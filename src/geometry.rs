//! Inverse image warps. Quad coordinates are pixel *edges*, so the identity
//! spans [0,width] × [0,height] and sample locations are half a pixel inside.
use crate::edit::check_size;
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

pub type Corner = (u32, u32);
pub type Corners = [Corner; 4];
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum BoundsMode {
    #[default]
    Fill,
    Keep,
    Expand,
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Aspect {
    #[default]
    Auto,
    Paper,
    Square,
    Photo,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Warp {
    Straighten(i32, BoundsMode),
    /// Inset is in thousandths of each side, applied after projection.
    Deskew(Corners, Aspect, u8),
}

pub fn full((w, h): Corner) -> Corners {
    [(0, 0), (w, 0), (w, h), (0, h)]
}

pub fn correction(start: Corner, end: Corner) -> i32 {
    let dx = end.0 as f64 - start.0 as f64;
    let dy = end.1 as f64 - start.1 as f64;
    let angle = dy.atan2(dx).to_degrees();
    ((45. - (angle + 45.).rem_euclid(90.)) * 10.).round() as i32
}

fn valid_quad(q: Corners, (w, h): Corner) -> bool {
    (0..4).all(|i| {
        let (x, y) = q[i];
        let (u, v) = q[(i + 1) % 4];
        let (m, n) = q[(i + 2) % 4];
        let diff = |a: u32, b: u32| a as i64 - b as i64;
        x <= w && y <= h && diff(u, x) * diff(n, v) - diff(v, y) * diff(m, u) > 0
    })
}

fn page_size(q: Corners, aspect: Aspect) -> Corner {
    let distance =
        |(x, y): Corner, (u, v): Corner| (x.abs_diff(u) as f64).hypot(y.abs_diff(v) as f64);
    let mut w = distance(q[0], q[1]).max(distance(q[2], q[3]));
    let mut h = distance(q[0], q[3]).max(distance(q[1], q[2]));
    let ratio = match aspect {
        Aspect::Auto => 0.,
        Aspect::Paper => 2f64.sqrt(),
        Aspect::Square => 1.,
        Aspect::Photo => 4. / 3.,
    };
    if ratio > 0. {
        if w >= h { h = w / ratio } else { w = h / ratio }
    }
    ((w.round() as u32).max(1), (h.round() as u32).max(1))
}

// Homography from the normalized unit square to the four source edges.
pub struct Homography([f64; 8]);
impl Homography {
    pub fn checked(q: Corners, dim: Corner) -> Option<Self> {
        (check_size(dim).is_ok() && valid_quad(q, dim)).then(|| Self::new(q))
    }
    fn new(q: Corners) -> Self {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.map(|(x, y)| (x as f64, y as f64));
        let (a, b, c) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
        let (d, e, f) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
        let det = a * e - b * d;
        let g = (c * e - b * f) / det;
        let h = (a * f - c * d) / det;
        Self([
            x1 - x0 + g * x1,
            x3 - x0 + h * x3,
            x0,
            y1 - y0 + g * y1,
            y3 - y0 + h * y3,
            y0,
            g,
            h,
        ])
    }
    /// Map a point inside the quad back to a texture coordinate.
    /// Keep all nine coefficients: the horizon may pass through (0, 0).
    pub(crate) fn inverse(&self) -> impl Fn(f64, f64) -> (f64, f64) + use<> {
        let [a, b, c, d, e, f, g, h] = self.0;
        let [l, m, n, o, p, q, r, s, t] = [
            e - f * h,
            c * h - b,
            b * f - c * e,
            f * g - d,
            a - c * g,
            c * d - a * f,
            d * h - e * g,
            b * g - a * h,
            a * e - b * d,
        ];
        move |x, y| {
            let w = 1. / (r * x + s * y + t);
            ((l * x + m * y + n) * w, (o * x + p * y + q) * w)
        }
    }
    pub fn at(&self, u: f64, v: f64) -> (f64, f64) {
        let [a, b, c, d, e, f, g, h] = self.0;
        let t = 1. / (g * u + h * v + 1.);
        ((a * u + b * v + c) * t, (d * u + e * v + f) * t)
    }
}

pub(crate) fn bilinear(src: &RgbaImage, x: f64, y: f64, extend: bool) -> [u8; 4] {
    let (w, h) = (src.width() as i32, src.height() as i32);
    let (x, y) = (x - 0.5, y - 0.5);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    if !extend && (i < -1 || j < -1 || i >= w || j >= h) {
        return [0; 4];
    }
    let (a, b) = ((x - i as f64) as f32, (y - j as f64) as f32);
    // Interior samples from opaque photos need no premultiplication,
    // unpremultiplication or border clamping.
    if i >= 0 && j >= 0 && i < w - 1 && j < h - 1 {
        let row = w as usize;
        let offset = j as usize * row + i as usize;
        let p = &src.as_chunks::<4>().0[offset..];
        let (lt, rt, lb, rb) = (p[0], p[1], p[row], p[row + 1]);
        if lt[3] & rt[3] & lb[3] & rb[3] == 255 {
            let mix = |x: u8, y: u8| f32::from(x) * (1. - a) + f32::from(y) * a;
            let at =
                |k: usize| (mix(lt[k], rt[k]) * (1. - b) + mix(lb[k], rb[k]) * b).round() as u8;
            return [at(0), at(1), at(2), 255];
        }
    }
    let mut sum = [0f32; 4];
    for (u, v, k) in [
        (i, j, (1. - a) * (1. - b)),
        (i + 1, j, a * (1. - b)),
        (i, j + 1, (1. - a) * b),
        (i + 1, j + 1, a * b),
    ] {
        if !extend && (u < 0 || v < 0 || u >= w || v >= h) {
            continue;
        }
        let p = src[(u.clamp(0, w - 1) as u32, v.clamp(0, h - 1) as u32)];
        let weight = p[3] as f32 * k;
        for c in 0..3 {
            sum[c] += p[c] as f32 * weight
        }
        sum[3] += weight;
    }
    if sum[3] < 0.5 {
        return [0; 4];
    }
    let inv = 1. / sum[3];
    [
        (sum[0] * inv).round() as u8,
        (sum[1] * inv).round() as u8,
        (sum[2] * inv).round() as u8,
        sum[3].round() as u8,
    ]
}

/// Read a strip of adjacent columns from each input scanline so both
/// rotations can use contiguous source pixels and independent output rows.
pub(crate) fn quarter_turn<const CLOCKWISE: bool>(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    if w.min(h) < 32 || w * h < 131072 {
        return if CLOCKWISE {
            image::imageops::rotate90(src)
        } else {
            image::imageops::rotate270(src)
        };
    }
    let mut result = RgbaImage::new(h, w);
    let (w, h) = (w as usize, h as usize);
    let input = src.as_chunks::<4>().0;
    const STRIP: usize = 32;
    result
        .as_chunks_mut::<4>()
        .0
        .par_chunks_mut(h * STRIP)
        .enumerate()
        .for_each(|(i, band)| {
            let n = band.len() / h;
            let start = if CLOCKWISE {
                i * STRIP
            } else {
                w - i * STRIP - n
            };
            for (y, row) in input.chunks_exact(w).enumerate() {
                let col = if CLOCKWISE { h - 1 - y } else { y };
                for (dx, &value) in row[start..start + n].iter().enumerate() {
                    let dy = if CLOCKWISE { dx } else { n - 1 - dx };
                    band[dy * h + col] = value;
                }
            }
        });
    result
}

pub(crate) fn rotation(n: i32) -> (f64, f64) {
    match n.rem_euclid(3600) {
        0 => (0., 1.),
        900 => (1., 0.),
        1800 => (0., -1.),
        2700 => (-1., 0.),
        _ => (n as f64 / 10.).to_radians().sin_cos(),
    }
}
impl Warp {
    pub fn size(self, src: Corner) -> Result<Corner> {
        check_size(src)?;
        let dim = match self {
            Self::Straighten(n, BoundsMode::Expand) => {
                let (w, h) = (src.0 as f64, src.1 as f64);
                let (s, c) = rotation(n);
                (
                    (w * c.abs() + h * s.abs() - 1e-9).ceil() as u32,
                    (w * s.abs() + h * c.abs() - 1e-9).ceil() as u32,
                )
            }
            Self::Straighten(..) => src,
            Self::Deskew(q, ratio, _) => {
                ensure!(valid_quad(q, src), tr!("四角需围成凸四边形，边线不能交叉"));
                page_size(q, ratio)
            }
        };
        check_size(dim)?;
        Ok(dim)
    }
    pub fn apply(self, src: &RgbaImage) -> Result<RgbaImage> {
        let size = src.dimensions();
        let (w, h) = self.size(size)?;
        let (iw, ih) = (size.0 as f64, size.1 as f64);
        let (ow, oh) = (w as f64, h as f64);
        let inset = match self {
            Self::Deskew(_, _, n) => f64::from(n) / 1000.,
            _ => 0.,
        };
        let (map, extend) = match self {
            Self::Straighten(n, mode) => {
                if n.rem_euclid(3600) == 0 {
                    return Ok(src.clone());
                }
                if mode == BoundsMode::Expand {
                    match n.rem_euclid(3600) {
                        900 => return Ok(quarter_turn::<true>(src)),
                        1800 => return Ok(image::imageops::rotate180(src)),
                        2700 => return Ok(quarter_turn::<false>(src)),
                        _ => {}
                    }
                }
                let (s, c) = rotation(n);
                let scale = if mode == BoundsMode::Fill {
                    c.abs() + s.abs() * (ih / iw).max(iw / ih)
                } else {
                    1.
                };
                let (a, b, d, e) = (
                    ow * c / scale,
                    oh * s / scale,
                    -ow * s / scale,
                    oh * c / scale,
                );
                (
                    Homography([a, b, (iw - a - b) / 2., d, e, (ih - d - e) / 2., 0., 0.]),
                    mode == BoundsMode::Fill,
                )
            }
            Self::Deskew(q, _, _) => {
                if inset == 0. && q == full(size) && size == (w, h) {
                    return Ok(src.clone());
                }
                (Homography::new(q), true)
            }
        };
        let mut result = RgbaImage::new(w, h);
        result
            .as_chunks_mut::<4>()
            .0
            .par_chunks_exact_mut(w as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, pixel) in row.iter_mut().enumerate() {
                    let (u, v) = map.at(
                        inset + (x as f64 + 0.5) * (1. - 2. * inset) / ow,
                        inset + (y as f64 + 0.5) * (1. - 2. * inset) / oh,
                    );
                    *pixel = bilinear(src, u, v, extend);
                }
            });
        Ok(result)
    }
}
