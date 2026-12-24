//! Cache one processed image while the batch watermark editor is open.
//! Keep a single worker, discard stale renders, never feed this scaled
//! preview into the actual export or clipboard.
use super::*;
use BatchCommand as B;
use pico::{
    collage::scaled,
    stamp::{Layer, Stamp},
};

#[derive(Default)]
pub(super) struct Live {
    cached: Option<(PathBuf, Arc<RgbaImage>)>,
    requested: Option<Arc<Request>>,
    image: Option<Result<Thumb, String>>,
    working: bool,
    layer: Option<Arc<Layer>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}
#[derive(PartialEq)]
struct Request {
    path: PathBuf,
    stamp: Option<Stamp>,
}

impl Live {
    fn clear_image(&mut self, cx: &mut Cx) {
        self.layer = None;
        if let Some(Ok(old)) = self.image.take() {
            cx.drop_image(old.tex.data, None)
        }
    }
}
fn prepare(src: Source) -> anyhow::Result<Arc<RgbaImage>> {
    let (w, h) = src.pixels.dimensions();
    let side = w.max(h);
    if side <= 1600 {
        return Ok(src.pixels);
    }
    let dim = (scaled(w, 1600, side), scaled(h, 1600, side));
    Ok(Arc::new(pico::edit::resize(&src.pixels, dim, false)?))
}
fn marked(
    src: &Arc<RgbaImage>,
    stamp: Option<&Stamp>,
    cached: Option<Arc<Layer>>,
) -> anyhow::Result<(Thumb, Option<Arc<Layer>>)> {
    let mut layer = None;
    let image = if let Some(stamp) = stamp {
        let shape = if let Some(v) = cached {
            v
        } else {
            Arc::new(stamp.layer(src.dimensions())?)
        };
        let output = shape.composite(src, stamp);
        layer = Some(shape);
        Some(output)
    } else {
        None
    };
    Ok((
        Thumb {
            size: src.dimensions(),
            tex: tasks::texture(image.as_ref().unwrap_or(src)),
            gif: Default::default(),
        },
        layer,
    ))
}
impl BatchView {
    fn sample_stamp(&self) -> anyhow::Result<Option<Stamp>> {
        let Some(s) = self
            .stamp
            .as_ref()
            .filter(|s| self.use_stamp && s.ready() && self.watermark_open)
        else {
            return Ok(None);
        };
        let Some(row) = self.rows.get(self.page) else {
            return Ok(None);
        };
        self.names
            .current()
            .watermark(s, &row.input, self.page)
            .map(Some)
    }
    pub(in crate::ui) fn refresh_stamp(&mut self, cx: &mut Cx) {
        let resolved = self.sample_stamp();
        let live = &mut self.mark_preview;
        let row = self.rows.get(self.page).filter(|_| self.watermark_open);
        let Some(row) = row else {
            live.clear_image(cx);
            live.requested = None;
            live.cached = None;
            return;
        };
        if self.proof.is_some() || self.running || live.working {
            return;
        }
        let stamp = match &resolved {
            Ok(s) => s.as_ref(),
            Err(e) => {
                live.clear_image(cx);
                live.requested = None;
                live.image = Some(Err(e.to_string()));
                return;
            }
        };
        if live
            .requested
            .as_ref()
            .is_some_and(|q| q.path == row.input && q.stamp.as_ref() == stamp)
        {
            return;
        }
        let req = Arc::new(Request {
            path: row.input.clone(),
            stamp: stamp.cloned(),
        });
        if live
            .cached
            .as_ref()
            .is_none_or(|(path, _)| *path != req.path)
        {
            live.clear_image(cx);
            live.cached = None;
        }
        live.working = true;
        live.requested = Some(req.clone());
        let base = live.cached.as_ref().map(|(_, img)| img.clone());
        let layer = live.layer.clone().filter(|l| {
            base.as_ref()
                .zip(stamp)
                .is_some_and(|(img, s)| l.matches(img.dimensions(), s))
        });
        let wait = if layer.is_some() { 12 } else { 85 };
        let edits = self.enabled_steps();
        let plan = self.plan;
        let delay = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(wait));
        cx.spawn(async move |this, cx| {
            delay.await;
            let copy = req.clone();
            let result = cx
                .background_spawn(async move {
                    tasks::guarded(|| {
                        let base = if let Some(img) = base {
                            img
                        } else {
                            prepare(plan.process(&copy.path, &edits, None)?)?
                        };
                        let img = marked(&base, copy.stamp.as_ref(), layer);
                        Ok((base, img))
                    })
                })
                .await;
            _ = this.update(cx, |app, cx| {
                let Some(state) = app.batch.as_mut().or(app.parked_batch.as_mut()) else {
                    return;
                };
                let stamp = state.sample_stamp();
                let live = &mut state.mark_preview;
                live.working = false;
                if !live
                    .requested
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &req))
                {
                    cx.notify();
                    return;
                }
                let result = result.and_then(|(image, thumb)| {
                    live.cached = Some((req.path.clone(), image));
                    thumb
                });
                if state.watermark_open
                    && stamp.is_ok_and(|s| s == req.stamp)
                    && state
                        .rows
                        .get(state.page)
                        .is_some_and(|r| r.input == req.path)
                {
                    live.clear_image(cx);
                    live.image = Some(
                        result
                            .map(|(thumb, layer)| {
                                live.layer = layer;
                                thumb
                            })
                            .map_err(|e| e.to_string()),
                    )
                } else {
                    live.requested = None
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn stamp_preview(&self, cx: &mut Cx) -> Div {
        let n = self.rows.len();
        let i = self.page.min(n - 1);
        let file = self.rows[i]
            .input
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let live = &self.mark_preview;
        let caption = if live.working {
            tr!("正在更新…")
        } else {
            tr!("水印预览")
        };
        let show = row()
            .h(px(56.))
            .flex_none()
            .gap(px(6.))
            .px(px(16.))
            .child(button(A::Batch(B::Page((i + n - 1) % n)), cx).child(tr!("上一张")))
            .child(hint(format!("{} / {n}", i + 1)))
            .child(button(A::Batch(B::Page((i + 1) % n)), cx).child(tr!("下一张")))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_center()
                    .child(file),
            )
            .child(border_button(A::Batch(B::Proof(i)), tr!("导出预览"), cx));
        col().flex_1().min_w_0().h_full().child(show).child(
            col()
                .flex_1()
                .min_h_0()
                .bg(rgb(theme::canvas()))
                .p(px(22.))
                .justify_center()
                .map(|d| match &live.image {
                    Some(Ok(thumb))
                        if live
                            .cached
                            .as_ref()
                            .is_some_and(|(path, _)| *path == self.rows[i].input) =>
                    {
                        d.child(
                            proof::positioned(thumb, Some(caption), Some(live.bounds.clone()))
                                .when(
                                    live.layer.is_some()
                                        && self.use_stamp
                                        && self.stamp.as_ref().is_some_and(|s| !s.tile),
                                    |d| {
                                        d.cursor(CursorStyle::OpenHand).on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|app, event: &MouseDownEvent, _, cx| {
                                                app.position_batch_stamp(event.position, None, cx)
                                            }),
                                        )
                                    },
                                ),
                        )
                    }
                    Some(Err(e)) => d.child(hint(e.clone()).text_center()),
                    _ => d.child(hint(tr!("正在读取样图…")).text_center()),
                }),
        )
    }
}

