//! Freehand closed selections, filled with even/odd winding. Rasterize
//! only the affected rectangle, including partially covered edge pixels.
use super::*;
use resvg::tiny_skia::{FillRule, Mask, PathBuilder, Transform};

pub fn valid(points: &[(u32, u32)]) -> bool {
    let Some((&(x, y), rest)) = points.split_first() else {
        return false;
    };
    let Some(&(u, v)) = rest.iter().find(|&&p| p != (x, y)) else {
        return false;
    };
    let dx = i64::from(u) - i64::from(x);
    let dy = i64::from(v) - i64::from(y);
    rest.iter()
        .any(|&(a, b)| dx * (i64::from(b) - i64::from(y)) != dy * (i64::from(a) - i64::from(x)))
}

pub(super) fn paint(
    stroke: &Stroke,
    mask: &mut GrayImage,
    (ox, oy): (u32, u32),
    weight: impl Fn(u32, u32) -> u8,
) {
    let (w, h) = mask.dimensions();
    if w == 0 || h == 0 || !valid(&stroke.points) {
        return;
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let mut path = PathBuilder::new();
    for (i, &(u, v)) in stroke.points.iter().enumerate() {
        let x = u.saturating_sub(ox).min(w - 1);
        let y = v.saturating_sub(oy).min(h - 1);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
        // A drag against the image edge should include that edge fully.
        let coord = |v: u32, n: u32| {
            if v == 0 {
                0.
            } else if v == n - 1 {
                n as f32
            } else {
                v as f32 + 0.5
            }
        };
        let (x, y) = (coord(x, w), coord(y, h));
        if i == 0 {
            path.move_to(x, y)
        } else {
            path.line_to(x, y)
        }
    }
    path.close();
    let Some(path) = path.finish() else { return };
    let Some(mut coverage) = Mask::new(right - left, bottom - top) else {
        return;
    };
    coverage.fill_path(
        &path,
        FillRule::EvenOdd,
        true,
        Transform::from_translate(-(left as f32), -(top as f32)),
    );
    for (j, line) in coverage
        .data()
        .chunks_exact((right - left) as usize)
        .enumerate()
    {
        let y = top + j as u32;
        let start = (y * w + left) as usize;
        let dst = &mut mask.as_mut()[start..start + line.len()];
        for (i, (&amount, target)) in line.iter().zip(dst).enumerate() {
            if amount == 0 {
                continue;
            }
            let factor = weight(ox + left + i as u32, oy + y);
            stroke.blend(target, amount, factor);
        }
    }
}
