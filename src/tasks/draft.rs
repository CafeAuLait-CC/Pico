//! Interactive display only. These pixels are never a Source or a Preview,
//! so copying, applying and exporting cannot accidentally downsample a file.
use super::*;
use pico::vector::Repaint;

#[derive(Clone)]
pub(crate) struct Frame {
    pub data: Arc<RenderImage>,
    pub rect: Rect,
    canvas: (u32, u32),
}
impl Frame {
    pub(crate) fn bounds(
        &self,
        area: Bounds<Pixels>,
        image: Bounds<Pixels>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.rect;
        let v = detail::visible(area, image, self.canvas)?;
        if v.x < r.x || v.y < r.y || v.x + v.w > r.x + r.w || v.y + v.h > r.y + r.h {
            return None;
        }
        let pos = |x: u32, y: u32| {
            image.origin
                + point(
                    image.size.width * (x as f32 / self.canvas.0 as f32),
                    image.size.height * (y as f32 / self.canvas.1 as f32),
                )
        };
        Some(Bounds::from_corners(
            pos(r.x, r.y),
            pos(r.x + r.w, r.y + r.h),
        ))
    }
}
enum Pass {
    Vector(Repaint),
    Raster(Arc<RgbaImage>, Filter),
}
enum Filter {
    Key(Key, Option<MaskView>),
    Remap(pico::remap::Palette, Option<MaskView>),
    Tone(Tone),
    Duotone(pico::filters::Duotone),
    Grade(pico::grade::Grade, pico::grade::Profile),
}
impl Filter {
    fn samples_pixels(&self) -> bool {
        matches!(self, Self::Key(..) | Self::Remap(..))
    }
    fn apply(self, proxy: &RgbaImage) -> Result<RgbaImage> {
        let (mut out, display) = match self {
            Self::Tone(t) => return Ok(t.apply(proxy)),
            Self::Duotone(d) => return Ok(d.apply(proxy)),
            Self::Grade(g, input) => return g.apply_measured(proxy, input),
            Self::Key(k, display) => (k.apply(proxy, display.is_some()), display),
            Self::Remap(r, display) => (r.apply(proxy, display.is_some()), display),
        };
        if let Some(tint) = display.and_then(MaskView::tint) {
            pico::mask::tint(proxy, &mut out, tint)?;
        }
        Ok(out)
    }
}
struct Proxy {
    nearest: bool,
    origin: std::sync::Weak<RgbaImage>,
    rect: Rect,
    image: RgbaImage,
}
struct Request {
    rect: Rect,
    canvas: (u32, u32),
    size: (u32, u32),
    pass: Pass,
}
impl Request {
    fn render(self, mut cache: Option<Proxy>) -> Result<(Frame, Option<Proxy>)> {
        let canvas = self.canvas;
        let rect = self.rect;
        let size = self.size;
        let img = match self.pass {
            Pass::Vector(paints) => paints.preview_region(size, canvas, rect)?,
            Pass::Raster(src, filter) => {
                // Interpolating before exact colour matching creates
                // intermediate colours that the source never contained.
                let nearest = filter.samples_pixels();
                let origin = Arc::downgrade(&src);
                if !cache.as_ref().is_some_and(|p| {
                    p.nearest == nearest
                        && p.rect == rect
                        && p.image.dimensions() == size
                        && p.origin.ptr_eq(&origin)
                }) {
                    cache = Some(Proxy {
                        nearest,
                        origin,
                        rect,
                        image: rect.resampled(&src, size, nearest)?,
                    });
                }
                let proxy = &cache.as_ref().unwrap().image;
                filter.apply(proxy)?
            }
        };
        Ok((
            Frame {
                rect,
                canvas,
                data: upload(img),
            },
            cache,
        ))
    }
}
#[derive(Default)]
pub(crate) struct Draft {
    pub(crate) data: Option<Frame>,
    pending: Option<Request>,
    // One display-sized crop per editor, never a reference to the full source.
    proxy: Option<Proxy>,
    generation: u64,
    running: bool,
}
impl Draft {
    pub(super) fn active(&self) -> bool {
        self.running || self.data.is_some()
    }
    pub(crate) fn reset(&mut self, cx: &mut Context<Pico>) {
        self.proxy = None;
        self.clear(cx);
    }
    pub(crate) fn clear(&mut self, cx: &mut Context<Pico>) {
        self.generation += 1;
        self.pending = None;
        if let Some(data) = self.data.take() {
            cx.drop_image(data.data, None);
        }
    }
}
impl Pico {
    pub(crate) fn preview_drag(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let display = self.mask.then_some(self.settings.mask_view);
        let pass = match self.pending.as_ref() {
            Some(Edit::Key(k)) if k.pointwise(self.mask) => self.doc.as_ref().map(|doc| {
                Pass::Raster(doc.current.image.pixels.clone(), Filter::Key(*k, display))
            }),
            Some(Edit::Remap(p)) => self.doc.as_ref().map(|doc| {
                Pass::Raster(
                    doc.current.image.pixels.clone(),
                    Filter::Remap(p.clone(), display),
                )
            }),
            _ if self.mask => None,
            Some(Edit::Repaint(p)) => Some(Pass::Vector(p.clone())),
            Some(Edit::Tone(t)) => self
                .doc
                .as_ref()
                .map(|doc| Pass::Raster(doc.current.image.pixels.clone(), Filter::Tone(*t))),
            Some(Edit::Grade(g)) => {
                self.doc
                    .as_ref()
                    .zip(self.settings.grade_input)
                    .map(|(doc, input)| {
                        Pass::Raster(doc.current.image.pixels.clone(), Filter::Grade(*g, input))
                    })
            }
            Some(Edit::Duotone(d)) => self
                .doc
                .as_ref()
                .map(|doc| Pass::Raster(doc.current.image.pixels.clone(), Filter::Duotone(*d))),
            _ => None,
        };
        if let Some(pass) = pass
            && matches!(
                self.drag,
                Some(Drag::Tolerance(..) | Drag::Slider(..) | Drag::ColorMap(..) | Drag::Curve(..))
            )
            && !self.pixel_grid
            && w * h > 2_000_000
        {
            let layout = self.layout.get();
            let mut rect = detail::visible(layout.viewport, layout.image, (w, h))
                .unwrap_or_else(|| Rect::full((w, h)));
            let right = (rect.x + rect.w + 6).min(w);
            let bottom = (rect.y + rect.h + 6).min(h);
            rect.x = rect.x.saturating_sub(6);
            rect.y = rect.y.saturating_sub(6);
            rect.w = right - rect.x;
            rect.h = bottom - rect.y;
            let long = rect.w.max(rect.h) as f32;
            let edge = (long * layout.scale * layout.device_scale).clamp(720., 1440.);
            // SVG can be sampled at display resolution even above 100%.
            // A raster draft never needs more pixels than the source region.
            let edge = if matches!(pass, Pass::Vector(_)) {
                edge
            } else {
                edge.min(long)
            };
            let scale = |n: u32| (n as f32 * edge / long).round().max(1.) as u32;
            self.draft.pending = Some(Request {
                pass,
                rect,
                canvas: (w, h),
                size: (scale(rect.w), scale(rect.h)),
            });
            self.next_draft(cx);
        } else {
            self.draft.clear(cx)
        }
    }
    fn next_draft(&mut self, cx: &mut Context<Self>) {
        if self.draft.running {
            return;
        }
        let Some(r) = self.draft.pending.take() else {
            return;
        };
        self.draft.running = true;
        let generation = self.draft.generation;
        let cached = self.draft.proxy.take();
        let task = cx.background_spawn(async move { guarded(|| r.render(cached)) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            _ = this.update(cx, |app, cx| {
                app.draft.running = false;
                if app.draft.generation == generation
                    && let Ok((data, cache)) = result
                {
                    app.draft.proxy = cache;
                    if let Some(old) = app.draft.data.replace(data) {
                        cx.drop_image(old.data, None);
                    }
                    cx.notify();
                }
                app.next_draft(cx)
            });
        })
        .detach();
    }
}
