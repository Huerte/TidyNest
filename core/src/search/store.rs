//! Saving the index to disk so the next start is instant.

use super::index::{Entry, Index};
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"TNIDX002";

impl Index {
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        let mut w = BufWriter::new(fs::File::create(&tmp)?);
        w.write_all(MAGIC)?;
        put(&mut w, self.dirs.len() as u64)?;
        for d in &self.dirs {
            put_str(&mut w, d)?;
        }
        put_str(&mut w, &self.names)?;
        put_str(&mut w, &self.lower)?;
        put(&mut w, self.entries.len() as u64)?;
        for e in &self.entries {
            w.write_all(&e.name.to_le_bytes())?;
            w.write_all(&e.name_len.to_le_bytes())?;
            w.write_all(&e.low.to_le_bytes())?;
            w.write_all(&e.low_len.to_le_bytes())?;
            w.write_all(&e.dir.to_le_bytes())?;
            w.write_all(&e.modified.to_le_bytes())?;
            w.write_all(&e.size.to_le_bytes())?;
            w.write_all(&[e.is_dir as u8 | (e.shared as u8) << 1])?;
        }
        w.flush()?;
        drop(w);
        fs::rename(tmp, path)
    }

    pub fn load(path: &Path) -> io::Result<Index> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "damaged index");
        let file = fs::File::open(path)?;
        let max = file.metadata()?.len();
        let mut r = BufReader::new(file);
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(bad());
        }
        let mut index = Index::default();
        for _ in 0..get(&mut r)? {
            let dir = get_str(&mut r, max)?;
            index.push_dir(dir);
        }
        index.names = get_str(&mut r, max)?;
        index.lower = get_str(&mut r, max)?;
        for _ in 0..get(&mut r)? {
            let mut b = [0u8; 29];
            r.read_exact(&mut b)?;
            let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
            let u16_at = |i: usize| u16::from_le_bytes(b[i..i + 2].try_into().unwrap());
            let e = Entry {
                name: u32_at(0),
                name_len: u16_at(4),
                low: u32_at(6),
                low_len: u16_at(10),
                dir: u32_at(12),
                modified: u32_at(16),
                size: u64::from_le_bytes(b[20..28].try_into().unwrap()),
                is_dir: b[28] & 1 != 0,
                shared: b[28] & 2 != 0,
            };
            let ok = index.names.get(e.name as usize..e.name as usize + e.name_len as usize).is_some()
                && (if e.shared { &index.names } else { &index.lower })
                    .get(e.low as usize..e.low as usize + e.low_len as usize)
                    .is_some()
                && (e.dir as usize) < index.dirs.len();
            if !ok {
                return Err(bad());
            }
            index.entries.push(e);
        }
        Ok(index)
    }
}

fn put(w: &mut impl Write, v: u64) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}
fn put_str(w: &mut impl Write, s: &str) -> io::Result<()> {
    put(w, s.len() as u64)?;
    w.write_all(s.as_bytes())
}
fn get(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}
fn get_str(r: &mut impl Read, max: u64) -> io::Result<String> {
    let len = get(r)?;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "damaged index"));
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
