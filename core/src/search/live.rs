//! The index plus everything that changed since the last scan.

use super::index::{unix_time, Index, Raw};
use super::query::{Hit, Query};
use crate::sys::MetadataExt;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The saved index plus changes seen since the last scan.
#[derive(Default)]
pub struct Live {
    /// Shared, so long reports can take it along and release the lock at once.
    pub index: Arc<Index>,
    /// Goes up with every new index, so reports know when to be made again.
    pub generation: u64,
    /// Path -> new state, or None when it was removed. Keys are lowercase paths.
    changes: Changes,
    /// Changes that arrive while a scan is running, which that scan may have missed.
    during_scan: Option<Changes>,
}

type State = Option<(String, u64, u32, bool)>;
type Changes = HashMap<String, State>;

/// One changed path, read from disk before anything is locked.
pub struct Change {
    path: String,
    state: State,
}

impl Change {
    pub fn read(path: &PathBuf) -> Change {
        let full = path.to_string_lossy().into_owned();
        let state = fs::symlink_metadata(path)
            .ok()
            .map(|m| (full.clone(), m.file_size(), unix_time(m.last_write_time()), m.is_dir()));
        Change { path: full, state }
    }
}

impl Live {
    pub fn begin_scan(&mut self) {
        self.during_scan = Some(Changes::new());
    }

    /// Returns the old index, to be dropped after the lock is released.
    pub fn replace(&mut self, index: Index) -> Arc<Index> {
        self.changes = self.during_scan.take().unwrap_or_default();
        self.generation += 1;
        std::mem::replace(&mut self.index, Arc::new(index))
    }

    /// Takes in changes. Quick: the disk was already read.
    pub fn apply(&mut self, changes: Vec<Change>) {
        for Change { path, state } in changes {
            // Bounded so a very busy machine cannot grow this forever; the next scan catches up.
            let key = path.to_lowercase();
            if let Some(recent) = self.during_scan.as_mut().filter(|c| c.len() < 20_000) {
                recent.insert(key.clone(), state.clone());
            }
            if self.changes.len() < 20_000 {
                self.changes.insert(key, state);
            }
        }
    }

    pub fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let mut extra = Index::default();
        for (path, size, modified, is_dir) in self.changes.values().flatten() {
            let p = Path::new(path);
            if let (Some(dir), Some(name)) = (p.parent(), p.file_name()) {
                let raw = Raw { name: name.to_string_lossy().into_owned(), size: *size, modified: *modified, is_dir: *is_dir };
                extra.add_dir(&dir.to_string_lossy(), &[raw]);
            }
        }
        let mut hits = self.index.search(query, limit + self.changes.len().min(limit));
        hits.retain(|h| !self.changes.contains_key(&h.path.to_lowercase()));
        hits.extend(extra.search(query, limit));
        hits.sort_by(|a, b| b.score.cmp(&a.score));
        hits.truncate(limit);
        hits
    }
}
