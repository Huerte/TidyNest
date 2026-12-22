use std::fs::{self, FileTimes};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use tidynest_core::pack::{self, Progress};
use tidynest_core::search::Index;
use zip::write::SimpleFileOptions;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        // Not the system temp folder: that is inside AppData, which suggestions never look in.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pack-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read(folder: &Path, rel: &str) -> Vec<u8> {
    fs::read(folder.join(rel)).unwrap()
}

#[test]
fn zip_and_unzip_bring_everything_back() {
    let t = Temp::new("round");
    let text = "hello tidy nest\n".repeat(5000);
    let big = vec![7u8; 17 * 1024 * 1024];
    t.file("Work/notes.txt", text.as_bytes());
    t.file("Work/deep/er/ünïcode 📁.bin", &big);
    t.file("Work/.hidden", b"x");
    fs::create_dir_all(t.0.join("Work/empty")).unwrap();
    let progress = Progress::default();

    let packed = pack::pack(&[t.0.join("Work")], &t.0, "Work", &progress).unwrap();
    assert_eq!(packed.archive, t.0.join("Work.zip"));
    assert_eq!(packed.files, 3);
    assert!(packed.skipped.is_empty());
    assert!(packed.packed < packed.original / 10);
    assert_eq!(packed.removable().unwrap(), [t.0.join("Work")]);

    let out = pack::unpack(&packed.archive, &t.0, u64::MAX, &progress).unwrap();
    // "Work" is taken, so the copy goes next to it.
    assert_eq!(out.folder, t.0.join("Work (2)"));
    assert_eq!((out.files, out.skipped.len()), (3, 0));
    assert_eq!(read(&out.folder, "notes.txt"), text.as_bytes());
    assert_eq!(read(&out.folder, "deep/er/ünïcode 📁.bin"), big);
    assert!(out.folder.join("empty").is_dir());
}

#[test]
fn originals_stay_when_something_changed() {
    let t = Temp::new("changed");
    let file = t.file("Old/a.txt", b"one");
    let packed = pack::pack(&[t.0.join("Old")], &t.0, "Old", &Progress::default()).unwrap();
    assert!(packed.removable().is_ok());
    t.file("Old/new.txt", b"added later");
    assert!(packed.removable().is_err());
    fs::remove_file(t.0.join("Old/new.txt")).unwrap();
    fs::write(file, b"two!").unwrap();
    assert!(packed.removable().is_err());
}

#[test]
fn never_overwrites_and_never_zips_into_itself() {
    let t = Temp::new("safe");
    t.file("Stuff/a.txt", b"a");
    t.file("Stuff.zip", b"mine");
    let packed = pack::pack(&[t.0.join("Stuff")], &t.0, "Stuff", &Progress::default()).unwrap();
    assert_eq!(packed.archive, t.0.join("Stuff (2).zip"));
    assert_eq!(read(&t.0, "Stuff.zip"), b"mine");
    assert!(pack::pack(&[t.0.join("Stuff")], &t.0.join("Stuff"), "x", &Progress::default()).is_err());
}

#[test]
fn stopping_leaves_no_half_zip() {
    let t = Temp::new("stop");
    t.file("In/a.txt", b"a");
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::SeqCst);
    assert!(pack::pack(&[t.0.join("In")], &t.0, "In", &progress).is_err());
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 1);
}

