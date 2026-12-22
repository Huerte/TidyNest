//! Folders that programming tools make again by themselves, such as node_modules.
//! A name alone is never enough: the project around it must show it can be rebuilt.

use super::{below, low, off_limits, owner, sizes, Item, Kind};
use crate::search::Index;
use memchr::memmem;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const NAMES: &[&str] = &[
    "node_modules", ".next", ".nuxt", ".svelte-kit", ".parcel-cache", ".turbo", "target", "__pycache__",
    ".pytest_cache", ".mypy_cache", ".ruff_cache", ".venv", "venv", ".gradle", "build", "obj", ".dart_tool",
];

/// Is `dir` a leftover that its own project can make again?
pub(super) fn can_rebuild(dir: &Path) -> bool {
    let (Some(name), Some(project)) = (dir.file_name(), dir.parent()) else { return false };
    let name = name.to_string_lossy().to_lowercase();
    let has = |files: &[&str]| files.iter().any(|f| project.join(f).is_file());
    let has_ending = |ending: &str| {
        fs::read_dir(project)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(ending))
    };
    let known = match name.as_str() {
        // The lock file is what makes an exact reinstall possible. Installed apps do not have one.
        "node_modules" => {
            has(&["package.json"])
                && has(&["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "bun.lock", "bun.lockb"])
        }
        ".next" | ".nuxt" | ".svelte-kit" | ".parcel-cache" | ".turbo" => has(&["package.json"]),
        "target" => has(&["Cargo.toml"]) && dir.join("CACHEDIR.TAG").is_file(),
        "__pycache__" => fs::read_dir(dir).is_ok_and(|mut d| {
            d.all(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".pyc")))
        }),
        ".pytest_cache" | ".mypy_cache" | ".ruff_cache" => dir.join("CACHEDIR.TAG").is_file(),
        ".venv" | "venv" => {
            dir.join("pyvenv.cfg").is_file() && has(&["requirements.txt", "pyproject.toml", "Pipfile"])
        }
        ".gradle" | "build" => {
            has(&["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"])
        }
        "obj" => has_ending(".csproj") && dir.join("project.assets.json").is_file(),
        ".dart_tool" => has(&["pubspec.yaml"]),
        _ => false,
    };
    known && !saved_in_git(dir)
}

/// True if git keeps files from this folder: then it is part of the project, not a leftover.
fn saved_in_git(dir: &Path) -> bool {
    let Some(repo) = dir.ancestors().skip(1).find(|a| a.join(".git").exists()) else { return false };
    let dot_git = repo.join(".git");
    let index = if dot_git.is_dir() {
        dot_git.join("index")
    } else {
        // Worktrees and submodules point to the real place.
        match fs::read_to_string(&dot_git) {
            Ok(text) => repo.join(text.trim().trim_start_matches("gitdir:").trim()).join("index"),
            Err(_) => return true,
        }
    };
    if !index.exists() {
        return false;
    }
    // When in doubt, say yes: the folder is then left alone.
    let Ok(bytes) = fs::read(index) else { return true };
    let compressed_names = bytes.get(4..8) == Some(&[0, 0, 0, 4]);
    let Ok(inside) = dir.strip_prefix(repo) else { return true };
    let name = format!("{}/", inside.to_string_lossy().replace('\\', "/"));
    compressed_names || memmem::find(&bytes, name.as_bytes()).is_some()
}

pub(super) fn find(index: &Index, within: Option<&Path>) -> Vec<Item> {
    let base = within.map(low);
    let mut found: Vec<PathBuf> = Vec::new();
    for (dir, name, _, _, is_dir) in index.items() {
        if !is_dir || !NAMES.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            continue;
        }
        let parent = &index.dirs_low()[dir];
        let allowed = match &base {
            Some(b) if parent == b => true,
            Some(b) => below(parent, b).is_some_and(|rest| !off_limits(rest)),
            None => !off_limits(parent),
        };
        if allowed {
            found.push(Path::new(&index.dirs()[dir]).join(name));
        }
    }
    // Outer folders first, so a node_modules inside a node_modules is not listed twice.
    found.sort_by_key(|p| p.as_os_str().len());
    let mut accepted: HashSet<String> = HashSet::new();
    let mut paths = Vec::new();
    for path in found {
        let key = low(&path);
        let link = fs::symlink_metadata(&path).map_or(true, |m| !m.is_dir());
        if !link && owner(&key, &accepted).is_none() && can_rebuild(&path) {
            accepted.insert(key);
            paths.push(path);
        }
    }

    let sizes = sizes(index, &accepted);
    let mut used: HashMap<String, u32> =
        paths.iter().filter_map(|p| p.parent()).map(|p| (low(p), 0)).collect();
    for (dir, name, _, modified, _) in index.items() {
        if let Some(latest) = used.get_mut(&index.dirs_low()[dir]) {
            if !NAMES.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                *latest = modified.max(*latest);
            }
        }
    }

    paths
        .into_iter()
        .filter_map(|path| {
            let size = sizes.get(&low(&path)).copied().unwrap_or(0);
            let project = path.parent()?.to_path_buf();
            let title = project.file_name().map_or_else(|| low(&project), |n| n.to_string_lossy().into_owned());
            let name = format!("{title}: {}", path.file_name()?.to_string_lossy());
            let last = used.get(&low(&project)).copied().unwrap_or(0);
            (size > 0).then(|| Item::new(Kind::Projects, name, &path, vec![path.clone()], size, last))
        })
        .collect()
}
