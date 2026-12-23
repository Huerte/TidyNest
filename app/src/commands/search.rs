use super::blocking;
use crate::indexer;
use crate::platform;
use crate::state::App;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::Ordering;
use tauri::AppHandle;
use tidynest_core::search::{now, Hit, Query};

#[tauri::command]
pub async fn find(
    app: AppHandle,
    state: App<'_>,
    text: String,
    kind: Option<String>,
    under: Option<String>,
    days: u32,
    limit: Option<usize>,
) -> Result<Vec<Hit>, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let under = under.and_then(|name| platform::personal_folder(&app, &name)).map(|p| p.to_string_lossy().into_owned());
        let since = if days == 0 { 0 } else { now().saturating_sub(days.saturating_mul(86_400)) };
        let mut hits = shared.live.read().unwrap().search(&Query { text, under, kind, since }, limit.unwrap_or(100).min(600));
        // Drop anything removed since it was indexed.
        hits.retain(|h| Path::new(&h.path).symlink_metadata().is_ok());
        hits
    })
    .await
}

#[derive(Serialize)]
pub struct Status {
    items: usize,
    scanning: bool,
    scanned: usize,
    complete: bool,
}

#[tauri::command(async)]
pub fn index_status(state: App<'_>) -> Status {
    Status {
        items: state.index().1.len(),
        scanning: state.scanning.load(Ordering::SeqCst),
        scanned: state.scanned.load(Ordering::Relaxed),
        complete: state.complete.load(Ordering::SeqCst),
    }
}

#[tauri::command(async)]
pub fn rescan(app: AppHandle, state: App<'_>) {
    indexer::start_scan(app, state.inner().clone(), false);
}
