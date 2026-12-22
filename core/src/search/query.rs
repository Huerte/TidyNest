//! Understanding what was typed, matching it, and putting the best results first.

use super::index::{Entry, Index};
use crate::organize::category_of_ext;
use crate::sys::SEP;
use memchr::memmem::Finder;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(serde::Serialize, Debug, Clone)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: u32,
    pub is_dir: bool,
    #[serde(skip)]
    pub(super) score: i64,
}

#[derive(Default, Clone)]
pub struct Query {
    pub text: String,
    /// Only items under this folder.
    pub under: Option<String>,
    /// Only this kind of file, named like the tidy folders: "Pictures", "Documents"...
    pub kind: Option<String>,
    /// Only items changed at or after this Unix time.
    pub since: u32,
}

struct Parsed {
    terms: Vec<String>,
    ext: Option<String>,
}

/// "*.exe" and ".exe" mean "files ending in .exe"; other words may appear anywhere in the name.
fn parse(text: &str) -> Parsed {
    let mut p = Parsed { terms: Vec::new(), ext: None };
    for word in text.to_lowercase().split_whitespace() {
        let w = word.trim_start_matches('*');
        match w.strip_prefix('.') {
            Some(ext) if !ext.is_empty() && !ext.contains('.') => p.ext = Some(format!(".{ext}")),
            _ if !w.is_empty() => p.terms.push(w.trim_end_matches('*').to_string()),
            _ => {}
        }
    }
    p
}

/// A name within one typo of a term still contains one of its halves intact, or the
/// term with the two middle letters swapped. Cheap to check before the exact test.
fn typo_hints(term: &str) -> Vec<Finder<'static>> {
    let mut chars: Vec<char> = term.chars().collect();
    if chars.len() < 4 {
        return Vec::new();
    }
    let mid = chars.len() / 2;
    let mut hints: Vec<String> = vec![chars[..mid].iter().collect(), chars[mid..].iter().collect()];
    chars.swap(mid - 1, mid);
    hints.push(chars.iter().collect());
    hints.iter().map(|h| Finder::new(h.as_bytes()).into_owned()).collect()
}

/// True if some stretch of `name` is within one typo of `term`.
fn close_match(name: &str, term: &str) -> bool {
    let t: Vec<char> = term.chars().collect();
    if t.len() < 4 {
        return false;
    }
    let n: Vec<char> = name.chars().collect();
    (0..n.len()).any(|start| {
        [t.len() - 1, t.len(), t.len() + 1]
            .iter()
            .any(|&len| start + len <= n.len() && one_edit(&n[start..start + len], &t))
    })
}

fn one_edit(a: &[char], b: &[char]) -> bool {
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[i..], &b[i..]);
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Equal => {
            ra.is_empty()
                || ra[1..] == rb[1..]
                || (ra.len() > 1 && ra[0] == rb[1] && ra[1] == rb[0] && ra[2..] == rb[2..])
        }
        std::cmp::Ordering::Greater => ra.get(1..) == Some(rb),
        std::cmp::Ordering::Less => rb.get(1..) == Some(ra),
    }
}

pub fn now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as u32
}

