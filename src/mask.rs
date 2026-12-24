mod background;
mod contour;
mod distance;
mod fill;
mod fringe;
pub(crate) use fringe::Finished;
pub(crate) mod patches;
mod protect;
mod ramp;
use crate::refine::{Refinement, Seed};
pub use background::Defocus;
pub(crate) use distance::Distances;
use image::{GrayImage, RgbaImage, imageops};
pub use protect::Protection;
pub use ramp::Ramp;
use rayon::prelude::*;
use std::{borrow::Cow, collections::VecDeque, sync::LazyLock};

pub type Color = [u8; 3];

/// Replace a grayscale preview in place with a translucent selection overlay.
pub fn tint(src: &RgbaImage, pixels: &mut RgbaImage, [r, g, b]: Color) -> anyhow::Result<()> {
    anyhow::ensure!(
        src.dimensions() == pixels.dimensions(),
        tr!("蒙版尺寸与底图不一致")
    );
    pixels
        .as_chunks_mut::<4>()
        .0
        .par_iter_mut()
        .zip(src.as_chunks::<4>().0.par_iter())
        .for_each(|(mask, src)| {
            let alpha = ((u16::from(mask[0]) * 3 + 2) / 5) as u8;
            *mask = *src;
            crate::composite::over(mask, [r, g, b, alpha]);
        });
    Ok(())
}

