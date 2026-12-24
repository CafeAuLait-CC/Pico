//! Integer registration for screenshots. Match distinctive neighborhoods,
//! vote for a translation, then verify it against the overlapping pixels.
//! No interpolation, rotation, or scaling is introduced into the diff.
use super::*;
use std::collections::HashMap;
type Point = (i32, i32);
type Features = HashMap<u64, Option<Point>>;

fn features(src: &RgbaImage) -> Features {
    let (w, h) = (src.width() as usize, src.height() as usize);
    if w < 12 || h < 12 {
        return Features::new();
    }
    let block = ((w * h / 50000) as f64).sqrt().ceil().max(8.) as usize;
    let stride = w;
    let grey: Vec<u8> = src
        .as_chunks::<4>()
        .0
        .par_iter()
        .map(|p| {
            // Flatten against neutral grey, ignoring hidden RGB.
            let a = u32::from(p[3]);
            ((crate::mask::luma(p) * a + 128 * (255 - a) + 127) / 255) as u8
        })
        .collect();
    let blocks: Vec<_> = (0..(h - 10).div_ceil(block))
        .into_par_iter()
        .map(|by| {
            let top = 5 + by * block;
            let mut row = Vec::new();
            for left in (5..w - 5).step_by(block) {
                let mut best = 0;
                let mut score = 11;
                for y in top..(top + block).min(h - 5) {
                    for x in left..(left + block).min(w - 5) {
                        let i = y * stride + x;
                        let d = grey[i - 1]
                            .abs_diff(grey[i + 1])
                            .min(grey[i - stride].abs_diff(grey[i + stride]));
                        if d > score {
                            score = d;
                            best = i
                        }
                    }
                }
                if best == 0 {
                    continue;
                }
                // Sixteen four-bit brightness samples reaching beyond the
                // center help distinguish different glyphs and corners.
                let mut signature = 0u64;
                for dy in [0, 3, 7, 10] {
                    for dx in [0, 3, 7, 10] {
                        let i = best - 5 * stride - 5 + dy * stride + dx;
                        signature = (signature << 4) | u64::from(grey[i] >> 4);
                    }
                }
                row.push((signature, ((best % w) as i32, (best / w) as i32)));
            }
            row
        })
        .collect();
    let mut unique = Features::new();
    for (key, p) in blocks.into_iter().flatten() {
        unique
            .entry(key)
            .and_modify(|hit| *hit = None)
            .or_insert(Some(p));
    }
    unique
}

fn unreliable() -> &'static str {
    tr!("无法可靠对齐，请在原始像素模式下手动调整位置")
}
pub fn estimate(base: &RgbaImage, reference: &RgbaImage) -> Result<Point> {
    check_size(base.dimensions())?;
    check_size(reference.dimensions())?;
    let a = features(base);
    let b = features(reference);
    let mut votes = HashMap::<Point, Stats>::new();
    for (key, pos) in &a {
        if let (Some((x, y)), Some(Some((u, v)))) = (pos, b.get(key)) {
            votes.entry((x - u, y - v)).or_default().add(
                Rect {
                    x: *x as u32,
                    y: *y as u32,
                    w: 1,
                    h: 1,
                },
                1,
            );
        }
    }
    let mut ranked: Vec<_> = votes.into_iter().collect();
    ranked.sort_unstable_by_key(|(_, s)| std::cmp::Reverse(s.count));
    let Some(&((dx, dy), best)) = ranked.first() else {
        anyhow::bail!(unreliable())
    };
    let runner = ranked.get(1).map_or(0, |p| p.1.count);
    ensure!(best.count >= 5 && best.count > runner * 2, unreliable());
    let (x0, y0) = (dx.max(0), dy.max(0));
    let x1 = (dx + reference.width() as i32).min(base.width() as i32);
    let y1 = (dy + reference.height() as i32).min(base.height() as i32);
    let area = (x1 - x0) * (y1 - y0);
    ensure!(
        area > 0 && area as usize * 3 >= base.len().min(reference.len()) / 4,
        unreliable()
    );
    let span = best.bounds.unwrap();
    ensure!(
        span.w * 6 >= (x1 - x0) as u32 || span.h * 6 >= (y1 - y0) as u32,
        unreliable()
    );
    let step = ((area as f32 / 32000.).sqrt().ceil() as usize).max(1);
    let (mut total, mut hits) = (0, 0);
    for y in (y0..y1).step_by(step) {
        for x in (x0..x1).step_by(step) {
            let d = deviation(
                &base[(x as u32, y as u32)].0,
                &reference[((x - dx) as u32, (y - dy) as u32)].0,
            );
            total += 1;
            hits += i32::from(d <= 20);
        }
    }
    ensure!(hits * 5 >= total * 3, unreliable());
    Ok((dx, dy))
}
