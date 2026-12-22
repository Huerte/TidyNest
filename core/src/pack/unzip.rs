//! Unpacking into a new folder. Zips are handled here on all cores; 7z, rar and tar files go to
//! the `tar.exe` that comes with Windows.

use super::{file_time, free_name, pour, threads, Progress};
#[cfg(windows)]
use super::walk;
use crate::organize::extension;
use std::fs::{self, File};
use std::io::{BufReader, Read};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Duration;
use zip::ZipArchive;

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, serde::Serialize)]
pub struct Unpacked {
    /// The new folder everything went into.
    pub folder: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub skipped: Vec<(String, String)>,
}

/// True for the kinds of file that can be unpacked.
pub fn can_unpack(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    // rar needs a program of its own, which only Windows brings along.
    if extension(&name) == "rar" {
        return cfg!(windows);
    }
    matches!(extension(&name).as_str(), "zip" | "7z" | "tar" | "tgz") || if cfg!(windows) { &[".tar.gz", ".tar.bz2", ".tar.xz"][..] } else { &[".tar.gz"][..] }.iter().any(|e| name.ends_with(e))
}

fn stem(path: &Path) -> String {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = name.strip_suffix(".tar").unwrap_or(&name).trim_end_matches([' ', '.']);
    if name.is_empty() { "Unzipped".into() } else { name.to_string() }
}

/// A name from inside an archive is untrusted: it must stay inside the new folder, and be a name
/// Windows really creates as written.
fn safe(path: &Path) -> bool {
    path.components().all(|c| {
        let Component::Normal(part) = c else { return false };
        let part = part.to_string_lossy();
        let base = part.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit()));
        !device && !part.ends_with([' ', '.']) && !part.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
    })
}

/// Windows marks files from the internet, and warns before running them. Unpacked files keep
/// the mark of the archive they came from.
fn mark_of(archive: &Path) -> Option<Vec<u8>> {
    if cfg!(windows) { fs::read(stream(archive)).ok() } else { None }
}

fn stream(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(":Zone.Identifier");
    name.into()
}

fn open(archive: &Path) -> Result<ZipArchive<BufReader<File>>, String> {
    let file = File::open(archive).map_err(|_| "That file is no longer there.".to_string())?;
    ZipArchive::new(BufReader::new(file)).map_err(|_| "This zip is damaged or not really a zip.".into())
}

/// Unpacks `archive` into a new folder inside `into`.
pub fn unpack(archive: &Path, into: &Path, free: u64, progress: &Progress) -> Result<Unpacked, String> {
    if !can_unpack(archive) {
        return Err("TidyNest can unzip zip, 7z, rar and tar files.".into());
    }
    if extension(&archive.to_string_lossy().to_lowercase()) == "zip" {
        unzip(archive, into, free, progress)
    } else {
        other(archive, into, free, progress)
    }
}

fn unzip(archive: &Path, into: &Path, free: u64, progress: &Progress) -> Result<Unpacked, String> {
    let mut zip = open(archive)?;
    let mut total = 0u64;
    let mut tops = std::collections::HashSet::new();
    let mut loose = false;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|_| "This zip is damaged.".to_string())?;
        if entry.encrypted() {
            return Err("This zip needs a password. TidyNest cannot open those yet.".into());
        }
        total = total.saturating_add(entry.size());
        if let Some(path) = entry.enclosed_name() {
            let mut parts = path.components();
            if let Some(first) = parts.next() {
                loose |= parts.next().is_none() && !entry.is_dir();
                tops.insert(first.as_os_str().to_os_string());
            }
        }
    }
    if total > free {
        return Err("There is not enough free space to unzip this.".into());
    }
    let count = zip.len();
    progress.start(total);

    // A zip holding one folder becomes that folder, not a folder inside a folder.
    let single = (tops.len() == 1 && !loose).then(|| tops.into_iter().next()).flatten().filter(|t| safe(Path::new(t)));
    let folder = free_name(into, &single.as_ref().map_or_else(|| stem(archive), |t| t.to_string_lossy().into_owned()), "");
    fs::create_dir(&folder).map_err(|_| "Could not make a folder there.".to_string())?;

    let mark = mark_of(archive);
    let next = AtomicUsize::new(0);
    let files = AtomicUsize::new(0);
    let skipped = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| {
                let Ok(mut zip) = open(archive) else { return };
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= count || progress.cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let skip = |name: String, why: &str| skipped.lock().unwrap().push((name, why.to_string()));
                    let mut entry = match zip.by_index(i) {
                        Ok(entry) => entry,
                        Err(_) => {
                            skip(format!("Item {}", i + 1), "It is damaged or packed in an unusual way.");
                            continue;
                        }
                    };
                    let name = entry.name().map(|n| n.into_owned()).unwrap_or_else(|_| format!("Item {}", i + 1));
                    let Some(mut path) = entry.enclosed_name().filter(|p| safe(p)) else {
                        skip(name, "Its name is not safe on Windows.");
                        continue;
                    };
                    if single.is_some() {
                        path = path.components().skip(1).collect();
                    }
                    if path.as_os_str().is_empty() {
                        continue;
                    }
                    if entry.is_symlink() {
                        skip(name, "It is a shortcut to another place.");
                        continue;
                    }
                    let target = folder.join(path);
                    if entry.is_dir() {
                        if fs::create_dir_all(&target).is_err() {
                            skip(name, "The folder could not be made.");
                        }
                        continue;
                    }
                    let parent = target.parent().unwrap_or(&folder);
                    let created = fs::create_dir_all(parent).and_then(|()| File::options().write(true).create_new(true).open(&target));
                    let Ok(mut out) = created else {
                        skip(name, "A file with the same name is already there.");
                        continue;
                    };
                    let most = entry.size();
                    let time = entry.last_modified().and_then(file_time);
                    if pour(&mut (&mut entry).take(most.saturating_add(1)), &mut out, most, progress).is_err() {
                        drop(out);
                        let _ = fs::remove_file(&target);
                        skip(name, "It is damaged.");
                        continue;
                    }
                    if let Some(time) = time {
                        let _ = out.set_modified(time);
                    }
                    drop(out);
                    if let Some(mark) = &mark {
                        let _ = fs::write(stream(&target), mark);
                    }
                    files.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
    });
    if let Err(why) = progress.check() {
        // Only the folder made a moment ago is removed.
        let _ = fs::remove_dir_all(&folder);
        return Err(why);
    }
    Ok(Unpacked { folder, files: files.into_inner(), bytes: progress.done.load(Ordering::SeqCst), skipped: skipped.into_inner().unwrap() })
}

