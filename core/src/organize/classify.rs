//! Decides what a file or folder *is*. Rules only: no network, no AI service.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use crate::sys::MetadataExt;
use std::path::Path;

pub const CATEGORY_FOLDERS: &[&str] = &[
    "Pictures", "Videos", "Music", "Documents", "Installers", "Archives", "Code", "Fonts",
    "Disk Images", "Projects",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Move into this folder (relative to the organized folder).
    Move { folder: String, reason: String },
    /// Unsure: shown to the user, not moved unless they tick it.
    Review { folder: String, reason: String },
    /// Never moved.
    Keep { reason: String },
}

fn mv(folder: impl Into<String>, reason: &str) -> Verdict {
    Verdict::Move { folder: folder.into(), reason: reason.into() }
}
fn review(folder: &str, reason: &str) -> Verdict {
    Verdict::Review { folder: folder.into(), reason: reason.into() }
}
pub fn keep(reason: &str) -> Verdict {
    Verdict::Keep { reason: reason.into() }
}

pub fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

pub fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

pub fn category_of_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => "Music",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" => "Videos",
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "heic" | "avif" => "Pictures",
        "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" | "md" | "xls" | "xlsx" | "csv" | "ods"
        | "ppt" | "pptx" | "odp" | "epub" => "Documents",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "Archives",
        "exe" | "msi" | "apk" | "msix" | "appx" => "Installers",
        "py" | "js" | "ts" | "html" | "css" | "java" | "c" | "cpp" | "h" | "cs" | "php" | "go"
        | "rs" | "sh" | "ps1" | "bat" | "json" | "xml" | "sql" | "ipynb" => "Code",
        "ttf" | "otf" | "woff" | "woff2" => "Fonts",
        "iso" | "img" | "vhd" | "vhdx" | "vmdk" => "Disk Images",
        _ => return None,
    })
}

/// Recognizes common types from the first bytes, for files with no or unknown extension.
fn sniff(path: &Path) -> Option<&'static str> {
    // Reading a cloud-only file (OneDrive) would download it.
    const CLOUD_ONLY: u32 = 0x1000 | 0x40000 | 0x400000;
    if fs::metadata(path).ok()?.file_attributes() & CLOUD_ONLY != 0 {
        return None;
    }
    let mut head = [0u8; 12];
    let n = fs::File::open(path).ok()?.read(&mut head).ok()?;
    let h = &head[..n];
    if h.starts_with(b"%PDF") {
        Some("pdf")
    } else if h.starts_with(b"\x89PNG") {
        Some("png")
    } else if h.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if h.starts_with(b"GIF8") {
        Some("gif")
    } else if h.len() >= 8 && &h[4..8] == b"ftyp" {
        Some("mp4")
    } else if h.starts_with(b"ID3") {
        Some("mp3")
    } else if h.starts_with(b"PK\x03\x04") {
        Some("zip")
    } else {
        None
    }
}

/// Lowercased words of a name: "My_Resume-v2" -> ["my", "resume", "v2"].
fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// "Show.Name.S01E02.720p" -> "Show Name".
pub fn series_name(name: &str) -> Option<String> {
    let parts: Vec<&str> = name
        .split(|c: char| matches!(c, '.' | ' ' | '_' | '-' | '[' | ']' | '(' | ')'))
        .filter(|p| !p.is_empty())
        .collect();
    let idx = parts.iter().position(|p| {
        let p = p.to_ascii_lowercase();
        let b = p.as_bytes();
        b.len() >= 4
            && b[0] == b's'
            && p[1..].split_once('e').is_some_and(|(s, e)| {
                !s.is_empty()
                    && !e.is_empty()
                    && s.bytes().all(|c| c.is_ascii_digit())
                    && e.bytes().all(|c| c.is_ascii_digit())
            })
    })?;
    if idx == 0 {
        return None;
    }
    Some(parts[..idx].join(" "))
}

/// First plausible year written as part of a date in the name, e.g. IMG_20240131.
fn year_in_name(name: &str) -> Option<String> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|run| run.len() == 8 || run.len() == 4)
        .map(|run| &run[..4])
        .find(|y| y.parse::<u32>().is_ok_and(|y| (1995..=2099).contains(&y)))
        .map(str::to_string)
}

fn classify_picture(name: &str) -> Verdict {
    let lower = name.to_lowercase();
    let sub = |base: &str| match year_in_name(name) {
        Some(y) => format!("Pictures/{base}/{y}"),
        None => format!("Pictures/{base}"),
    };
    if lower.starts_with("screenshot") || lower.starts_with("screen shot") {
        mv(sub("Screenshots"), "Screenshot")
    } else if ["img_", "img-", "dsc_", "dsc0", "dscn", "pxl_"].iter().any(|p| lower.starts_with(p)) {
        mv(sub("Camera"), "Camera or phone photo")
    } else if lower.contains("wallpaper") {
        mv("Pictures/Wallpapers", "Wallpaper")
    } else {
        mv("Pictures", "Picture")
    }
}

fn classify_document(name: &str) -> Verdict {
    let w = words(stem(name));
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    if has(&["invoice", "receipt", "billing", "payslip"]) {
        mv("Documents/Receipts and Invoices", "Name says it is a receipt or bill")
    } else if has(&["resume", "résumé", "cv"]) {
        mv("Documents/Resumes", "Name says it is a resume")
    } else if has(&["assignment", "module", "thesis", "reviewer", "activity", "lab", "quiz", "exam", "lesson", "syllabus"]) {
        mv("Documents/School", "Name looks like schoolwork")
    } else {
        match extension(name).as_str() {
            "xls" | "xlsx" | "csv" | "ods" => mv("Documents/Spreadsheets", "Spreadsheet"),
            "ppt" | "pptx" | "odp" => mv("Documents/Presentations", "Presentation"),
            _ => mv("Documents", "Document"),
        }
    }
}

