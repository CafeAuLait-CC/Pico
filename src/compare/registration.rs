//! One immutable offset per preview revision. Dragging and arrow repeats
//! can skip intermediate offsets without computing any distance maps.
use super::*;
use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
pub struct Registration {
    pixels: Arc<RgbaImage>,
    svg: Option<Arc<Vec<u8>>>,
    offset: Option<(i32, i32)>,
    prepared: OnceLock<Result<Comparison, String>>,
}
impl Registration {
    pub fn new(src: Source) -> Self {
        Self {
            pixels: src.pixels,
            svg: src.svg,
            offset: None,
            prepared: OnceLock::new(),
        }
    }
    pub fn estimate(&self, base: &RgbaImage) -> Result<(i32, i32)> {
        super::estimate(base, &self.pixels)
    }
    pub fn native(&self) -> (u32, u32) {
        self.pixels.dimensions()
    }
    pub fn offset(&self) -> Option<(i32, i32)> {
        self.offset
    }
    pub fn positioned(&self, offset: Option<(i32, i32)>) -> Self {
        Self {
            pixels: self.pixels.clone(),
            svg: self.svg.clone(),
            offset,
            prepared: OnceLock::new(),
        }
    }
    pub fn cached(&self) -> Option<&Comparison> {
        self.prepared.get()?.as_ref().ok()
    }
    pub fn resolve(&self, base: &RgbaImage) -> Result<&Comparison> {
        self.prepared
            .get_or_init(|| {
                let source = Source {
                    pixels: self.pixels.clone(),
                    svg: self.svg.clone(),
                };
                Comparison::aligned(base, source, self.offset).map_err(|e| format!("{e:#}"))
            })
            .as_ref()
            .map_err(|msg| anyhow::anyhow!("{msg}"))
    }
    pub fn render(&self, base: &RgbaImage, mode: Mode, threshold: u8) -> Result<RgbaImage> {
        self.resolve(base)?.render(base, mode, threshold)
    }
}

pub(super) fn align(
    size: (u32, u32),
    reference: Source,
    offset: Option<(i32, i32)>,
) -> Result<(Arc<RgbaImage>, Rect)> {
    let native = reference.pixels.dimensions();
    if size == native && offset.unwrap_or_default() == (0, 0) {
        return Ok((reference.pixels, Rect::full(size)));
    }
    let Some((x, y)) = offset else {
        return Ok((
            reference.edited(Edit::Resize(size, false))?.pixels,
            Rect::full(size),
        ));
    };
    let axis = |pos: i32, span: u32, outer: u32| {
        let start = pos.max(0) as u32;
        let end = pos.saturating_add(span as i32).max(0) as u32;
        (start, end.min(outer).saturating_sub(start))
    };
    let (left, w) = axis(x, native.0, size.0);
    let (top, h) = axis(y, native.1, size.1);
    ensure!(w > 0 && h > 0, tr!("参考图与画面没有重叠"));
    let mut out = RgbaImage::new(size.0, size.1);
    image::imageops::replace(&mut out, reference.pixels.as_ref(), x.into(), y.into());
    Ok((
        Arc::new(out),
        Rect {
            x: left,
            y: top,
            w,
            h,
        },
    ))
}
