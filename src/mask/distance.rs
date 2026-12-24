//! Lab values are rounded at conversion. For thresholds up to 255 the
//! squared distance therefore fits exactly in 16 bits, with 65535 reserved
//! for everything outside the reachable range. Exact RGB bypasses Lab.
use super::*;

pub(crate) struct Distances {
    colors: Vec<Color>,
    metric: Metric,
    ramp: Option<Ramp>,
    squared: Vec<u16>,
}

pub(super) fn squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn measure<T: Copy + Send>(
    src: &RgbaImage,
    ramp: Option<Ramp>,
    colors: &[Color],
    metric: Metric,
    result: &mut [T],
    map: impl Fn(f32) -> T + Sync,
) {
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    if let Some(ramp) = ramp {
        let dx = 1. / w.saturating_sub(1).max(1) as f32;
        let dy = 1. / h.saturating_sub(1).max(1) as f32;
        result
            .par_chunks_exact_mut(w as usize)
            .zip(src.as_chunks::<4>().0.par_chunks_exact(w as usize))
            .enumerate()
            .for_each(|(y, (out, pixels))| {
                for (x, (v, &[r, g, b, _])) in out.iter_mut().zip(pixels).enumerate() {
                    let sample = ramp.color(x as f32 * dx, y as f32 * dy);
                    *v = map(squared(lab([r, g, b]), lab(sample)));
                }
            });
        return;
    }
    match metric {
        Metric::Color => compare(src, colors, result, map, lab, squared),
        Metric::Hue => compare(src, colors, result, map, hue, hue_squared),
        Metric::Luma => compare(
            src,
            colors,
            result,
            map,
            |c| luma(&c),
            |p, q| (p.abs_diff(q) as f32).powi(2),
        ),
    }
}

// Hue in integer degrees, with neutral samples compared only to other
// neutrals by luminance. Arbitrary hue values near grey amplify JPEG noise.
#[derive(Clone, Copy)]
enum Hue {
    Neutral(u32),
    Angle(u16),
}
impl Key {
    pub fn has_neutral_sample(&self) -> bool {
        matches!(self.mode, Match::Sample(c,_) if neutral(c))
            || self.extra.iter().flatten().any(|pin| neutral(pin.color))
    }
}
fn neutral([r, g, b]: Color) -> bool {
    r.max(g).max(b) - r.min(g).min(b) < 12
}
fn hue(c: Color) -> Hue {
    if neutral(c) {
        Hue::Neutral(luma(&c))
    } else {
        Hue::Angle((crate::colors::Hsv::from_rgb(c, 0.).h * 360.).round() as u16 % 360)
    }
}
fn hue_squared(p: Hue, q: Hue) -> f32 {
    match (p, q) {
        (Hue::Neutral(a), Hue::Neutral(b)) => (a.abs_diff(b) as f32).powi(2),
        (Hue::Angle(a), Hue::Angle(b)) => {
            let d = a.abs_diff(b);
            (d.min(360 - d) as f32).powi(2)
        }
        _ => f32::INFINITY,
    }
}
fn compare<T: Copy + Send, Sample: Copy + Sync>(
    src: &RgbaImage,
    colors: &[Color],
    result: &mut [T],
    map: impl Fn(f32) -> T + Sync,
    project: impl Fn(Color) -> Sample + Sync,
    distance: impl Fn(Sample, Sample) -> f32 + Sync,
) {
    let samples = colors.iter().copied().map(&project).collect::<Vec<_>>();
    result
        .par_chunks_mut(8192)
        .zip(src.as_chunks::<4>().0.par_chunks(8192))
        .for_each(|(out, pixels)| {
            let mut last = None;
            for (v, &[r, g, b, _]) in out.iter_mut().zip(pixels) {
                let c = [r, g, b];
                if let Some((prev, value)) = last
                    && prev == c
                {
                    *v = value;
                    continue;
                }
                let p = project(c);
                let d = samples
                    .iter()
                    .fold(f32::INFINITY, |best, &q| best.min(distance(p, q)));
                *v = map(d);
                last = Some((c, *v));
            }
        });
}

impl Key {
    pub(crate) fn threshold(
        &self,
        src: &RgbaImage,
        out: &mut GrayImage,
        cache: Option<&mut Option<Distances>>,
    ) {
        let pixels = src.as_chunks::<4>().0;
        let (primary, tol) = match self.mode {
            Match::White(t) => {
                out.par_iter_mut()
                    .zip(pixels.par_iter())
                    .for_each(|(v, &[r, g, b, _])| {
                        *v = 255 * u8::from(r.min(g).min(b) >= t);
                    });
                return;
            }
            Match::Sample(c, tol) => (c, tol),
        };
        let colors = std::iter::once(primary)
            .chain(self.extra.iter().flatten().map(|p| p.color))
            .collect::<Vec<_>>();
        if tol == 0 && self.falloff == 0 && (self.metric.is_color() || self.ramp.is_some()) {
            let (w, h) = src.dimensions();
            let dx = 1. / w.saturating_sub(1).max(1) as f32;
            let dy = 1. / h.saturating_sub(1).max(1) as f32;
            out.par_iter_mut()
                .zip(pixels.par_iter())
                .enumerate()
                .for_each(|(i, (v, &[r, g, b, _]))| {
                    let c = [r, g, b];
                    *v = 255
                        * u8::from(if let Some(ramp) = self.ramp {
                            ramp.color((i as u32 % w) as f32 * dx, (i as u32 / w) as f32 * dy) == c
                        } else {
                            colors.contains(&c)
                        });
                });
            return;
        }
        let inner = f32::from(tol);
        let outer = inner + f32::from(self.falloff);
        let coverage = |d: f32| -> u8 {
            if d <= inner * inner {
                255
            } else if d >= outer * outer {
                0
            } else {
                let f = (outer - d.sqrt()) / f32::from(self.falloff);
                (255. * f * f * (3. - 2. * f)).round() as u8
            }
        };
        let Some(slot) = cache.filter(|_| outer <= 255. && pixels.len() <= 16 << 20) else {
            measure(src, self.ramp, &colors, self.metric, out, coverage);
            return;
        };
        if slot
            .as_ref()
            .is_some_and(|f| f.colors != colors || f.ramp != self.ramp || f.metric != self.metric)
        {
            *slot = None;
        }
        let field = slot.get_or_insert_with(|| {
            let mut squared = vec![0; pixels.len()];
            measure(src, self.ramp, &colors, self.metric, &mut squared, |v| {
                v as u16
            });
            Distances {
                colors,
                metric: self.metric,
                ramp: self.ramp,
                squared,
            }
        });
        if self.falloff == 0 {
            let max = u16::from(tol).pow(2);
            out.par_iter_mut()
                .zip(field.squared.par_iter())
                .for_each(|(a, &v)| *a = 255 * u8::from(v <= max));
        } else {
            out.par_iter_mut()
                .zip(field.squared.par_iter())
                .for_each(|(a, &v)| *a = coverage(f32::from(v)));
        }
    }
}