/// Files that must be left exactly where they are.
pub fn protected_file(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    let ext = extension(&lower);
    if lower == "desktop.ini" || lower == "thumbs.db" {
        Some("Windows system file")
    } else if ext == "lnk" || ext == "url" {
        Some("Shortcut")
    } else if matches!(ext.as_str(), "crdownload" | "part" | "partial" | "download" | "tmp") || lower.starts_with("~$") {
        Some("Unfinished download or file in use")
    } else {
        None
    }
}

pub fn classify_file(path: &Path, name: &str) -> Verdict {
    if let Some(reason) = protected_file(name) {
        return keep(reason);
    }
    let mut ext = extension(name);
    let mut guessed = false;
    if category_of_ext(&ext).is_none() {
        if let Some(found) = sniff(path) {
            ext = found.into();
            guessed = true;
        }
    }
    let Some(category) = category_of_ext(&ext) else {
        return review("Other", "Unknown kind of file");
    };
    if guessed {
        return review(category, "Type guessed from the file's content");
    }
    match category {
        "Pictures" => classify_picture(name),
        "Documents" => classify_document(name),
        "Videos" => match series_name(stem(name)) {
            Some(series) => mv(format!("Videos/Series/{series}"), "Episode of a series"),
            None if name.to_lowercase().starts_with("screen recording") => {
                mv("Videos/Screen Recordings", "Screen recording")
            }
            None => mv("Videos", "Video"),
        },
        other => mv(other, "Sorted by file type"),
    }
}

const PROJECT_MARKERS: &[&str] = &[
    ".git", "cargo.toml", "package.json", "pyproject.toml", "requirements.txt", "setup.py",
    "cmakelists.txt", "pom.xml", "build.gradle", "go.mod", "composer.json", "makefile",
];

pub fn is_project(entries: &[String]) -> bool {
    entries.iter().any(|e| {
        let e = e.to_lowercase();
        PROJECT_MARKERS.contains(&e.as_str()) || e.ends_with(".sln") || e.ends_with(".csproj")
    })
}

/// A folder is always moved whole or left alone; its contents are never split up.
pub fn classify_folder(path: &Path) -> Verdict {
    let Ok(read) = fs::read_dir(path) else {
        return keep("Cannot be opened");
    };
    let top: Vec<String> = read.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    if top.is_empty() {
        return keep("Empty folder");
    }
    if is_project(&top) {
        return mv("Projects", "Code project, moved as one piece");
    }
    let has_ext = |x: &str| top.iter().any(|n| extension(n) == x);
    if has_ext("exe") && (has_ext("dll") || top.iter().any(|n| n.to_lowercase().starts_with("unins"))) {
        return keep("Looks like an app or game; moving it could break it");
    }
    if top.iter().any(|n| n.eq_ignore_ascii_case("index.html")) {
        return mv("Projects", "Website folder, moved as one piece");
    }

    // What is mostly inside? Bounded so a huge folder cannot stall the preview.
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    let (mut total, mut seen) = (0usize, 0usize);
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            return keep("Part of it cannot be opened");
        };
        for entry in read.flatten() {
            seen += 1;
            if seen > 5000 {
                return review("Other", "Very large mixed folder");
            }
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if name == ".git" {
                    return mv("Projects", "Contains a code project, moved as one piece");
                }
                stack.push(entry.path());
            } else if protected_file(&name).is_none() {
                let ext = extension(&name);
                // Cover art and subtitles travel with music and video.
                if matches!(ext.as_str(), "srt" | "ass" | "vtt" | "nfo" | "cue" | "m3u") {
                    continue;
                }
                total += 1;
                if let Some(c) = category_of_ext(&ext) {
                    *counts.entry(c).or_default() += 1;
                }
            }
        }
    }
    let at_least = |c: &str, pct: usize| total > 0 && counts.get(c).copied().unwrap_or(0) * 100 >= total * pct;
    if at_least("Music", 60) {
        return mv("Music", "Music album, moved as one piece");
    }
    for c in ["Pictures", "Videos", "Documents", "Code", "Fonts"] {
        if at_least(c, 80) {
            let dest = if c == "Code" { "Projects" } else { c };
            return mv(dest, "Folder of one kind, moved as one piece");
        }
    }
    review("Other", "Mixed folder")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_series_names() {
        assert_eq!(series_name("The.Show.S02E10.720p").as_deref(), Some("The Show"));
        assert_eq!(series_name("season finale"), None);
        assert_eq!(series_name("S01E01"), None);
    }

    #[test]
    fn name_clues() {
        let folder = |n: &str| match classify_file(Path::new(n), n) {
            Verdict::Move { folder, .. } => folder,
            other => panic!("{other:?}"),
        };
        assert_eq!(folder("Screenshot 2025-03-01.png"), "Pictures/Screenshots/2025");
        assert_eq!(folder("IMG_20240131_1200.jpg"), "Pictures/Camera/2024");
        assert_eq!(folder("My_Resume-v2.pdf"), "Documents/Resumes");
        assert_eq!(folder("collab notes.pdf"), "Documents");
        assert_eq!(folder("setup.EXE"), "Installers");
    }
}
