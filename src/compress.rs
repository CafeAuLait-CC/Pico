//! Capped JPEG, WebP and palette PNG export. Keep resolution unless the user opted in to scaling.
//! Each resize is made from the original to avoid accumulating artifacts.
use crate::{
    edit::{flatten, resize},
    files::{Encoded, Export},
};
use anyhow::{Result, ensure};
use image::{RgbImage, RgbaImage, codecs::jpeg::JpegEncoder};
use std::io::{BufWriter, Write};

fn jpeg<W: Write>(dst: W, rgb: &RgbImage, quality: u8, dpi: Option<u16>) -> Result<()> {
    let mut encoder = JpegEncoder::new_with_quality(dst, quality);
    if let Some(dpi) = dpi {
        encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi));
    }
    encoder.encode_image(rgb)?;
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct CompressionInfo {
    pub size: (u32, u32),
    pub setting: Setting,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Quality(u8),
    Palette(u16),
}
impl std::fmt::Display for Setting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Quality(q) => write!(f, "{}", trf!("质量 {q}")),
            Self::Palette(n) => write!(f, "{}", trf!("{n} 色")),
        }
    }
}
impl CompressionInfo {
    pub fn quality(self) -> Option<u8> {
        if let Setting::Quality(q) = self.setting {
            Some(q)
        } else {
            None
        }
    }
}

// Abort rejected JPEG trials as soon as they cross the budget. Only the
// minimum-quality trial needs the exact length to estimate a resize.
enum Trial {
    Fit(Encoded),
    Over(usize),
}
struct Sink {
    bytes: Vec<u8>,
    limit: usize,
    count: usize,
    measure: bool,
}
impl std::io::Write for Sink {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.count += data.len();
        if self.count <= self.limit {
            self.bytes.extend_from_slice(data);
        } else if !self.measure {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(crate) fn capped(src: &RgbaImage, cfg: Export) -> Result<Encoded> {
    use crate::files::Format;
    let webp = cfg.format == Format::WebP;
    let png = cfg.format == Format::Png;
    let shrink = cfg.may_shrink();
    let dpi = cfg.density()?;
    let budget = cfg
        .limit()
        .map_or(usize::MAX, |kib| (kib as usize).saturating_mul(1024));
    ensure!(
        !png || (2..=256).contains(&cfg.palette_size),
        tr!("调色板颜色数量须在 2 至 256 之间")
    );
    ensure!(budget >= 1024, tr!("文件大小上限至少为 1 KB"));
    let (w, h) = src.dimensions();
    let long = w.max(h);
    let mut current = long;
    if webp && long > 16383 {
        ensure!(shrink, tr!("有损 WebP 的宽和高不能超过 16383 像素"));
        current = 16383;
    }
    for attempt in 0..=12 {
        let fit = |n: u32| ((n * current + long / 2) / long).max(1);
        let resized;
        let img = if current == long {
            src
        } else {
            resized = resize(src, (fit(w), fit(h)), false)?;
            &resized
        };

        let trial = if png {
            let mut choices = crate::indexed::Candidates::new(img, cfg.palette_size);
            let max = choices.ceiling(cfg.palette_size);
            search(max.min(16), max, |colors| {
                let (data, count) = choices.encode(colors, dpi)?;
                if data.len() > budget {
                    return Ok(Trial::Over(data.len()));
                }
                Ok(Trial::Fit(Encoded {
                    data,
                    compression: Some(CompressionInfo {
                        size: img.dimensions(),
                        setting: Setting::Palette(count),
                    }),
                }))
            })?
        } else {
            let high = cfg.quality.clamp(1, 100);
            let low = if shrink { high.min(70) } else { 1 };
            let rgb = (!webp).then(|| flatten(img, cfg.matte));
            if let Some(rgb) = &rgb
                && cfg.limit_kib.is_none()
            {
                let mut data = Vec::new();
                jpeg(&mut data, rgb, high, dpi)?;
                return Ok(Encoded {
                    data,
                    compression: Some(CompressionInfo {
                        size: img.dimensions(),
                        setting: Setting::Quality(high),
                    }),
                });
            }
            let encode = |quality: u8| -> Result<Trial> {
                let data = if let Some(rgb) = &rgb {
                    let mut sink = Sink {
                        bytes: Vec::new(),
                        limit: budget,
                        count: 0,
                        measure: shrink && quality == low,
                    };
                    let result = {
                        // JpegEncoder emits individual bytes. Check the limit per
                        // buffer rather than on every byte of the entropy stream.
                        let mut out = BufWriter::with_capacity(4096, &mut sink);
                        let result =
                            jpeg(&mut out, rgb, quality, dpi).and_then(|()| Ok(out.flush()?));
                        // Do not re-attempt a rejected write during Drop.
                        let _ = out.into_parts();
                        result
                    };
                    if sink.count > budget {
                        if sink.measure {
                            result?;
                        }
                        return Ok(Trial::Over(sink.count));
                    }
                    result?;
                    sink.bytes
                } else {
                    let buffer = webp::Encoder::from_rgba(img.as_raw(), img.width(), img.height())
                        .encode_simple(false, f32::from(quality))
                        .map_err(|e| anyhow::anyhow!(trf!("WebP 编码失败 {e:?}")))?;
                    if buffer.len() > budget {
                        return Ok(Trial::Over(buffer.len()));
                    }
                    buffer.to_vec()
                };
                Ok(Trial::Fit(Encoded {
                    data,
                    compression: Some(CompressionInfo {
                        setting: Setting::Quality(quality),
                        size: img.dimensions(),
                    }),
                }))
            };

            search(low.into(), high.into(), |q| encode(q as u8))?
        };
        let length = match trial {
            Trial::Fit(result) => return Ok(result),
            Trial::Over(n) => n,
        };
        if !shrink && (png || webp) {
            anyhow::bail!(trf!(
                "保持原尺寸仍需 {} KB，可提高上限或允许缩小",
                length.div_ceil(1024)
            ));
        }
        ensure!(
            shrink,
            tr!("保持原尺寸时无法满足上限，请允许缩小或提高上限")
        );
        if current <= 1 || attempt == 12 {
            break;
        }
        // Estimate the next area after subtracting a small codec-specific header allowance.
        let overhead = if webp {
            32
        } else if png {
            128
        } else {
            600
        };
        let scale = ((budget - overhead) as f64 / (length - overhead) as f64).sqrt();
        let next = if attempt >= 11 {
            1
        } else {
            ((current as f64 * (0.96 * scale).min(0.92)) as u32).clamp(1, current - 1)
        };
        current = next;
    }
    anyhow::bail!(tr!("无法满足大小上限，请提高上限"))
}

// Compression size is not strictly monotone. Keep the highest setting
// actually measured within budget, never return an interpolated result.
fn search(low: u16, high: u16, mut encode: impl FnMut(u16) -> Result<Trial>) -> Result<Trial> {
    let first = encode(high)?;
    if matches!(first, Trial::Fit(_)) {
        return Ok(first);
    }
    let trial = if low == high { first } else { encode(low)? };
    match trial {
        Trial::Over(n) => Ok(Trial::Over(n)),
        Trial::Fit(mut best) => {
            let mut a = low + 1;
            let mut b = high - 1;
            while a <= b {
                let mid = a + (b - a) / 2;
                if let Trial::Fit(test) = encode(mid)? {
                    best = test;
                    a = mid + 1;
                } else {
                    b = mid - 1;
                }
            }
            Ok(Trial::Fit(best))
        }
    }
}
