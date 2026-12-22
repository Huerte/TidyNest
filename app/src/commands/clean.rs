use super::{blocking, remember};
use crate::platform;
use crate::state::{personal_folders, App};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tauri::AppHandle;
use tidynest_core::clean::{self, Item, Report};
use tidynest_core::history::Action;
use tidynest_core::search::Index;

/// Looks for things to clean: in one folder, or on the whole PC when there is no folder.
#[tauri::command]
pub async fn clean_check(app: AppHandle, state: App<'_>, folder: Option<PathBuf>) -> Result<Vec<Item>, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let items = match folder {
            Some(folder) => {
                clean::check_folder(&folder)?;
                let roots = [folder.clone()];
                let index = Index::scan(&roots, &[], &AtomicBool::new(false), &AtomicUsize::new(0));
                clean::find_leftovers(&index, Some(&folder), &roots)
            }
            None => {
                let places = platform::places(&app)?;
                let (_, index) = shared.index();
                let mut items = clean::find_junk(&places, Some(&index));
                items.extend(clean::find_leftovers(&index, None, &places.personal));
                items
            }
        };
        let items = clean::number(items);
        *shared.cleanable.lock().unwrap() = items.clone();
        Ok(items)
    })
    .await?
}

/// Looks for files saved more than once in the personal folders.
#[tauri::command]
pub async fn copies_check(app: AppHandle, state: App<'_>) -> Result<Vec<Item>, String> {
    let shared = state.inner().clone();
    shared.cancel.store(false, Ordering::SeqCst);
    blocking(move || {
        // A fresh look, so the search index is not locked while files are being compared.
        let roots = personal_folders(&app);
        let index = Index::scan(&roots, &[], &shared.cancel, &AtomicUsize::new(0));
        let items = clean::number(clean::find_copies(&index, &roots, &shared.cancel));
        if shared.cancel.load(Ordering::SeqCst) {
            return Err("Stopped.".into());
        }
        *shared.cleanable.lock().unwrap() = items.clone();
        Ok(items)
    })
    .await?
}

#[tauri::command(async)]
pub fn copies_stop(state: App<'_>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// The cache of other apps is cleared by CacheHelper.kt; the page tells what was really freed, for the diary.
#[cfg(not(windows))]
#[tauri::command(async)]
pub fn cache_cleared(app: AppHandle, items: usize, freed: u64) {
    remember(&app, Action::Clean, items, freed, 0, [("all_apps".to_string(), freed)].into());
}

#[tauri::command]
pub async fn clean_items(app: AppHandle, state: App<'_>, ids: HashSet<usize>) -> Result<Report, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        let items = std::mem::take(&mut *shared.cleanable.lock().unwrap());
        if items.is_empty() {
            return Err("Please check again first.".to_string());
        }
        let places = platform::places(&app)?;
        let mut keep = places.personal;
        keep.extend([places.home, places.local, places.roaming, places.temp]);
        keep.extend(platform::system_folders());
        let recycle = |path: &Path| platform::recycle(&[path.to_path_buf()]);
        let report = clean::apply(&items, &ids, &keep, &recycle);
        let kinds = report.kinds.iter().filter_map(|(k, bytes)| Some((serde_json::to_value(k).ok()?.as_str()?.to_string(), *bytes)));
        shared.old_things.clear();
        shared.space_map.clear();
        remember(&app, Action::Clean, report.done, report.freed, report.recycled, kinds.collect());
        Ok(report)
    })
    .await?
}
