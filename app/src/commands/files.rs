//! Rename, move and delete, for one's own files.

use super::blocking;
use crate::platform;
use crate::state::App;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tidynest_core::files;

/// Folders that stay where they are, whatever is asked.
fn keep(app: &AppHandle) -> Result<Vec<PathBuf>, String> {
    let places = platform::places(app)?;
    let mut keep = places.personal;
    keep.extend([places.home, places.local, places.roaming, places.temp]);
    keep.extend(platform::system_folders());
    #[cfg(not(windows))]
    keep.push(platform::bin_folder());
    Ok(keep)
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
}

/// Does one thing to each path, and says which were left alone and why.
async fn each(
    app: AppHandle,
    state: App<'_>,
    paths: Vec<PathBuf>,
    act: impl Fn(&Path, &[PathBuf]) -> Result<(), String> + Send + 'static,
) -> Result<Vec<(String, String)>, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        let keep = keep(&app)?;
        let failed = paths.iter().filter_map(|p| act(p, &keep).err().map(|why| (name_of(p), why))).collect();
        shared.old_things.clear();
        shared.space_map.clear();
        Ok(failed)
    })
    .await?
}

#[tauri::command]
pub async fn rename_item(app: AppHandle, state: App<'_>, path: PathBuf, name: String) -> Result<(), String> {
    let shared = state.inner().clone();
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        files::rename(&path, &name, &keep(&app)?).map(drop)
    })
    .await?
}

#[tauri::command]
pub async fn move_items(app: AppHandle, state: App<'_>, paths: Vec<PathBuf>, folder: PathBuf) -> Result<Vec<(String, String)>, String> {
    each(app, state, paths, move |p, keep| files::move_into(p, &folder, keep)).await
}

/// To the Recycle Bin on a PC, to TidyNest's own bin on a phone: never gone at once.
#[tauri::command]
pub async fn delete_items(app: AppHandle, state: App<'_>, paths: Vec<PathBuf>) -> Result<Vec<(String, String)>, String> {
    each(app, state, paths, |p, keep| {
        files::check(p, keep)?;
        platform::recycle(&[p.to_path_buf()])
    })
    .await
}
