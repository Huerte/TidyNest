//! What fills the drive, by kind of file, and the biggest files of each kind.

use crate::organize::category_of_ext;
use crate::search::Index;
use crate::sys::SEP;
use serde::Serialize;
use std::collections::HashMap;

const BIGGEST: usize = 8;

#[derive(Debug, Clone, Serialize)]
pub struct Big {
    pub name: String,
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Slice {
    pub kind: String,
    pub bytes: u64,
    pub files: usize,
    /// Empty for "System": those files are not the user's to remove.
    pub biggest: Vec<Big>,
}

/// Splits the `used` bytes of `drive` ("C:\") into kinds. Whatever is not the user's own files
/// becomes "System", so the parts always add up to what Windows reports as used.
pub fn by_kind(index: &Index, drive: &str, used: u64) -> Vec<Slice> {
    let drive = drive.to_lowercase();
    let own: Vec<bool> = index
        .dirs_low()
        .iter()
        .map(|d| d.strip_prefix(&drive).is_some_and(|rest| !crate::clean::off_limits(rest)))
        .collect();
    let mut kinds: HashMap<&str, (u64, usize, Vec<(u64, usize, &str)>)> = HashMap::new();
    for (dir, name, size, _, is_dir) in index.items() {
        if is_dir || !own[dir] {
            continue;
        }
        // pagefile.sys and friends sit at the top of the drive.
        if index.dirs_low()[dir] == drive {
            continue;
        }
        let kind = match name.rsplit_once('.').and_then(|(_, ext)| category_of_ext(&ext.to_ascii_lowercase())) {
            Some(k @ ("Pictures" | "Videos" | "Music" | "Documents" | "Archives")) => k,
            Some("Installers") => "Apps",
            _ => "Other",
        };
        let entry = kinds.entry(kind).or_default();
        entry.0 += size;
        entry.1 += 1;
        let big = &mut entry.2;
        if big.len() < BIGGEST || size > big[BIGGEST - 1].0 {
            let at = big.partition_point(|b| b.0 >= size);
            big.insert(at, (size, dir, name));
            big.truncate(BIGGEST);
        }
    }
    let mut slices: Vec<Slice> = kinds
        .into_iter()
        .map(|(kind, (bytes, files, big))| Slice {
            kind: kind.into(),
            bytes,
            files,
            biggest: big
                .into_iter()
                .map(|(size, dir, name)| Big {
                    name: name.into(),
                    path: format!("{}{SEP}{name}", index.dirs()[dir].trim_end_matches(SEP)),
                    size,
                })
                .collect(),
        })
        .collect();
    slices.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    let known: u64 = slices.iter().map(|s| s.bytes).sum();
    slices.push(Slice { kind: "System".into(), bytes: used.saturating_sub(known), files: 0, biggest: Vec::new() });
    slices
}
