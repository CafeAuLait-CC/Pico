//! Render magnified SVG artwork at screen resolution. During continuous
//! gestures use the normal pixel layer, replacing it only on an exact
//! viewport match. At most one worker per window, one result per split side.
use super::*;
use std::time::Duration;

#[derive(PartialEq, Clone, Copy)]
struct Key {
    image: usize,
    canvas: (u32, u32),
    rect: Rect,
    screen: (u32, u32),
}
#[derive(Clone)]
struct Request {
    key: Key,
    bytes: Arc<Vec<u8>>,
}
#[derive(Clone)]
struct Frame {
    key: Key,
    // Remember failed requests too, so a bad SVG cannot loop on redraw.
    data: Option<Arc<RenderImage>>,
}
#[derive(Default)]
pub(crate) struct View {
    pub pixels: bool,
    requests: Vec<Request>,
    frames: Vec<Frame>,
    running: bool,
}
pub(crate) struct Pass {
    editor: WeakEntity<Pico>,
    last: Vec<Key>,
    frames: Vec<Frame>,
    requests: Vec<Request>,
}
impl View {
    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn active(&self) -> Vec<usize> {
        self.frames
            .iter()
            .filter(|f| f.data.is_some())
            .map(|f| f.key.image)
            .collect()
    }

    pub(crate) fn sample(
        &self,
        layout: crate::canvas::Layout,
        id: usize,
        at: Point<Pixels>,
    ) -> Option<[u8; 4]> {
        let frame = self.frames.iter().find(|f| f.key.image == id)?;
        let Key {
            rect: r,
            canvas,
            screen: (w, h),
            ..
        } = frame.key;
        let image = layout.image;
        let region = Surface {
            origin: image.origin,
            scale: point(
                f32::from(image.size.width) / canvas.0 as f32,
                f32::from(image.size.height) / canvas.1 as f32,
            ),
            device: layout.device_scale,
        }
        .box_at(r.x, r.y, r.x + r.w, r.y + r.h);
        if !region.contains(&at) {
            return None;
        }
        let offset = at - region.origin;
        let x = ((offset.x / region.size.width * w as f32) as u32).min(w - 1);
        let y = ((offset.y / region.size.height * h as f32) as u32).min(h - 1);
        let &[b, g, r, a] = frame
            .data
            .as_ref()?
            .as_bytes(0)?
            .as_chunks::<4>()
            .0
            .get((y * w + x) as usize)?;
        Some([r, g, b, a])
    }
}

impl Pico {
    pub(crate) fn shows_vector(&self) -> bool {
        let Some(doc) = self.doc.as_ref() else {
            return false;
        };
        let (right, left) = if let Some(p) = &self.preview {
            (&p.image, &doc.current.image)
        } else {
            (&doc.current.image, &doc.original)
        };
        !self.proof_active()
            && ((!self.before || self.split.is_some()) && right.svg.is_some()
                || self.before && left.svg.is_some())
    }

    pub(crate) fn vector_pass(&self, cx: &Context<Self>) -> Pass {
        Pass {
            editor: cx.weak_entity(),
            last: self
                .vector_view
                .requests
                .iter()
                .map(|item| item.key)
                .collect(),
            frames: self.vector_view.frames.clone(),
            requests: vec![],
        }
    }

    fn request_views(&mut self, requests: Vec<Request>, cx: &mut Context<Self>) {
        let state = &mut self.vector_view;
        state.requests = requests;
        state.frames.retain(|frame| {
            let keep = state.requests.iter().any(|r| r.key == frame.key);
            if !keep && let Some(data) = &frame.data {
                cx.drop_image(data.clone(), None)
            }
            keep
        });
        if state.running || state.requests.len() == state.frames.len() {
            return;
        }
        state.running = true;
        let delay = cx.background_executor().timer(Duration::from_millis(55));
        cx.spawn(async move |this, cx| {
            delay.await;
            loop {
                let Ok(Some(r)) = this.update(cx, |app, _| {
                    let state = &mut app.vector_view;
                    let next = state
                        .requests
                        .iter()
                        .find(|v| !state.frames.iter().any(|f| f.key == v.key))
                        .cloned();
                    if next.is_none() {
                        state.running = false
                    }
                    next
                }) else {
                    break;
                };
                let key = r.key;
                let data = cx
                    .background_spawn(async move {
                        tasks::guarded(|| {
                            let pixels = files::raster_part(
                                &r.bytes,
                                Some(key.screen),
                                Some((key.canvas, key.rect)),
                            )?;
                            Ok(tasks::upload(pixels))
                        })
                        .ok()
                    })
                    .await;
                if this
                    .update(cx, move |app, cx| {
                        let state = &mut app.vector_view;
                        if state.requests.iter().any(|r| r.key == key) {
                            state.frames.push(Frame { key, data });
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
}
impl Pass {
    pub(crate) fn paint(
        &mut self,
        window: &mut Window,
        area: Bounds<Pixels>,
        image: Bounds<Pixels>,
        layer: &Layer,
    ) -> bool {
        let Some(bytes) = &layer.svg else {
            return false;
        };
        let canvas = layer.pixels.dimensions();
        let scale = point(
            f32::from(image.size.width) / canvas.0 as f32,
            f32::from(image.size.height) / canvas.1 as f32,
        );
        let device = window.scale_factor();
        if scale.x.max(scale.y) * device <= 1.05 {
            return false;
        }
        let Some(mut rect) = visible(area, image, canvas) else {
            return false;
        };
        // Add a small gutter around the clip for antialiasing and filters.
        let right = (rect.x + rect.w + 4).min(canvas.0);
        let bottom = (rect.y + rect.h + 4).min(canvas.1);
        rect.x = rect.x.saturating_sub(4);
        rect.y = rect.y.saturating_sub(4);
        rect.w = right - rect.x;
        rect.h = bottom - rect.y;
        let surface = Surface {
            origin: image.origin,
            scale,
            device,
        };
        let region = surface.box_at(rect.x, rect.y, right, bottom);
        let w = f32::from(region.size.width) * device;
        let h = f32::from(region.size.height) * device;
        let factor = 1f32
            .min(4096. / w.max(h))
            .min((10_000_000. / (w * h)).sqrt());
        let screen = (
            (w * factor).round().max(1.) as u32,
            (h * factor).round().max(1.) as u32,
        );
        let key = Key {
            image: layer.tex.data.id.0,
            canvas,
            rect,
            screen,
        };
        if !self.requests.iter().any(|r| r.key == key) {
            self.requests.push(Request {
                key,
                bytes: bytes.clone(),
            });
        }
        let Some(data) = self
            .frames
            .iter()
            .find(|f| f.key == key)
            .and_then(|f| f.data.clone())
        else {
            return false;
        };
        window
            .paint_image(region, region, Corners::default(), data, 0, false)
            .is_ok()
    }
    pub(crate) fn finish(self, cx: &mut App) {
        if self
            .last
            .iter()
            .copied()
            .eq(self.requests.iter().map(|r| r.key))
        {
            return;
        }
        cx.defer(move |cx| {
            _ = self
                .editor
                .update(cx, |app, cx| app.request_views(self.requests, cx))
        });
    }
}
