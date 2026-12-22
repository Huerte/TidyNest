use std::{env, fs, io, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=ui");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_pages().expect("could not prepare the pages for Windows");
    }
    tauri_build::build()
}

/// Copies `ui` to `dist`, which tauri.windows.conf.json points at, leaving out what only a phone uses.
fn windows_pages() -> io::Result<()> {
    fs::create_dir_all("dist")?;
    for old in fs::read_dir("dist")? {
        let old = old?;
        if old.file_type()?.is_dir() {
            fs::remove_dir_all(old.path())?;
        } else if old.file_name() != ".gitignore" {
            fs::remove_file(old.path())?;
        }
    }
    copy(Path::new("ui"), Path::new("dist"))
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_name() == "phone" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}
