//! Folders, the device and opening things.

use super::blocking;
use crate::platform::{self, personal_folder};
use serde::Serialize;
use std::path::PathBuf;
use tauri::AppHandle;

#[derive(Serialize)]
pub struct Folder {
    name: String,
    path: PathBuf,
}

#[tauri::command(async)]
pub fn quick_folders(app: AppHandle) -> Vec<Folder> {
    platform::QUICK_FOLDERS
        .into_iter()
        .filter_map(|name| Some(Folder { name: name.into(), path: personal_folder(&app, name)? }))
        .collect()
}

#[cfg(desktop)]
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    blocking(move || app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok())).await
}

/// `archives` limits the choice to files that can be unzipped.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_files(app: AppHandle, archives: bool) -> Result<Vec<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    blocking(move || {
        let mut dialog = app.dialog().file();
        if archives {
            dialog = dialog.add_filter("Zip files", &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz"]);
        }
        let picked = if archives { dialog.blocking_pick_file().map(|f| vec![f]) } else { dialog.blocking_pick_files() };
        picked.unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect()
    })
    .await
}

#[derive(Serialize)]
pub struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: u64,
}

#[derive(Serialize)]
pub struct Listing {
    path: PathBuf,
    /// None at the top, so the chooser cannot leave the user's own storage.
    parent: Option<PathBuf>,
    entries: Vec<Entry>,
}

/// One folder, for the chooser used where the system has none that gives real paths.
#[tauri::command]
pub async fn list_dir(path: Option<PathBuf>) -> Result<Listing, String> {
    blocking(move || {
        let top = tidynest_core::sys::home_dir().ok_or("No storage found.")?;
        let path = path.filter(|p| p.starts_with(&top)).unwrap_or_else(|| top.clone());
        let read = std::fs::read_dir(&path).map_err(|_| "This folder cannot be opened. Is access allowed?".to_string())?;
        let mut entries: Vec<Entry> = read
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                let meta = e.metadata().ok();
                let modified = meta.as_ref().and_then(|m| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok());
                Some(Entry {
                    name,
                    path: e.path(),
                    is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                    size: meta.as_ref().filter(|m| m.is_file()).map_or(0, |m| m.len()),
                    modified: modified.map_or(0, |d| d.as_secs()),
                })
            })
            .collect();
        entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
        let parent = (path != top).then(|| path.parent().map(PathBuf::from)).flatten();
        Ok(Listing { path, parent, entries })
    })
    .await?
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn open_item(path: String, reveal: bool) -> Result<(), String> {
    if !std::path::Path::new(&path).exists() {
        return Err("That item is no longer there.".into());
    }
    // Windows names cannot contain quotes, so quoting the path is enough.
    platform::explorer(if reveal { format!("/select,\"{path}\"") } else { format!("\"{path}\"") })
}

/// Opens one of the app's own two links in the browser. The page names it; it cannot pass an address.
#[cfg(windows)]
#[tauri::command(async)]
pub fn open_link(link: String) -> Result<(), String> {
    let url = match link.as_str() {
        "github" => "https://github.com/Huerte/TidyNest",
        "coffee" => "https://ko-fi.com/huerte",
        _ => return Err("Unknown link.".into()),
    };
    platform::explorer(format!("\"{url}\""))
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn open_recycle_bin() -> Result<(), String> {
    platform::explorer("shell:RecycleBinFolder".into())
}

/// What the phone's own bin holds.
#[cfg(not(windows))]
#[tauri::command(async)]
pub fn bin_list() -> Vec<tidynest_core::bin::Binned> {
    tidynest_core::bin::list(&platform::bin_folder())
}

#[cfg(not(windows))]
#[tauri::command(async)]
pub fn bin_restore(id: String) -> Result<(), String> {
    tidynest_core::bin::restore(&platform::bin_folder(), &id)
}

#[cfg(not(windows))]
#[tauri::command(async)]
pub fn bin_empty(app: tauri::AppHandle) -> u64 {
    let freed = tidynest_core::bin::empty(&platform::bin_folder());
    if freed > 0 {
        super::remember(&app, tidynest_core::history::Action::Empty, 1, freed, 0, Default::default());
    }
    freed
}
