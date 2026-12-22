//! The same file saved twice. Files only count as copies when every byte is equal.

use super::{below, last_used, low, newest_time, off_limits, Item, Kind};
use crate::organize::stem;
use crate::search::Index;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

const SMALLEST: u64 = 1024 * 1024;
const EDGE: usize = 64 * 1024;
const SKIP: u32 = 0x2 | 0x4 | 0x400 | 0x1000 | 0x40000 | 0x400000;

/// The file that stays, as it was when it was compared.
#[derive(Debug, Clone)]
pub(super) struct Original {
    path: PathBuf,
    size: u64,
    changed: u32,
}

impl Original {
    pub(super) fn still_there(&self) -> bool {
        fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_file() && m.file_size() == self.size && newest_time(&m) <= self.changed)
    }
}

/// First and last part of the file. Different means surely not a copy; equal needs a full look.
fn edges(path: &Path, size: u64) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut bytes = vec![0; EDGE * 2];
    file.read_exact(&mut bytes[..EDGE])?;
    file.seek(SeekFrom::Start(size - EDGE as u64))?;
    file.read_exact(&mut bytes[EDGE..])?;
    Ok(bytes)
}

fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(b.read(&mut y)? == 0);
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// "photo (1).jpg" and "photo - Copy.jpg" look like copies; of two equally new ones the plain name should stay.
fn looks_like_copy(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let stem = stem(&name).trim_end();
    let numbered = stem.strip_suffix(')').and_then(|s| s.rsplit_once('(')).is_some_and(|(_, n)| {
        !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    });
    numbered || stem.ends_with("copy") || stem.starts_with("copy of")
}

/// Reads every byte of possible copies, which can take minutes. `cancel` stops it.
pub fn find_copies(index: &Index, roots: &[PathBuf], cancel: &AtomicBool) -> Vec<Item> {
    let roots: Vec<String> = roots.iter().map(|r| low(r)).collect();
    let allowed: Vec<bool> = index
        .dirs_low()
        .iter()
        .map(|d| roots.iter().any(|r| d == r || below(d, r).is_some_and(|rest| !off_limits(rest))))
        .collect();
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (dir, name, size, _, is_dir) in index.items() {
        if !is_dir && size >= SMALLEST && allowed[dir] {
            by_size.entry(size).or_default().push(Path::new(&index.dirs()[dir]).join(name));
        }
    }
    let mut in_project: HashMap<PathBuf, bool> = HashMap::new();
    // Projects repeat files on purpose.
    let mut groups: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().filter(|(_, g)| g.len() > 1).collect();
    for (_, group) in &mut groups {
        group.retain(|p| {
            let dir = p.parent().unwrap_or(p).to_path_buf();
            !*in_project.entry(dir).or_insert_with_key(|d| d.ancestors().any(|a| a.join(".git").exists()))
        });
        group.sort();
        group.dedup();
    }
    groups.retain(|(_, g)| g.len() > 1);

    let next = AtomicUsize::new(0);
    let items = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        // More readers than this only slows a disk down.
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((size, group)) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let found = compare(*size, group);
                    items.lock().unwrap().extend(found);
                }
            });
        }
    });
    items.into_inner().unwrap()
}

fn compare(size: u64, group: &[PathBuf]) -> Vec<Item> {
    let mut alike: HashMap<Vec<u8>, Vec<(PathBuf, fs::Metadata)>> = HashMap::new();
    for path in group {
        let Ok(meta) = fs::symlink_metadata(path) else { continue };
        if !meta.is_file() || meta.file_size() != size || meta.file_attributes() & SKIP != 0 {
            continue;
        }
        if let Ok(edges) = edges(path, size) {
            alike.entry(edges).or_default().push((path.clone(), meta));
        }
    }
    let mut items = Vec::new();
    for mut files in alike.into_values() {
        // The one that stays comes first: the last one saved, then a plain name.
        files.sort_by_key(|(p, m)| (Reverse(newest_time(m)), looks_like_copy(p), p.clone()));
        while files.len() > 1 {
            let (original, meta) = files.remove(0);
            let (copies, others): (Vec<_>, Vec<_>) =
                files.into_iter().partition(|(p, _)| same_content(&original, p).unwrap_or(false));
            for (path, copy) in copies {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let mut item = Item::new(Kind::Copies, name, &path, vec![path.clone()], size, last_used(&copy));
                item.original = original.to_string_lossy().into_owned();
                item.twin = Some(Original { path: original.clone(), size, changed: newest_time(&meta) });
                items.push(item);
            }
            files = others;
        }
    }
    items
}
