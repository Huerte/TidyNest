//! Small file system helpers shared by tidying and cleaning.

use crate::sys::SEP;
use std::path::Path;

pub use crate::sys::rename_no_replace;

/// True if `path` is `base` or inside it. Upper and lower case do not matter here.
pub fn starts_with_ci(path: &Path, base: &Path) -> bool {
    let p = path.to_string_lossy().to_lowercase();
    let b = base.to_string_lossy().to_lowercase();
    let b = b.trim_end_matches(SEP);
    p == b || p.starts_with(&format!("{b}{SEP}"))
}

/// Windows, Program Files and app data. Temp lives inside app data and is fine to tidy.
#[cfg(windows)]
pub fn belongs_to_windows(path: &Path) -> bool {
    ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|base| starts_with_ci(path, Path::new(&base)))
        && !starts_with_ci(path, &std::env::temp_dir())
}

/// On a phone: the folder where apps keep their own data.
#[cfg(unix)]
pub fn belongs_to_windows(path: &Path) -> bool {
    crate::sys::home_dir().is_some_and(|home| starts_with_ci(path, &home.join("Android")))
}
