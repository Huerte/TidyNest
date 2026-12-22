//! A Recycle Bin for places that have none, such as Android storage. Putting something in is a
//! rename on the same drive, so it is instant, and it can always be put back.

use crate::disk::rename_no_replace;
use crate::search::now;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct Binned {
    /// The folder inside the bin that holds it.
    pub id: String,
    pub name: String,
    pub from: PathBuf,
    pub size: u64,
    pub folder: bool,
}

fn size_of(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path).map_or(0, |d| d.flatten().map(|e| size_of(&e.path())).sum())
}

fn slot(bin: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(bin).map_err(|e| e.to_string())?;
    // Keeps gallery apps from showing what was thrown away.
    let _ = fs::write(bin.join(".nomedia"), []);
    for n in 0..100_000 {
        let slot = bin.join(format!("{}-{n}", now()));
        if fs::create_dir(&slot).is_ok() {
            return Ok(slot);
        }
    }
    Err("The bin is full.".into())
}

pub fn put(bin: &Path, path: &Path) -> Result<(), String> {
    let name = path.file_name().ok_or("That cannot be removed.")?;
    if bin.starts_with(path) {
        return Err("That cannot be removed.".into());
    }
    let slot = slot(bin)?;
    let result = fs::write(slot.join("from.txt"), path.to_string_lossy().as_bytes())
        .and_then(|()| fs::create_dir(slot.join("item")))
        .and_then(|()| rename_no_replace(path, &slot.join("item").join(name)));
    result.map_err(|_| {
        // Only what was made a moment ago; the file itself never moved.
        let _ = fs::remove_file(slot.join("from.txt"));
        let _ = fs::remove_dir(slot.join("item"));
        let _ = fs::remove_dir(&slot);
        "It could not be moved to the bin.".to_string()
    })
}

fn read(slot: &Path) -> Option<Binned> {
    let from = PathBuf::from(fs::read_to_string(slot.join("from.txt")).ok()?);
    let item = fs::read_dir(slot.join("item")).ok()?.flatten().next()?.path();
    Some(Binned {
        id: slot.file_name()?.to_string_lossy().into_owned(),
        name: item.file_name()?.to_string_lossy().into_owned(),
        size: size_of(&item),
        folder: item.is_dir(),
        from,
    })
}

/// Newest first.
pub fn list(bin: &Path) -> Vec<Binned> {
    let mut found: Vec<Binned> = fs::read_dir(bin).into_iter().flatten().flatten().filter_map(|e| read(&e.path())).collect();
    found.sort_by(|a, b| b.id.cmp(&a.id));
    found
}

/// Puts one thing back where it was. Never overwrites.
pub fn restore(bin: &Path, id: &str) -> Result<(), String> {
    if id.contains(['/', '\\']) || id.starts_with('.') {
        return Err("That is not in the bin.".into());
    }
    let slot = bin.join(id);
    let found = read(&slot).ok_or("That is not in the bin.")?;
    if let Some(parent) = found.from.parent() {
        fs::create_dir_all(parent).map_err(|_| "Its folder could not be made again.".to_string())?;
    }
    rename_no_replace(&slot.join("item").join(&found.name), &found.from)
        .map_err(|_| "Something with the same name is there now.".to_string())?;
    let _ = fs::remove_file(slot.join("from.txt"));
    let _ = fs::remove_dir(slot.join("item"));
    let _ = fs::remove_dir(slot);
    Ok(())
}

/// Deletes everything in the bin for good and says how many bytes that freed.
pub fn empty(bin: &Path) -> u64 {
    let mut freed = 0;
    for found in list(bin) {
        if fs::remove_dir_all(bin.join(&found.id)).is_ok() {
            freed += found.size;
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_in_comes_back_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("tidynest-bin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join(".bin");
        let file = root.join("docs").join("a.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "first").unwrap();

        put(&bin, &file).unwrap();
        assert!(!file.exists());
        assert_eq!(list(&bin)[0].size, 5);

        fs::write(&file, "new one").unwrap();
        let id = list(&bin)[0].id.clone();
        assert!(restore(&bin, &id).is_err());
        fs::remove_file(&file).unwrap();
        restore(&bin, &id).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "first");
        assert!(list(&bin).is_empty());

        assert!(restore(&bin, "../docs").is_err());
        assert!(put(&bin, &root).is_err());
        put(&bin, &file).unwrap();
        assert_eq!(empty(&bin), 5);
        fs::remove_dir_all(root).unwrap();
    }
}
