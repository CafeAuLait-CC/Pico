//! Conservative visual duplicate candidates for manual review. Work with
//! oriented, colour-managed stills. Do not group animations by the cover.
use super::duplicates::Scan;
use crate::frames::{self, Input};
use image::RgbaImage;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub size: (u32, u32),
    pub bytes: u64,
}
pub struct Candidates {
    pub scan: Scan,
    pub files: Vec<Option<Info>>,
}
const SIDE: u32 = 32;
const N: u32 = SIDE * SIDE;
struct Sample {
    ratio: f64,
    pixels: Box<[[u8; 4]]>,
    mean: [i32; 4],
    flat: bool,
}

impl Sample {
    fn new(image: &RgbaImage) -> Self {
        let ratio = image.width() as f64 / image.height() as f64;
        let small = crate::sample::resize(image, (SIDE, SIDE), false);
        let mut sums = [0u32; 4];
        let mut low = [255; 4];
        let mut high = [0; 4];
        let pixels = small
            .pixels()
            .map(|p| {
                let mut premul = p.0;
                let a = u32::from(p[3]);
                for c in &mut premul[..3] {
                    *c = ((u32::from(*c) * a + 127) / 255) as u8
                }
                for i in 0..4 {
                    sums[i] += u32::from(premul[i]);
                    low[i] = low[i].min(premul[i]);
                    high[i] = high[i].max(premul[i]);
                }
                premul
            })
            .collect();
        let flat = (0..4).all(|i| high[i] - low[i] < 9);
        Self {
            ratio,
            pixels,
            mean: sums.map(|n| ((n + N / 2) / N) as i32),
            flat,
        }
    }
    // The peak bounds local changes (e.g. a changed headline on a white
    // page) while absolute and squared errors reject global changes.
    fn difference(&self, other: &Self) -> Option<u32> {
        if (self.ratio / other.ratio).max(other.ratio / self.ratio) > 1.012 {
            return None;
        }
        let flat = self.flat || other.flat;
        if (0..4).any(|i| self.mean[i].abs_diff(other.mean[i]) > if flat { 1 } else { 6 }) {
            return None;
        }
        let mut err = 0;
        let mut squared = 0;
        for (p, q) in self.pixels.iter().zip(&other.pixels) {
            // Account for both black and white backing colours.
            let alpha = i32::from(p[3]) - i32::from(q[3]);
            let mut delta = alpha.unsigned_abs();
            for j in 0..3 {
                let channel = i32::from(p[j]) - i32::from(q[j]);
                delta = delta
                    .max(channel.unsigned_abs())
                    .max((channel - alpha).unsigned_abs());
            }
            if delta > if flat { 3 } else { 48 } {
                return None;
            }
            err += delta;
            squared += delta * delta;
            if err > 6 * N || squared > 81 * N {
                return None;
            }
        }
        Some(squared)
    }
}

fn read(path: &Path) -> Option<(Sample, Info)> {
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    let Input::Still(src) = frames::open(path).ok()? else {
        return None;
    };
    let info = Info {
        size: src.pixels.dimensions(),
        bytes: metadata.len(),
    };
    Some((Sample::new(&src.pixels), info))
}

/// Index group representatives by coarse average colour. Match every
/// member against its representative to avoid transitive similarity drift.
pub fn scan(
    paths: &[PathBuf],
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Option<Candidates> {
    let mut scan = Scan::default();
    let mut files = vec![None; paths.len()];
    let mut buckets: HashMap<[i32; 3], Vec<(usize, Sample)>> = HashMap::new();
    for (i, path) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(i + 1);
        let Some((sample, info)) = std::panic::catch_unwind(|| read(path)).ok().flatten() else {
            scan.skipped.push(i);
            continue;
        };
        files[i] = Some(info);
        let [r, g, b, _] = sample.mean.map(|c| c / 8);
        let mut best = None;
        'outer: for a in r - 1..=r + 1 {
            for c in g - 1..=g + 1 {
                for d in b - 1..=b + 1 {
                    let Some(entries) = buckets.get(&[a, c, d]) else {
                        continue;
                    };
                    for (group, other) in entries {
                        if cancel.load(Ordering::Relaxed) {
                            return None;
                        }
                        if let Some(error) = sample.difference(other) {
                            let candidate = (error, *group);
                            if best.is_none_or(|x| candidate < x) {
                                best = Some(candidate)
                            }
                            if error == 0 {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
        if let Some((_, g)) = best {
            scan.groups[g].push(i)
        } else {
            buckets
                .entry([r, g, b])
                .or_default()
                .push((scan.groups.len(), sample));
            scan.groups.push(vec![i])
        }
    }
    scan.groups.retain(|g| g.len() > 1);
    (!cancel.load(Ordering::Relaxed)).then_some(Candidates { scan, files })
}
