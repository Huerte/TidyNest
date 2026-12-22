//! Moving and undoing. Items are only ever renamed inside one folder tree:
//! nothing is copied, overwritten or deleted.

use super::plan::{Plan, Status};
use crate::disk::rename_no_replace;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct Journal {
    root: PathBuf,
    moves: Vec<Move>,
    /// Folders this run created, so undo can remove them again if empty.
    created: Vec<PathBuf>,
}

/// Replaces the record in one step, so a crash leaves either the old or the new one.
fn write_journal(path: &Path, journal: &Journal) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec(journal)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

#[derive(Serialize, Deserialize, Clone)]
struct Move {
    from: PathBuf,
    to: PathBuf,
}

#[derive(Serialize, Default, Debug)]
pub struct Report {
    pub done: usize,
    pub failed: Vec<(String, String)>,
}

/// `dir\name`, or `dir\name (2)` and so on when taken on disk or by this plan.
fn free_path(dir: &Path, name: &str, is_dir: bool, taken: &HashSet<String>) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !is_dir && !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut candidate = dir.join(name);
    let mut n = 2;
    while candidate.symlink_metadata().is_ok() || taken.contains(&candidate.to_string_lossy().to_lowercase()) {
        candidate = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    candidate
}

fn journal_files(journal_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(journal_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

/// Moves the chosen plan items. The whole list is saved to disk *before* the first move,
/// so undo still works after a crash or power cut.
pub fn apply(plan: &Plan, chosen: &HashSet<usize>, journal_dir: &Path) -> Result<Report, String> {
    let mut journal = Journal { root: plan.root.clone(), moves: Vec::new(), created: Vec::new() };
    let mut taken = HashSet::new();
    let mut new_dirs = HashSet::new();
    for item in plan.items.iter().filter(|i| i.status != Status::Keep && chosen.contains(&i.id)) {
        let mut dir = plan.root.clone();
        for part in item.folder.split('/') {
            dir.push(part);
            if !dir.exists() && new_dirs.insert(dir.clone()) {
                journal.created.push(dir.clone());
            }
        }
        let to = free_path(&dir, &item.name, item.is_dir, &taken);
        taken.insert(to.to_string_lossy().to_lowercase());
        journal.moves.push(Move { from: plan.root.join(&item.name), to });
    }
    if journal.moves.is_empty() {
        return Ok(Report::default());
    }

    fs::create_dir_all(journal_dir).map_err(|e| format!("Cannot save the undo record: {e}"))?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = journal_dir.join(format!("{stamp:030}.json"));
    // No undo record, no moving.
    write_journal(&path, &journal).map_err(|e| format!("Cannot save the undo record: {e}"))?;

    let mut report = Report::default();
    let mut failed = HashSet::new();
    for (i, m) in journal.moves.iter().enumerate() {
        let parent = m.to.parent().expect("destination has a parent");
        match fs::create_dir_all(parent).and_then(|()| rename_no_replace(&m.from, &m.to)) {
            Ok(()) => report.done += 1,
            Err(e) => {
                failed.insert(i);
                report.failed.push((display_name(&m.from), e.to_string()));
            }
        }
    }
    if report.done == 0 {
        remove_empty(&journal.created);
        let _ = fs::remove_file(&path);
    } else if !failed.is_empty() {
        // Undo must only touch what really moved.
        let mut i = 0;
        journal.moves.retain(|_| {
            i += 1;
            !failed.contains(&(i - 1))
        });
        let _ = write_journal(&path, &journal);
    }
    Ok(report)
}

fn display_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn remove_empty(dirs: &[PathBuf]) {
    for dir in dirs.iter().rev() {
        // remove_dir only succeeds on an empty folder.
        let _ = fs::remove_dir(dir);
    }
}

pub fn can_undo(journal_dir: &Path) -> bool {
    !journal_files(journal_dir).is_empty()
}

/// Reverses the most recent run. If something cannot be put back, its record is kept
/// so the user can try again.
pub fn undo(journal_dir: &Path) -> Result<Report, String> {
    let path = journal_files(journal_dir).pop().ok_or("Nothing to undo.")?;
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let mut journal: Journal = serde_json::from_slice(&bytes).map_err(|e| format!("Undo record is damaged: {e}"))?;
    let mut report = Report::default();
    let mut left = Vec::new();
    for m in journal.moves.iter().rev() {
        let at_dest = m.to.symlink_metadata().is_ok();
        let at_source = m.from.symlink_metadata().is_ok();
        // Never moved (failed, or the app stopped first).
        if at_source && !at_dest {
            continue;
        }
        let result = match m.from.parent() {
            Some(parent) => fs::create_dir_all(parent).and_then(|()| rename_no_replace(&m.to, &m.from)),
            None => Ok(()),
        };
        match result {
            Ok(()) => report.done += 1,
            Err(e) => {
                let why = if !at_dest {
                    "It was moved or deleted after organizing".to_string()
                } else if at_source {
                    "Something with the same name is now in the original place".to_string()
                } else {
                    e.to_string()
                };
                report.failed.push((display_name(&m.from), why));
                // Items that are gone can never be restored, so do not retry them.
                if at_dest {
                    left.push(m.clone());
                }
            }
        }
    }
    remove_empty(&journal.created);
    if left.is_empty() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    } else {
        left.reverse();
        journal.moves = left;
        write_journal(&path, &journal).map_err(|e| e.to_string())?;
    }
    Ok(report)
}
