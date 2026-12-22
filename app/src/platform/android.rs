use super::Space;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tidynest_core::clean::Places;

pub const QUICK_FOLDERS: [&str; 3] = ["Downloads", "Camera", "Documents"];
pub const PERSONAL: [&str; 6] = ["Downloads", "Camera", "Documents", "Pictures", "Videos", "Music"];
const STORAGE: &str = "/storage/emulated/0";

/// Android uses the same folder names on every phone.
pub fn personal_folder(_app: &AppHandle, name: &str) -> Option<PathBuf> {
    let folder = match name {
        "Downloads" => "Download",
        "Camera" => "DCIM",
        "Documents" => "Documents",
        "Pictures" => "Pictures",
        "Videos" => "Movies",
        "Music" => "Music",
        _ => return None,
    };
    Some(PathBuf::from(STORAGE).join(folder)).filter(|p| p.is_dir())
}

pub fn main_drive() -> Option<String> {
    Some(format!("{STORAGE}/"))
}

pub fn disk_space() -> Option<Space> {
    let path = c"/storage/emulated/0";
    // SAFETY: a zeroed statvfs is a valid out value; both pointers live through the call.
    let stats = unsafe {
        let mut stats: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(path.as_ptr(), &mut stats) != 0 {
            return None;
        }
        stats
    };
    let block = stats.f_frsize as u64;
    Some(Space { free: stats.f_bavail as u64 * block, total: stats.f_blocks as u64 * block })
}

pub fn search_roots() -> Vec<PathBuf> {
    vec![PathBuf::from(STORAGE)]
}

/// Other apps' private folders cannot be read, and what was thrown away should not turn up.
pub fn skipped_by_search() -> Vec<PathBuf> {
    ["Android/data", "Android/obb", ".TidyNestBin"].iter().map(|d| PathBuf::from(STORAGE).join(d)).collect()
}

pub fn places(app: &AppHandle) -> Result<Places, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(Places {
        home: PathBuf::from(STORAGE),
        local: data.clone(),
        roaming: data.clone(),
        temp: data,
        personal: PERSONAL.iter().filter_map(|n| personal_folder(app, n)).collect(),
    })
}

pub fn system_folders() -> Vec<PathBuf> {
    vec![PathBuf::from(STORAGE).join("Android")]
}

pub fn bin_folder() -> PathBuf {
    PathBuf::from(STORAGE).join(".TidyNestBin")
}

pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    paths.iter().try_for_each(|p| tidynest_core::bin::put(&bin_folder(), p))
}
