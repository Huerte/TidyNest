//! Keeps the search index filled: loads the saved one, scans, watches for changes.

use crate::platform;
use crate::state::{personal_folders, Shared};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tidynest_core::search::Index;

/// A list saved this recently is used as it is, without looking again at every start.
const FRESH: Duration = Duration::from_secs(3600);

fn saved_at(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("index.bin"))
}

pub fn run(app: AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        let _watcher = watch(&app, shared.clone());
        let file = saved_at(&app);
        match file.as_ref().and_then(|f| Index::load(f).ok()) {
            Some(index) => {
                let old = shared.live.write().unwrap().replace(index);
                drop(old);
                shared.complete.store(true, Ordering::SeqCst);
                let age = file.and_then(|f| f.metadata().ok()?.modified().ok()?.elapsed().ok());
                if age.is_none_or(|a| a > FRESH) {
                    // Let the window open and the first clicks happen before looking again.
                    std::thread::sleep(Duration::from_secs(15));
                    start_scan(app, shared, true);
                }
            }
            None => start_scan(app, shared, false),
        }
        // The watcher stops when dropped, so this thread stays to hold it.
        loop {
            std::thread::park();
        }
    });
}

/// `quietly` is for refreshing what is already there.
pub fn start_scan(app: AppHandle, shared: Arc<Shared>, quietly: bool) {
    if shared.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let never = AtomicBool::new(false);
        let roots = platform::search_roots();
        let skip = platform::skipped_by_search();

        // First run: make personal folders searchable within seconds.
        if shared.index().1.is_empty() {
            shared.scanned.store(0, Ordering::Relaxed);
            let first = Index::scan(&personal_folders(&app), &skip, &never, &shared.scanned);
            let old = shared.live.write().unwrap().replace(first);
            drop(old);
        }

        shared.scanned.store(0, Ordering::Relaxed);
        shared.live.write().unwrap().begin_scan();
        let scan = if quietly { Index::scan_quietly } else { Index::scan };
        let full = scan(&roots, &skip, &never, &shared.scanned);
        if let Some(file) = saved_at(&app) {
            let saved = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| full.save(&file));
            if let Err(e) = saved {
                eprintln!("could not save the index: {e}");
            }
        }
        // Dropped after the lock is free again: a big list takes a moment to let go.
        let old = shared.live.write().unwrap().replace(full);
        drop(old);
        shared.complete.store(true, Ordering::SeqCst);
        shared.scanning.store(false, Ordering::SeqCst);
    });
}

/// Changes are gathered for a moment and taken in together, so a busy program cannot keep the
/// list locked.
#[cfg(windows)]
fn watch(app: &AppHandle, shared: Arc<Shared>) -> Option<notify::RecommendedWatcher> {
    use notify::{RecursiveMode, Watcher};
    use std::collections::HashSet;
    use tidynest_core::search::Change;

    let (send, receive) = std::sync::mpsc::sync_channel::<PathBuf>(10_000);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        for path in event.paths {
            // Apps write to AppData constantly; the next scan picks those up.
            if !path.to_string_lossy().contains("\\AppData\\") {
                // Full means a flood of changes; the next scan catches up.
                let _ = send.try_send(path);
            }
        }
    })
    .ok()?;
    watcher.watch(&app.path().home_dir().ok()?, RecursiveMode::Recursive).ok()?;
    std::thread::spawn(move || {
        tidynest_core::sys::run_in_background();
        while let Ok(first) = receive.recv() {
            std::thread::sleep(Duration::from_secs(1));
            let mut paths: HashSet<PathBuf> = receive.try_iter().take(10_000).collect();
            paths.insert(first);
            let changes: Vec<Change> = paths.iter().map(Change::read).collect();
            shared.live.write().unwrap().apply(changes);
        }
    });
    Some(watcher)
}
