//! Find byte-identical queue entries without decoding images. Size and CRC are
//! only filters. An exact comparison is required before suggesting any removal.
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Default, Debug)]
pub struct Scan {
    pub groups: Vec<Vec<usize>>,
    pub skipped: Vec<usize>,
}

const BLOCK: usize = 65536;

fn read_blocks(
    file: &mut File,
    mut length: u64,
    cancel: &AtomicBool,
    mut f: impl FnMut(&[u8]) -> io::Result<bool>,
) -> io::Result<bool> {
    let mut buf = [0; BLOCK];
    while length > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = length.min(BLOCK as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        if !f(&buf[..n])? {
            return Ok(false);
        }
        length -= n as u64;
    }
    Ok(file.read(&mut [0])? == 0)
}

fn fingerprint(mut file: File, len: u64, cancel: &AtomicBool) -> io::Result<u32> {
    let mut crc = crc32fast::Hasher::new();
    if !read_blocks(&mut file, len, cancel, |block| {
        crc.update(block);
        Ok(true)
    })? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(crc.finalize())
}

fn identical(mut a: File, mut b: File, len: u64, cancel: &AtomicBool) -> io::Result<bool> {
    let mut buf = [0; BLOCK];
    let same = read_blocks(&mut a, len, cancel, |block| {
        b.read_exact(&mut buf[..block.len()])?;
        Ok(&buf[..block.len()] == block)
    })?;
    Ok(same && b.read(&mut [0])? == 0)
}

/// Indices follow input order. Cancellation discards the entire result.
pub fn scan(
    paths: &[PathBuf],
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Option<Scan> {
    let mut out = Scan::default();
    let mut lengths = HashMap::new();
    let mut candidates = vec![];
    for (i, path) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() && m.len() > 0 => {
                *lengths.entry(m.len()).or_insert(0usize) += 1;
                candidates.push((i, m.len()))
            }
            _ => out.skipped.push(i),
        }
    }
    let mut buckets: HashMap<_, Vec<Vec<usize>>> = HashMap::new();
    for (i, len) in candidates {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(i + 1);
        if lengths[&len] < 2 {
            continue;
        }
        let mut insert = || -> io::Result<()> {
            let crc = fingerprint(File::open(&paths[i])?, len, cancel)?;
            let groups = buckets.entry((len, crc)).or_default();
            for group in groups.iter_mut() {
                if identical(
                    File::open(&paths[i])?,
                    File::open(&paths[group[0]])?,
                    len,
                    cancel,
                )? {
                    group.push(i);
                    return Ok(());
                }
            }
            groups.push(vec![i]);
            Ok(())
        };
        if insert().is_err() {
            out.skipped.push(i)
        }
    }
    out.groups = buckets
        .into_values()
        .flatten()
        .filter(|g| g.len() > 1)
        .collect();
    out.groups.sort_unstable_by_key(|g| g[0]);
    out.skipped.sort_unstable();
    (!cancel.load(Ordering::Relaxed)).then_some(out)
}
