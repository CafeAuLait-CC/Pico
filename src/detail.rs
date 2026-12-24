//! Keep the overview light. When zoom exceeds its resolution, upload only
//! intersecting source tiles. A one-pixel gutter gives linear filtering the
//! real neighboring samples at seams. The comparison halves share this cache.
use super::*;
mod proof;
pub(crate) mod vector;
pub(crate) use proof::Proof;
use std::collections::HashMap;

const EDGE: u32 = 1024;

#[derive(Clone)]
pub struct Layer {
    pub tex: Texture,
    pub pixels: Arc<RgbaImage>,
    pub svg: Option<Arc<Vec<u8>>>,
}

#[derive(Default)]
pub struct Tiles {
    drawn: std::collections::HashSet<(usize, u32, u32)>,
    frames: HashMap<(usize, u32, u32), Arc<RenderImage>>,
}

pub(crate) fn visible(
    area: Bounds<Pixels>,
    image: Bounds<Pixels>,
    (w, h): (u32, u32),
) -> Option<Rect> {
    let b = area.intersect(&image);
    if b.size.width <= px(0.) || b.size.height <= px(0.) {
        return None;
    }
    let start = b.origin - image.origin;
    let limit = b.bottom_right() - image.origin;
    let scale = |x: Pixels, y: Pixels| {
        (
            x / image.size.width * w as f32,
            y / image.size.height * h as f32,
        )
    };
    let (x, y) = scale(start.x, start.y);
    let (u, v) = scale(limit.x, limit.y);
    let (x, y) = (x as u32, y as u32);
    let w = (u.ceil() as u32).min(w).saturating_sub(x);
    let h = (v.ceil() as u32).min(h).saturating_sub(y);
    (w > 0 && h > 0).then_some(Rect { x, y, w, h })
}

struct Surface {
    origin: Point<Pixels>,
    scale: Point<f32>,
    device: f32,
}
impl Surface {
    fn pos(&self, x: u32, y: u32) -> Point<Pixels> {
        let p = self.origin + point(px(x as f32 * self.scale.x), px(y as f32 * self.scale.y));
        let snap = |a: Pixels| px((f32::from(a) * self.device).round() / self.device);
        point(snap(p.x), snap(p.y))
    }
    fn box_at(&self, x: u32, y: u32, u: u32, v: u32) -> Bounds<Pixels> {
        Bounds::from_corners(self.pos(x, y), self.pos(u, v))
    }
}

impl Tiles {
    pub fn paint(
        &mut self,
        window: &mut Window,
        area: Bounds<Pixels>,
        image: Bounds<Pixels>,
        layer: Layer,
        grid: bool,
    ) {
        let Layer { tex, pixels, .. } = layer;
        let (w, h) = pixels.dimensions();
        let Some(crop) = visible(area, image, (w, h)) else {
            return;
        };
        let device = window.scale_factor();
        let s = f32::from(image.size.width) / w as f32;
        let surface = Surface {
            origin: image.origin,
            scale: point(s, f32::from(image.size.height) / h as f32),
            device,
        };
        if (s >= 7. || (s >= 2. && w.max(h) <= 128)) && crop.w * crop.h <= 24000 {
            for y in crop.y..crop.y + crop.h {
                for x in crop.x..crop.x + crop.w {
                    let [r, g, b, a] = pixels[(x, y)].0;
                    if a == 0 {
                        continue;
                    }
                    let bnd = surface.box_at(x, y, x + 1, y + 1);
                    window.paint_quad(fill(bnd, rgba(u32::from_be_bytes([r, g, b, a]))));
                }
            }
            if grid {
                let color = rgba(0x77777a50);
                let stroke = px(1. / device);
                for x in crop.x..=crop.x + crop.w {
                    let o = surface.pos(x, crop.y);
                    let height = surface.pos(x, crop.y + crop.h).y - o.y;
                    window.paint_quad(fill(Bounds::new(o, size(stroke, height)), color))
                }
                for y in crop.y..=crop.y + crop.h {
                    let o = surface.pos(crop.x, y);
                    let width = surface.pos(crop.x + crop.w, y).x - o.x;
                    window.paint_quad(fill(Bounds::new(o, size(width, stroke)), color))
                }
            }
            return;
        }
        let max_edge = w.max(h);
        if max_edge <= 4096
            || s * device * max_edge as f32 <= 4096.
            || u64::from(crop.w) * u64::from(crop.h) > 16_000_000
        {
            _ = window.paint_image(image, image, Corners::default(), tex.data, 0, false);
            return;
        }
        let id = tex.data.id.0;
        for y in crop.y / EDGE..=(crop.y + crop.h - 1) / EDGE {
            for x in crop.x / EDGE..=(crop.x + crop.w - 1) / EDGE {
                let (i, j) = (x * EDGE, y * EDGE);
                let (u, v) = ((i + EDGE).min(w), (j + EDGE).min(h));
                let (l, t, r, b) = (
                    i.saturating_sub(1),
                    j.saturating_sub(1),
                    (u + 1).min(w),
                    (v + 1).min(h),
                );
                let key = (id, x, y);
                self.drawn.insert(key);
                let data = self
                    .frames
                    .entry(key)
                    .or_insert_with(|| {
                        let tile = image::imageops::crop_imm(pixels.as_ref(), l, t, r - l, b - t)
                            .to_image();
                        tasks::upload(tile)
                    })
                    .clone();
                let bounds = surface.box_at(i, j, u, v);
                let gutter = surface.box_at(l, t, r, b);
                window.with_content_mask(Some(ContentMask { bounds }), |w| {
                    _ = w.paint_image(gutter, gutter, Corners::default(), data, 0, false);
                });
            }
        }
    }

