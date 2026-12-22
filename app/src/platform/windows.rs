use super::Space;
use std::path::PathBuf;
use std::process::Command;
use std::os::windows::process::CommandExt;
use tauri::{AppHandle, Manager};
use tidynest_core::clean::Places;

/// Buttons on the Home page and Tidy page: the label, and the folder behind it.
pub const QUICK_FOLDERS: [&str; 3] = ["Downloads", "Desktop", "Documents"];
pub const PERSONAL: [&str; 6] = ["Downloads", "Desktop", "Documents", "Pictures", "Videos", "Music"];

/// Asks Windows where a personal folder is: OneDrive often moves Desktop and Documents.
pub fn personal_folder(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let paths = app.path();
    match name {
        "Downloads" => paths.download_dir(),
        "Desktop" => paths.desktop_dir(),
        "Documents" => paths.document_dir(),
        "Pictures" => paths.picture_dir(),
        "Videos" => paths.video_dir(),
        "Music" => paths.audio_dir(),
        _ => return None,
    }
    .ok()
    .filter(|p| p.is_dir())
}

/// The drive Windows is on, such as `C:\`.
pub fn main_drive() -> Option<String> {
    Some(format!("{}\\", std::env::var("SystemDrive").ok()?))
}

pub fn disk_space() -> Option<Space> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let root: Vec<u16> = main_drive()?.encode_utf16().chain([0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: NUL-terminated string and two valid out pointers; the last one may be null.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0).then_some(Space { free, total })
}

/// Every drive that is built in.
pub fn search_roots() -> Vec<PathBuf> {
    ('A'..='Z')
        .filter(|letter| {
            let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
            // SAFETY: NUL-terminated string that outlives the call. 3 means a fixed drive.
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 3 }
        })
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .collect()
}

pub fn skipped_by_search() -> Vec<PathBuf> {
    search_roots().iter().map(|d| d.join("$Recycle.Bin")).collect()
}

pub fn places(app: &AppHandle) -> Result<Places, String> {
    let p = app.path();
    let read = || -> tauri::Result<Places> {
        Ok(Places {
            home: p.home_dir()?,
            local: p.local_data_dir()?,
            roaming: p.data_dir()?,
            temp: std::env::temp_dir(),
            personal: PERSONAL.iter().filter_map(|n| personal_folder(app, n)).collect(),
        })
    };
    read().map_err(|e| e.to_string())
}

/// Folders Windows itself needs.
pub fn system_folders() -> Vec<PathBuf> {
    ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect()
}

pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    trash::delete_all(paths).map_err(|_| "Windows could not move it to the Recycle Bin. Is a file open?".to_string())
}

pub fn explorer(argument: String) -> Result<(), String> {
    Command::new("explorer.exe").raw_arg(argument).spawn().map(drop).map_err(|e| e.to_string())
}
