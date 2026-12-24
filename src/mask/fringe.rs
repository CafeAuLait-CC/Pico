//! Estimate the original foreground under an anti-aliased matte. Only
//! consider rays leaving a fully selected pixel and crossing a monotonic,
//! nearly collinear color transition. Transparent RGB is never evidence.
use super::*;

pub(super) fn one() -> u8 {
    1
}
const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];

struct Edge<'a> {
    src: &'a RgbaImage,
    mask: &'a GrayImage,
    radius: usize,
}
fn delta(a: Color, b: Color) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] as f32 - b[i] as f32)
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
impl Edge<'_> {
    fn ray(&self, x: i32, y: i32, (dx, dy): (i32, i32)) -> Option<(Color, u8, f32)> {
        let at = |i: i32| {
            let x = (x + dx * i) as u32;
            let y = (y + dy * i) as u32;
            let &image::Luma([m]) = self.mask.get_pixel_checked(x, y)?;
            let [r, g, b, a] = self.src[(x, y)].0;
            (a != 0).then_some(([r, g, b], m))
        };
        let mut d = 1;
        let bg = loop {
            let (c, m) = at(-(d as i32))?;
            if m == 255 {
                break c;
            }
            if m != 0 || d == self.radius {
                return None;
            }
            d += 1;
        };
        let mut colors = [[0; 3]; 6];
        let mut n = 0;
        // Gather up to four mixed pixels and the first solid interior one.
        // Stop at flat areas or a reversal, including thin lines and corners.
        let mut last = 0.;
        for (j, slot) in colors.iter_mut().enumerate().take(self.radius + 2).skip(1) {
            let Some((color, 0)) = at(j as i32 - d as i32) else {
                break;
            };
            let v = delta(color, bg);
            let distance = dot(v, v);
            if distance <= last {
                break;
            }
            *slot = color;
            last = distance;
            n = j;
        }
        if n <= d {
            return None;
        }
        for end in (d + 1..=n).rev() {
            let fg = colors[end];
            let axis = delta(fg, bg);
            let length = dot(axis, axis);
            if length < 24. * 24. {
                break;
            }
            let mut error = 0f32;
            let mut fraction = 0.;
            for (j, &color) in colors.iter().enumerate().take(end).skip(1) {
                let v = delta(color, bg);
                let coverage = dot(v, axis) / length;
                if !(0.001..1.).contains(&coverage) {
                    error = 64.;
                    break;
                }
                if j == d {
                    fraction = coverage
                }
                let residual = [0, 1, 2].map(|i| v[i] - coverage * axis[i]);
                error = error.max(dot(residual, residual));
            }
            if error < 64. {
                // A tangent may fit just as well as an edge normal, but ends on
                // another mixed pixel. Prefer the longest local color segment
                // when both residuals are within RGB rounding error.
                let score = (error.sqrt() - 1.75).max(0.) + 0.02 * (442. - length.sqrt());
                return Some((fg, ((1. - fraction) * 255.).round() as u8, score));
            }
        }
        None
    }
    fn row(&self, y: usize, row: &mut [u8], mut out: Option<&mut [u8]>) {
        let w = row.len();
        let r = self.radius;
        let top = y.saturating_sub(r);
        let bottom = (y + r + 1).min(self.mask.height() as usize);
        let pixels = self.mask.as_raw();
        // Reject uniform blocks before looking along the eight rays.
        for (block, part) in row.chunks_mut(64).enumerate() {
            let start = block * 64;
            let left = start.saturating_sub(r);
            let right = (start + part.len() + r).min(w);
            if !part.contains(&0)
                || !(top..bottom).any(|j| pixels[j * w + left..j * w + right].contains(&255))
            {
                continue;
            }
            for (i, value) in part.iter_mut().enumerate() {
                if *value != 0 {
                    continue;
                }
                let x = start + i;
                let mut best = 64.;
                for dir in DIRECTIONS {
                    if let Some((c, a, error)) = self.ray(x as i32, y as i32, dir)
                        && error < best
                    {
                        *value = a;
                        if let Some(data) = out.as_deref_mut() {
                            data[x * 4..x * 4 + 3].copy_from_slice(&c);
                        }
                        best = error;
                    }
                }
            }
        }
    }
}
pub(super) fn correct(
    src: &RgbaImage,
    mask: &GrayImage,
    coverage: &mut GrayImage,
    out: Option<&mut RgbaImage>,
    radius: u8,
) {
    let w = src.width() as usize;
    if w == 0 {
        return;
    }
    let edge = Edge {
        src,
        mask,
        radius: usize::from(radius.clamp(1, 4)),
    };
    let rows = coverage.par_chunks_exact_mut(w);
    if let Some(out) = out {
        rows.zip(out.par_chunks_exact_mut(w * 4))
            .enumerate()
            .for_each(|(y, (row, data))| edge.row(y, row, Some(data)));
    } else {
        rows.enumerate().for_each(|(y, row)| edge.row(y, row, None));
    }
}

// The finished selection is owned by a particular source, seed and exact
// stroke list. Limit additional retained memory to 16 MiB of coverage plus
// 4 MiB of recovered foreground samples. Dense corrections stay uncached.
pub(crate) struct Finished {
    pub(super) params: Key,
    pub(super) mask: GrayImage,
    pub(super) fix: Vec<(u32, Color)>,
}
impl Finished {
    pub(super) fn restore(&self, src: &RgbaImage) -> RgbaImage {
        let mut out = src.clone();
        let pixels = out.as_chunks_mut::<4>().0;
        for &(i, c) in &self.fix {
            pixels[i as usize][..3].copy_from_slice(&c)
        }
        out
    }
}
pub(super) fn differences(src: &RgbaImage, out: &RgbaImage) -> Option<Vec<(u32, Color)>> {
    let mut changes = Vec::new();
    for (part, (a, b)) in src
        .as_raw()
        .chunks(1024)
        .zip(out.as_raw().chunks(1024))
        .enumerate()
    {
        if a == b {
            continue;
        }
        for (i, (x, y)) in a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .enumerate()
        {
            if x != y {
                if changes.len() == 1 << 19 {
                    return None;
                }
                changes.push(((part * 256 + i) as u32, [y[0], y[1], y[2]]));
            }
        }
    }
    Some(changes)
}
