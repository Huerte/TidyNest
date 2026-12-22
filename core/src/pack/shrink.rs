//! Making a folder take less space while every file stays usable, with the compression built into
//! Windows (`compact.exe`, the same idea as CompactOS). Undone the same way.

use super::{walk, Progress, ONLINE_ONLY};
use crate::clean::check_folder;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, serde::Serialize)]
pub struct Shrunk {
    /// Bytes on disk before and after.
    pub before: u64,
    pub after: u64,
}

fn on_disk(path: &Path, length: u64) -> u64 {
    let wide: Vec<u16> = r"\\?\".encode_utf16().chain(path.as_os_str().encode_wide()).chain([0]).collect();
    let mut high = 0u32;
    // SAFETY: NUL-terminated path and a valid out pointer.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == u32::MAX && high == 0 {
        return length;
    }
    ((high as u64) << 32) | low as u64
}

fn measure(folder: &Path, progress: &Progress) -> Result<u64, String> {
    let mut size = 0;
    let mut cloud = false;
    walk(folder, &mut |path, meta| {
        if meta.is_file() {
            cloud |= meta.file_attributes() & ONLINE_ONLY != 0;
            size += on_disk(&path, meta.len());
        }
    })
    .map_err(|_| "Part of this folder cannot be read.".to_string())?;
    progress.check()?;
    if cloud {
        return Err("Some files here are only in the cloud. Shrinking would download them.".into());
    }
    Ok(size)
}

/// Shrinks `folder`, or brings it back to normal when `undo` is true.
pub fn shrink(folder: &Path, undo: bool, progress: &Progress) -> Result<Shrunk, String> {
    check_folder(folder)?;
    let Some(text) = folder.to_str().filter(|_| folder.parent().is_some()) else {
        return Err("A whole drive cannot be shrunk.".into());
    };
    let windows = std::env::var_os("SystemRoot").ok_or("Windows was not found.")?;
    progress.start(0);
    let before = measure(folder, progress)?;
    let mut command = Command::new(PathBuf::from(windows).join("System32").join("compact.exe"));
    command.raw_arg(if undo { "/u" } else { "/c" });
    // Windows names cannot contain quotes, so quoting the path is enough.
    command.raw_arg(format!("\"/s:{text}\"")).raw_arg("/a /i /q").raw_arg(if undo { "/exe" } else { "/exe:lzx" });
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|_| "Windows could not start compressing.".to_string())?;
    loop {
        if let Err(why) = progress.check() {
            // Files already done stay compressed and keep working.
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return Err("Compressing stopped unexpectedly.".into()),
        }
    }
    Ok(Shrunk { before, after: measure(folder, progress)? })
}