impl Pico {
    pub(crate) fn position_batch_stamp(
        &mut self,
        pos: Point<Pixels>,
        drag: Option<(i32, i32)>,
        cx: &mut Cx,
    ) {
        if self.busy.is_some() || !self.commit_field(cx) {
            return;
        }
        self.entry.blur();
        let Some(state) = self.batch.as_mut() else {
            return;
        };
        if !state.watermark_open || !state.use_stamp || state.running || state.proof.is_some() {
            return;
        }
        let live = &state.mark_preview;
        let Some((path, base)) = &live.cached else {
            return;
        };
        if !state
            .rows
            .get(state.page)
            .is_some_and(|row| row.input == *path)
        {
            return;
        }
        let dim = base.dimensions();
        let area = live.bounds.get();
        if area.size.width <= px(0.)
            || area.size.height <= px(0.)
            || (drag.is_none() && !area.contains(&pos))
        {
            return;
        }
        let Ok(Some(ref stamp)) = state.sample_stamp() else {
            return;
        };
        let Some(place) = stamp.placement(dim, live.layer.as_deref()) else {
            return;
        };
        let r = place.bounds(stamp);
        let at = pos - area.origin;
        let x = (at.x / area.size.width * dim.0 as f32).floor() as i32;
        let y = (at.y / area.size.height * dim.1 as f32).floor() as i32;
        let (dx, dy) = drag.unwrap_or_else(|| {
            if r.contains(x as u32, y as u32) {
                (x - r.x as i32, y - r.y as i32)
            } else {
                ((r.w / 2) as i32, (r.h / 2) as i32)
            }
        });
        self.drag = Some(Drag::BatchStamp(dx, dy));
        place.place(state.edit_stamp(), x - dx, y - dy);
        cx.notify()
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl BatchView {
    pub(crate) fn stamp_sample(&self) -> (Bounds<Pixels>, (u32, u32)) {
        assert!(!self.mark_preview.working);
        let expected = &self.sample_stamp().unwrap().unwrap();
        let thumb = self.mark_preview.image.as_ref().unwrap().as_ref().unwrap();
        assert!(
            self.mark_preview
                .layer
                .as_ref()
                .unwrap()
                .matches(thumb.size, expected)
        );
        (self.mark_preview.bounds.get(), thumb.size)
    }
}
