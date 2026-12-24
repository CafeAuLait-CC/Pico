//! Fill the space around a contained image. Reflection reads the scaled
//! foreground, while soft focus samples a centred cover of the source.
use super::*;
use image::Rgba;

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Padding {
    #[default]
    Clear,
    White,
    Black,
    Mirror,
    Blur {
        amount: u8,
        shade: u8,
    },
}

impl Padding {
    pub const SOFT: Self = Self::Blur {
        amount: 40,
        shade: 15,
    };
    pub fn clear(&self) -> bool {
        *self == Self::Clear
    }
    pub fn range(self, shadow: bool) -> (i32, i32, i32) {
        let (blur, dark) = match self {
            Self::Blur { amount, shade } => (amount, shade),
            _ => (40, 15),
        };
        if shadow {
            (dark as i32, 0, 100)
        } else {
            (blur as i32, 1, 100)
        }
    }
    pub fn set(&mut self, shadow: bool, value: u8) {
        if let Self::Blur { amount, shade } = self {
            if shadow {
                *shade = value.min(100)
            } else {
                *amount = value.clamp(1, 100)
            }
        }
    }
    pub fn valid(self) -> bool {
        !matches!(self,Self::Blur{amount,shade} if !(1..=100).contains(&amount)|| shade>100)
    }
    pub fn solid(self) -> Option<[u8; 3]> {
        match self {
            Self::White => Some([255; 3]),
            Self::Black => Some([0; 3]),
            _ => None,
        }
    }
    pub fn raster(self) -> bool {
        matches!(self, Self::Mirror | Self::Blur { .. })
    }
    pub(super) fn compose(
        self,
        src: &RgbaImage,
        layer: RgbaImage,
        to: Rect,
        size: (u32, u32),
    ) -> Result<RgbaImage> {
        ensure!(self.valid(), tr!("留边参数超出范围"));
        let (w, h) = size;
        if layer.dimensions() == size && self.solid().is_none() {
            return Ok(layer);
        }
        let (x, y) = (i64::from(to.x), i64::from(to.y));
        let mut out = match self {
            Self::Clear => {
                let mut blank = RgbaImage::new(w, h);
                imageops::replace(&mut blank, &layer, x, y);
                return Ok(blank);
            }
            Self::Mirror => {
                // Reflect repeatedly, including a one-pixel strip. Copy
                // straight RGBA so partially transparent edges stay intact.
                let reflect = |v: u32, origin: u32, length: u32| {
                    let d = (v as i32 - origin as i32).rem_euclid(2 * length as i32) as u32;
                    d.min(2 * length - 1 - d)
                };
                let cols: Vec<_> = (0..w).map(|x| reflect(x, to.x, to.w) as usize).collect();
                let mut output = RgbaImage::new(w, h);
                output
                    .par_chunks_exact_mut(w as usize * 4)
                    .enumerate()
                    .for_each(|(y, row)| {
                        let sy = reflect(y as u32, to.y, to.h);
                        let input = &layer.as_chunks::<4>().0[(sy * to.w) as usize..];
                        for (pixel, &sx) in row.as_chunks_mut::<4>().0.iter_mut().zip(&cols) {
                            *pixel = input[sx];
                        }
                    });
                return Ok(output);
            }
            Self::Blur { amount, shade } => {
                // Blur at a bounded resolution: a 6000 px photo doesn't
                // need a second full-resolution image and blur buffers.
                let max = w.max(h);
                let target = max.min(1200);
                let scale = |v: u32| ((v * target + max / 2) / max).max(1);
                let proxy = (scale(w), scale(h));
                let crop = inside(size, src.dimensions(), 50);
                let sample = crop.resampled(src, proxy, false)?;
                let radius = (proxy.0.min(proxy.1) as f32 * amount as f32 / 1200.).max(0.6);
                let mut blurred = crate::blur::blur(&sample, radius);
                if shade > 0 {
                    for p in blurred.pixels_mut() {
                        for v in &mut p.0[..3] {
                            *v = ((u16::from(*v) * u16::from(100 - shade) + 50) / 100) as u8;
                        }
                    }
                }
                if proxy == size {
                    blurred
                } else {
                    crate::edit::resize(&blurred, size, false)?
                }
            }
            Self::White | Self::Black => {
                let [r, g, b] = self.solid().unwrap();
                RgbaImage::from_pixel(w, h, Rgba([r, g, b, 255]))
            }
        };
        if matches!(self, Self::Blur { .. }) {
            imageops::replace(&mut out, &layer, x, y);
        } else {
            crate::composite::overlay(&mut out, &layer, x, y);
        }
        Ok(out)
    }
}
