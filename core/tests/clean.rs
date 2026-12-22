use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::{self, FileTimes, OpenOptions};
use std::os::windows::fs::FileTimesExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::{Duration, SystemTime};
use tidynest_core::clean::{self, Item, Kind, Places};
use tidynest_core::search::Index;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tidynest-clean-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn file(&self, rel: &str, days_old: u64) -> PathBuf {
        self.sized(rel, days_old, 10)
    }
    fn sized(&self, rel: &str, days_old: u64, size: u64) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let f = fs::File::create(&p).unwrap();
        f.set_len(size).unwrap();
        age(&f, days_old);
        p
    }
    fn age_dir(&self, rel: &str, days_old: u64) {
        use std::os::windows::fs::OpenOptionsExt;
        // Opening a folder needs FILE_FLAG_BACKUP_SEMANTICS.
        let f = OpenOptions::new().write(true).custom_flags(0x0200_0000).open(self.0.join(rel)).unwrap();
        age(&f, days_old);
    }
    fn leftovers(&self) -> Vec<Item> {
        let index = Index::scan(&[self.0.clone()], &[], &AtomicBool::new(false), &AtomicUsize::new(0));
        clean::number(clean::find_leftovers(&index, Some(&self.0), &[self.0.clone()]))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn age(f: &fs::File, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    f.set_times(FileTimes::new().set_created(t).set_modified(t).set_accessed(t)).unwrap();
}

fn all(items: &[Item]) -> HashSet<usize> {
    items.iter().map(|i| i.id).collect()
}

fn names(items: &[Item], kind: Kind) -> Vec<&str> {
    let mut n: Vec<&str> = items.iter().filter(|i| i.kind == kind).map(|i| i.name.as_str()).collect();
    n.sort();
    n
}

fn no_recycling(p: &Path) -> Result<(), String> {
    panic!("{p:?} should not go to the Recycle Bin")
}

#[test]
fn rebuildable_project_folders_are_removed_and_source_stays() {
    let t = Temp::new("projects");
    t.file("shop/package.json", 1);
    t.file("shop/package-lock.json", 1);
    t.file("shop/src/app.js", 1);
    t.file("shop/node_modules/a/node_modules/b/index.js", 1);
    t.file("tool/Cargo.toml", 1);
    t.file("tool/target/CACHEDIR.TAG", 1);
    t.file("tool/target/debug/tool.exe", 1);
    let items = t.leftovers();
    assert_eq!(names(&items, Kind::Projects), ["shop: node_modules", "tool: target"]);
    assert!(items.iter().all(|i| !i.ticked));
    let report = clean::apply(&items, &all(&items), &[], &no_recycling);
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(report.freed, 30);
    assert!(!t.0.join("shop/node_modules").exists());
    assert!(!t.0.join("tool/target").exists());
    assert!(t.0.join("shop/src/app.js").exists());
}

#[test]
fn lookalikes_are_left_alone() {
    let t = Temp::new("lookalikes");
    // No lock file: could be an installed app.
    t.file("app/package.json", 1);
    t.file("app/node_modules/a.js", 1);
    // Someone's own folders that share a name with a tool's.
    t.file("photos/target/me.jpg", 1);
    t.file("house/build/plan.pdf", 1);
    t.file("py/venv/notes.txt", 1);
    t.file("py/__pycache__/notes.txt", 1);
    // An editor extension.
    t.file(".vscode/ext/package.json", 1);
    t.file(".vscode/ext/package-lock.json", 1);
    t.file(".vscode/ext/node_modules/a.js", 1);
    assert_eq!(names(&t.leftovers(), Kind::Projects), [""; 0]);
}

#[test]
fn folders_saved_in_git_are_left_alone() {
    let t = Temp::new("git");
    t.file("repo/src/__pycache__/a.pyc", 1);
    t.file("repo/lib/__pycache__/b.pyc", 1);
    fs::create_dir_all(t.0.join("repo/.git")).unwrap();
    fs::write(t.0.join("repo/.git/index"), b"DIRC\0\0\0\x02....src/__pycache__/a.pyc\0").unwrap();
    assert_eq!(names(&t.leftovers(), Kind::Projects), ["lib: __pycache__"]);
}

#[test]
fn personal_files_only_go_to_the_recycle_bin() {
    let t = Temp::new("personal");
    let setup = t.file("GameSetup.exe", 90);
    let part = t.file("movie.crdownload", 30);
    t.file("NewSetup.exe", 5);
    t.file("tool.exe", 400);
    t.file("fresh.crdownload", 1);
    t.file("holiday.jpg", 900);
    fs::create_dir_all(t.0.join("nothing here")).unwrap();
    let items = t.leftovers();
    assert_eq!(names(&items, Kind::Installers), ["GameSetup.exe"]);
    assert_eq!(names(&items, Kind::Unfinished), ["movie.crdownload"]);
    assert_eq!(names(&items, Kind::Empty), ["nothing here"]);
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|i| !i.ticked));
    let binned = RefCell::new(Vec::new());
    let report = clean::apply(&items, &all(&items), &[], &|p| {
        binned.borrow_mut().push(p.to_path_buf());
        Ok(())
    });
    assert_eq!((report.done, report.freed, report.recycled), (3, 0, 20));
    let mut binned = binned.into_inner();
    binned.sort();
    assert_eq!(binned, [setup.clone(), part]);
    assert!(setup.exists(), "only the Recycle Bin may take it");
}

