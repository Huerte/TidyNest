//! The few things Windows and Android do differently. Everything else in the engine is shared.

use std::path::{Path, PathBuf};

/// Between the parts of a path.
pub const SEP: char = std::path::MAIN_SEPARATOR;

#[cfg(windows)]
pub use std::os::windows::fs::MetadataExt;

/// The same questions Windows answers about a file, asked the same way. Times are in Windows
/// ticks (100 ns since 1601) so the rest of the engine has one kind of time.
#[cfg(unix)]
pub trait MetadataExt {
    fn file_attributes(&self) -> u32;
    fn file_size(&self) -> u64;
    fn last_write_time(&self) -> u64;
    fn creation_time(&self) -> u64;
    fn last_access_time(&self) -> u64;
}

#[cfg(unix)]
fn ticks(seconds: i64) -> u64 {
    (seconds.max(0) as u64 + 11_644_473_600) * 10_000_000
}

#[cfg(unix)]
impl MetadataExt for std::fs::Metadata {
    fn file_attributes(&self) -> u32 {
        // Only "this is a link" matters here; hidden names start with a dot and are checked by name.
        if self.file_type().is_symlink() { 0x400 } else { 0 }
    }
    fn file_size(&self) -> u64 {
        self.len()
    }
    fn last_write_time(&self) -> u64 {
        ticks(std::os::unix::fs::MetadataExt::mtime(self))
    }
    fn creation_time(&self) -> u64 {
        self.last_write_time()
    }
    fn last_access_time(&self) -> u64 {
        ticks(std::os::unix::fs::MetadataExt::atime(self))
    }
}

/// The user's own top folder.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(unix)]
    return Some(PathBuf::from("/storage/emulated/0"));
}

/// Lets the rest of the PC or phone go first: for work nobody is waiting on.
pub fn run_in_background() {
    #[cfg(windows)]
    // SAFETY: changes only the priority of the calling thread.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
    #[cfg(unix)]
    // SAFETY: as above; 0 means the calling thread on Linux.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

/// Rename that fails if the destination exists (`std::fs::rename` would replace it).
#[cfg(windows)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| {
        let mut v: Vec<u16> = Vec::new();
        let s = p.as_os_str();
        // Long path prefix so deeply nested names do not hit the 260 character limit.
        if p.is_absolute() && !s.to_string_lossy().starts_with(r"\\") {
            v.extend(r"\\?\".encode_utf16());
        }
        v.extend(s.encode_wide());
        v.push(0);
        v
    };
    let (f, t) = (wide(from), wide(to));
    // SAFETY: both buffers are NUL-terminated and live for the duration of the call.
    if unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), 0) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other);
    let (f, t) = (c(from)?, c(to)?);
    const NO_REPLACE: libc::c_uint = 1;
    // SAFETY: two NUL-terminated paths that outlive the call.
    let done = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, f.as_ptr(), libc::AT_FDCWD, t.as_ptr(), NO_REPLACE) };
    if done == 0 {
        return Ok(());
    }
    let why = std::io::Error::last_os_error();
    // Some phone storage does not know the flag: look first, then rename.
    if matches!(why.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EPERM)) {
        if std::fs::symlink_metadata(to).is_ok() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        return std::fs::rename(from, to);
    }
    Err(why)
}
