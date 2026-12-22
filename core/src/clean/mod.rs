//! Freeing up space: find things that are safe to remove, let the user choose, remove them.
//!
//! Two rules hold everywhere:
//! - Only things that apps or tools make again by themselves are deleted for good.
//!   Anything a person could have made or saved goes to the Recycle Bin.
//! - Every item is checked again right before it is removed.

mod copies;
mod junk;
mod personal;
mod projects;
mod remove;

pub use copies::find_copies;
pub use junk::find_junk;
pub use remove::{apply, Report};

use crate::disk;
use crate::search::Index;
use crate::sys::SEP;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};

const DAY: u32 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Temp,
    Browser,
    Apps,
    Crashes,
    Unfinished,
    Installers,
    Large,
    Copies,
    Empty,
    Projects,
    DevCache,
}

impl Kind {
    /// Personal things go to the Recycle Bin; the rest can be made again.
    pub fn recycles(self) -> bool {
        matches!(self, Kind::Unfinished | Kind::Installers | Kind::Large | Kind::Copies)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: usize,
    pub kind: Kind,
    pub name: String,
    /// Where it is, for the user to read.
    pub place: String,
    pub size: u64,
    /// Unix time it was last used, 0 when that says nothing useful.
    pub used: u32,
    /// True when it is safe enough to be ticked from the start.
    pub ticked: bool,
    /// True when it goes to the Recycle Bin instead of being deleted.
    pub recycles: bool,
    /// For a copy: the same file that stays. Empty otherwise.
    pub original: String,
    #[serde(skip)]
    twin: Option<copies::Original>,
    #[serde(skip)]
    pub paths: Vec<PathBuf>,
}

impl Item {
    fn new(kind: Kind, name: impl Into<String>, place: &Path, paths: Vec<PathBuf>, size: u64, used: u32) -> Self {
        Item {
            id: 0,
            kind,
            name: name.into(),
            place: place.to_string_lossy().into_owned(),
            size,
            used,
            ticked: matches!(kind, Kind::Temp | Kind::Browser | Kind::Apps | Kind::Crashes),
            recycles: kind.recycles(),
            original: String::new(),
            twin: None,
            paths,
        }
    }
}

/// The folders Windows gives this user. Passed in, so tests can use fake ones.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub home: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub temp: PathBuf,
    /// Downloads, Desktop, Documents and so on.
    pub personal: Vec<PathBuf>,
}

/// Gives every item a number and puts the biggest first.
pub fn number(mut items: Vec<Item>) -> Vec<Item> {
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.place.cmp(&b.place)));
    for (id, item) in items.iter_mut().enumerate() {
        item.id = id;
    }
    items
}

/// Finds leftovers using the file index. `within` limits it to one folder;
/// `personal` are the folders to look through for old and unused files.
pub fn find_leftovers(index: &Index, within: Option<&Path>, personal: &[PathBuf]) -> Vec<Item> {
    let mut items = projects::find(index, within);
    let taken: Vec<PathBuf> = items.iter().flat_map(|i| i.paths.clone()).collect();
    items.extend(personal::find(index, personal, &taken));
    items
}

/// Cleaning one folder is refused inside Windows and installed apps.
pub fn check_folder(folder: &Path) -> Result<(), String> {
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Choose an existing folder.".into());
    }
    if disk::belongs_to_windows(folder) {
        return Err("This folder belongs to Windows or installed apps, so TidyNest leaves it alone.".into());
    }
    Ok(())
}

/// Folders that belong to Windows, apps or tools. `below` is the part of the path under the
/// folder being cleaned.
pub(crate) fn off_limits(below: &str) -> bool {
    below.split(SEP).any(|part| {
        // Tools keep their own files in dot folders (.vscode, .cargo); removing parts breaks them.
        part.starts_with('.')
            || part.starts_with('$')
            || matches!(
                part,
                "windows" | "windows.old" | "program files" | "program files (x86)" | "programdata" | "appdata"
                    | "system volume information" | "recovery" | "resources" | "android"
            )
    })
}

fn low(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches(SEP).to_lowercase()
}

/// The part of a lowercase path under a lowercase base.
fn below<'a>(path: &'a str, base: &str) -> Option<&'a str> {
    path.strip_prefix(base)?.strip_prefix(SEP)
}

/// Newest of created, changed: files unpacked today can carry a change date from years ago.
fn newest_time(meta: &fs::Metadata) -> u32 {
    use crate::search::unix_time;
    unix_time(meta.last_write_time()).max(unix_time(meta.creation_time()))
}

fn last_used(meta: &fs::Metadata) -> u32 {
    newest_time(meta).max(crate::search::unix_time(meta.last_access_time()))
}

/// The closest folder above (or equal to) `path` that is in `set`.
fn owner<'a>(path: &str, set: &'a HashSet<String>) -> Option<&'a String> {
    let mut p = path;
    loop {
        if let Some(found) = set.get(p) {
            return Some(found);
        }
        p = &p[..p.rfind(SEP)?];
    }
}

/// The size of each folder in `set` (lowercase paths), from the index: much faster than the disk.
fn sizes(index: &Index, set: &HashSet<String>) -> HashMap<String, u64> {
    let owners: Vec<Option<&String>> = index.dirs_low().iter().map(|d| owner(d, set)).collect();
    let mut sizes: HashMap<String, u64> = HashMap::new();
    for (dir, _, size, _, is_dir) in index.items() {
        if let (Some(owner), false) = (owners[dir], is_dir) {
            match sizes.get_mut(owner) {
                Some(total) => *total += size,
                None => drop(sizes.insert(owner.clone(), size)),
            }
        }
    }
    sizes
}

/// Total size of a file or a whole folder. Links are not followed. None if any part cannot be
/// read, because then we do not know what is in there, or if any part is newer than `before`.
fn measure(path: &Path, before: Option<u32>) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    let too_new = |meta: &fs::Metadata| before.is_some_and(|b| newest_time(meta) >= b);
    if too_new(&meta) {
        return None;
    }
    if !meta.is_dir() {
        return Some(meta.file_size());
    }
    let mut size = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).ok()? {
            let entry = entry.ok()?;
            // Comes with the folder listing, so files are not opened one by one.
            let meta = entry.metadata().ok()?;
            if too_new(&meta) {
                return None;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                size += meta.file_size();
            }
        }
    }
    Some(size)
}
