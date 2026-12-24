//! Photo backdrops for cutouts. Cover crops before resizing, preventing large
//! intermediate images when one input is a panorama.
use crate::edit::check_size;
use anyhow::Result;
use image::RgbaImage;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Tile,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub pixels: Arc<RgbaImage>,
    pub fit: Fit,
    pub x: u8,
    pub y: u8,
    pub blur: u8,
}
impl Photo {
    pub fn new(pixels: Arc<RgbaImage>) -> Self {
        Self {
            pixels,
            fit: Fit::Cover,
            x: 50,
            y: 50,
            blur: 0,
        }
    }
    pub fn place(&self, size: (u32, u32)) -> Result<RgbaImage> {
        check_size(size)?;
        let (w, h) = size;
        let (a, b) = self.pixels.dimensions();
        check_size((a, b))?;
        let img = match self.fit {
            Fit::Cover | Fit::Contain => {
                use crate::sizing::{Mode, Sizing};
                let cfg = Sizing {
                    mode: if self.fit == Fit::Cover {
                        Mode::Cover
                    } else {
                        Mode::Contain
                    },
                    ..Sizing::new(size)
                };
                let horizontal = cfg.travel((a, b)).is_some_and(|(horizontal, _)| horizontal);
                Sizing {
                    position: if horizontal { self.x } else { self.y },
                    ..cfg
                }
                .render(&self.pixels, None)?
            }
            Fit::Tile => RgbaImage::from_fn(w, h, |x, y| self.pixels[(x % a, y % b)]),
        };
        if self.blur == 0 {
            Ok(img)
        } else {
            Ok(crate::blur::blur(&img, self.blur as f32))
        }
    }
}

/// A cutout can be brushed repeatedly while the backdrop stays unchanged.
/// Bound preview memory to one fitted photo and never pin a previous input.
pub(crate) struct Prepared {
    source: std::sync::Weak<RgbaImage>,
    layout: (Fit, u8, u8, u8),
    image: RgbaImage,
}
impl Photo {
    pub fn behind(
        &self,
        mut front: RgbaImage,
        cache: Option<&mut crate::brush::SelectionCache>,
    ) -> Result<RgbaImage> {
        use rayon::prelude::*;
        let size = front.dimensions();
        check_size(size)?;
        let placed;
        let back = if self.pixels.dimensions() == size && self.blur == 0 {
            if let Some(cache) = cache {
                cache.photo = None;
            }
            &*self.pixels
        } else if let Some(cache) = cache
            && front.len() <= 64 * 1024 * 1024
        {
            let source = Arc::downgrade(&self.pixels);
            let layout = (self.fit, self.x, self.y, self.blur);
            if !cache.photo.as_ref().is_some_and(|p| {
                p.source.ptr_eq(&source) && p.layout == layout && p.image.dimensions() == size
            }) {
                cache.photo = None;
                cache.photo = Some(Prepared {
                    source,
                    layout,
                    image: self.place(size)?,
                });
            }
            &cache.photo.as_ref().unwrap().image
        } else {
            placed = self.place(size)?;
            &placed
        };
        front
            .as_chunks_mut::<4>()
            .0
            .par_iter_mut()
            .with_min_len(4096)
            .zip(back.as_chunks::<4>().0.par_iter())
            .for_each(|(fg, bg)| {
                if fg[3] != 255 {
                    let mut composite = *bg;
                    crate::composite::over(&mut composite, *fg);
                    *fg = composite;
                }
            });
        Ok(front)
    }
}
