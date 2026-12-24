//! Local rectangle suggestions. No identity, biometric descriptors or
//! barcode contents are returned by the location request.
use crate::{
    collage::scaled,
    edit::{Rect, check_size, resize},
};
use anyhow::{Result, ensure};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Face,
    Code,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Face => tr!("人脸"),
            Self::Code => tr!("条码"),
        }
    }
    pub fn area(self, (w, h): (u32, u32), [l, t, r, b]: [f64; 4]) -> Option<Rect> {
        if w == 0
            || h == 0
            || ![l, t, r, b].into_iter().all(f64::is_finite)
            || l >= r
            || t >= b
            || r <= 0.
            || b <= 0.
            || l >= 1.
            || t >= 1.
        {
            return None;
        }
        let (side, top, bottom) = match self {
            Self::Face => (0.18, 0.32, 0.15),
            Self::Code => (0.06, 0.1, 0.1),
        };
        let x = ((l - (r - l) * side) * w as f64).floor() as u32;
        let y = ((t - (b - t) * top) * h as f64).floor() as u32;
        let right = (((r + (r - l) * side) * w as f64).ceil() as u32).min(w);
        let bottom = (((b + (b - t) * bottom) * h as f64).ceil() as u32).min(h);
        Some(Rect {
            x,
            y,
            w: right.checked_sub(x)?,
            h: bottom.checked_sub(y)?,
        })
        .filter(|a| a.w > 0 && a.h > 0)
    }
}

pub fn locate(src: &RgbaImage, kind: Kind) -> Result<Vec<Rect>> {
    unsafe extern "C" {
        fn pico_locate(
            rgba: *const u8,
            w: usize,
            h: usize,
            faces: i32,
            boxes: *mut f64,
            capacity: usize,
        ) -> i32;
    }
    let size = src.dimensions();
    check_size(size)?;
    let edge = size.0.max(size.1);
    let mut image = if edge > 4096 {
        resize(
            src,
            (scaled(size.0, 4096, edge), scaled(size.1, 4096, edge)),
            false,
        )?
    } else {
        src.clone()
    };
    crate::ocr::white_backing(&mut image);
    let mut boxes = [[0_f64; 4]; 512];
    // SAFETY: The native call is synchronous, reads exactly width*height
    // RGBA pixels and writes at most capacity groups of four doubles.
    let n = unsafe {
        pico_locate(
            image.as_ptr(),
            image.width() as usize,
            image.height() as usize,
            i32::from(kind == Kind::Face),
            boxes.as_mut_ptr().cast(),
            boxes.len(),
        )
    };
    ensure!(n != -3, tr!("检测到超过 512 处，请先分割图片"));
    ensure!(
        n >= 0 && n as usize <= boxes.len(),
        trf!("系统{}检测不可用（{n}）", kind.name())
    );
    let mut areas: Vec<_> = boxes[..n as usize]
        .iter()
        .filter_map(|&b| kind.area(size, b))
        .collect();
    areas.sort_by_key(|r| (r.y, r.x, r.h, r.w));
    areas.dedup();
    Ok(areas)
}
