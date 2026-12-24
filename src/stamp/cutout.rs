//! Background removal applies to the inserted image alone, before placement,
//! rotation and opacity. Always start with the original unscaled source.
use super::*;
use crate::{mask, scan::LineArt, trim::Trim};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Cutout {
    #[default]
    Keep,
    Edge,
    Ink,
    #[cfg(target_os = "macos")]
    Subject,
}
// A luminance-based paper correction can still leave a pale yellow or
// blue fringe on a phone photo. Estimate the additional tint allowance
// from light background samples, excluding dark ink and saturated marks.
fn signature(pixels: &RgbaImage) -> LineArt {
    let mut tints = Vec::new();
    for p in pixels.pixels().step_by((pixels.len() / 4 / 8192).max(1)) {
        let [r, g, b, a] = p.0;
        let lo = r.min(g).min(b);
        let hi = r.max(g).max(b);
        if a >= 192 && lo >= 150 && hi - lo <= 55 {
            tints.push(hi - lo);
        }
    }
    let index = tints.len() * 7 / 8;
    let tint = if tints.is_empty() {
        0
    } else {
        *tints.select_nth_unstable(index).1
    };
    LineArt {
        cutoff: (tint + 9).clamp(15, 48),
        ..Default::default()
    }
}

impl Cutout {
    pub fn apply(self, mut source: Source, trim: bool) -> Result<Source> {
        check_size(source.pixels.dimensions())?;
        match self {
            Self::Keep => {}
            Self::Ink => source = source.edited(Edit::LineArt(signature(&source.pixels)))?,
            Self::Edge => {
                let key = mask::background(&source.pixels)?;
                source.pixels = Arc::new(key.apply(&source.pixels, false));
                source.svg = None;
            }
            #[cfg(target_os = "macos")]
            Self::Subject => {
                let mask = crate::subject::background(&source.pixels)?;
                for (p, &m) in Arc::make_mut(&mut source.pixels)
                    .pixels_mut()
                    .zip(mask.iter())
                {
                    p[3] = ((u32::from(p[3]) * u32::from(255 - m) + 127) / 255) as u8;
                }
                source.svg = None;
            }
        }
        ensure!(
            source.pixels.pixels().any(|p| p[3] != 0),
            tr!("去底后贴图为空，请换一种方式")
        );
        if trim {
            let bounds = Trim::scan(&source.pixels, false)?
                .selection()
                .context(tr!("找不到贴图内容"))?;
            if bounds != Rect::full(source.pixels.dimensions()) {
                source = source.edited(if source.svg.is_some() {
                    Edit::VectorCrop(bounds)
                } else {
                    Edit::Crop(bounds)
                })?;
            }
        }
        Ok(source)
    }
}
