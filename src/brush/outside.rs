//! Apply one treatment to the background, then restore all protected areas
//! from the unmodified input. Restoring the same rectangle twice is harmless.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Outside {
    Boxes(Vec<Rect>, Paint),
    Strokes(Brush),
}

impl Outside {
    pub fn preview(
        &self,
        src: &RgbaImage,
        view_mask: bool,
        cache: &mut SelectionCache,
    ) -> Result<RgbaImage> {
        let dim = src.dimensions();
        check_size(dim)?;
        let unchanged = || {
            if view_mask {
                RgbaImage::from_pixel(dim.0, dim.1, Rgba([0, 0, 0, 255]))
            } else {
                src.clone()
            }
        };
        let (effect, area, mask) = match self {
            Self::Boxes(areas, effect) => {
                if areas.is_empty() {
                    return Ok(unchanged());
                }
                for r in areas {
                    r.check(src)?;
                }
                (*effect, areas.as_slice(), None)
            }
            Self::Strokes(brush) => {
                let Some(r) = bounds(dim, &brush.strokes)? else {
                    return Ok(unchanged());
                };
                let mask = cache.update(r, &brush.strokes, src);
                if !mask.as_raw().iter().any(|&a| a > 0) {
                    return Ok(unchanged());
                }
                (brush.effect, &[][..], Some((r, mask)))
            }
        };
        ensure!(
            !matches!(effect, Paint::Repair | Paint::Clone(_)),
            tr!("修补不支持反选")
        );
        let mut out = if view_mask {
            RgbaImage::from_pixel(dim.0, dim.1, Rgba([255; 4]))
        } else {
            crate::edit::Edit::Region(Rect::full(dim), effect).apply(src)?
        };
        let width = dim.0 as usize;
        let rows = |r: Rect, dst: &mut RgbaImage, mask: Option<&GrayImage>| {
            let start = r.x as usize;
            let end = start + r.w as usize;
            dst.as_chunks_mut::<4>()
                .0
                .par_chunks_exact_mut(width)
                .zip(src.as_chunks::<4>().0.par_chunks_exact(width))
                .skip(r.y as usize)
                .take(r.h as usize)
                .enumerate()
                .for_each(|(j, (row, input))| {
                    let output = &mut row[start..end];
                    let original = &input[start..end];
                    if let Some(coverage) = mask {
                        let offset = j * r.w as usize;
                        for ((q, p), &a) in output
                            .iter_mut()
                            .zip(original)
                            .zip(&coverage.as_raw()[offset..])
                        {
                            if view_mask {
                                let v = 255 - a;
                                *q = [v, v, v, 255];
                            } else if a > 0 {
                                *q = mix(Rgba(*q), Rgba(*p), a).0;
                            }
                        }
                    } else if view_mask {
                        output.fill([0, 0, 0, 255]);
                    } else {
                        output.copy_from_slice(original);
                    }
                })
        };
        for &r in area {
            rows(r, &mut out, None)
        }
        if let Some((r, mask)) = mask {
            rows(r, &mut out, Some(mask))
        }
        Ok(out)
    }
}
