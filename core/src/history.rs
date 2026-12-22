//! A diary of what TidyNest did, for the dashboard. One line per run; no file names are kept.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Tidy,
    Undo,
    Clean,
    /// The phone's bin was emptied: what was sent there earlier is really free now.
    Empty,
    Zip,
    Shrink,
    Unshrink,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// Unix time.
    pub when: u32,
    pub action: Action,
    /// Items moved, put back or removed.
    pub items: usize,
    /// Bytes deleted for good.
    #[serde(default)]
    pub freed: u64,
    /// Bytes sent to the Recycle Bin.
    #[serde(default)]
    pub recycled: u64,
    /// Bytes saved by zipping (once the originals are gone) or shrinking.
    #[serde(default)]
    pub saved: u64,
    /// Bytes for each kind of thing cleaned.
    #[serde(default)]
    pub kinds: BTreeMap<String, u64>,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub freed: u64,
    pub recycled: u64,
    pub cleaned_items: usize,
    pub tidied_items: usize,
    /// Bytes saved by zip and shrink.
    pub saved: u64,
    pub kinds: BTreeMap<String, u64>,
    /// Newest first.
    pub recent: Vec<Entry>,
}

pub fn add(file: &Path, entry: &Entry) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_vec(entry)?;
    line.push(b'\n');
    fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(&line)
}

/// Adds everything up. A damaged line is skipped instead of losing the rest.
pub fn summary(file: &Path, recent: usize) -> Summary {
    let text = fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut entries: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let mut s = Summary::default();
    for e in &entries {
        match e.action {
            Action::Tidy => s.tidied_items += e.items,
            Action::Undo => s.tidied_items = s.tidied_items.saturating_sub(e.items),
            Action::Zip | Action::Shrink => s.saved += e.saved,
            Action::Unshrink => s.saved = s.saved.saturating_sub(e.saved),
            Action::Empty => s.freed += e.freed,
            Action::Clean => {
                s.cleaned_items += e.items;
                s.freed += e.freed;
                s.recycled += e.recycled;
                for (kind, bytes) in &e.kinds {
                    *s.kinds.entry(kind.clone()).or_default() += bytes;
                }
            }
        }
    }
    entries.reverse();
    entries.truncate(recent);
    s.recent = entries;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_and_survives_a_damaged_line() {
        let file = std::env::temp_dir().join(format!("tidynest-history-{}", std::process::id()));
        let _ = fs::remove_file(&file);
        let entry = |action, items, freed| Entry {
            when: 1,
            action,
            items,
            freed,
            recycled: 5,
            saved: 0,
            kinds: BTreeMap::from([("temp".into(), freed)]),
        };
        add(&file, &entry(Action::Clean, 2, 100)).unwrap();
        fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{broken\n").unwrap();
        add(&file, &entry(Action::Clean, 1, 50)).unwrap();
        add(&file, &entry(Action::Tidy, 9, 0)).unwrap();
        add(&file, &entry(Action::Undo, 4, 0)).unwrap();
        add(&file, &entry(Action::Empty, 1, 10)).unwrap();
        let s = summary(&file, 2);
        assert_eq!((s.freed, s.recycled, s.cleaned_items, s.tidied_items), (160, 10, 3, 5));
        assert_eq!(s.kinds["temp"], 150);
        assert_eq!(s.recent.len(), 2);
        assert_eq!(s.recent[0].action, Action::Empty);
        fs::remove_file(file).unwrap();
    }
}
