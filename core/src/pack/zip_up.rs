//! Making a zip that Windows opens without any extra program. Small files are compressed on
//! all processor cores at once; files that are already compressed are only stored.

use super::{free_name, local_time, pour, threads, walk, Progress, ONLINE_ONLY, REPARSE_POINT};
use crate::disk::rename_no_replace;
use crate::organize::extension;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Cursor, Write};
use crate::sys::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Files up to this size are compressed side by side, in memory.
const SMALL: u64 = 16 * 1024 * 1024;
/// Kinds that are compressed already; squeezing them again only wastes time.
pub(super) const ALREADY_PACKED: &str =
    "jpg jpeg png gif webp heic avif mp4 mkv avi mov wmv webm m4v mp3 aac ogg m4a wma opus flac zip rar 7z gz bz2 xz zst docx xlsx pptx odt ods odp epub apk msix appx jar cab";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    path: PathBuf,
    /// The name inside the zip, with forward slashes. Folders end with one.
    name: String,
    size: u64,
    written: u64,
}

impl Source {
    fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

#[derive(Debug)]
pub struct Packed {
    pub archive: PathBuf,
    /// Bytes of the files put in.
    pub original: u64,
    /// Bytes of the zip.
    pub packed: u64,
    pub files: usize,
    /// Name and reason, in plain words. When not empty, the originals must stay.
    pub skipped: Vec<(String, String)>,
    roots: Vec<PathBuf>,
    manifest: Vec<Source>,
}

impl Packed {
    /// The files and folders that were zipped, but only if removing them would lose nothing:
    /// nothing was left out, nothing changed or appeared since, and the zip is still there.
    pub fn removable(&self) -> Result<&[PathBuf], String> {
        if !self.skipped.is_empty() {
            return Err("Some items are not in the zip, so the originals stay.".into());
        }
        if fs::metadata(&self.archive).map(|m| m.len()).ok() != Some(self.packed) {
            return Err("The zip changed or is gone, so the originals stay.".into());
        }
        let (mut now, skipped) = gather(&self.roots)?;
        let mut before = self.manifest.clone();
        // A folder's own date changes easily; its contents are what counts.
        for list in [&mut now, &mut before] {
            list.iter_mut().filter(|s| s.is_dir()).for_each(|s| s.written = 0);
            list.sort_by(|a, b| a.path.cmp(&b.path));
        }
        if !skipped.is_empty() || now != before {
            return Err("Something changed since zipping, so the originals stay.".into());
        }
        Ok(&self.roots)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Lists what goes into the zip, and what has to be left out.
fn gather(roots: &[PathBuf]) -> Result<(Vec<Source>, Vec<(String, String)>), String> {
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut taken = HashSet::new();
    for root in roots {
        let meta = fs::symlink_metadata(root).map_err(|_| format!("{} is no longer there.", name_of(root)))?;
        let top = name_of(root);
        if top.is_empty() {
            return Err("A whole drive cannot be zipped.".into());
        }
        // Two chosen files may share a name; the second becomes "name (2)".
        let mut unique = top.clone();
        let mut n = 2;
        while !taken.insert(unique.to_lowercase()) {
            unique = match top.rsplit_once('.') {
                Some((stem, ext)) if !meta.is_dir() && !stem.is_empty() => format!("{stem} ({n}).{ext}"),
                _ => format!("{top} ({n})"),
            };
            n += 1;
        }
        let mut add = |path: PathBuf, meta: fs::Metadata| {
            let rest = path.strip_prefix(root).unwrap_or(Path::new(""));
            let mut name = unique.clone();
            for part in rest.components() {
                name.push('/');
                name.push_str(&part.as_os_str().to_string_lossy());
            }
            let attributes = meta.file_attributes();
            if attributes & ONLINE_ONLY != 0 {
                skipped.push((name, "It is only in the cloud, not on this PC.".to_string()));
            } else if attributes & REPARSE_POINT != 0 {
                skipped.push((name, "It is a shortcut to another place.".to_string()));
            } else {
                let size = if meta.is_dir() {
                    name.push('/');
                    0
                } else {
                    meta.file_size()
                };
                found.push(Source { path, name, size, written: meta.last_write_time() });
            }
        };
        let is_folder = meta.is_dir() && meta.file_attributes() & REPARSE_POINT == 0;
        add(root.clone(), meta);
        if is_folder {
            walk(root, &mut add).map_err(|_| format!("Part of {top} cannot be read, so it was not zipped."))?;
        }
    }
    Ok((found, skipped))
}

fn options(source: &Source) -> SimpleFileOptions {
    let stored = ALREADY_PACKED.split(' ').any(|e| e == extension(&source.name));
    let mut options = SimpleFileOptions::default()
        .compression_method(if stored { CompressionMethod::Stored } else { CompressionMethod::Deflated })
        .large_file(source.size >= u32::MAX as u64);
    if let Some(time) = local_time(source.written) {
        options = options.last_modified_time(time);
    }
    options
}

fn explain(e: impl std::fmt::Display) -> String {
    let text = e.to_string();
    if text.contains("os error 112") {
        "There is not enough free space for the zip.".into()
    } else {
        text
    }
}

/// Compresses one small file into a tiny zip of its own, ready to be copied into the big one.
fn prepare(source: &Source, progress: &Progress) -> io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(source.name.as_str(), options(source))?;
    pour(&mut File::open(&source.path)?, &mut zip, source.size, progress)?;
    Ok(zip.finish()?.into_inner())
}

fn write(sources: &[Source], out: &Path, progress: &Progress) -> Result<Vec<(String, String)>, String> {
    let file = File::options().write(true).create_new(true).open(out).map_err(explain)?;
    let mut zip = ZipWriter::new(BufWriter::with_capacity(1 << 20, file));
    let mut failed = Vec::new();
    let small: Vec<&Source> = sources.iter().filter(|s| !s.is_dir() && s.size <= SMALL).collect();
    let next = AtomicUsize::new(0);
    let workers = threads();

    std::thread::scope(|scope| -> Result<(), String> {
        // Only a few finished files wait at a time, so memory stays small.
        let (send, receive) = sync_channel(workers);
        for _ in 0..workers {
            let send = send.clone();
            let (small, next) = (&small, &next);
            scope.spawn(move || {
                while let Some(source) = small.get(next.fetch_add(1, Ordering::SeqCst)) {
                    if progress.check().is_err() || send.send((*source, prepare(source, progress))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (source, ready) in receive {
            match ready {
                Ok(bytes) => {
                    let mut one = ZipArchive::new(Cursor::new(bytes)).map_err(explain)?;
                    zip.raw_copy_file(one.by_index_raw(0).map_err(explain)?).map_err(explain)?;
                }
                Err(_) => failed.push((source.name.clone(), "It could not be read. Is it open somewhere?".into())),
            }
        }
        Ok(())
    })?;

    for source in sources.iter().filter(|s| s.is_dir() || s.size > SMALL) {
        progress.check()?;
        if source.is_dir() {
            zip.add_directory(source.name.as_str(), options(source)).map_err(explain)?;
            continue;
        }
        let Ok(input) = File::open(&source.path) else {
            failed.push((source.name.clone(), "It could not be read. Is it open somewhere?".into()));
            continue;
        };
        zip.start_file(source.name.as_str(), options(source)).map_err(explain)?;
        pour(&mut BufReader::new(input), &mut zip, source.size, progress).map_err(explain)?;
    }
    progress.check()?;
    let mut out = zip.finish().map_err(explain)?;
    out.flush().map_err(explain)?;
    out.get_ref().sync_all().map_err(explain)?;
    Ok(failed)
}

/// Reads every file in the zip back; the zip library checks each one's checksum.
fn verify(archive: &Path, expected: usize, progress: &Progress) -> Result<(), String> {
    let open = || ZipArchive::new(BufReader::new(File::open(archive).map_err(explain)?)).map_err(explain);
    let entries = open()?.len();
    if entries != expected {
        return Err("The zip did not come out complete.".into());
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads())
            .map(|_| {
                scope.spawn(|| -> Result<(), String> {
                    let mut zip = open()?;
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= entries {
                            return Ok(());
                        }
                        let mut file = zip.by_index(i).map_err(explain)?;
                        pour(&mut file, &mut io::sink(), u64::MAX, progress).map_err(|_| "The zip failed its check.".to_string())?;
                    }
                })
            })
            .collect();
        workers.into_iter().try_for_each(|w| w.join().unwrap_or_else(|_| Err("The zip failed its check.".into())))
    })
}

/// Zips `roots` (files or folders) into `into\name.zip`.
pub fn pack(roots: &[PathBuf], into: &Path, name: &str, progress: &Progress) -> Result<Packed, String> {
    if roots.iter().any(|r| into.starts_with(r)) {
        return Err("The zip cannot be put inside the folder being zipped.".into());
    }
    let (manifest, mut skipped) = gather(roots)?;
    let original: u64 = manifest.iter().map(|s| s.size).sum();
    // Twice: once to write, once to check.
    progress.start(original * 2);

    let part = free_name(into, name, ".zip.part");
    let result = write(&manifest, &part, progress).and_then(|failed| {
        verify(&part, manifest.len() - failed.len(), progress)?;
        let archive = free_name(into, name, ".zip");
        rename_no_replace(&part, &archive).map_err(explain)?;
        Ok((archive, failed))
    });
    let (archive, failed) = match result {
        Ok(done) => done,
        Err(why) => {
            let _ = fs::remove_file(&part);
            return Err(why);
        }
    };
    skipped.extend(failed);
    Ok(Packed {
        packed: fs::metadata(&archive).map_err(explain)?.len(),
        files: manifest.iter().filter(|s| !s.is_dir()).count(),
        archive,
        original,
        skipped,
        roots: roots.to_vec(),
        manifest,
    })
}
