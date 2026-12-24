//! WCAG 2.2 relative luminance. Compare before formatting, and use the
//! actual 8-bit sRGB colors produced by the editor's source-over operation.
use super::Color;
use crate::composite::over;

fn luminance(c: Color) -> f64 {
    let [r, g, b] = c.map(|v| {
        let x = v as f64 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn ratio(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[derive(Debug, Clone, Copy)]
pub struct Contrast {
    pub foreground: Color,
    pub background: Color,
    pub ratio: f64,
}
impl Contrast {
    pub fn new(fg: [u8; 4], bg: [u8; 4], [r, g, b]: Color) -> Self {
        let mut base = [r, g, b, 255];
        over(&mut base, bg);
        let mut ink = base;
        over(&mut ink, fg);
        let [r, g, b, _] = base;
        let background = [r, g, b];
        let [r, g, b, _] = ink;
        let foreground = [r, g, b];
        Self {
            foreground,
            background,
            ratio: ratio(foreground, background),
        }
    }

    /// Search along both sRGB lines toward white and black. Return an
    /// opaque suggestion with the smaller RGB change for normal AA text.
    pub fn suggestion(self) -> Option<Color> {
        if self.ratio >= 4.5 {
            return None;
        }
        [0, 255]
            .into_iter()
            .filter_map(|end| {
                if ratio([end; 3], self.background) < 4.5 {
                    return None;
                }
                let mix = |n: u32| {
                    self.foreground.map(|v| {
                        ((u32::from(v) * (255 - n) + u32::from(end) * n + 127) / 255) as u8
                    })
                };
                let (mut lo, mut hi) = (0, 255);
                while lo + 1 < hi {
                    let mid = (lo + hi) / 2;
                    if ratio(mix(mid), self.background) >= 4.5 {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                Some(mix(hi))
            })
            .min_by_key(|v| {
                v.iter()
                    .zip(self.foreground)
                    .map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2))
                    .sum::<u32>()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contrast_boundaries_and_rounded_alpha() {
        assert_eq!(ratio([0; 3], [255; 3]), 21.);
        assert_eq!(ratio([80; 3], [80; 3]), 1.);
        assert!(ratio([119; 3], [255; 3]) < 4.5);
        assert!(ratio([118; 3], [255; 3]) >= 4.5);
        let v = Contrast::new([0, 0, 0, 128], [255, 255, 255, 128], [0; 3]);
        assert_eq!(v.background, [128; 3]);
        assert_eq!(v.foreground, [64; 3]);
        assert_eq!(v.ratio, ratio([64; 3], [128; 3]));
    }
    #[test]
    fn suggestions_meet_threshold_after_quantization() {
        for b in 0..=255 {
            let c = Contrast::new([172, 118, 169, 180], [b, b, b, 255], [255; 3]);
            if let Some(s) = c.suggestion() {
                assert!(c.ratio < 4.5);
                assert!(ratio(s, c.background) >= 4.5);
            } else {
                assert!(c.ratio >= 4.5)
            }
        }
    }
}