    pub fn finish(&mut self, window: &mut Window) {
        self.frames.retain(|key, data| {
            if self.drawn.contains(key) {
                return true;
            }
            _ = window.drop_image(data.clone());
            false
        });
        self.drawn.clear();
    }
}

pub struct Probe {
    pub position: Point<Pixels>,
    pub x: u32,
    pub y: u32,
    pub source: Arc<RgbaImage>,
    pub sample: [u8; 4],
    pub area: Rect,
}
impl Probe {
    pub fn code(&self) -> String {
        ui::swatches::code(self.sample)
    }
    pub fn caption(&self) -> String {
        let [r, g, b, a] = self.sample;
        format!(
            "{}    RGB {r} {g} {b}    A {a}    ({}, {})",
            self.code(),
            self.x,
            self.y
        )
    }
    pub fn paint(&self, window: &mut Window, area: Bounds<Pixels>) {
        let edge = px(99.);
        let offset = px(20.);
        let place = |v: Pixels, limit: Pixels| {
            if v + edge + offset <= limit {
                v + offset
            } else {
                v - edge - offset
            }
        };
        let origin = point(
            place(self.position.x, area.right()),
            place(self.position.y, area.bottom()),
        );
        let target = Bounds::new(origin, size(edge, edge));
        window.paint_quad(fill(target.dilate(px(4.)), rgba(0x18181ad9)).corner_radii(px(5.)));
        for y in 0..9 {
            for x in 0..9 {
                let p = origin + point(px(x as f32 * 11.), px(y as f32 * 11.));
                let bnd = Bounds::new(p, size(px(11.), px(11.)));
                let u = self.x.wrapping_add_signed(x - 4);
                let v = self.y.wrapping_add_signed(y - 4);
                if let Some(c) = self.source.get_pixel_checked(u, v) {
                    if c[3] < 255 {
                        window.paint_quad(fill(
                            bnd,
                            rgb(if (x + y) % 2 == 0 { 0xfcfcfc } else { 0xdadadd }),
                        ));
                    }
                    window.paint_quad(fill(bnd, rgba(u32::from_be_bytes(c.0))));
                }
            }
        }
        let Rect { x, y, w, h } = self.area;
        let start = origin
            + point(
                px((x + 4 - self.x) as f32 * 11.),
                px((y + 4 - self.y) as f32 * 11.),
            );
        let bnd = Bounds::new(start, size(px(w as f32 * 11.), px(h as f32 * 11.)));
        window.paint_quad(outline(bnd, rgb(0x121212), BorderStyle::Solid));
        window.paint_quad(outline(
            bnd.dilate(px(-1.)),
            rgb(0xffffff),
            BorderStyle::Solid,
        ));
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl Tiles {
    pub fn count(&self) -> usize {
        self.frames.len()
    }
}