/// How to compare manually sampled colours. The original Lab metric
/// remains the default for exact RGB, white and estimated backgrounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Metric {
    #[default]
    Color,
    Hue,
    Luma,
}
impl Metric {
    pub fn is_color(&self) -> bool {
        *self == Self::Color
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Match {
    White(u8),
    Sample(Color, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Scope {
    All,
    Border,
    Point(u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub color: Color,
    pub point: (u16, u16),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<Protection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<Ramp>,
    pub extra: [Option<Pin>; 5],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defocus: Option<Defocus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<crate::frame::Gradient>,
    #[serde(default)]
    pub skip_hidden: bool,
    pub preserve_tones: bool,
    pub amount: u8,
    pub mode: Match,
    #[serde(default, skip_serializing_if = "Metric::is_color")]
    pub metric: Metric,
    pub scope: Scope,
    pub invert: bool,
    pub radius: u8,
    /// Four-connected area thresholds in source pixels, after hand edits.
    #[serde(default)]
    pub specks: u16,
    #[serde(default)]
    pub holes: u16,
    /// Additional Lab distance over which coverage smoothly falls to zero.
    pub falloff: u8,
    pub feather: f32,
    #[serde(default)]
    pub align: u8,
    pub grow: i8,
    pub decontaminate: bool,
    #[serde(default = "fringe::one")]
    pub fringe: u8,
    pub target: Option<Color>,
}

impl Default for Key {
    fn default() -> Self {
        Self {
            protection: None,
            extra: [None; 5],
            ramp: None,
            defocus: None,
            gradient: None,
            skip_hidden: false,
            preserve_tones: false,
            amount: 100,
            mode: Match::White(250),
            metric: Metric::Color,
            scope: Scope::All,
            invert: false,
            radius: 0,
            specks: 0,
            holes: 0,
            falloff: 0,
            feather: 0.,
            align: 0,
            grow: 0,
            decontaminate: false,
            fringe: 1,
            target: Some([63; 3]),
        }
    }
}

// D65 sRGB -> Lab, with OpenCV's 8-bit channel scaling for the tolerance.
pub(crate) fn lab([r, g, b]: Color) -> [f32; 3] {
    static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let [r, g, b] = [r, g, b].map(|x| LINEAR[x as usize]);
    fn f(t: f32) -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16. / 116.
        }
    }
    let x = f((0.412456 * r + 0.357576 * g + 0.180438 * b) / 0.95047);
    let y = f(0.212673 * r + 0.715152 * g + 0.072175 * b);
    let z = f((0.019334 * r + 0.119192 * g + 0.950304 * b) / 1.08883);
    [(116. * y - 16.) * 2.55, 500. * (x - y), 200. * (y - z)].map(f32::round)
}

fn exclude_hidden(src: &RgbaImage, mask: &mut GrayImage) {
    mask.par_iter_mut()
        .zip(src.as_chunks::<4>().0.par_iter())
        .for_each(|(v, p)| {
            if p[3] == 0 {
                *v = 0
            }
        });
}

pub(crate) fn connected(mask: &mut GrayImage, scope: Scope, extra: &[Option<Pin>]) {
    if scope == Scope::All {
        return;
    }
    let pixels = mask.dimensions();
    let raw = mask.as_mut();
    visit(
        pixels,
        scope,
        extra,
        |i| {
            if raw[i] != 255 {
                return false;
            }
            raw[i] = 128;
            true
        },
        |_, _, _| {},
    );
    for x in mask.iter_mut() {
        *x = if *x == 128 { 255 } else { 0 };
    }
}

/// Four-neighbor flood fill. A successful claim must mark the pixel
/// visited before returning. Queue complete horizontal runs only.
pub(crate) fn visit(
    dimensions: (u32, u32),
    scope: Scope,
    extra: &[Option<Pin>],
    claim: impl FnMut(usize) -> bool,
    found: impl FnMut(usize, usize, usize),
) {
    visit_reusing(dimensions, scope, extra, &mut VecDeque::new(), claim, found)
}

pub(crate) fn visit_reusing(
    (width, height): (u32, u32),
    scope: Scope,
    extra: &[Option<Pin>],
    queue: &mut VecDeque<(usize, usize, usize)>,
    mut claim: impl FnMut(usize) -> bool,
    mut found: impl FnMut(usize, usize, usize),
) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 {
        return;
    }
    debug_assert!(queue.is_empty());
    let mut runs = |y: usize, first: usize, end: usize, q: &mut VecDeque<_>| {
        let start = y * w;
        let mut x = first;
        while x < end {
            if !claim(start + x) {
                x += 1;
                continue;
            }
            let mut left = x;
            while left > 0 && claim(start + left - 1) {
                left -= 1
            }
            x += 1;
            while x < w && claim(start + x) {
                x += 1
            }
            found(y, left, x);
            q.push_back((y, left, x));
        }
    };
    match scope {
        Scope::Point(x, y) if (x as usize) < w && (y as usize) < h => {
            runs(y as usize, x as usize, x as usize + 1, queue);
            for pin in extra.iter().flatten() {
                let (u, v) = (usize::from(pin.point.0), usize::from(pin.point.1));
                if u < w && v < h {
                    runs(v, u, u + 1, queue)
                }
            }
        }
        Scope::Border => {
            runs(0, 0, w, queue);
            runs(h - 1, 0, w, queue);
            for y in 1..h - 1 {
                runs(y, 0, 1, queue);
                runs(y, w - 1, w, queue);
            }
        }
        _ => (),
    }
    while let Some((y, start, end)) = queue.pop_front() {
        if y > 0 {
            runs(y - 1, start, end, queue);
        }
        if y + 1 < h {
            runs(y + 1, start, end, queue);
        }
    }
}

fn morphology(mask: &GrayImage, radius: i32, dilate: bool) -> GrayImage {
    if dilate {
        ellipse::<true>(mask, radius as usize)
    } else {
        ellipse::<false>(mask, radius as usize)
    }
}

// Work from widest to narrowest ellipse spans. Each step horizontally
// expands the running extrema by one pixel before adding shorter spans.
// A row introduced at step R-d therefore contributes exactly [x-d,x+d].
// Both loops operate on contiguous slices for auto-vectorization.
fn ellipse<const DILATE: bool>(mask: &GrayImage, r: usize) -> GrayImage {
    let (w, h) = (mask.width() as usize, mask.height() as usize);
    if w == 0 || h == 0 {
        return mask.clone();
    }
    let mut out = GrayImage::new(w as u32, h as u32);
    let mut widths = vec![Vec::new(); r + 1];
    for dy in 1..=r {
        let dx = ((r * r - dy * dy) as f32).sqrt().round() as usize;
        widths[r - dx].push(dy);
    }
    let combine = |a: u8, b: u8| if DILATE { a.max(b) } else { a.min(b) };
    let src = mask.as_raw();
    out.par_chunks_exact_mut(w).enumerate().for_each_init(
        || vec![0; w + 2],
        |scratch, (y, row)| {
            row.copy_from_slice(&src[y * w..][..w]);
            for (step, offsets) in widths.iter().enumerate() {
                if step > 0 {
                    scratch[0] = row[0];
                    scratch[1..=w].copy_from_slice(row);
                    scratch[w + 1] = row[w - 1];
                    for (a, neighbors) in row.iter_mut().zip(scratch.windows(3)) {
                        *a = combine(*a, combine(neighbors[0], neighbors[2]));
                    }
                }
                for &dy in offsets {
                    for j in [y.wrapping_sub(dy), y + dy] {
                        if j < h {
                            for (a, &b) in row.iter_mut().zip(&src[j * w..][..w]) {
                                *a = combine(*a, b);
                            }
                        }
                    }
                }
            }
        },
    );
    out
}

pub(crate) fn luma(p: &[u8]) -> u32 {
    (54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2]) + 128) >> 8
}

