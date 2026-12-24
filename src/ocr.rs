//! Offline text recognition on an optional region. Results retain document
//! coordinates for the overlay even when a large source has been resampled.
mod find;
mod table;
use crate::edit::Rect;
use anyhow::Result;
pub use find::Find;
use image::RgbaImage;
pub use table::{Table, TableState};

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    Auto,
    Chinese,
    English,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub area: Rect,
    pub text: String,
}

#[cfg(target_os = "macos")]
pub fn recognize(
    src: &RgbaImage,
    roi: Rect,
    language: Language,
    correct: bool,
) -> Result<Vec<Line>> {
    let lines = detect(src, roi, Some((language, correct)))?;
    anyhow::ensure!(!lines.is_empty(), tr!("没找到文字，请扩大选区或更换语言"));
    Ok(lines)
}

#[cfg(target_os = "macos")]
pub fn codes(src: &RgbaImage, roi: Rect) -> Result<Vec<Line>> {
    detect(src, roi, None)
}
#[cfg(not(target_os = "macos"))]
pub fn codes(_src: &RgbaImage, _roi: Rect) -> Result<Vec<Line>> {
    anyhow::bail!(tr!("条码识别需要 macOS"))
}

#[cfg(target_os = "macos")]
fn detect(src: &RgbaImage, roi: Rect, text_options: Option<(Language, bool)>) -> Result<Vec<Line>> {
    use crate::{
        collage::scaled,
        edit::{check_size, resize},
    };
    use anyhow::ensure;
    use std::ffi::c_void;

    type Append = unsafe extern "C" fn(*mut c_void, *const u8, usize, f64, f64, f64, f64);
    unsafe extern "C" {
        fn pico_read_codes(
            rgba: *const u8,
            w: usize,
            h: usize,
            output: *mut c_void,
            append: Append,
        ) -> i32;
        fn pico_read_text(
            rgba: *const u8,
            w: usize,
            h: usize,
            language: i32,
            correction: i32,
            output: *mut c_void,
            append: Append,
        ) -> i32;
    }
    struct Lines {
        codes: bool,
        roi: Rect,
        lines: Vec<Line>,
    }
    unsafe extern "C" fn append(
        output: *mut c_void,
        text: *const u8,
        len: usize,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    ) {
        // SAFETY: The bridge calls synchronously, sequentially, and keeps
        // NSData alive through this callback. No borrowed bytes are retained.
        let result = unsafe { &mut *output.cast::<Lines>() };
        let bytes = unsafe { std::slice::from_raw_parts(text, len) };
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        let text = if result.codes { text } else { text.trim() };
        if text.is_empty() || text.contains('\0') {
            return;
        }
        let r = result.roi;
        let rect = |start: f64, end: f64, size: u32| {
            let a = ((start * size as f64).floor() as u32).min(size - 1);
            let b = ((end * size as f64).ceil() as u32).clamp(a + 1, size);
            (a, b - a)
        };
        let (x, w) = rect(left, right, r.w);
        let (y, h) = rect(top, bottom, r.h);
        result.lines.push(Line {
            text: text.to_owned(),
            area: Rect {
                x: x + r.x,
                y: y + r.y,
                w,
                h,
            },
        });
    }

    check_size(src.dimensions())?;
    let mut img = roi.crop(src)?;
    let edge = roi.w.max(roi.h);
    ensure!(roi.w.min(roi.h) >= 8, tr!("选区太小，请扩大识别范围"));
    if edge > 4096 {
        img = resize(
            &img,
            (scaled(roi.w, 4096, edge), scaled(roi.h, 4096, edge)),
            false,
        )?;
    }
    white_backing(&mut img);
    let mut result = Lines {
        codes: text_options.is_none(),
        roi,
        lines: Vec::new(),
    };
    let output = std::ptr::from_mut(&mut result).cast();
    let Some((language, correct)) = text_options else {
        // SAFETY: synchronous call with a live RGBA buffer and a local
        // accumulator. The callback copies every payload before returning.
        let status = unsafe {
            pico_read_codes(
                img.as_ptr(),
                img.width() as usize,
                img.height() as usize,
                output,
                append,
            )
        };
        ensure!(status != 4, tr!("条码太多，请缩小识别范围"));
        ensure!(status == 0, trf!("系统条码识别暂不可用（{status}）"));
        ensure!(
            !result.lines.is_empty(),
            tr!("未发现可读取的条码文字，请保留完整图案与白边")
        );
        result.lines.sort_by_key(|line| (line.area.y, line.area.x));
        return Ok(result.lines);
    };
    let lang = match language {
        Language::Auto => 0,
        Language::Chinese => 1,
        Language::English => 2,
    };
    // SAFETY: img owns the contiguous RGBA8 buffer throughout the request.
    // The output lives on this stack until the synchronous bridge returns.
    let status = unsafe {
        pico_read_text(
            img.as_ptr(),
            img.width() as usize,
            img.height() as usize,
            lang,
            i32::from(correct),
            output,
            append,
        )
    };
    ensure!(status == 0, trf!("系统文字识别暂不可用（{status}）"));
    Ok(result.lines)
}

#[cfg(not(target_os = "macos"))]
pub fn recognize(
    _src: &RgbaImage,
    _roi: Rect,
    _language: Language,
    _correct: bool,
) -> Result<Vec<Line>> {
    anyhow::bail!(tr!("文字识别需要 macOS"))
}

#[cfg(target_os = "macos")]
pub(crate) fn white_backing(img: &mut RgbaImage) {
    // Transparent areas in screenshots should not contribute hidden text.
    for p in img.pixels_mut() {
        let a = u32::from(p[3]);
        if a == 255 {
            continue;
        }
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

/// Pages with no detections are valid, but a Vision failure must abort
/// export rather than silently create an incomplete searchable document.
pub(crate) fn page(src: &RgbaImage, language: Language) -> Result<Vec<Line>> {
    if src.width().min(src.height()) < 8 {
        return Ok(Vec::new());
    }
    let area = Rect::full(src.dimensions());
    #[cfg(target_os = "macos")]
    {
        detect(src, area, Some((language, false)))
    }
    #[cfg(not(target_os = "macos"))]
    {
        recognize(src, area, language, false)
    }
}
