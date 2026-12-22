//! Old installers, unfinished downloads, big files nobody opened for months, empty folders.
//! These can matter to the user, so none of them is ticked from the start.

use super::{below, last_used, low, newest_time, off_limits, Item, Kind, DAY};
use crate::organize::extension;
use crate::search::{now, Index};
use std::collections::HashSet;
use std::fs;
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};

const BIG: u64 = 500 * 1024 * 1024;
const MOST: usize = 200;
const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
/// OneDrive files that are only online take no space here.
const ONLINE_ONLY: u32 = 0x1000 | 0x40000 | 0x400000;

fn is_installer(name: &str) -> bool {
    let name = name.to_lowercase();
    match extension(&name).as_str() {
        "msi" | "msix" | "appx" => true,
        // Android app packages; on a phone these are what piles up.
        "apk" => cfg!(target_os = "android"),
        "exe" => name.contains("setup") || name.contains("install"),
        _ => false,
    }
}

fn classify(name: &str, top_level: bool, meta: &fs::Metadata, today: u32) -> Option<Kind> {
    let days = |time: u32| today.saturating_sub(time) / DAY;
    if meta.file_attributes() & (HIDDEN_OR_SYSTEM | ONLINE_ONLY) != 0 {
        return None;
    }
    let ext = extension(name);
    if matches!(ext.as_str(), "crdownload" | "part" | "partial" | "download") {
        return (top_level && days(newest_time(meta)) >= 7).then_some(Kind::Unfinished);
    }
    if is_installer(name) && days(newest_time(meta)) >= 60 {
        return Some(Kind::Installers);
    }
    (meta.file_size() >= BIG && days(last_used(meta)) >= 180).then_some(Kind::Large)
}

pub(super) fn find(index: &Index, roots: &[PathBuf], taken: &[PathBuf]) -> Vec<Item> {
    let roots: Vec<String> = roots.iter().map(|r| low(r)).collect();
    let taken: Vec<String> = taken.iter().map(|t| low(t)).collect();
    let today = now();
    let with_content: HashSet<&str> = index.dirs_low().iter().map(String::as_str).collect();

    // Which root each folder is under: None is not ours to look at.
    let places: Vec<Option<bool>> = index
        .dirs_low()
        .iter()
        .map(|dir| {
            roots.iter().find_map(|root| {
                if dir == root {
                    return Some(true);
                }
                let rest = below(dir, root)?;
                let in_leftover = taken.iter().any(|t| dir == t || below(dir, t).is_some());
                (!off_limits(rest) && !in_leftover).then_some(false)
            })
        })
        .collect();

    let mut items = Vec::new();
    let mut empty = 0;
    for (dir, name, size, _, is_dir) in index.items() {
        let Some(top_level) = places[dir] else { continue };
        let worth_a_look = is_dir
            || size >= BIG
            || is_installer(name)
            || matches!(extension(name).as_str(), "crdownload" | "part" | "partial" | "download");
        if !worth_a_look {
            continue;
        }
        let path = Path::new(&index.dirs()[dir]).join(name);
        if is_dir {
            let key = low(&path);
            let skip = empty >= MOST || name.starts_with('.') || roots.contains(&key) || with_content.contains(key.as_str());
            if !skip && is_plain_empty(&path) && !in_repository(&path) {
                empty += 1;
                items.push(Item::new(Kind::Empty, name, &path, vec![path.clone()], 0, 0));
            }
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_file() {
            if let Some(kind) = classify(name, top_level, &meta, today) {
                items.push(Item::new(kind, name, &path, vec![path.clone()], meta.file_size(), last_used(&meta)));
            }
        }
    }
    items
}

fn is_plain_empty(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.file_attributes() & HIDDEN_OR_SYSTEM == 0)
        && fs::read_dir(path).is_ok_and(|mut d| d.next().is_none())
}

fn in_repository(path: &Path) -> bool {
    path.ancestors().skip(1).any(|a| a.join(".git").exists())
}

/// Checked again right before removing: the file must still be the same old file.
/// Being looked at is fine, being written to is not.
pub(super) fn unchanged(item: &Item) -> bool {
    let Some(path) = item.paths.first() else { return false };
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.file_size() == item.size && newest_time(&m) <= item.used)
}
