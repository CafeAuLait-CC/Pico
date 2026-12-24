//! Map an image onto four destination edges. Translation is external to the
//! cached texture. Keep the inverse well-conditioned by working locally.
use super::*;
use crate::geometry::{self, Corner, Corners, Homography};
use rayon::prelude::*;
use std::borrow::Cow;

pub(super) fn bounds(q: Corners) -> Rect {
    let x = q.iter().map(|p| p.0).min().unwrap();
    let y = q.iter().map(|p| p.1).min().unwrap();
    Rect {
        x,
        y,
        w: q.iter().map(|p| p.0).max().unwrap() - x,
        h: q.iter().map(|p| p.1).max().unwrap() - y,
    }
}
pub(super) fn checked_bounds(q: Corners, dim: Corner) -> Result<Rect> {
    ensure!(
        Homography::checked(q, dim).is_some(),
        tr!("四角需要按顺序围成凸四边形，不能交叉")
    );
    Ok(bounds(q))
}
pub(super) fn local(q: Corners) -> Corners {
    let r = bounds(q);
    q.map(|(x, y)| (x - r.x, y - r.y))
}

impl Stamp {
    pub fn begin_projection(&mut self, dim: Corner) -> Result<()> {
        if self.quad.is_some() {
            return Ok(());
        }
        let layout = self.placement(dim, None).context(tr!("请先添加贴图"))?;
        let r = layout.bounds(self);
        let (sn, cs) = geometry::rotation((self.angle % 360) * 10);
        let (w, h) = layout.unrotated;
        let q = geometry::full((w, h)).map(|(x, y)| {
            let (dx, dy) = (x as f64 - w as f64 / 2., y as f64 - h as f64 / 2.);
            let x = r.w as f64 / 2. + cs * dx - sn * dy;
            let y = r.h as f64 / 2. + sn * dx + cs * dy;
            (
                r.x + (x.round() as u32).min(r.w),
                r.y + (y.round() as u32).min(r.h),
            )
        });
        let mut proposal = self.clone();
        proposal.quad = Some(q);
        proposal.layout(dim, (w, h))?;
        self.quad = Some(q);
        Ok(())
    }
    pub fn adjust_corner(&mut self, dim: Corner, index: usize, point: Corner) -> bool {
        let Some(mut q) = self.quad else { return false };
        if index >= 4 || q[index] == point {
            return false;
        }
        q[index] = point;
        if Homography::checked(q, dim).is_none() {
            return false;
        }
        self.quad = Some(q);
        true
    }
}

// Half-plane coverage of a unit pixel. Projecting two independent uniform
// coordinates onto the normal gives a trapezoidal density. Integrate its
// outer triangle and constant middle to avoid jagged edges on shallow lines.
#[derive(Clone, Copy)]
struct Edge {
    a: f64,
    b: f64,
    c: f64,
    minor: f64,
}
impl Edge {
    fn new((x, y): Corner, (u, v): Corner) -> Self {
        let (dx, dy) = (u as f64 - x as f64, v as f64 - y as f64);
        let k = (dx.abs() + dy.abs()).recip();
        let (a, b) = (-dy * k, dx * k);
        Self {
            a,
            b,
            c: -(a * x as f64 + b * y as f64),
            minor: a.abs().min(b.abs()),
        }
    }
    fn coverage(self, x: f64, y: f64) -> f64 {
        let d = self.a * x + self.b * y + self.c;
        if d >= 0.5 {
            return 1.;
        }
        if d <= -0.5 {
            return 0.;
        }
        let p = 0.5 - d.abs();
        let m = self.minor;
        let tail = if p < m {
            p * p / (2. * m * (1. - m))
        } else {
            (p - 0.5 * m) / (1. - m)
        };
        if d < 0. { tail } else { 1. - tail }
    }
}

// Use Lanczos as a prefilter for very large imported images. Keep SVG paths
// until the projected size is known. Do not allocate a full canvas texture.
fn texture<'a>(src: &'a RgbaImage, svg: Option<&[u8]>, q: Corners) -> Result<Cow<'a, RgbaImage>> {
    let distance = |i: usize, j: usize| {
        (q[i].0.abs_diff(q[j].0) as f64)
            .hypot(q[i].1.abs_diff(q[j].1) as f64)
            .ceil() as u32
    };
    let w = distance(0, 1).max(distance(2, 3));
    let h = distance(1, 2).max(distance(3, 0));
    let (a, b) = src.dimensions();
    if let Some(bytes) = svg {
        let s = (w as f64 / a as f64).max(h as f64 / b as f64);
        let dim = ((a as f64 * s).round() as u32, (b as f64 * s).round() as u32);
        if dim != (a, b)
            && check_size(dim).is_ok()
            && u64::from(dim.0) * u64::from(dim.1) <= 16_000_000
        {
            return Ok(Cow::Owned(files::raster(bytes, Some(dim))?));
        }
    }
    let dim = (a.min(w), b.min(h));
    if dim != (a, b) {
        Ok(Cow::Owned(resize(src, dim, false)?))
    } else {
        Ok(Cow::Borrowed(src))
    }
}
pub(super) fn render(
    src: &RgbaImage,
    svg: Option<&[u8]>,
    flip: bool,
    q: Corners,
) -> Result<RgbaImage> {
    let q = local(q);
    let r = bounds(q);
    let dim = (r.w, r.h);
    if geometry::full(dim) == q && (svg.is_none() || src.dimensions() == dim) {
        let mut layer = resize(src, dim, false)?;
        if flip {
            imageops::flip_horizontal_in_place(&mut layer)
        }
        return Ok(layer);
    }
    let uv = Homography::checked(q, dim)
        .context(tr!("无效的透视贴图范围"))?
        .inverse();
    let edges: [Edge; 4] = std::array::from_fn(|i| Edge::new(q[i], q[(i + 1) % 4]));
    let image = texture(src, svg, q)?;
    let (w, h) = (image.width() as f64, image.height() as f64);
    let mut out = RgbaImage::new(r.w, r.h);
    out.as_chunks_mut::<4>()
        .0
        .par_chunks_mut(r.w as usize)
        .enumerate()
        .for_each(|(j, row)| {
            let y = j as f64 + 0.5;
            'pixel: for (i, p) in row.iter_mut().enumerate() {
                let x = i as f64 + 0.5;
                let mut coverage = 1.;
                for edge in edges {
                    let amount = edge.coverage(x, y);
                    if amount <= 0. {
                        continue 'pixel;
                    }
                    coverage *= amount;
                }
                let (u, v) = uv(x, y);
                let u = if flip { 1. - u } else { u };
                *p = geometry::bilinear(&image, u.clamp(0., 1.) * w, v.clamp(0., 1.) * h, true);
                p[3] = (p[3] as f64 * coverage).round() as u8;
                if p[3] == 0 {
                    *p = [0; 4];
                }
            }
        });
    Ok(out)
}