// Map the reference luminance exactly to the requested color. Interpolate
// toward black below it and toward white above it to retain surface detail.
pub(crate) fn shade(target: Color, reference: u32, value: u32) -> Color {
    target.map(|c| {
        let c = u32::from(c);
        if value < reference {
            ((c * value + reference / 2) / reference) as u8
        } else if value > reference {
            let range = 255 - reference;
            (c + ((255 - c) * (value - reference) + range / 2) / range) as u8
        } else {
            c as u8
        }
    })
}

impl Key {
    /// Whether individual source samples can be edited independently, for
    /// interactive previews of a subsampled or zoomed portion of the image.
    pub fn pointwise(&self, mask: bool) -> bool {
        self.scope == Scope::All
            && self.ramp.is_none()
            && self.radius == 0
            && self.grow == 0
            && self.specks == 0
            && self.holes == 0
            && !self.decontaminate
            && self.align == 0
            && self.feather == 0.
            && (mask || self.gradient.is_none() && self.defocus.is_none())
    }
    pub fn adjusted_edges(&self) -> bool {
        self.decontaminate
            || self.skip_hidden
            || self.grow != 0
            || self.radius > 0
            || self.align > 0
            || self.feather > 0.
            || self.specks > 0
            || self.holes > 0
    }
    pub fn mask(&self, src: &RgbaImage) -> GrayImage {
        self.finish_mask(src, None, Cow::Owned(self.initial(src, &Seed::Color, None)))
            .into_owned()
    }
    fn keyed(&self, src: &RgbaImage, cache: Option<&mut Option<Distances>>) -> GrayImage {
        let mut m = GrayImage::new(src.width(), src.height());
        self.threshold(src, &mut m, cache);
        if self.skip_hidden {
            exclude_hidden(src, &mut m)
        }
        let sample = matches!(self.mode, Match::Sample(..));
        let pins: &[_] = if sample { &self.extra } else { &[] };
        if self.scope != Scope::All && self.falloff != 0 && sample {
            let mut support = m.clone();
            support
                .par_iter_mut()
                .for_each(|a| *a = u8::from(*a > 0) * 255);
            connected(&mut support, self.scope, pins);
            m.par_iter_mut()
                .zip(support.par_iter())
                .for_each(|(a, &keep)| *a &= keep);
        } else {
            connected(&mut m, self.scope, pins);
        }
        m
    }
    fn initial(
        &self,
        src: &RgbaImage,
        seed: &Seed,
        cache: Option<&mut Option<Distances>>,
    ) -> GrayImage {
        let mut m = match seed {
            Seed::Color => self.keyed(src, cache),
            Seed::Blank => GrayImage::new(src.width(), src.height()),
            Seed::Subject(mask) => mask.as_ref().clone(),
        };
        if self.radius > 0 {
            for dilate in [false, true, true, false] {
                m = morphology(&m, self.radius as i32, dilate);
            }
        }
        m
    }
    fn finish_mask<'a>(
        &self,
        src: &RgbaImage,
        mut dst: Option<&mut RgbaImage>,
        mut m: Cow<'a, GrayImage>,
    ) -> Cow<'a, GrayImage> {
        // Inversion includes manual paint, then expansion/feathering operate
        // on the resulting selection.
        if self.invert {
            imageops::invert(m.to_mut())
        }
        if self.specks != 0 || self.holes != 0 {
            patches::clean(m.to_mut(), self.specks, self.holes)
        }
        if self.grow != 0 {
            m = Cow::Owned(morphology(&m, i32::from(self.grow).abs(), self.grow > 0));
        }
        if self.decontaminate {
            let hard = m;
            m = Cow::Owned(hard.as_ref().clone());
            let m = m.to_mut();
            fringe::correct(src, &hard, m, dst.as_deref_mut(), self.fringe);
        }
        if self.align > 0 {
            m = Cow::Owned(contour::align(src, &m, self.align));
        }
        if self.feather > 0. {
            m = Cow::Owned(crate::feather::gaussian(&m, self.feather));
        }
        if let Some(filter) = self.protection {
            filter.exclude(src, m.to_mut(), if self.decontaminate { dst } else { None });
        }
        // Hand edits, inversion and edge processing can introduce new coverage.
        if self.skip_hidden {
            exclude_hidden(src, m.to_mut())
        }
        m
    }

    pub fn apply(&self, src: &RgbaImage, show_mask: bool) -> RgbaImage {
        self.compose(
            src,
            show_mask,
            Cow::Owned(self.initial(src, &Seed::Color, None)),
        )
    }
    pub fn refined(
        &self,
        src: &RgbaImage,
        r: &Refinement,
        show_mask: bool,
    ) -> anyhow::Result<RgbaImage> {
        Self::check_seed(src, r)?;
        let mut mask = self.initial(src, &r.seed, None);
        r.paint(&mut mask, src);
        Ok(self.compose(src, show_mask, Cow::Owned(mask)))
    }
    fn check_seed(src: &RgbaImage, r: &Refinement) -> anyhow::Result<()> {
        if let Seed::Subject(mask) = &r.seed {
            anyhow::ensure!(
                mask.dimensions() == src.dimensions(),
                tr!("掩码与当前图片尺寸不一致")
            )
        }
        Ok(())
    }
    /// Only inputs to initial() belong to the cache key. Changing fill color,
    /// feathering, or display mode can reuse the entire painted mask.
    pub fn preview(
        &self,
        src: &std::sync::Arc<RgbaImage>,
        r: &Refinement,
        show_mask: bool,
        cache: &mut crate::brush::SelectionCache,
    ) -> anyhow::Result<RgbaImage> {
        Self::check_seed(src, r)?;
        let key = Self {
            mode: self.mode,
            metric: self.metric,
            falloff: self.falloff,
            extra: self.extra,
            ramp: self.ramp,
            scope: self.scope,
            radius: self.radius,
            skip_hidden: self.skip_hidden,
            ..Default::default()
        };
        let (mask, cache) =
            cache.keyed(src, key, r, |field| self.initial(src, &r.seed, Some(field)));
        let params = Self {
            protection: self.protection,
            skip_hidden: self.skip_hidden,
            invert: self.invert,
            specks: self.specks,
            holes: self.holes,
            grow: self.grow,
            decontaminate: self.decontaminate,
            fringe: self.fringe,
            align: self.align,
            feather: self.feather,
            ..Default::default()
        };
        if let Some(hit) = cache.as_ref().filter(|c| c.params == params) {
            return Ok(self.composite(src, show_mask, &hit.mask, || hit.restore(src)));
        }
        if !show_mask
            && self.defocus.is_none()
            && mask.len() <= 16 << 20
            && (self.protection.is_some()
                || self.decontaminate
                || self.grow != 0
                || self.align > 0
                || self.feather > 0.
                || self.specks != 0
                || self.holes != 0)
        {
            let mut out = src.as_ref().clone();
            let finished = self.finish_mask(src, Some(&mut out), Cow::Borrowed(mask));
            let corrections = if self.decontaminate {
                fringe::differences(src, &out)
            } else {
                Some(Vec::new())
            };
            let image = self.composite(src, false, &finished, || out);
            *cache = corrections.map(|fix| Finished {
                params,
                mask: finished.into_owned(),
                fix,
            });
            return Ok(image);
        }
        Ok(self.compose(src, show_mask, Cow::Borrowed(mask)))
    }
    fn compose(&self, src: &RgbaImage, show_mask: bool, mask: Cow<'_, GrayImage>) -> RgbaImage {
        let mut out = (!show_mask && self.defocus.is_none()).then(|| src.clone());
        let mask = self.finish_mask(src, out.as_mut(), mask);
        self.composite(src, show_mask, &mask, || out.unwrap())
    }
    fn composite(
        &self,
        src: &RgbaImage,
        show_mask: bool,
        mask: &GrayImage,
        restore: impl FnOnce() -> RgbaImage,
    ) -> RgbaImage {
        if show_mask {
            let mut out = RgbaImage::new(src.width(), src.height());
            out.as_chunks_mut::<4>()
                .0
                .par_iter_mut()
                .zip(mask.par_iter())
                .for_each(|(p, &a)| *p = [a, a, a, 255]);
            return out;
        }
        if let Some(bg) = self.defocus {
            return bg.apply(src, mask, self.amount);
        }
        let mut out = restore();
        let reference = match self.mode {
            Match::White(_) => 255,
            Match::Sample(color, _) => luma(&color),
        };
        let fill = self
            .gradient
            .filter(|_| self.target.is_some())
            .and_then(|g| fill::Fill::new(g, src, mask));
        let width = src.width() as usize;
        out.par_chunks_exact_mut(4)
            .zip(mask.par_iter())
            .enumerate()
            .for_each(|(i, (p, &a))| {
                if a == 0 {
                    return;
                }
                let a = u32::from(a);
                let blend =
                    |x: u8, y: u8| ((x as u32 * (255 - a) + y as u32 * a + 127) / 255) as u8;
                if let Some(color) = self.target {
                    let color = fill
                        .as_ref()
                        .map_or(color, |g| g.at((i % width) as f32, (i / width) as f32));
                    let color = if self.preserve_tones {
                        shade(color, reference, luma(p))
                    } else {
                        color
                    };
                    for i in 0..3 {
                        p[i] = blend(p[i], color[i]);
                    }
                } else {
                    p[3] = blend(p[3], 0);
                }
            });
        if self.amount < 100 {
            let mix = u32::from(self.amount);
            out.par_chunks_exact_mut(4)
                .zip(src.par_chunks_exact(4))
                .for_each(|(p, q)| {
                    let a = u32::from(p[3]) * mix;
                    let b = u32::from(q[3]) * (100 - mix);
                    if a + b == 0 {
                        p.copy_from_slice(q);
                        return;
                    }
                    for c in 0..3 {
                        p[c] = ((u32::from(p[c]) * a + u32::from(q[c]) * b + (a + b) / 2) / (a + b))
                            as u8;
                    }
                    p[3] = ((a + b + 50) / 100) as u8;
                });
        }
        out
    }
}