#[test]
fn things_that_changed_after_the_check_stay() {
    let t = Temp::new("changed");
    let setup = t.file("setup.exe", 90);
    fs::create_dir_all(t.0.join("empty")).unwrap();
    t.file("p/Cargo.toml", 1);
    t.file("p/target/CACHEDIR.TAG", 1);
    let items = t.leftovers();
    assert_eq!(items.len(), 3);
    fs::write(&setup, "new content").unwrap();
    t.file("empty/now has a file.txt", 0);
    fs::remove_file(t.0.join("p/Cargo.toml")).unwrap();
    let report = clean::apply(&items, &all(&items), &[], &no_recycling);
    assert_eq!((report.done, report.failed.len()), (0, 3), "{report:?}");
    assert!(setup.exists() && t.0.join("empty").exists() && t.0.join("p/target").exists());
}

fn places(t: &Temp) -> Places {
    Places {
        home: t.0.join("home"),
        local: t.0.join("local"),
        roaming: t.0.join("roaming"),
        temp: t.0.join("temp"),
        personal: vec![],
    }
}

#[test]
fn browser_cache_goes_but_passwords_stay() {
    let t = Temp::new("browser");
    let profile = "local/Google/Chrome/User Data/Default";
    for f in ["Preferences", "Login Data", "History", "Network/Cookies", "Cache/Cache_Data/f_1", "Code Cache/js/x"] {
        t.file(&format!("{profile}/{f}"), 1);
    }
    let items = clean::number(clean::find_junk(&places(&t), None));
    assert_eq!(names(&items, Kind::Browser), ["Google Chrome"]);
    assert!(items[0].ticked);
    let report = clean::apply(&items, &all(&items), &[], &no_recycling);
    assert_eq!(report.freed, 20);
    for f in ["Preferences", "Login Data", "History", "Network/Cookies"] {
        assert!(t.0.join(profile).join(f).exists(), "{f}");
    }
    assert!(!t.0.join(profile).join("Cache").exists());
}

#[test]
fn cache_in_use_is_left_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = Temp::new("in-use");
    let a = t.file("roaming/discord/Cache/a", 1);
    let b = t.file("roaming/discord/Cache/b", 1);
    let items = clean::number(clean::find_junk(&places(&t), None));
    // Shared like a running app would: others may read, write and delete.
    let open = OpenOptions::new().read(true).share_mode(7).open(&a).unwrap();
    let report = clean::apply(&items, &all(&items), &[], &no_recycling);
    drop(open);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(a.exists() && b.exists());
}

#[test]
fn only_old_temporary_files_go() {
    let t = Temp::new("temp");
    let old = t.file("temp/old.tmp", 30);
    let new = t.file("temp/new.tmp", 1);
    // An old file unpacked today: the folder is new.
    let unpacked = t.file("temp/unpacked/old.dll", 400);
    t.file("temp/stale/x", 30);
    t.age_dir("temp/stale", 30);
    let items = clean::number(clean::find_junk(&places(&t), None));
    assert_eq!(items.len(), 1);
    clean::apply(&items, &all(&items), &[], &no_recycling);
    assert!(!old.exists() && !t.0.join("temp/stale").exists());
    assert!(new.exists() && unpacked.exists());
}

#[test]
fn links_are_never_followed() {
    let t = Temp::new("links");
    let precious = t.file("documents/precious.txt", 1);
    t.file("p/Cargo.toml", 1);
    t.file("p/target/CACHEDIR.TAG", 1);
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(t.0.join("p").join("target").join("link"))
        .arg(t.0.join("documents"))
        .output()
        .unwrap();
    assert!(made.status.success());
    let items = t.leftovers();
    let projects: HashSet<usize> = items.iter().filter(|i| i.kind == Kind::Projects).map(|i| i.id).collect();
    let report = clean::apply(&items, &projects, &[], &no_recycling);
    assert_eq!(report.done, 1, "{report:?}");
    assert!(!t.0.join("p/target").exists());
    assert!(precious.exists());
}

