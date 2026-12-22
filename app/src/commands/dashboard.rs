use super::blocking;
use crate::platform::{self, Space};
use crate::state::{history_file, App};
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::AppHandle;
use tidynest_core::history::{self, Summary};
use tidynest_core::usage::{self, Slice};

#[derive(Serialize)]
pub struct Dashboard {
    space: Option<Space>,
    history: Summary,
}

#[tauri::command(async)]
pub fn dashboard(app: AppHandle) -> Dashboard {
    let history = history_file(&app).map(|f| history::summary(&f, 6)).unwrap_or_default();
    Dashboard { space: platform::disk_space(), history }
}

/// What fills the drive. None until the whole drive has been looked at once.
#[tauri::command]
pub async fn space_map(state: App<'_>) -> Result<Option<Vec<Slice>>, String> {
    let shared = state.inner().clone();
    blocking(move || {
        if !shared.complete.load(Ordering::SeqCst) {
            return None;
        }
        let space = platform::disk_space()?;
        let drive = platform::main_drive()?;
        let (generation, index) = shared.index();
        let slices = shared.space_map.get(generation, || usage::by_kind(&index, &drive, space.total - space.free));
        Some((*slices).clone())
    })
    .await
}
