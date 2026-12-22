//! Old things worth zipping or shrinking: folders and projects nobody touched for months, and
//! piles of old documents. Only suggestions; nothing here changes a file.

use super::zip_up::ALREADY_PACKED;
use crate::organize::extension;
use crate::search::{now, Index};
use crate::sys::SEP;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const DAY: u32 = 86_400;
const OLD_FOLDER: u32 = 180 * DAY;
const OLD_DOCUMENT: u32 = 365 * DAY;
/// Smaller wins are not worth the trouble.
const WORTH: u64 = 5 * 1024 * 1024;
const MOST: usize = 40;
const DOCUMENTS: &str = "pdf doc docx txt rtf odt md xls xlsx csv ods ppt pptx odp";
const MARKERS: [&str; 7] = [".git", "package.json", "cargo.toml", "pyproject.toml", "requirements.txt", "pom.xml", "build.gradle"];

#[derive(Debug, Clone, serde::Serialize)]
pub struct Suggestion {
    pub id: usize,
    /// "folder", "project" or "documents".
    pub kind: &'static str,
    pub name: String,
    pub place: String,
    pub size: u64,
    /// A guess at what zipping frees.
    pub saves: u64,
    /// Unix time of the newest file.
    pub used: u32,
    /// What would be zipped.
    #[serde(skip)]
    pub paths: Vec<PathBuf>,
}

/// How much of a file of this kind usually disappears, in percent.
fn gain(name: &str) -> u64 {
    let ext = extension(&name.to_lowercase());
    let is = |list: &str| list.split(' ').any(|e| e == ext);
    if is(ALREADY_PACKED) {
        1
    } else if ext == "pdf" {
        10
    } else if is("txt csv log json xml html htm css js ts py rs java c cpp h cs php sql md bmp wav psd tif tiff svg") {
        70
    } else {
        40
    }
}

#[derive(Default, Clone, Copy)]
struct Total {
    size: u64,
    saves: u64,
    newest: u32,
}

impl Total {
    fn add(&mut self, name: &str, size: u64, modified: u32) {
        self.size += size;
        self.saves += size / 100 * gain(name) + size % 100 * gain(name) / 100;
        self.newest = self.newest.max(modified);
    }
}

fn off_limits(path: &str) -> bool {
    path.split(SEP).any(|part| {
        part.starts_with('.') || part.starts_with('$') || matches!(part, "windows" | "windows.old" | "program files" | "program files (x86)" | "programdata" | "appdata" | "node_modules" | "android")
    })
}

/// The closest folder at or above `path` that is in `set`.
fn owner<'a>(path: &str, set: &'a HashSet<String>) -> Option<&'a String> {
    let mut p = path;
    loop {
        if let Some(found) = set.get(p) {
            return Some(found);
        }
        p = &p[..p.rfind(SEP)?];
    }
}

/// `personal` are Documents, Downloads and so on. `never` are folders that are not offered even if
/// they look like a project, such as the home folder.
pub fn find_old(index: &Index, personal: &[PathBuf], never: &[PathBuf]) -> Vec<Suggestion> {
    let low = |p: &Path| p.to_string_lossy().trim_end_matches(SEP).to_lowercase();
    let roots: Vec<String> = personal.iter().map(|p| low(p)).collect();
    let never: HashSet<String> = never.iter().chain(personal).map(|p| low(p)).collect();
    let dirs = index.dirs();
    let dirs_low = index.dirs_low();

    // Folders that could be zipped, by lowercase path: the real path and whether it is a project.
    let mut units: HashMap<String, (PathBuf, bool)> = HashMap::new();
    for (dir, name, _, _, is_dir) in index.items() {
        let place = &dirs_low[dir];
        let name_low = name.to_lowercase();
        if MARKERS.contains(&name_low.as_str()) && !never.contains(place) && !off_limits(place) && Path::new(place).parent().is_some() {
            units.insert(place.clone(), (PathBuf::from(&dirs[dir]), true));
        }
        if is_dir && roots.contains(place) && !off_limits(&name_low) {
            let path = Path::new(&dirs[dir]).join(name);
            let key = low(&path);
            if !never.contains(&key) {
                units.entry(key).or_insert((path, false));
            }
        }
    }
    // A project inside another one is part of it.
    let projects: HashSet<String> = units.iter().filter(|(_, u)| u.1).map(|(k, _)| k.clone()).collect();
    units.retain(|key, unit| !unit.1 || key.rfind(SEP).and_then(|end| owner(&key[..end], &projects)).is_none());

    let keys: HashSet<String> = units.keys().cloned().collect();
    let owners: Vec<Option<&String>> = dirs_low.iter().map(|d| owner(d, &keys)).collect();
    let mut totals: HashMap<&str, Total> = HashMap::new();
    // Folders that hold a project are not offered as a whole; the project is offered by itself.
    let holds_project: HashSet<&str> = projects
        .iter()
        .flat_map(|p| p.match_indices(SEP).map(|(end, _)| &p[..end]))
        .collect();
    let mut loose: HashMap<usize, (Total, Vec<PathBuf>)> = HashMap::new();
    let today = now();
    for (dir, name, size, modified, is_dir) in index.items() {
        if is_dir {
            continue;
        }
        if let Some(key) = owners[dir] {
            totals.entry(key.as_str()).or_default().add(name, size, modified);
        } else if roots.contains(&dirs_low[dir]) && today.saturating_sub(modified) >= OLD_DOCUMENT {
            let ext = extension(&name.to_lowercase());
            if DOCUMENTS.split(' ').any(|e| e == ext) {
                let pile = loose.entry(dir).or_default();
                pile.0.add(name, size, modified);
                pile.1.push(Path::new(&dirs[dir]).join(name));
            }
        }
    }

    let mut found = Vec::new();
    for (key, total) in totals {
        let (path, project) = &units[key];
        if today.saturating_sub(total.newest) < OLD_FOLDER || total.saves < WORTH || (!project && holds_project.contains(key)) {
            continue;
        }
        found.push(Suggestion {
            id: 0,
            kind: if *project { "project" } else { "folder" },
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            place: path.to_string_lossy().into_owned(),
            size: total.size,
            saves: total.saves,
            used: total.newest,
            paths: vec![path.clone()],
        });
    }
    for (dir, (total, paths)) in loose {
        // A pile is worth it for tidiness alone, so no size limit.
        if paths.len() < 10 {
            continue;
        }
        let folder = Path::new(&dirs[dir]);
        found.push(Suggestion {
            id: 0,
            kind: "documents",
            name: format!("Old documents in {}", folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            place: dirs[dir].clone(),
            size: total.size,
            saves: total.saves,
            used: total.newest,
            paths,
        });
    }
    found.sort_by(|a, b| b.saves.cmp(&a.saves).then_with(|| a.place.cmp(&b.place)));
    found.truncate(MOST);
    for (id, item) in found.iter_mut().enumerate() {
        item.id = id;
    }
    found
}
