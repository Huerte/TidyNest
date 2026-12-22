//! Builds the preview: what would move where. Reads only, changes nothing.

use super::classify::{self, Verdict};
use crate::disk::{belongs_to_windows, starts_with_ci};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const REPARSE_POINT: u32 = 0x400;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Move,
    Review,
    Keep,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: usize,
    pub name: String,
    pub is_dir: bool,
    pub status: Status,
    /// Destination folder relative to the root, empty for kept items.
    pub folder: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub root: PathBuf,
    pub items: Vec<Item>,
}

/// Refuses places where moving things around would break Windows or apps.
pub fn check_root(root: &Path) -> Result<(), String> {
    if !root.is_absolute() || !root.is_dir() {
        return Err("Choose an existing folder.".into());
    }
    if root.parent().is_none() {
        return Err("A whole drive cannot be organized. Choose a folder inside it.".into());
    }
    if belongs_to_windows(root) {
        return Err("This folder belongs to Windows or installed apps.".into());
    }
    if let Some(home) = crate::sys::home_dir() {
        if starts_with_ci(&home, root) {
            return Err("This is your whole user folder. Choose Downloads, Desktop or similar.".into());
        }
    }
    let names: Vec<String> = fs::read_dir(root)
        .map_err(|e| format!("Cannot open folder: {e}"))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    if classify::is_project(&names) {
        return Err("This folder is a code project. Organizing it would break it.".into());
    }
    // A folder inside a repository is part of that project. Stop at the user folder,
    // which some people keep under git for their settings.
    let home = crate::sys::home_dir();
    let inside_repo = root
        .ancestors()
        .skip(1)
        .take_while(|a| home.as_deref().is_none_or(|h| !starts_with_ci(h, a)))
        .any(|a| a.join(".git").exists());
    if inside_repo {
        return Err("This folder is inside a code project. Organizing it would break it.".into());
    }
    Ok(())
}

pub fn build(root: &Path) -> Result<Plan, String> {
    check_root(root)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else {
            found.push((name, false, classify::keep("Cannot be read")));
            continue;
        };
        let attrs = meta.file_attributes();
        let is_dir = meta.is_dir();
        let verdict = if attrs & (HIDDEN | SYSTEM) != 0 {
            classify::keep("Hidden or system item")
        } else if attrs & REPARSE_POINT != 0 && meta.file_type().is_symlink() {
            classify::keep("Link to another place")
        } else if is_dir && classify::CATEGORY_FOLDERS.iter().chain(&["Other"]).any(|c| c.eq_ignore_ascii_case(&name)) {
            classify::keep("Already a sorted folder")
        } else if is_dir {
            classify::classify_folder(&entry.path())
        } else {
            classify::classify_file(&entry.path(), &name)
        };
        found.push((name, is_dir, verdict));
    }

    keep_loose_app_together(&mut found);
    follow_videos(&mut found);
    found.sort_by_key(|(name, _, _)| name.to_lowercase());

    let items = found
        .into_iter()
        .enumerate()
        .map(|(id, (name, is_dir, verdict))| {
            let (status, folder, reason) = match verdict {
                Verdict::Move { folder, reason } => (Status::Move, folder, reason),
                Verdict::Review { folder, reason } => (Status::Review, folder, reason),
                Verdict::Keep { reason } => (Status::Keep, String::new(), reason),
            };
            Item { id, name, is_dir, status, folder, reason }
        })
        .collect();
    Ok(Plan { root: root.to_path_buf(), items })
}

type Found = Vec<(String, bool, Verdict)>;

/// Loose .exe + .dll side by side is a portable app unpacked here: separating them breaks it.
fn keep_loose_app_together(found: &mut Found) {
    let has = |x: &str| found.iter().any(|(n, d, _)| !d && classify::extension(n) == x);
    if !(has("exe") && has("dll")) {
        return;
    }
    for (name, is_dir, verdict) in found.iter_mut() {
        if !*is_dir && matches!(classify::extension(name).as_str(), "exe" | "dll" | "ini" | "dat" | "cfg" | "pak") {
            *verdict = classify::keep("Part of a portable app unpacked here");
        }
    }
}

/// Subtitles go wherever their video goes.
fn follow_videos(found: &mut Found) {
    let videos: HashMap<String, Verdict> = found
        .iter()
        .filter(|(n, d, _)| !d && classify::category_of_ext(&classify::extension(n)) == Some("Videos"))
        .map(|(n, _, v)| (classify::stem(n).to_lowercase(), v.clone()))
        .collect();
    let subtitles: HashSet<&str> = ["srt", "ass", "vtt"].into_iter().collect();
    for (name, is_dir, verdict) in found.iter_mut() {
        if *is_dir || !subtitles.contains(classify::extension(name).as_str()) {
            continue;
        }
        let stem = classify::stem(name).to_lowercase();
        // "movie.en.srt" belongs to "movie.mp4".
        let video = videos.get(&stem).or_else(|| videos.get(classify::stem(&stem)));
        if let Some(video) = video {
            *verdict = video.clone();
        }
    }
}
