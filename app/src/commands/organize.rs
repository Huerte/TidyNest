use super::{blocking, remember};
use crate::state::App;
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tidynest_core::history::Action;
use tidynest_core::organize::{self, Plan, Report};

fn journal_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map(|d| d.join("journal")).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn preview(state: App<'_>, path: PathBuf) -> Result<Plan, String> {
    let shared = state.inner().clone();
    blocking(move || {
        let built = organize::build(&path)?;
        *shared.plan.lock().unwrap() = Some(built.clone());
        Ok(built)
    })
    .await?
}

#[tauri::command]
pub async fn organize_items(app: AppHandle, state: App<'_>, ids: HashSet<usize>) -> Result<Report, String> {
    let shared = state.inner().clone();
    let journal = journal_dir(&app)?;
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        let plan = shared.plan.lock().unwrap().take().ok_or("Please choose the folder again.")?;
        let report = organize::apply(&plan, &ids, &journal)?;
        remember(&app, Action::Tidy, report.done, 0, 0, Default::default());
        Ok(report)
    })
    .await?
}

#[tauri::command]
pub async fn undo(app: AppHandle, state: App<'_>) -> Result<Report, String> {
    let shared = state.inner().clone();
    let journal = journal_dir(&app)?;
    blocking(move || {
        let _guard = shared.working.lock().unwrap();
        let report = organize::undo(&journal)?;
        remember(&app, Action::Undo, report.done, 0, 0, Default::default());
        Ok(report)
    })
    .await?
}

#[tauri::command(async)]
pub fn can_undo(app: AppHandle) -> bool {
    journal_dir(&app).is_ok_and(|d| organize::can_undo(&d))
}
