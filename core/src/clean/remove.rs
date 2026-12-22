//! Removing what the user ticked.

use super::{junk, low, measure, personal, projects, Item, Kind};
use crate::disk::rename_no_replace;
use crate::search::now;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub done: usize,
    /// Bytes that are free again now.
    pub freed: u64,
    /// Bytes waiting in the Recycle Bin.
    pub recycled: u64,
    /// Bytes for each kind of thing.
    pub kinds: BTreeMap<Kind, u64>,
    /// Name and reason, in plain words.
    pub failed: Vec<(String, String)>,
}

const IN_USE: &str = "It is being used right now. Close the app and try again.";
const CHANGED: &str = "It changed since the check, so it was left alone.";

/// `recycle` sends one path to the Recycle Bin. `keep` are folders that must survive no matter what.
pub fn apply(
    items: &[Item],
    chosen: &HashSet<usize>,
    keep: &[PathBuf],
    recycle: &dyn Fn(&Path) -> Result<(), String>,
) -> Report {
    let keep: Vec<String> = keep.iter().map(|k| low(k)).collect();
    let mut report = Report::default();
    for item in items.iter().filter(|i| chosen.contains(&i.id)) {
        let result = if item.paths.iter().any(|p| is_vital(p, &keep)) {
            Err("This folder is protected.".to_string())
        } else if item.kind.recycles() {
            // A copy may only go while the file it is a copy of is still there.
            if personal::unchanged(item) && item.twin.as_ref().is_none_or(|t| t.still_there()) {
                recycle(&item.paths[0]).map(|()| {
                    report.recycled += item.size;
                    item.size
                })
            } else {
                Err(CHANGED.into())
            }
        } else {
            remove_all(item).inspect(|bytes| report.freed += bytes)
        };
        match result {
            Ok(bytes) => {
                report.done += 1;
                *report.kinds.entry(item.kind).or_default() += bytes;
            }
            Err(why) => report.failed.push((item.name.clone(), why)),
        }
    }
    report
}

/// A drive, or a folder that holds (or is) one of the user's own main folders.
fn is_vital(path: &Path, keep: &[String]) -> bool {
    let p = low(path);
    path.parent().is_none() || !path.is_absolute() || keep.iter().any(|k| *k == p || k.starts_with(&format!("{p}{}", crate::sys::SEP)))
}

fn remove_all(item: &Item) -> Result<u64, String> {
    if item.kind == Kind::Empty {
        // Only ever succeeds on a folder that is still empty.
        return fs::remove_dir(&item.paths[0]).map(|()| 0).map_err(|_| CHANGED.into());
    }
    if item.kind == Kind::Projects && !projects::can_rebuild(&item.paths[0]) {
        return Err(CHANGED.into());
    }
    let cutoff = now().saturating_sub(junk::TEMP_AGE);
    let (mut freed, mut removed) = (0, 0);
    for path in &item.paths {
        if item.kind == Kind::Temp && measure(path, Some(cutoff)).is_none() {
            continue;
        }
        if let Some(bytes) = remove_one(path) {
            freed += bytes;
            removed += 1;
        }
    }
    // Temporary files that are in use are normal; it counts as long as something went.
    if removed == 0 { Err(IN_USE.into()) } else { Ok(freed) }
}

/// Deletes a file, or a folder with everything in it. A folder is renamed first: Windows refuses
/// that while any file inside is open, so an app in use is left whole instead of half deleted.
fn remove_one(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    if meta.is_file() {
        return fs::remove_file(path).ok().map(|()| meta.len());
    }
    let mut name = path.file_name()?.to_os_string();
    name.push(".tidynest-removing");
    let aside = path.with_file_name(name);
    rename_no_replace(path, &aside).ok()?;
    let size = measure(&aside, None).unwrap_or(0);
    // remove_dir_all removes links themselves and never follows them.
    if fs::remove_dir_all(&aside).is_err() {
        let left = measure(&aside, None).unwrap_or(0);
        // Put what is left back under its own name so nothing strange stays behind.
        let _ = rename_no_replace(&aside, path);
        return (left < size).then_some(size - left);
    }
    Some(size)
}
