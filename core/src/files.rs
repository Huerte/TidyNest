//! What a person does to their own files by hand: rename, move, and choosing what may be removed.

use crate::disk::{belongs_to_windows, rename_no_replace, starts_with_ci};
use std::fs;
use std::path::{Path, PathBuf};

const PROTECTED: &str = "This one is needed, so it cannot be changed.";
const TAKEN: &str = "Something with that name is already there.";

/// Says why `path` must not be renamed, moved or removed. `keep` are folders that have to stay
/// where they are, such as Downloads; what is inside them is the person's own.
pub fn check(path: &Path, keep: &[PathBuf]) -> Result<(), String> {
    let holds_a_kept_folder = keep.iter().any(|k| starts_with_ci(k, path));
    if !path.is_absolute() || path.parent().is_none() || holds_a_kept_folder || belongs_to_windows(path) {
        return Err(PROTECTED.into());
    }
    let meta = fs::symlink_metadata(path).map_err(|_| "That item is no longer there.".to_string())?;
    if meta.file_type().is_symlink() {
        return Err(PROTECTED.into());
    }
    Ok(())
}

/// Gives a file or folder a new name, in the same place. Never replaces anything.
pub fn rename(path: &Path, name: &str, keep: &[PathBuf]) -> Result<PathBuf, String> {
    check(path, keep)?;
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() {
        return Err("Type a name first.".into());
    }
    if name.starts_with('.') {
        return Err("A name that starts with a dot would hide it.".into());
    }
    if name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c)) {
        return Err(r#"A name cannot have these: \ / : * ? " < > |"#.into());
    }
    let to = path.with_file_name(name);
    let old = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if old == name {
        return Ok(to);
    }
    // Only the big and small letters differ: it is the same file, which "never replace" would refuse.
    let done = if old.to_lowercase() == name.to_lowercase() { fs::rename(path, &to) } else { rename_no_replace(path, &to) };
    done.map(|()| to).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => TAKEN.into(),
        _ => "It could not be renamed. Is it open in another app?".into(),
    })
}

/// Moves one file or folder into `folder`. Never replaces anything.
pub fn move_into(path: &Path, folder: &Path, keep: &[PathBuf]) -> Result<(), String> {
    check(path, keep)?;
    if !folder.is_dir() || belongs_to_windows(folder) || starts_with_ci(folder, path) {
        return Err("It cannot be moved into that folder.".into());
    }
    let to = folder.join(path.file_name().ok_or(PROTECTED)?);
    if to == path {
        return Err("It is already in that folder.".into());
    }
    rename_no_replace(path, &to).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => TAKEN.into(),
        _ => "It could not be moved. It may be open, or the folder is on another drive.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_and_moves_but_never_replaces_or_touches_kept_folders() {
        // Not in the temp folder's parent list of protected places on any system.
        let root = std::env::temp_dir().join(format!("tidynest-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let downloads = root.join("Downloads");
        fs::create_dir_all(downloads.join("old")).unwrap();
        fs::write(downloads.join("a.txt"), "a").unwrap();
        fs::write(downloads.join("b.txt"), "b").unwrap();
        let keep = [downloads.clone()];

        assert!(check(&downloads, &keep).is_err());
        assert!(check(&root, &keep).is_err());
        assert!(rename(&downloads.join("a.txt"), "b.txt", &keep).is_err());
        assert!(rename(&downloads.join("a.txt"), "../c.txt", &keep).is_err());
        assert!(rename(&downloads.join("a.txt"), "  ", &keep).is_err());
        let renamed = rename(&downloads.join("a.txt"), "A.txt", &keep).unwrap();
        assert_eq!(fs::read_to_string(&renamed).unwrap(), "a");

        move_into(&renamed, &downloads.join("old"), &keep).unwrap();
        assert!(downloads.join("old").join("A.txt").is_file());
        assert!(move_into(&downloads.join("old"), &downloads.join("old"), &keep).is_err());
        assert_eq!(fs::read_to_string(downloads.join("b.txt")).unwrap(), "b");
        fs::remove_dir_all(root).unwrap();
    }
}
