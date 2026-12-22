//! Zip, unzip and shrink. One job runs at a time and reports how far it is.

use super::{blocking, remember_saved};
use crate::platform;
use crate::state::{personal_folders, App, Shared};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tidynest_core::clean;
use tidynest_core::history::Action;
use tidynest_core::pack::{self, Packed, Suggestion, Unpacked};
#[cfg(windows)]
use tidynest_core::pack::Shrunk;

#[derive(Serialize, Clone)]
struct Tick {
    done: u64,
    total: u64,
}

/// Runs one job away from the window, telling the page how far it is.
async fn job<T: Send + 'static>(
    app: AppHandle,
    shared: Arc<Shared>,
    work: impl FnOnce(&AppHandle, &Shared) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        shared.progress.cancel.store(false, Ordering::SeqCst);
        shared.progress.start(0);
        let finished = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !finished.load(Ordering::SeqCst) {
                    let p = &shared.progress;
                    let _ = app.emit("pack-progress", Tick { done: p.done.load(Ordering::Relaxed), total: p.total.load(Ordering::Relaxed) });
                    std::thread::sleep(Duration::from_millis(150));
                }
            });
            let result = work(&app, &shared);
            finished.store(true, Ordering::SeqCst);
            result
        })
    })
    .await?
}

#[tauri::command(async)]
pub fn pack_stop(state: App<'_>) {
    state.progress.cancel.store(true, Ordering::SeqCst);
}

/// Old folders, projects and documents worth zipping or shrinking.
#[tauri::command]
pub async fn old_things(app: AppHandle, state: App<'_>) -> Result<Vec<Suggestion>, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let (generation, index) = shared.index();
        let found = shared.old_things.get(generation, || {
            let never: Vec<PathBuf> = tidynest_core::sys::home_dir().into_iter().collect();
            pack::find_old(&index, &personal_folders(&app), &never)
        });
        // The index can be a little behind the disk.
        let found: Vec<Suggestion> = found.iter().filter(|s| s.paths.iter().all(|p| p.exists())).cloned().collect();
        *shared.suggestions.lock().unwrap() = found.clone();
        found
    })
    .await
}

#[derive(Serialize)]
pub struct Zip {
    archive: PathBuf,
    original: u64,
    packed: u64,
    files: usize,
}

#[derive(Serialize, Default)]
pub struct Zipped {
    zips: Vec<Zip>,
    skipped: Vec<(String, String)>,
}

fn file_name(path: &Path) -> String {
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() };
    name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Files".into())
}

/// Each entry is one zip to make: what goes in, and what to call it.
fn zip_all(shared: &Shared, wanted: Vec<(Vec<PathBuf>, String)>) -> Result<Zipped, String> {
    let mut made: Vec<Packed> = Vec::new();
    let mut result = Zipped::default();
    for (paths, name) in wanted {
        for path in &paths {
            if path.is_dir() {
                clean::check_folder(path)?;
            }
        }
        let into = paths.first().and_then(|p| p.parent()).ok_or("Nothing was chosen.")?.to_path_buf();
        match pack::pack(&paths, &into, &name, &shared.progress) {
            Ok(packed) => {
                result.zips.push(Zip { archive: packed.archive.clone(), original: packed.original, packed: packed.packed, files: packed.files });
                result.skipped.extend(packed.skipped.clone());
                made.push(packed);
            }
            // Stopping or failing keeps the zips already finished.
            Err(why) if made.is_empty() => return Err(why),
            Err(why) => {
                result.skipped.push((name, why));
                break;
            }
        }
    }
    *shared.packed.lock().unwrap() = made;
    Ok(result)
}

#[tauri::command]
pub async fn zip_old(app: AppHandle, state: App<'_>, ids: Vec<usize>) -> Result<Zipped, String> {
    job(app, state.inner().clone(), move |_, shared| {
        let wanted = shared
            .suggestions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| ids.contains(&s.id))
            .map(|s| (s.paths.clone(), s.name.clone()))
            .collect();
        zip_all(shared, wanted)
    })
    .await
}

#[tauri::command]
pub async fn zip_paths(app: AppHandle, state: App<'_>, paths: Vec<PathBuf>) -> Result<Zipped, String> {
    job(app, state.inner().clone(), move |_, shared| {
        let name = paths.first().map(|p| file_name(p)).ok_or("Nothing was chosen.")?;
        zip_all(shared, vec![(paths, name)])
    })
    .await
}

/// Moves what was just zipped to the Recycle Bin, after checking the zips still hold all of it.
#[tauri::command]
pub async fn remove_originals(app: AppHandle, state: App<'_>) -> Result<Vec<(String, String)>, String> {
    job(app, state.inner().clone(), |app, shared| {
        let made = std::mem::take(&mut *shared.packed.lock().unwrap());
        let mut keep = personal_folders(app);
        keep.extend(app.path().home_dir());
        let mut failed = Vec::new();
        let (mut items, mut saved) = (0, 0);
        for packed in made {
            let name = file_name(&packed.archive);
            let roots = match packed.removable() {
                Ok(roots) => roots,
                Err(why) => {
                    failed.push((name, why));
                    continue;
                }
            };
            if roots.iter().any(|r| keep.iter().any(|k| k.starts_with(r))) {
                failed.push((name, "This is one of your main folders, so it stays.".into()));
                continue;
            }
            match platform::recycle(roots) {
                Ok(()) => {
                    items += packed.files;
                    saved += packed.original.saturating_sub(packed.packed);
                }
                Err(why) => failed.push((name, why)),
            }
        }
        shared.old_things.clear();
        shared.space_map.clear();
        remember_saved(app, Action::Zip, items, saved);
        Ok(failed)
    })
    .await
}

#[tauri::command]
pub async fn unzip_file(app: AppHandle, state: App<'_>, path: PathBuf) -> Result<Unpacked, String> {
    job(app, state.inner().clone(), move |_, shared| {
        let into = path.parent().ok_or("That file is no longer there.")?;
        // The free space known is for the main drive; other drives find out while writing.
        let on_main = platform::main_drive().is_some_and(|d| into.to_string_lossy().starts_with(&d));
        let free = platform::disk_space().filter(|_| on_main).map_or(u64::MAX, |s| s.free);
        pack::unpack(&path, into, free, &shared.progress)
    })
    .await
}

#[cfg(windows)]
#[tauri::command]
pub async fn shrink_folder(app: AppHandle, state: App<'_>, path: PathBuf, undo: bool) -> Result<Shrunk, String> {
    job(app, state.inner().clone(), move |app, shared| {
        let result = pack::shrink(&path, undo, &shared.progress)?;
        let change = result.before.abs_diff(result.after);
        if change > 0 {
            remember_saved(app, if undo { Action::Unshrink } else { Action::Shrink }, 1, change);
        }
        Ok(result)
    })
    .await
}
