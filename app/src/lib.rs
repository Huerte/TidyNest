//! TidyNest for Windows and Android: one window over the same engine.

mod commands;
mod indexer;
mod platform;
mod state;

use commands::{clean, dashboard, files, organize, pack, search, system};
use state::Shared;
use std::io::Write;
use std::sync::Arc;
use tauri::Manager;

/// The app has no console, so write crashes where they can be found and reported.
fn log_crashes(app: &tauri::AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else { return };
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("error.log")) {
            let _ = writeln!(file, "TidyNest {}: {info}", env!("CARGO_PKG_VERSION"));
        }
        usual(info);
    }));
}

/// One window only, and Ctrl+Shift+Space brings it forward to search.
#[cfg(desktop)]
fn desktop_extras(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri::Emitter;
    use tauri_plugin_global_shortcut::ShortcutState;
    fn show(app: &tauri::AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        show(app);
                        let _ = app.emit("focus-search", ());
                    }
                })
                .build(),
        )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = Arc::new(Shared::default());
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = desktop_extras(builder);
    builder
        .manage(shared.clone())
        .setup(move |app| {
            log_crashes(app.handle());
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                // Until the page is drawn, show its background colour instead of white.
                if let Some(window) = app.get_webview_window("main") {
                    if matches!(window.theme(), Ok(tauri::Theme::Dark)) {
                        let _ = window.set_background_color(Some(tauri::window::Color(0x20, 0x20, 0x20, 0xff)));
                    }
                }
                // Another program may own the shortcut; the app still works without it.
                if let Err(e) = app.global_shortcut().register("Ctrl+Shift+Space") {
                    eprintln!("shortcut unavailable: {e}");
                }
            }
            indexer::run(app.handle().clone(), shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            organize::preview,
            organize::organize_items,
            organize::undo,
            organize::can_undo,
            search::find,
            search::index_status,
            search::rescan,
            clean::clean_check,
            clean::clean_items,
            #[cfg(not(windows))]
            clean::cache_cleared,
            clean::copies_check,
            clean::copies_stop,
            dashboard::dashboard,
            dashboard::space_map,
            system::quick_folders,
            system::list_dir,
            files::rename_item,
            files::move_items,
            files::delete_items,
            #[cfg(desktop)]
            system::pick_folder,
            #[cfg(desktop)]
            system::pick_files,
            #[cfg(windows)]
            system::open_item,
            #[cfg(windows)]
            system::open_recycle_bin,
            #[cfg(windows)]
            system::open_link,
            #[cfg(not(windows))]
            system::bin_list,
            #[cfg(not(windows))]
            system::bin_restore,
            #[cfg(not(windows))]
            system::bin_empty,
            pack::old_things,
            pack::zip_old,
            pack::zip_paths,
            pack::unzip_file,
            #[cfg(windows)]
            pack::shrink_folder,
            pack::remove_originals,
            pack::pack_stop
        ])
        .run(tauri::generate_context!())
        .expect("TidyNest could not start");
}
