//! Temporary files and caches of Windows, browsers and popular apps.
//! Never touches cookies, passwords, history, settings or saved games.

use super::{low, measure, sizes, Item, Kind, Places, DAY};
use crate::search::{now, Index};
use std::collections::HashSet;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Temporary files newer than this may still be needed.
pub(super) const TEMP_AGE: u32 = 7 * DAY;

struct Candidate {
    kind: Kind,
    name: String,
    place: PathBuf,
    paths: Vec<PathBuf>,
}

#[cfg(windows)]
fn children(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

#[cfg(windows)]
fn existing(base: &Path, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| base.join(n)).filter(|p| p.is_dir()).collect()
}

#[cfg(windows)]
const WEB_CACHES: &[&str] = &["Cache", "Code Cache", "GPUCache"];

/// A phone app cannot reach other apps' caches. Thumbnails are the leftovers it can.
#[cfg(unix)]
fn candidates(p: &Places) -> Vec<Candidate> {
    let paths: Vec<PathBuf> = p.personal.iter().map(|folder| folder.join(".thumbnails")).filter(|t| t.is_dir()).collect();
    vec![Candidate { kind: Kind::Apps, name: "Photo thumbnails".into(), place: p.home.clone(), paths }]
}

#[cfg(windows)]
fn candidates(p: &Places) -> Vec<Candidate> {
    let mut found = Vec::new();
    let mut add = |kind, name: &str, place: &Path, paths: Vec<PathBuf>| {
        found.push(Candidate { kind, name: name.into(), place: place.into(), paths });
    };

    add(Kind::Temp, "Temporary files left by apps", &p.temp, children(&p.temp));

    for (name, dir) in [
        ("Google Chrome", r"Google\Chrome\User Data"),
        ("Microsoft Edge", r"Microsoft\Edge\User Data"),
        ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
        ("Vivaldi", r"Vivaldi\User Data"),
        ("Chromium", r"Chromium\User Data"),
    ] {
        let base = p.local.join(dir);
        let paths = children(&base)
            .iter()
            .filter(|profile| profile.join("Preferences").is_file())
            .flat_map(|profile| existing(profile, WEB_CACHES))
            .collect();
        add(Kind::Browser, name, &base, paths);
    }
    let opera = p.local.join(r"Opera Software\Opera Stable");
    let mut paths = existing(&opera, WEB_CACHES);
    paths.extend(existing(&opera.join("Default"), WEB_CACHES));
    add(Kind::Browser, "Opera", &opera, paths);
    let firefox = p.local.join(r"Mozilla\Firefox\Profiles");
    let paths = children(&firefox).iter().flat_map(|profile| existing(profile, &["cache2"])).collect();
    add(Kind::Browser, "Firefox", &firefox, paths);

    for (name, dir) in [("Discord", "discord"), ("Slack", "Slack"), ("Microsoft Teams", r"Microsoft\Teams")] {
        let base = p.roaming.join(dir);
        add(Kind::Apps, name, &base, existing(&base, WEB_CACHES));
    }
    let code = p.roaming.join("Code");
    add(Kind::Apps, "Visual Studio Code", &code, existing(&code, &["Cache", "Code Cache", "GPUCache", "CachedData"]));
    let shaders = p.local.join("D3DSCache");
    add(Kind::Apps, "Windows graphics", &shaders, children(&shaders));
    let nvidia = p.local.join("NVIDIA");
    let paths = ["DXCache", "GLCache"].iter().flat_map(|d| children(&nvidia.join(d))).collect();
    add(Kind::Apps, "NVIDIA graphics", &nvidia, paths);

    let dumps = p.local.join("CrashDumps");
    add(Kind::Crashes, "Reports from apps that crashed", &dumps, children(&dumps));
    let wer = p.local.join(r"Microsoft\Windows\WER");
    let paths = ["ReportArchive", "ReportQueue"].iter().flat_map(|d| children(&wer.join(d))).collect();
    add(Kind::Crashes, "Windows error reports", &wer, paths);

    for (name, base, dirs) in [
        ("npm", p.local.join("npm-cache"), &["_cacache"][..]),
        ("pip (Python)", p.local.join("pip"), &["Cache"]),
        ("Yarn", p.local.join("Yarn"), &["Cache"]),
        ("Gradle", p.home.join(".gradle"), &["caches"]),
        ("Cargo (Rust)", p.home.join(r".cargo\registry"), &["cache", "src"]),
        ("NuGet (.NET)", p.home.join(".nuget"), &["packages"]),
    ] {
        add(Kind::DevCache, name, &base, existing(&base, dirs));
    }
    found
}

/// Sizes come from the index where it knows them. The rest, and temporary files (whose age must
/// be exact), are read from disk on a few threads.
pub fn find_junk(places: &Places, index: Option<&Index>) -> Vec<Item> {
    let candidates = candidates(places);
    let folders: HashSet<String> =
        candidates.iter().filter(|c| c.kind != Kind::Temp).flat_map(|c| c.paths.iter().map(|p| low(p))).collect();
    let known = index.map(|i| sizes(i, &folders)).unwrap_or_default();
    let work: Vec<(usize, &PathBuf)> =
        candidates.iter().enumerate().flat_map(|(i, c)| c.paths.iter().map(move |p| (i, p))).collect();
    let next = AtomicUsize::new(0);
    let measured = Mutex::new(Vec::new());
    let cutoff = now().saturating_sub(TEMP_AGE);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(&(i, path)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let before = (candidates[i].kind == Kind::Temp).then_some(cutoff);
                    let size = known.get(&low(path)).copied().or_else(|| measure(path, before));
                    if let Some(size) = size {
                        measured.lock().unwrap().push((i, path.clone(), size));
                    }
                }
            });
        }
    });
    let measured = measured.into_inner().unwrap();
    candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let mine = || measured.iter().filter(|m| m.0 == i);
            let size: u64 = mine().map(|m| m.2).sum();
            let paths: Vec<PathBuf> = mine().map(|m| m.1.clone()).collect();
            (size > 0).then(|| Item::new(c.kind, &c.name, &c.place, paths, size, 0))
        })
        .collect()
}