/// Without a tool like tar.exe the phone unpacks tar and 7z itself, with the same name checks.
#[cfg(unix)]
fn other(archive: &Path, into: &Path, free: u64, progress: &Progress) -> Result<Unpacked, String> {
    use std::cell::RefCell;
    let folder = free_name(into, &stem(archive), "");
    fs::create_dir(&folder).map_err(|_| "Could not make a folder there.".to_string())?;
    progress.start(0);
    let out = RefCell::new(Unpacked { folder: folder.clone(), files: 0, bytes: 0, skipped: Vec::new() });
    let put = |name: &Path, is_dir: bool, from: &mut dyn Read| -> std::io::Result<()> {
        let name: PathBuf = name.components().filter(|c| !matches!(c, Component::CurDir)).collect();
        if progress.check().is_err() {
            return Err(std::io::Error::other("Stopped."));
        }
        if name.as_os_str().is_empty() {
            return Ok(());
        }
        let mut out = out.borrow_mut();
        if !safe(&name) {
            out.skipped.push((name.to_string_lossy().into_owned(), "Its name is not safe.".into()));
            return Ok(());
        }
        let target = folder.join(&name);
        if is_dir {
            return fs::create_dir_all(target);
        }
        fs::create_dir_all(target.parent().unwrap_or(&folder))?;
        let Ok(mut file) = File::options().write(true).create_new(true).open(&target) else {
            out.skipped.push((name.to_string_lossy().into_owned(), "A file with the same name is already there.".into()));
            return Ok(());
        };
        let room = free.saturating_sub(out.bytes);
        out.bytes += pour(from, &mut file, room, progress)?;
        out.files += 1;
        Ok(())
    };
    let name = archive.to_string_lossy().to_lowercase();
    let result: Result<(), String> = (|| {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        if name.ends_with(".7z") {
            sevenz_rust2::decompress_with_extract_fn(file, &folder, |entry, reader, _| {
                put(Path::new(&entry.name), entry.is_directory, reader).map_err(sevenz_rust2::Error::from)?;
                Ok(true)
            })
            .map_err(|e| e.to_string())
        } else {
            let reader: Box<dyn Read> =
                if name.ends_with("gz") { Box::new(flate2::read::GzDecoder::new(file)) } else { Box::new(file) };
            for entry in tar::Archive::new(reader).entries().map_err(|e| e.to_string())? {
                let mut entry = entry.map_err(|e| e.to_string())?;
                let kind = entry.header().entry_type();
                let path = entry.path().map_err(|e| e.to_string())?.into_owned();
                if kind.is_dir() || kind.is_file() {
                    put(&path, kind.is_dir(), &mut entry).map_err(|e| e.to_string())?;
                } else {
                    out.borrow_mut().skipped.push((path.to_string_lossy().into_owned(), "It is a shortcut to another place.".into()));
                }
            }
            Ok(())
        }
    })();
    let out = out.into_inner();
    if result.is_err() {
        let _ = fs::remove_dir_all(&folder);
        return Err(progress.check().err().unwrap_or_else(|| "This file is damaged or needs a password.".into()));
    }
    Ok(out)
}

/// `tar.exe` refuses names that would land outside the folder it is given.
#[cfg(windows)]
fn other(archive: &Path, into: &Path, _free: u64, progress: &Progress) -> Result<Unpacked, String> {
    let windows = std::env::var_os("SystemRoot").ok_or("Windows was not found.")?;
    let folder = free_name(into, &stem(archive), "");
    fs::create_dir(&folder).map_err(|_| "Could not make a folder there.".to_string())?;
    progress.start(0);
    let give_up = |why: &str| {
        let _ = fs::remove_dir_all(&folder);
        Err(why.to_string())
    };
    let child = Command::new(PathBuf::from(windows).join("System32").join("tar.exe"))
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn();
    let Ok(mut child) = child else { return give_up("This version of Windows cannot open this kind of file.") };
    let status = loop {
        if let Err(why) = progress.check() {
            let _ = child.kill();
            let _ = child.wait();
            return give_up(&why);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return give_up("Unzipping stopped unexpectedly."),
        }
    };
    let mark = mark_of(archive);
    let (mut files, mut bytes) = (0, 0);
    let _ = walk(&folder, &mut |path, meta| {
        if meta.is_file() {
            files += 1;
            bytes += meta.len();
            if let Some(mark) = &mark {
                let _ = fs::write(stream(&path), mark);
            }
        }
    });
    if !status.success() && files == 0 {
        return give_up("This file is damaged, needs a password, or your Windows cannot open this kind.");
    }
    let mut skipped = Vec::new();
    if !status.success() {
        skipped.push(("Some items".to_string(), "Windows could not unpack them.".to_string()));
    }
    Ok(Unpacked { folder, files, bytes, skipped })
}