/// Find a dominant flat color at the perimeter, tolerating JPEG noise and
/// subjects that touch one edge. Refuse guesses on a multicolored background.
pub(crate) fn edge_color(src: &RgbaImage) -> anyhow::Result<(Color, u8)> {
    use anyhow::ensure;
    let (w, h) = src.dimensions();
    ensure!(w >= 3 && h >= 3, tr!("图片太小，无法自动取样"));
    let mut border = Vec::with_capacity((w as usize + h as usize) * 2);
    for x in 0..w {
        border.extend([src[(x, 0)], src[(x, h - 1)]]);
    }
    for y in 1..h - 1 {
        border.extend([src[(0, y)], src[(w - 1, y)]]);
    }
    let len = border.len();
    border.retain(|p| p[3] >= 240);
    ensure!(border.len() * 2 >= len, tr!("图片边缘大部分已透明"));
    let samples = border.len();
    let median: Color =
        std::array::from_fn(|c| border.select_nth_unstable_by_key(samples / 2, |p| p[c]).1[c]);
    let distance = |c: Color| {
        let a = lab(c);
        let b = lab(median);
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    };
    let mut errors: Vec<_> = border
        .iter()
        .map(|p| distance([p[0], p[1], p[2]]))
        .collect();
    let error = *errors
        .select_nth_unstable_by(samples * 3 / 5, f32::total_cmp)
        .1;
    ensure!(error <= 18., tr!("边缘颜色差异较大，请手动取色"));
    let tol = (error * 1.75 + 7.).round().clamp(10., 34.) as u8;
    Ok((median, tol))
}
pub fn background(src: &RgbaImage) -> anyhow::Result<Key> {
    use anyhow::ensure;
    let flat = edge_color(src);
    let (ramp, median, tol) =
        if let Some((model, tol)) = Ramp::detect(src, flat.as_ref().ok().map(|v| v.0)) {
            (Some(model), model.color(0.5, 0.5), tol)
        } else {
            let (median, tol) = flat?;
            (None, median, tol)
        };
    let (w, h) = src.dimensions();
    let different = |(x, y, p): (u32, u32, &image::Rgba<u8>)| {
        if p[3] == 0 {
            return false;
        }
        let reference = ramp.map_or(median, |v| {
            v.color(x as f32 / (w - 1) as f32, y as f32 / (h - 1) as f32)
        });
        let a = lab([p[0], p[1], p[2]]);
        let b = lab(reference);
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() > (tol as f32).powi(2)
    };
    ensure!(
        src.enumerate_pixels()
            .step_by((src.len() / 4 / 16384).max(1))
            .any(different),
        tr!("未检测到与背景有明显区别的区域")
    );
    Ok(Key {
        ramp,
        mode: Match::Sample(median, tol),
        target: None,
        scope: Scope::Border,
        decontaminate: true,
        ..Key::default()
    })
}

