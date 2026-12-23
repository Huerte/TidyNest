//! What the window can ask for. Each command is thin: the work is in tidynest-core.

pub mod clean;
pub mod dashboard;
pub mod files;
pub mod organize;
pub mod pack;
pub mod search;
pub mod system;

use crate::state::history_file;
use std::collections::BTreeMap;
use tauri::AppHandle;
use tidynest_core::history::{self, Action, Entry};
use tidynest_core::search::now;

/// Writes one line in the diary. Losing it never spoils the work itself.
fn remember(app: &AppHandle, action: Action, items: usize, freed: u64, recycled: u64, kinds: BTreeMap<String, u64>) {
    if items == 0 {
        return;
    }
    write(app, Entry { when: now(), action, items, freed, recycled, saved: 0, kinds });
}

/// The diary line for zipping and shrinking.
fn remember_saved(app: &AppHandle, action: Action, items: usize, saved: u64) {
    write(app, Entry { when: now(), action, items, freed: 0, recycled: 0, saved, kinds: BTreeMap::new() });
}

fn write(app: &AppHandle, entry: Entry) {
    if let Some(file) = history_file(app) {
        if let Err(e) = history::add(&file, &entry) {
            eprintln!("could not write the history: {e}");
        }
    }
}

/// Runs slow work away from the window so it never freezes.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}
