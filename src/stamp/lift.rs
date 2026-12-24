//! Duplicate or move native pixels within a single, flattened document.
//! The untransformed patch determines how much alpha leaves the original
//! location, even when the destination is scaled, rotated or mirrored.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lift {
    pub origin: (u32, u32),
    pub cut: bool,
}

impl Stamp {
    pub fn from_selection(canvas: (u32, u32), r: Rect, mut image: RgbaImage) -> Result<Self> {
        check_size(canvas)?;
        check_size(image.dimensions())?;
        ensure!(
            image.dimensions() == (r.w, r.h)
                && r.w <= canvas.0
                && r.h <= canvas.1
                && r.x <= canvas.0 - r.w
                && r.y <= canvas.1 - r.h,
            tr!("选区超出图片范围")
        );
        let mut visible = false;
        for p in image.pixels_mut() {
            if p[3] == 0 {
                p.0 = [0; 4]
            } else {
                visible = true
            }
        }
        ensure!(visible, tr!("该区域没有可见像素"));
        let mut s = Self::overlay(canvas, Arc::new(image));
        s.lift = Some(Lift {
            origin: (r.x, r.y),
            cut: false,
        });
        s.width_px = Some(r.w);
        let shift = (canvas.0.min(canvas.1) / 25).clamp(4, 64);
        let offset = |x: u32, space: u32| {
            if space - x >= shift || space - x >= x {
                (x + shift).min(space) as i32
            } else {
                x.saturating_sub(shift) as i32
            }
        };
        let placement = s.placement(canvas, None).context(tr!("无法放置选区"))?;
        placement.place(
            &mut s,
            offset(r.x, canvas.0 - r.w),
            offset(r.y, canvas.1 - r.h),
        );
        Ok(s)
    }

    /// Returns true if cutting and replacing at the same location cancels
    /// out exactly. Avoid compositing soft edges twice in that case.
    pub(super) fn cut_original(&self, output: &mut RgbaImage, destination: Rect) -> bool {
        let Some(Lift {
            origin: (x, y),
            cut: true,
        }) = self.lift
        else {
            return false;
        };
        let Some(piece) = self.logo.as_ref() else {
            return false;
        };
        let (w, h) = piece.dimensions();
        if w > output.width()
            || h > output.height()
            || x > output.width() - w
            || y > output.height() - h
        {
            return false;
        }
        if destination == (Rect { x, y, w, h })
            && self.angle == 0
            && self.blend == Blend::Normal
            && !self.flip
            && self.opacity == 100
        {
            return true;
        }
        let width = output.width() as usize;
        let start = (y as usize) * width + x as usize;
        for (j, row) in piece
            .as_chunks::<4>()
            .0
            .chunks_exact(w as usize)
            .enumerate()
        {
            let base = start + j * width;
            let out = &mut output.as_chunks_mut::<4>().0[base..base + w as usize];
            for (p, q) in out.iter_mut().zip(row) {
                if q[3] == 0 {
                    continue;
                }
                p[3] = p[3].saturating_sub(q[3]);
                if p[3] == 0 {
                    *p = [0; 4];
                }
            }
        }
        false
    }
}