#[cfg(test)]
mod tests {
    use super::{GrayImage, morphology};
    use image::Luma;

    #[test]
    fn scanline_flood_matches_four_neighbors() {
        use super::{Scope, connected};
        for (w, h) in [(1, 1), (2, 7), (13, 1), (34, 27)] {
            for seed in 0..7 {
                let input = GrayImage::from_fn(w, h, |x, y| {
                    let fill = (x * 155 + y * 23 + seed * 81 + x * y * 345) % 23 < 15;
                    Luma([u8::from(fill) * 255])
                });
                for scope in [
                    Scope::Border,
                    Scope::Point(w / 2, h / 2),
                    Scope::Point(0, 0),
                    Scope::Point(w, h),
                ] {
                    let mut result = input.clone();
                    connected(&mut result, scope, &[]);
                    let mut expected = GrayImage::new(w, h);
                    loop {
                        let mut changed = false;
                        for (x, y, v) in input.enumerate_pixels() {
                            if v[0] == 0 || expected[(x, y)][0] != 0 {
                                continue;
                            }
                            let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                            let neighbor = [
                                (x.wrapping_sub(1), y),
                                (x + 1, y),
                                (x, y.wrapping_sub(1)),
                                (x, y + 1),
                            ]
                            .into_iter()
                            .any(|(i, j)| {
                                expected.get_pixel_checked(i, j).is_some_and(|p| p[0] > 0)
                            });
                            if neighbor
                                || (scope == Scope::Border && border)
                                || scope == Scope::Point(x, y)
                            {
                                changed = true;
                                expected[(x, y)] = *v;
                            }
                        }
                        if !changed {
                            break;
                        }
                    }
                    assert_eq!(result, expected);
                }
            }
        }
    }

    #[test]
    fn expanded_spans_match_reference_ellipse() {
        for (w, h) in [(31, 21), (1, 8), (13, 1), (2, 2), (1, 1)] {
            let mask = GrayImage::from_fn(w, h, |x, y| {
                Luma([((127 * x + 53 * y + x * y * 79) % 256) as u8])
            });
            for r in 0i32..=8 {
                for dilate in [true, false] {
                    let expected = GrayImage::from_fn(w, h, |x, y| {
                        let mut a = if dilate { 0 } else { 255 };
                        for dy in -r..=r {
                            let span = ((r * r - dy * dy) as f32).sqrt().round() as i32;
                            for dx in -span..=span {
                                if let Some(b) = mask.get_pixel_checked(
                                    x.wrapping_add_signed(dx),
                                    y.wrapping_add_signed(dy),
                                ) {
                                    a = if dilate { a.max(b[0]) } else { a.min(b[0]) };
                                }
                            }
                        }
                        Luma([a])
                    });
                    assert_eq!(morphology(&mask, r, dilate), expected);
                }
            }
        }
    }
}
