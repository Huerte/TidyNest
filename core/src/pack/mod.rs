//! Saving space without losing anything: zip, unzip and shrink.
//!
//! Three rules hold everywhere:
//! - Nothing is ever overwritten. A taken name gets " (2)".
//! - A new zip is read back and checked before it gets its real name.
//! - Originals are only offered for removal when every one of them is in the zip.

#[cfg(windows)]
mod shrink;
mod suggest;
mod unzip;
mod zip_up;

#[cfg(windows)]
pub use shrink::{shrink, Shrunk};
pub use suggest::{find_old, Suggestion};
pub use unzip::{can_unpack, unpack, Unpacked};
pub use zip_up::{pack, Packed};

use std::fs;
use std::io;
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};

pub(crate) const REPARSE_POINT: u32 = 0x400;
/// Cloud files that are not on this PC. Reading one would download it.
pub(crate) const ONLINE_ONLY: u32 = 0x1000 | 0x40000 | 0x400000;
const STOPPED: &str = "Stopped.";

/// Shared with whoever is watching a long job.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn start(&self, total: u64) {
        self.done.store(0, Ordering::SeqCst);
        self.total.store(total, Ordering::SeqCst);
    }
    fn check(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    }
}

/// Copies while counting, and stops when asked or when there is more than `most`.
fn pour(from: &mut dyn io::Read, to: &mut dyn io::Write, most: u64, progress: &Progress) -> io::Result<u64> {
    let mut buffer = vec![0u8; 256 * 1024];
    let mut copied = 0u64;
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other(STOPPED));
        }
        let n = from.read(&mut buffer)?;
        if n == 0 {
            return Ok(copied);
        }
        copied += n as u64;
        if copied > most {
            return Err(io::Error::other("The file is bigger than it says."));
        }
        to.write_all(&buffer[..n])?;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// `dir\stem.ext`, or `dir\stem (2).ext` and so on. `ext` includes the dot, or is empty.
fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}{ext}"));
    let mut n = 2;
    while fs::symlink_metadata(&path).is_ok() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 12)
}

/// File time to the local calendar time that zip files store.
#[cfg(windows)]
fn local_time(filetime: u64) -> Option<zip::DateTime> {
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;
    let utc = FILETIME { dwLowDateTime: filetime as u32, dwHighDateTime: (filetime >> 32) as u32 };
    let mut local = FILETIME::default();
    let mut t = SYSTEMTIME::default();
    // SAFETY: valid in and out pointers.
    let ok = unsafe { FileTimeToLocalFileTime(&utc, &mut local) != 0 && FileTimeToSystemTime(&local, &mut t) != 0 };
    if !ok {
        return None;
    }
    zip::DateTime::from_date_and_time(t.wYear, t.wMonth as u8, t.wDay as u8, t.wHour as u8, t.wMinute as u8, t.wSecond as u8).ok()
}

/// The other way round, for unzipped files.
#[cfg(windows)]
fn file_time(time: zip::DateTime) -> Option<std::time::SystemTime> {
    use windows_sys::Win32::Storage::FileSystem::LocalFileTimeToFileTime;
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;
    let t = SYSTEMTIME {
        wYear: time.year(),
        wMonth: time.month().into(),
        wDay: time.day().into(),
        wHour: time.hour().into(),
        wMinute: time.minute().into(),
        wSecond: time.second().into(),
        ..Default::default()
    };
    let mut local = FILETIME::default();
    let mut utc = FILETIME::default();
    // SAFETY: valid in and out pointers.
    let ok = unsafe { SystemTimeToFileTime(&t, &mut local) != 0 && LocalFileTimeToFileTime(&local, &mut utc) != 0 };
    let ticks = ((utc.dwHighDateTime as u64) << 32) | utc.dwLowDateTime as u64;
    let since_1970 = ticks.checked_sub(116_444_736_000_000_000)?;
    ok.then(|| std::time::UNIX_EPOCH + std::time::Duration::from_nanos(since_1970.saturating_mul(100)))
}

#[cfg(unix)]
fn local_time(filetime: u64) -> Option<zip::DateTime> {
    let seconds = (filetime / 10_000_000).checked_sub(11_644_473_600)? as libc::time_t;
    // SAFETY: a zeroed tm is a valid out value, and both pointers live through the call.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&seconds, &mut t).is_null() {
            return None;
        }
        t
    };
    let year = u16::try_from(t.tm_year + 1900).ok()?;
    zip::DateTime::from_date_and_time(year, t.tm_mon as u8 + 1, t.tm_mday as u8, t.tm_hour as u8, t.tm_min as u8, t.tm_sec as u8).ok()
}

#[cfg(unix)]
fn file_time(time: zip::DateTime) -> Option<std::time::SystemTime> {
    // SAFETY: a zeroed tm is valid; every field that matters is set below.
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    t.tm_year = i32::from(time.year()) - 1900;
    t.tm_mon = i32::from(time.month()) - 1;
    t.tm_mday = time.day().into();
    t.tm_hour = time.hour().into();
    t.tm_min = time.minute().into();
    t.tm_sec = time.second().into();
    t.tm_isdst = -1;
    // SAFETY: valid pointer to the struct above.
    let seconds = unsafe { libc::mktime(&mut t) };
    u64::try_from(seconds).ok().map(|s| std::time::UNIX_EPOCH + std::time::Duration::from_secs(s))
}

/// Every file and folder under `root`, links not followed. An unreadable folder is an error:
/// we must know everything that is in there.
fn walk(root: &Path, visit: &mut dyn FnMut(PathBuf, fs::Metadata)) -> io::Result<()> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_dir() && meta.file_attributes() & REPARSE_POINT == 0 {
                stack.push(entry.path());
            }
            visit(entry.path(), meta);
        }
    }
    Ok(())
}