#[test]
fn a_hostile_zip_stays_in_its_folder() {
    let t = Temp::new("evil");
    let inbox = t.0.join("inbox");
    fs::create_dir_all(&inbox).unwrap();
    let path = inbox.join("evil.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for name in ["../outside.txt", "..\\outside2.txt", "C:\\outside3.txt", "good.txt", "a.txt:hidden", "CON", "trail. "] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(b"data").unwrap();
    }
    zip.finish().unwrap();
    fs::write(format!("{}:Zone.Identifier", path.display()), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();

    let out = pack::unpack(&path, &inbox, u64::MAX, &Progress::default()).unwrap();
    assert!(!t.0.join("outside.txt").exists() && !t.0.join("outside2.txt").exists());
    assert!(!inbox.join("outside.txt").exists());
    assert_eq!(read(&out.folder, "good.txt"), b"data");
    assert_eq!(out.files + out.skipped.len(), 7);
    assert!(out.skipped.len() >= 5, "{:?}", out.skipped);
    // Still marked as coming from the internet.
    assert!(fs::read_to_string(format!("{}:Zone.Identifier", out.folder.join("good.txt").display())).unwrap().contains("ZoneId=3"));
}

#[test]
fn refuses_when_there_is_no_room() {
    let t = Temp::new("room");
    t.file("In/a.txt", &[1u8; 1000]);
    let packed = pack::pack(&[t.0.join("In")], &t.0, "In", &Progress::default()).unwrap();
    assert!(pack::unpack(&packed.archive, &t.0, 10, &Progress::default()).is_err());
    assert!(!t.0.join("In (2)").exists());
}

#[test]
fn unpacks_7z_with_the_tool_in_windows() {
    let t = Temp::new("seven");
    t.file("src/hello.txt", b"hello");
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
    let archive = t.0.join("thing.7z");
    let made = Command::new(tar).args(["--format", "7zip", "-cf"]).arg(&archive).arg("-C").arg(t.0.join("src")).arg("hello.txt").status().unwrap();
    assert!(made.success());
    let out = pack::unpack(&archive, &t.0, u64::MAX, &Progress::default()).unwrap();
    assert_eq!(read(&out.folder, "hello.txt"), b"hello");

    let broken = t.file("broken.rar", b"not a rar");
    assert!(pack::unpack(&broken, &t.0, u64::MAX, &Progress::default()).is_err());
    assert!(!t.0.join("broken").exists());
}

/// Whether Windows can compress files where the tests run. Some drives cannot, such as those of
/// build servers. Asked of Windows itself, not of TidyNest, so a fault in TidyNest still fails the test.
fn drive_can_compress(t: &Temp) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let file = t.file("probe.log", "the same line again and again\n".repeat(100_000).as_bytes());
    let compact = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/compact.exe");
    Command::new(compact).args(["/c", "/a", "/i", "/q", "/exe:lzx"]).arg(&file).output().unwrap();
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let mut high = 0u32;
    // SAFETY: NUL-terminated path and a valid out pointer.
    let low = unsafe { windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    let size = fs::metadata(&file).unwrap().len();
    high == 0 && low != u32::MAX && u64::from(low) < size / 2
}

#[test]
fn shrinking_keeps_files_the_same_and_can_be_undone() {
    let t = Temp::new("shrink");
    let text = "the same line again and again\n".repeat(100_000);
    t.file("App/data.log", text.as_bytes());
    let progress = Progress::default();
    let can = drive_can_compress(&t);
    let shrunk = pack::shrink(&t.0.join("App"), false, &progress).unwrap();
    if !can {
        // Written straight to the console, so it shows even when the test passes.
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "NOTE: this drive cannot compress, so shrinking was not tested.");
        assert_eq!(shrunk.after, shrunk.before, "{shrunk:?}");
        assert_eq!(read(&t.0, "App/data.log"), text.as_bytes());
        return;
    }
    assert!(shrunk.after < shrunk.before / 2, "{shrunk:?}");
    assert_eq!(read(&t.0, "App/data.log"), text.as_bytes());
    let back = pack::shrink(&t.0.join("App"), true, &progress).unwrap();
    assert!(back.after > back.before, "{back:?}");
}

#[test]
fn suggests_only_old_things() {
    let t = Temp::new("suggest");
    let age = |path: &Path, days: u64| {
        let f = fs::File::options().write(true).open(path).unwrap();
        let time = SystemTime::now() - Duration::from_secs(days * 86_400);
        f.set_times(FileTimes::new().set_modified(time)).unwrap();
    };
    let sized = |rel: &str, days: u64| {
        let p = t.file(rel, b"");
        fs::File::options().write(true).open(&p).unwrap().set_len(20 * 1024 * 1024).unwrap();
        age(&p, days);
    };
    sized("Documents/Old trip/plan.txt", 400);
    sized("Documents/Busy/plan.txt", 3);
    sized("Code/shop/src/data.json", 300);
    age(&t.file("Code/shop/package.json", b"{}"), 300);
    for n in 0..12 {
        age(&t.file(&format!("Documents/letter {n}.docx"), b"x"), 500);
    }
    let index = Index::scan(&[t.0.clone()], &[], &AtomicBool::new(false), &AtomicUsize::new(0));
    let found = pack::find_old(&index, &[t.0.join("Documents")], &[t.0.clone()]);
    let mut names: Vec<(&str, &str)> = found.iter().map(|s| (s.kind, s.name.as_str())).collect();
    names.sort();
    assert_eq!(names, [("documents", "Old documents in Documents"), ("folder", "Old trip"), ("project", "shop")]);
}
