//! Estimate small rotations of documents from horizontal text edges.
//! Project darkening and lightening transitions separately so thin strokes
//! still vote for one baseline. Restrict work to a bounded analysis image.
use super::luma;
use image::RgbaImage;
use rayon::prelude::*;

struct Edge {
    x: f32,
    y: f32,
    sign: usize,
    weight: f32,
}

fn edges(src: &RgbaImage) -> Vec<Edge> {
    let (w, h) = src.dimensions();
    let mut points = Vec::new();
    let margin = (w / 36).max(2);
    let border = (h / 36).max(2);
    for y in border..h - border {
        let line = |y: u32| &src.as_chunks::<4>().0[(w * y) as usize..(w * (y + 1)) as usize];
        let (up, center, down) = (line(y - 1), line(y), line(y + 1));
        for i in margin as usize..(w - margin) as usize {
            let (a, b) = (&up[i], &down[i]);
            if a[3].min(b[3]).min(center[i][3]) < 200 {
                continue;
            }
            let vertical = luma(a) as i32 - luma(b) as i32;
            let d = vertical.unsigned_abs() as u8;
            if d < 40 || d < luma(&center[i - 1]).abs_diff(luma(&center[i + 1])) {
                continue;
            }
            if points.len() >= (w * h / 4) as usize {
                return Vec::new();
            }
            points.push(Edge {
                x: i as f32 - w as f32 / 2.,
                y: y as f32,
                sign: usize::from(vertical > 0),
                weight: d.min(160) as f32 / 160.,
            });
        }
    }
    points
}

fn project(points: &[Edge], w: u32, h: u32, angle: i32) -> (f64, usize) {
    let slope = (angle as f32 / 10.).to_radians().tan();
    let padding = w / 8 + 2;
    let mut rows = vec![[0f32; 2]; (h + 2 * padding) as usize];
    for p in points {
        let y = p.y + padding as f32 + slope * p.x;
        let i = y as usize;
        let f = y - i as f32;
        rows[i][p.sign] += p.weight * (1. - f);
        rows[i + 1][p.sign] += p.weight * f;
    }
    let mut score = 0.;
    let mut last = None;
    let mut peaks = 0;
    let minimum = (w as f32 * 0.018).max(6.);
    for (i, [dark, light]) in rows.into_iter().enumerate() {
        // Limit the influence of a single dark frame around the page.
        let cap = w as f32 * 0.24;
        let a = dark.min(cap);
        let b = light.min(cap);
        score += f64::from(a * dark + b * light);
        if a.max(b) > minimum && last.is_none_or(|j| i >= j + 6) {
            last = Some(i);
            peaks += 1;
        }
    }
    (score, peaks)
}

/// Signed clockwise correction in tenths of a degree, or None if no
/// sufficiently distinct set of parallel edges was found.
pub fn skew(src: &RgbaImage) -> Option<i32> {
    let long = src.width().max(src.height());
    let proxy;
    let src = if long > 1600 {
        let scale = |n: u32| (n * 1600 + long / 2) / long;
        proxy = crate::edit::resize(src, (scale(src.width()), scale(src.height())), false).ok()?;
        &proxy
    } else {
        src
    };
    let (w, h) = src.dimensions();
    if w < 96 || h < 64 {
        return None;
    }
    let points = edges(src);
    if points.len() < 100 {
        return None;
    }
    let score = |n| project(&points, w, h, n);
    let mut coarse: Vec<_> = (-26..=26)
        .into_par_iter()
        .map(|i| (i * 5, score(i * 5).0))
        .collect();
    coarse.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (angle, best) = coarse[0];
    let background = coarse[coarse.len() / 2].1;
    if best <= background * 1.25 {
        return None;
    }
    let (angle, (peak, n)) = ((angle - 5).max(-130)..=(angle + 5).min(130))
        .into_par_iter()
        .map(|a| (a, score(a)))
        .max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
    let other = coarse.iter().find(|(a, _)| a.abs_diff(angle) >= 20)?.1;
    (n >= 3 && angle.abs() <= 120 && peak > other * 1.06).then_some(angle)
}
