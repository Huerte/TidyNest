//! The list of file names kept in memory, and the scan that fills it.

use std::fs;
use crate::sys::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const REPARSE_POINT: u32 = 0x400;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    /// Offsets into `names` and `lower`.
    pub(super) name: u32,
    pub(super) name_len: u16,
    pub(super) low: u32,
    pub(super) low_len: u16,
    pub(super) dir: u32,
    pub(super) modified: u32,
    pub(super) size: u64,
    pub(super) is_dir: bool,
    /// The name is already lowercase, so `low` points into `names`.
    pub(super) shared: bool,
}

#[derive(Default)]
pub struct Index {
    pub(super) dirs: Vec<String>,
    /// Lowercased once here instead of on every keystroke.
    pub(super) dirs_low: Vec<String>,
    pub(super) dir_scores: Vec<i64>,
    pub(super) names: String,
    pub(super) lower: String,
    pub(super) entries: Vec<Entry>,
}

/// One file or folder, before it is packed into an index.
pub struct Raw {
    pub name: String,
    pub size: u64,
    pub modified: u32,
    pub is_dir: bool,
}

/// Windows FILETIME (100 ns since 1601) to Unix seconds.
pub(crate) fn unix_time(filetime: u64) -> u32 {
    (filetime / 10_000_000).saturating_sub(11_644_473_600).min(u32::MAX as u64) as u32
}

pub fn raw_of(name: String, meta: &fs::Metadata) -> Raw {
    Raw { name, size: meta.file_size(), modified: unix_time(meta.last_write_time()), is_dir: meta.is_dir() }
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn add_dir(&mut self, dir: &str, items: &[Raw]) {
        if items.is_empty() {
            return;
        }
        let dir_id = self.push_dir(dir.to_string());
        for item in items {
            let low = item.name.to_lowercase();
            // Offsets are 32 bit: stop rather than wrap (over 100 million files).
            if self.names.len() + item.name.len() > u32::MAX as usize || self.lower.len() + low.len() > u32::MAX as usize {
                return;
            }
            let shared = low == item.name;
            self.entries.push(Entry {
                name: self.names.len() as u32,
                name_len: item.name.len() as u16,
                low: if shared { self.names.len() } else { self.lower.len() } as u32,
                low_len: low.len() as u16,
                shared,
                dir: dir_id,
                modified: item.modified,
                size: item.size,
                is_dir: item.is_dir,
            });
            self.names.push_str(&item.name);
            if !shared {
                self.lower.push_str(&low);
            }
        }
    }

    pub(super) fn push_dir(&mut self, dir: String) -> u32 {
        let low = dir.to_lowercase();
        self.dir_scores.push(dir_score(&low));
        self.dirs_low.push(low);
        self.dirs.push(dir);
        self.dirs.len() as u32 - 1
    }

    /// Scans `roots` on several threads. `skip` paths are not entered.
    /// Setting `cancel` stops early. `count` reports progress.
    pub fn scan(roots: &[PathBuf], skip: &[PathBuf], cancel: &AtomicBool, count: &AtomicUsize) -> Index {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(1).max(2);
        Index::scan_on(threads, false, roots, skip, cancel, count)
    }

    /// For refreshing while the user does other things: two threads at most, at low priority,
    /// so a slow PC or disk stays usable.
    pub fn scan_quietly(roots: &[PathBuf], skip: &[PathBuf], cancel: &AtomicBool, count: &AtomicUsize) -> Index {
        Index::scan_on(2, true, roots, skip, cancel, count)
    }

    fn scan_on(threads: usize, quiet: bool, roots: &[PathBuf], skip: &[PathBuf], cancel: &AtomicBool, count: &AtomicUsize) -> Index {
        let skip: Vec<String> = skip.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
        let queue = Mutex::new(roots.to_vec());
        let pending = AtomicUsize::new(roots.len());
        let index = Mutex::new(Index::default());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    if quiet {
                        crate::sys::run_in_background();
                    }
                    loop {
                    let next = queue.lock().unwrap().pop();
                    let Some(dir) = next else {
                        if pending.load(Ordering::SeqCst) == 0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_micros(200));
                        continue;
                    };
                    let mut items = Vec::new();
                    let mut subdirs = Vec::new();
                    if !cancel.load(Ordering::Relaxed) {
                        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                            let Ok(meta) = entry.metadata() else { continue };
                            let name = entry.file_name().to_string_lossy().into_owned();
                            if meta.is_dir() && meta.file_attributes() & REPARSE_POINT == 0 {
                                let path = entry.path();
                                if !skip.contains(&path.to_string_lossy().to_lowercase()) {
                                    subdirs.push(path);
                                }
                            }
                            items.push(raw_of(name, &meta));
                        }
                    }
                    count.fetch_add(items.len(), Ordering::Relaxed);
                    index.lock().unwrap().add_dir(&dir.to_string_lossy(), &items);
                    pending.fetch_add(subdirs.len(), Ordering::SeqCst);
                    queue.lock().unwrap().extend(subdirs);
                    pending.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
        });
        index.into_inner().unwrap()
    }

    pub(super) fn name(&self, e: &Entry) -> &str {
        &self.names[e.name as usize..e.name as usize + e.name_len as usize]
    }
    pub(super) fn low(&self, e: &Entry) -> &str {
        let pool = if e.shared { &self.names } else { &self.lower };
        &pool[e.low as usize..e.low as usize + e.low_len as usize]
    }

    /// Every folder that was scanned and holds something, by folder number.
    pub(crate) fn dirs(&self) -> &[String] {
        &self.dirs
    }

    /// The same folders in lower case, for comparing.
    pub(crate) fn dirs_low(&self) -> &[String] {
        &self.dirs_low
    }

    /// Every item: folder number, name, size, modified time, is it a folder.
    pub(crate) fn items(&self) -> impl Iterator<Item = (usize, &str, u64, u32, bool)> {
        self.entries.iter().map(|e| (e.dir as usize, self.name(e), e.size, e.modified, e.is_dir))
    }
}

/// Personal folders first; Windows and app internals last.
fn dir_score(dir_lower: &str) -> i64 {
    let dir = dir_lower.replace('/', "\\");
    let has = |s: &str| dir.contains(s);
    if has("\\appdata") || has("\\android\\") || has(":\\windows") || has("\\node_modules") || has("\\program files") || has("$recycle") {
        -200
    } else if has("\\download") || has("\\dcim") || has("\\desktop") || has("\\documents") || has("\\pictures") || has("\\videos") || has("\\music") {
        150
    } else {
        0
    }
}