impl Index {
    pub fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let parsed = parse(&query.text);
        // A kind alone is a fair question: "show me my pictures", newest first.
        if parsed.terms.is_empty() && parsed.ext.is_none() && query.kind.is_none() {
            return Vec::new();
        }
        // Which folders pass the "where" filter. Without a filter there is nothing to compute.
        let inside: Option<Vec<bool>> = query.under.as_ref().map(|u| {
            let u = u.to_lowercase();
            let prefix = format!("{u}{SEP}");
            self.dirs_low.iter().map(|d| *d == u || d.starts_with(&prefix)).collect()
        });
        let mut hits = self.pass(&parsed, query.since, query.kind.as_deref(), inside.as_deref(), false, limit);
        if hits.is_empty() {
            hits = self.pass(&parsed, query.since, query.kind.as_deref(), inside.as_deref(), true, limit);
        }
        hits
    }

    fn pass(&self, q: &Parsed, since: u32, kind: Option<&str>, inside: Option<&[bool]>, fuzzy: bool, limit: usize) -> Vec<Hit> {
        let finders: Vec<Finder> = q.terms.iter().map(|t| Finder::new(t.as_bytes())).collect();
        let typos: Vec<Vec<Finder>> = q.terms.iter().map(|t| typo_hints(t)).collect();
        let today = now();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = self.entries.len().div_ceil(threads).max(20_000);
        let mut best: Vec<(i64, usize)> = std::thread::scope(|s| {
            let handles: Vec<_> = self
                .entries
                .chunks(chunk)
                .enumerate()
                .map(|(c, part)| {
                    let (finders, typos) = (&finders, &typos);
                    s.spawn(move || {
                        let mut found = Vec::new();
                        for (i, e) in part.iter().enumerate() {
                            if inside.is_some_and(|i| !i[e.dir as usize]) || e.modified < since {
                                continue;
                            }
                            let low = self.low(e);
                            if let Some(kind) = kind {
                                let ext = low.rsplit_once('.').map_or("", |(_, ext)| ext);
                                if e.is_dir || category_of_ext(ext) != Some(kind) {
                                    continue;
                                }
                            }
                            if let Some(ext) = &q.ext {
                                if e.is_dir || !low.ends_with(ext.as_str()) {
                                    continue;
                                }
                            }
                            let matched = finders.iter().zip(&q.terms).zip(typos).all(|((f, t), hints)| {
                                f.find(low.as_bytes()).is_some()
                                    || (fuzzy
                                        && hints.iter().any(|h| h.find(low.as_bytes()).is_some())
                                        && close_match(low, t))
                            });
                            if matched {
                                found.push((score(low, q, e, today) + self.dir_scores[e.dir as usize], c * chunk + i));
                            }
                        }
                        trim(&mut found, limit);
                        found
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        trim(&mut best, limit);
        best.into_iter()
            .map(|(score, i)| {
                let e = &self.entries[i];
                let dir = self.dirs[e.dir as usize].trim_end_matches(SEP);
                Hit {
                    name: self.name(e).to_string(),
                    path: format!("{dir}{SEP}{}", self.name(e)),
                    size: e.size,
                    modified: e.modified,
                    is_dir: e.is_dir,
                    score,
                }
            })
            .collect()
    }
}

fn trim(found: &mut Vec<(i64, usize)>, limit: usize) {
    if found.len() > limit {
        found.select_nth_unstable_by(limit, |a, b| b.0.cmp(&a.0));
        found.truncate(limit);
    }
    found.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
}

fn score(low: &str, q: &Parsed, e: &Entry, today: u32) -> i64 {
    let mut s = 0i64;
    for t in &q.terms {
        let stem = crate::organize::stem(low);
        if low == t || stem == t {
            s += 1000;
        } else if low.starts_with(t.as_str()) {
            s += 500;
        } else if low.find(t.as_str()).is_some_and(|i| low[..i].ends_with(|c: char| !c.is_alphanumeric())) {
            s += 250;
        }
    }
    let age_days = today.saturating_sub(e.modified) / 86_400;
    s += match age_days {
        0..=1 => 200,
        2..=7 => 120,
        8..=31 => 60,
        _ => 0,
    };
    s - low.len().min(100) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Raw;
    use std::fs;

    fn index() -> Index {
        let raw = |n: &str| Raw { name: n.into(), size: 1, modified: 1000, is_dir: false };
        let mut i = Index::default();
        i.add_dir(r"C:\Users\a\Downloads", &[raw("Setup.EXE"), raw("Report Final.docx"), raw("exercise.txt")]);
        i.add_dir(r"C:\Windows", &[raw("report.exe")]);
        i
    }

    fn names(i: &Index, text: &str) -> Vec<String> {
        i.search(&Query { text: text.into(), ..Default::default() }, 10).into_iter().map(|h| h.name).collect()
    }

    #[test]
    fn extension_forms_and_case() {
        let i = index();
        for q in [".exe", "*.exe", ".EXE"] {
            assert_eq!(names(&i, q), ["Setup.EXE", "report.exe"], "{q}");
        }
        assert!(names(&i, "exe").contains(&"Setup.EXE".to_string()));
    }

    #[test]
    fn words_in_any_order_and_typos() {
        let i = index();
        assert_eq!(names(&i, "final report"), ["Report Final.docx"]);
        assert_eq!(names(&i, "reprot final"), ["Report Final.docx"]);
        assert!(names(&i, "zzzzzz").is_empty());
    }

    #[test]
    fn kind_filter_works_alone_and_with_words() {
        let i = index();
        let find = |text: &str, kind: &str| {
            let q = Query { text: text.into(), kind: Some(kind.into()), ..Default::default() };
            i.search(&q, 10).into_iter().map(|h| h.name).collect::<Vec<_>>()
        };
        assert_eq!(find("", "Installers"), ["Setup.EXE", "report.exe"]);
        assert_eq!(find("report", "Documents"), ["Report Final.docx"]);
    }

    #[test]
    fn folder_filter_and_save_load() {
        let i = index();
        let path = std::env::temp_dir().join(format!("tidynest-idx-{}", std::process::id()));
        i.save(&path).unwrap();
        let back = Index::load(&path).unwrap();
        let q = Query { text: "report".into(), under: Some(r"c:\windows".into()), since: 0, kind: None };
        assert_eq!(back.search(&q, 10).len(), 1);
        fs::remove_file(path).unwrap();
    }
}
