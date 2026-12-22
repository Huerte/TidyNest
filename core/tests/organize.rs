use std::collections::HashSet;
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use tidynest_core::organize;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tidynest-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("messy")).unwrap();
        Temp(dir)
    }
    fn root(&self) -> PathBuf {
        self.0.join("messy")
    }
    fn journal(&self) -> PathBuf {
        self.0.join("journal")
    }
    fn file(&self, rel: &str, body: &str) {
        let p = self.root().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root().join(rel)).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every file with its content, for exact before/after comparison.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.push((e.path(), None));
            out.extend(snapshot(&e.path()));
        } else {
            out.push((e.path(), fs::read(e.path()).ok()));
        }
    }
    out.sort();
    out
}

fn all(plan: &organize::Plan) -> HashSet<usize> {
    plan.items.iter().map(|i| i.id).collect()
}

#[test]
fn organize_then_undo_restores_everything() {
    let t = Temp::new("roundtrip");
    t.file("a.mp3", "1");
    t.file("Screenshot 2025-01-01.png", "2");
    t.file("shop/package.json", "{}");
    t.file("shop/src/logo.png", "3");
    t.file("Game/game.exe", "4");
    t.file("Game/engine.dll", "5");
    t.file("movie.mp4", "6");
    t.file("movie.en.srt", "7");
    t.file("shortcut.lnk", "8");
    t.file("file.crdownload", "9");
    let before = snapshot(&t.root());

    let p = organize::build(&t.root()).unwrap();
    let report = organize::apply(&p, &all(&p), &t.journal()).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(t.read("Music/a.mp3"), "1");
    assert_eq!(t.read("Projects/shop/src/logo.png"), "3");
    assert_eq!(t.read("Videos/movie.en.srt"), "7");
    assert_eq!(t.read("Game/game.exe"), "4");
    assert_eq!(t.read("shortcut.lnk"), "8");
    assert_eq!(t.read("file.crdownload"), "9");

    let undone = organize::undo(&t.journal()).unwrap();
    assert!(undone.failed.is_empty(), "{undone:?}");
    assert_eq!(snapshot(&t.root()), before);
    assert!(!organize::can_undo(&t.journal()));
}

#[test]
fn never_overwrites() {
    let t = Temp::new("overwrite");
    t.file("Music/a.mp3", "old");
    t.file("a.mp3", "new");
    let p = organize::build(&t.root()).unwrap();
    organize::apply(&p, &all(&p), &t.journal()).unwrap();
    assert_eq!(t.read("Music/a.mp3"), "old");
    assert_eq!(t.read("Music/a (2).mp3"), "new");
}

#[test]
fn file_created_after_preview_is_not_replaced() {
    let t = Temp::new("race");
    t.file("a.mp3", "mine");
    let p = organize::build(&t.root()).unwrap();
    t.file("Music/a.mp3", "appeared later");
    organize::apply(&p, &all(&p), &t.journal()).unwrap();
    assert_eq!(t.read("Music/a.mp3"), "appeared later");
    assert_eq!(t.read("Music/a (2).mp3"), "mine");
}

#[test]
fn locked_file_is_reported_and_kept() {
    let t = Temp::new("locked");
    t.file("a.mp3", "1");
    t.file("b.mp3", "2");
    let p = organize::build(&t.root()).unwrap();
    let lock = fs::OpenOptions::new().read(true).share_mode(0).open(t.root().join("a.mp3")).unwrap();
    let report = organize::apply(&p, &all(&p), &t.journal()).unwrap();
    drop(lock);
    assert_eq!(report.done, 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(t.read("a.mp3"), "1");
    // A later file at the failed item's destination must not be touched by undo.
    t.file("Music/a.mp3", "unrelated");
    fs::remove_file(t.root().join("a.mp3")).unwrap();
    let undone = organize::undo(&t.journal()).unwrap();
    assert_eq!(undone.done, 1);
    assert_eq!(t.read("Music/a.mp3"), "unrelated");
    assert_eq!(t.read("b.mp3"), "2");
}

#[test]
fn undo_after_stopping_halfway() {
    let t = Temp::new("crash");
    t.file("a.mp3", "1");
    t.file("b.mp3", "2");
    let before = snapshot(&t.root());
    let p = organize::build(&t.root()).unwrap();
    organize::apply(&p, &all(&p), &t.journal()).unwrap();
    // As if the app had died before moving b.mp3: the record lists both, only a moved.
    fs::rename(t.root().join("Music/b.mp3"), t.root().join("b.mp3")).unwrap();
    let undone = organize::undo(&t.journal()).unwrap();
    assert!(undone.failed.is_empty(), "{undone:?}");
    assert_eq!(snapshot(&t.root()), before);
}

#[test]
fn undo_keeps_the_record_when_the_old_name_is_taken() {
    let t = Temp::new("taken");
    t.file("a.mp3", "first");
    let p = organize::build(&t.root()).unwrap();
    organize::apply(&p, &all(&p), &t.journal()).unwrap();
    t.file("a.mp3", "second");
    let undone = organize::undo(&t.journal()).unwrap();
    assert_eq!(undone.failed.len(), 1);
    assert_eq!(t.read("a.mp3"), "second");
    assert_eq!(t.read("Music/a.mp3"), "first");
    assert!(organize::can_undo(&t.journal()));
}

#[test]
fn unticked_items_stay() {
    let t = Temp::new("unticked");
    t.file("a.mp3", "1");
    let p = organize::build(&t.root()).unwrap();
    let report = organize::apply(&p, &HashSet::new(), &t.journal()).unwrap();
    assert_eq!(report.done, 0);
    assert_eq!(t.read("a.mp3"), "1");
}

#[test]
fn refuses_dangerous_folders() {
    let windows = std::env::var("SystemRoot").unwrap();
    assert!(organize::build(Path::new(&windows)).is_err());
    assert!(organize::build(Path::new("C:\\")).is_err());
    assert!(organize::build(Path::new(&std::env::var("USERPROFILE").unwrap())).is_err());
    let t = Temp::new("project");
    t.file("Cargo.toml", "");
    assert!(organize::build(&t.root()).is_err());
    let t = Temp::new("inside-repo");
    t.file(".git/HEAD", "");
    t.file("src/main.rs", "");
    assert!(organize::build(&t.root().join("src")).is_err());
}