#[test]
fn main_folders_are_protected() {
    let t = Temp::new("vital");
    t.file("p/Cargo.toml", 1);
    t.file("p/target/CACHEDIR.TAG", 1);
    t.file("p/target/Documents/a.txt", 1);
    let items = t.leftovers();
    let report = clean::apply(&items, &all(&items), &[t.0.join("p").join("target").join("Documents")], &no_recycling);
    assert_eq!(report.done, 0);
    assert!(t.0.join("p/target/Documents/a.txt").exists());
}

#[test]
fn windows_and_apps_are_refused() {
    let windows = std::env::var("SystemRoot").unwrap();
    assert!(clean::check_folder(Path::new(&windows)).is_err());
    assert!(clean::check_folder(Path::new(&std::env::var("LOCALAPPDATA").unwrap())).is_err());
}

fn copies(t: &Temp) -> Vec<Item> {
    let roots = [t.0.clone()];
    let index = Index::scan(&roots, &[], &AtomicBool::new(false), &AtomicUsize::new(0));
    clean::number(clean::find_copies(&index, &roots, &AtomicBool::new(false)))
}

#[test]
fn copies_keep_one_and_need_every_byte_equal() {
    let t = Temp::new("copies");
    let mut body = vec![7u8; 3 << 20];
    fs::write(t.0.join("film (1).mp4"), &body).unwrap();
    fs::write(t.0.join("film.mp4"), &body).unwrap();
    fs::create_dir_all(t.0.join("backup")).unwrap();
    fs::write(t.0.join("backup/film - Copy.mp4"), &body).unwrap();
    // Same size, same start and end, one byte different in the middle.
    body[1 << 20] = 8;
    fs::write(t.0.join("other.mp4"), &body).unwrap();
    let soon = std::time::SystemTime::now() + std::time::Duration::from_secs(100);
    let saved = |name: &str, when| fs::File::options().write(true).open(t.0.join(name)).unwrap().set_modified(when).unwrap();
    // Equally new: the plain name stays.
    for name in ["film (1).mp4", "film.mp4", "backup/film - Copy.mp4"] {
        saved(name, soon);
    }
    let items = copies(&t);
    assert_eq!(names(&items, Kind::Copies), ["film (1).mp4", "film - Copy.mp4"]);
    assert!(items.iter().all(|i| i.original.ends_with("film.mp4") && !i.ticked && i.recycles));
    // Otherwise the last one saved stays, whatever its name.
    saved("film (1).mp4", soon + std::time::Duration::from_secs(100));
    let items = copies(&t);
    assert_eq!(names(&items, Kind::Copies), ["film - Copy.mp4", "film.mp4"]);
    assert!(items.iter().all(|i| i.original.ends_with("film (1).mp4")));
}

#[test]
fn a_copy_stays_when_the_original_is_gone() {
    let t = Temp::new("copy-original");
    let body = vec![7u8; 2 << 20];
    for name in ["a.zip", "a (1).zip"] {
        fs::write(t.0.join(name), &body).unwrap();
    }
    let items = copies(&t);
    fs::remove_file(t.0.join("a.zip")).unwrap();
    let report = clean::apply(&items, &all(&items), &[], &no_recycling);
    assert_eq!((report.done, report.failed.len()), (0, 1));
}

#[test]
fn space_map_adds_up_to_what_is_used() {
    use tidynest_core::usage;
    let t = Temp::new("usage");
    t.sized("a.mp4", 1, 3000);
    t.sized("b.jpg", 1, 100);
    t.sized("sub/c.mp4", 1, 5000);
    t.sized("AppData/x.mp4", 1, 9000);
    let index = Index::scan(&[t.0.clone()], &[], &AtomicBool::new(false), &AtomicUsize::new(0));
    // The part of the path before the test folder counts as the "drive".
    let drive = format!("{}\\", t.0.parent().unwrap().display());
    let slices = usage::by_kind(&index, &drive, 10_000);
    assert_eq!(slices.iter().map(|s| s.bytes).sum::<u64>(), 10_000);
    assert_eq!((slices[0].kind.as_str(), slices[0].bytes), ("Videos", 8000));
    assert_eq!(slices[0].biggest[0].name, "c.mp4");
}
