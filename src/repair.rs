//! Small dust and blemish removal on smooth backgrounds. Interpolate across
//! each selected run in four directions. Short spans with similar endpoint
//! colors are more trustworthy than lines crossing a hard edge.
use crate::edit::Rect;
use anyhow::{Result, ensure};
use image::{GrayImage, Rgba, RgbaImage};

pub fn rectangles(src: &RgbaImage, areas: &[Rect]) -> Result<RgbaImage> {
    if areas.is_empty() {
        return Ok(src.clone());
    }
    let (mut x, mut y) = src.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for &r in areas {
        r.check(src)?;
        x = x.min(r.x);
        y = y.min(r.y);
        right = right.max(r.x + r.w);
        bottom = bottom.max(r.y + r.h);
    }
    let r = Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    };
    let mut mask = GrayImage::new(r.w, r.h);
    for area in areas {
        for row in area.y..area.y + area.h {
            let n = ((row - r.y) * r.w + area.x - r.x) as usize;
            mask.as_mut()[n..][..area.w as usize].fill(255);
        }
    }
    let mut out = src.clone();
    apply(src, &mut out, r, &mask)?;
    Ok(out)
}

pub fn apply(src: &RgbaImage, out: &mut RgbaImage, r: Rect, mask: &GrayImage) -> Result<()> {
    // Accumulate weights in the temporary output alpha byte. Each pass
    // contributes at most 63. Restore the original alpha after blending.
    for (x, y, a) in mask.enumerate_pixels() {
        if a[0] != 0 {
            out[(x + r.x, y + r.y)] = Rgba([0; 4]);
        }
    }
    let (w, h) = (r.w as i32, r.h as i32);
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h;
    let sample = |x: i32, y: i32| {
        let (x, y) = ((x + r.x as i32) as u32, (y + r.y as i32) as u32);
        if x >= src.width() || y >= src.height() {
            return None;
        }
        let p = src[(x, y)];
        (p[3] > 0).then_some(p.0.map(i32::from))
    };
    let mut ray = |mut x: i32, mut y: i32, dx: i32, dy: i32| {
        while inside(x, y) {
            if mask[(x as u32, y as u32)][0] == 0 {
                x += dx;
                y += dy;
                continue;
            }
            let (sx, sy) = (x, y);
            let mut len = 0;
            while inside(x, y) && mask[(x as u32, y as u32)][0] > 0 {
                len += 1;
                x += dx;
                y += dy;
            }
            let (a, b, multiplier) = match (sample(sx - dx, sy - dy), sample(x, y)) {
                (Some(a), Some(b)) => (a, b, 63),
                (Some(p), None) | (None, Some(p)) => (p, p, 12),
                _ => continue,
            };
            let contrast = (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap();
            let weight = (multiplier * 24 * 48 / ((24 + len) * (48 + contrast))).max(1);
            for j in 0..len {
                let p = &mut out[((sx + j * dx) as u32 + r.x, (sy + j * dy) as u32 + r.y)];
                let total = p[3] as i32 + weight;
                for i in 0..3 {
                    let value = (a[i] * (len - j) + b[i] * (j + 1) + (len + 1) / 2) / (len + 1);
                    p[i] = ((p[i] as i32 * p[3] as i32 + value * weight + total / 2) / total) as u8;
                }
                p[3] = total as u8;
            }
        }
    };
    for y in 0..h {
        ray(0, y, 1, 0);
        ray(0, y, 1, 1);
        ray(w - 1, y, -1, 1);
    }
    for x in 0..w {
        ray(x, 0, 0, 1);
        if x > 0 {
            ray(x, 0, 1, 1)
        }
        if x + 1 < w {
            ray(x, 0, -1, 1)
        }
    }
    for (x, y, a) in mask.enumerate_pixels() {
        let strength = a[0] as u32;
        if strength == 0 {
            continue;
        }
        let pos = (x + r.x, y + r.y);
        let old = src[pos];
        let p = &mut out[pos];
        if old[3] == 0 {
            *p = old;
            continue;
        }
        ensure!(p[3] != 0, tr!("周围缺少可参考的颜色，请减小修补范围"));
        for i in 0..3 {
            p[i] = ((p[i] as u32 * strength + old[i] as u32 * (255 - strength) + 127) / 255) as u8;
        }
        p[3] = old[3];
    }
    Ok(())
}

/// Aligned clone stamp. One fixed offset for every stroke in the selection.
/// Only RGB changes. A transparent donor contributes no color, even at 100%.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub dx: i32,
    pub dy: i32,
    pub opacity: u8,
}

impl Sample {
    pub(crate) fn apply(
        self,
        src: &RgbaImage,
        out: &mut RgbaImage,
        r: Rect,
        mask: Option<&GrayImage>,
    ) {
        use rayon::prelude::*;
        let opacity = self.opacity.min(100) as u32;
        let (w, h) = src.dimensions();
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_exact_mut(w as usize)
            .skip(r.y as usize)
            .take(r.h as usize)
            .enumerate()
            .for_each(|(j, row)| {
                let y = r.y + j as u32;
                let Some(v) = y.checked_add_signed(self.dy).filter(|&v| v < h) else {
                    return;
                };
                for (i, p) in row[r.x as usize..]
                    .iter_mut()
                    .take(r.w as usize)
                    .enumerate()
                {
                    let x = r.x + i as u32;
                    let Some(u) = x.checked_add_signed(self.dx).filter(|&u| u < w) else {
                        continue;
                    };
                    let a = mask.map_or(255, |m| m[(i as u32, j as u32)][0]) as u32;
                    let donor = src[(u, v)];
                    let weight = a * opacity * donor[3] as u32;
                    let old = src[(x, y)];
                    if weight == 0 || old[3] == 0 {
                        continue;
                    }
                    const FULL: u32 = 255 * 255 * 100;
                    for c in 0..3 {
                        p[c] = ((donor[c] as u32 * weight
                            + old[c] as u32 * (FULL - weight)
                            + FULL / 2)
                            / FULL) as u8
                    }
                }
            });
    }
}
