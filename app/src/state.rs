//! What the running app remembers.

use crate::platform;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Manager, State};
use tidynest_core::usage::Slice;
use tidynest_core::{clean, organize, pack, search};

/// A report that takes a while to make, kept until there is a new index.
pub struct Cached<T>(Mutex<Option<(u64, Arc<T>)>>);

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Cached(Mutex::new(None))
    }
}

impl<T> Cached<T> {
    /// Holds its own lock while working, so two screens asking at once do the work once.
    pub fn get(&self, generation: u64, make: impl FnOnce() -> T) -> Arc<T> {
        let mut saved = self.0.lock().unwrap();
        match &*saved {
            Some((from, value)) if *from == generation => value.clone(),
            _ => {
                let value = Arc::new(make());
                *saved = Some((generation, value.clone()));
                value
            }
        }
    }

    pub fn clear(&self) {
        *self.0.lock().unwrap() = None;
    }
}

#[derive(Default)]
pub struct Shared {
    /// The tidy preview on screen. Only its own items can be moved.
    pub plan: Mutex<Option<organize::Plan>>,
    /// The clean up list on screen. Only its own items can be removed.
    pub cleanable: Mutex<Vec<clean::Item>>,
    /// The old things on screen. Only these can be zipped by number.
    pub suggestions: Mutex<Vec<pack::Suggestion>>,
    /// The last zips made, so their originals can be moved to the Recycle Bin.
    pub packed: Mutex<Vec<pack::Packed>>,
    /// How far the zip, unzip or shrink job is.
    pub progress: pack::Progress,
    /// Set to stop a long search for copies.
    pub cancel: AtomicBool,
    /// Held while files are moved or removed, so two runs cannot overlap.
    pub working: Mutex<()>,
    pub live: RwLock<search::Live>,
    pub old_things: Cached<Vec<pack::Suggestion>>,
    pub space_map: Cached<Vec<Slice>>,
    pub scanning: AtomicBool,
    pub scanned: AtomicUsize,
    /// True once the index covers the whole drive and not only the personal folders.
    pub complete: AtomicBool,
}

impl Shared {
    /// The index as it is now. The lock is let go at once, so long work never stops searching.
    pub fn index(&self) -> (u64, Arc<search::Index>) {
        let live = self.live.read().unwrap();
        (live.generation, live.index.clone())
    }
}

pub type App<'a> = State<'a, Arc<Shared>>;

/// The diary behind the dashboard.
pub fn history_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("history.jsonl"))
}

pub fn personal_folders(app: &AppHandle) -> Vec<PathBuf> {
    platform::PERSONAL.iter().filter_map(|name| platform::personal_folder(app, name)).collect()
}
