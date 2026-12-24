//! Device RGB picker. Keep floating point coordinates between pointer events
//! so that picking a gray or pure black doesn't lose the selected hue.
pub mod contrast;
pub mod palette;
use crate::mask::Color;

#[derive(Clone, Copy, Debug)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}
impl Hsv {
    pub fn from_rgb(color: Color, previous_hue: f32) -> Self {
        let [r, g, b] = color.map(|x| x as f32 / 255.);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        if d == 0. {
            return Self {
                h: previous_hue,
                s: 0.,
                v,
            };
        }
        let sector = if v == r {
            (g - b) / d
        } else if v == g {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        };
        Self {
            h: sector.rem_euclid(6.) / 6.,
            s: d / v,
            v,
        }
    }
    pub fn rgb(self) -> Color {
        let n = self.h.rem_euclid(1.) * 6.;
        let c = self.v * self.s;
        let x = c * (1. - (n.rem_euclid(2.) - 1.).abs());
        let triple = match n as u8 {
            0 => [c, x, 0.],
            1 => [x, c, 0.],
            2 => [0., c, x],
            3 => [0., x, c],
            4 => [x, 0., c],
            _ => [c, 0., x],
        };
        triple.map(|a| ((a + self.v - c) * 255.).round() as u8)
    }
}

/// Representative, visible pixels in order of prominence. Jitter the sample
/// within each cell to avoid always taking the same phase of a pattern.
pub fn dominant(src: &image::RgbaImage) -> Vec<crate::mask::Pin> {
    use crate::mask::{Pin, lab};
    #[derive(Clone, Default)]
    struct Bin {
        mass: u64,
        sum: [u64; 3],
        best: Option<(i32, Pin)>,
    }
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 || w > 32768 || h > 32768 {
        return vec![];
    }
    let mut bins = vec![Bin::default(); 4096];
    let mut samples = Vec::new();
    let stride = ((w as f64 * h as f64 / 48000.).sqrt().ceil() as u32).max(1);
    let mut seed = 5243_u32;
    let mut next = |size: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed as u64 * size as u64) >> 32) as u32
    };
    for j in (0..h).step_by(stride as usize) {
        for i in (0..w).step_by(stride as usize) {
            let x = i + next(stride.min(w - i));
            let y = j + next(stride.min(h - j));
            let [r, g, b, a] = src[(x, y)].0;
            if a == 0 {
                continue;
            }
            let index = ((r as usize >> 4) << 8) | ((g as usize >> 4) << 4) | (b as usize >> 4);
            let bin = &mut bins[index];
            let color = [r, g, b];
            bin.mass += a as u64;
            for (sum, c) in bin.sum.iter_mut().zip(color) {
                *sum += c as u64 * a as u64;
            }
            samples.push((
                index,
                Pin {
                    color,
                    point: (x as u16, y as u16),
                },
                a,
            ));
        }
    }
    for (index, pin, a) in samples {
        let bin = &mut bins[index];
        let difference = pin
            .color
            .iter()
            .zip(bin.sum)
            .map(|(&c, s)| (c as i32 - ((s + bin.mass / 2) / bin.mass) as i32).pow(2))
            .sum::<i32>();
        let score = difference + 255 - a as i32;
        if bin.best.is_none_or(|(v, _)| score < v) {
            bin.best = Some((score, pin));
        }
    }
    let mut options: Vec<_> = bins
        .into_iter()
        .filter_map(|b| {
            let (_, pin) = b.best?;
            Some((b.mass, pin, lab(pin.color)))
        })
        .collect();
    options.sort_by_key(|(mass, ..)| std::cmp::Reverse(*mass));
    let mut chosen = vec![];
    let mut points = vec![];
    for (_, pin, loc) in options {
        if points
            .iter()
            .any(|p: &[f32; 3]| (0..3).map(|c| (loc[c] - p[c]).powi(2)).sum::<f32>() < 20. * 20.)
        {
            continue;
        }
        points.push(loc);
        chosen.push(pin);
        if chosen.len() == 8 {
            break;
        }
    }
    chosen
}

/// Pixel coordinates and the clipped window are shared with the loupe.
/// Zero radius preserves raw RGBA, even when the pixel is transparent.
pub fn sample(
    image: &image::RgbaImage,
    at: (u32, u32),
    radius: u8,
) -> ([u8; 4], crate::edit::Rect) {
    let (x, y) = at;
    let r = u32::from(radius.min(4));
    let (left, top) = (x.saturating_sub(r), y.saturating_sub(r));
    let right = x.saturating_add(r + 1).min(image.width());
    let bottom = y.saturating_add(r + 1).min(image.height());
    let area = crate::edit::Rect {
        x: left,
        y: top,
        w: right.saturating_sub(left),
        h: bottom.saturating_sub(top),
    };
    if radius == 0 {
        return (image.get_pixel_checked(x, y).map_or([0; 4], |p| p.0), area);
    }
    let mut sum = [0u32; 3];
    let mut mass = 0;
    for v in top..bottom {
        for u in left..right {
            let p = image[(u, v)];
            let a = u32::from(p[3]);
            for i in 0..3 {
                sum[i] += u32::from(p[i]) * a;
            }
            mass += a;
        }
    }
    if mass == 0 {
        return ([0; 4], area);
    }
    let n = area.w * area.h;
    let [r, g, b] = sum.map(|s| ((s + mass / 2) / mass) as u8);
    ([r, g, b, ((mass + n / 2) / n) as u8], area)
}

#[cfg(test)]
mod tests {
    use super::Hsv;
    #[test]
    fn sample_excludes_hidden_rgb_and_clips_to_the_image() {
        use image::{Rgba, RgbaImage};
        let mut image = RgbaImage::from_pixel(3, 2, Rgba([0, 255, 0, 0]));
        assert_eq!(super::sample(&image, (0, 1), 0).0, [0, 255, 0, 0]);
        assert_eq!(super::sample(&image, (0, 1), 4).0, [0; 4]);
        image[(0, 0)] = Rgba([255, 0, 0, 255]);
        image[(1, 1)] = Rgba([0, 0, 255, 128]);
        image[(2, 1)] = Rgba([255; 4]);
        let (color, area) = super::sample(&image, (0, 1), 1);
        assert_eq!(color, [170, 0, 85, 96]);
        assert_eq!((area.x, area.y, area.w, area.h), (0, 0, 2, 2));
        assert_eq!(super::sample(&image, (2, 1), 2).0, [204, 102, 153, 106]);
    }
    #[test]
    fn hue_roundtrip() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let color = [r, g, b];
                    let hsv = Hsv::from_rgb(color, 0.38);
                    assert_eq!(hsv.rgb(), color);
                    if r == g && g == b {
                        assert_eq!(hsv.h, 0.38);
                    }
                }
            }
        }
        assert_eq!(
            Hsv {
                h: 1.,
                s: 1.,
                v: 1.
            }
            .rgb(),
            [255, 0, 0]
        );
    }
}
