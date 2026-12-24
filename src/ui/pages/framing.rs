//! A crop in adjusted frame or PDF output coordinates. During selection we draw
//! the whole frame with handles. During playback we clip the same texture.
use super::*;
use crate::canvas::Layout;
use CropCmd as C;
use pico::{crop::Side, pdf_input::Region};

#[derive(Default)]
pub(super) struct Framing {
    pub saved: Option<Region>,
    // Restore the original precision after paging through smaller previews.
    anchor: Option<Region>,
    requested: Option<Arc<(usize, Options, Rect)>>,
    pub(super) detail: Option<Texture>,
    pub draft: Option<Rect>,
    pub layout: Rc<Cell<Layout>>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CropCmd {
    Edit,
    Done,
    Clear,
    Cancel,
    Center(u32, u32),
}
fn cmd(c: C) -> A {
    A::Pages(D::Crop(c))
}
impl Pages {
    pub(super) fn release_detail(&mut self, cx: &mut Cx) {
        self.framing.requested = None;
        if let Some(detail) = self.framing.detail.take() {
            cx.drop_image(detail.data, None);
        }
    }
    // Zoom into the original page, not a small fraction of its 1600px thumbnail.
    // A dropped request cannot overwrite another page or a newer selection.
    pub(in crate::ui) fn refresh_detail(&mut self, cx: &mut Cx) {
        let (w, h) = self.page.size;
        let Some(rect) = self
            .active_crop()
            .filter(|_| !self.file.frames() && self.framing.draft.is_none() && w.max(h) > 1600)
        else {
            self.release_detail(cx);
            return;
        };
        let key = (self.current, self.options, rect);
        if self.framing.requested.as_deref() == Some(&key) {
            return;
        }
        self.release_detail(cx);
        let Book::Pdf(pdf) = self.output_book() else {
            return;
        };
        let req = Arc::new(key);
        self.framing.requested = Some(req.clone());
        let task = cx.background_spawn(async move {
            pdf.page(key.0, key.1, true)
                .ok()
                .map(|p| tasks::texture(&p.image))
        });
        cx.spawn(async move |this, cx| {
            let tex = task.await;
            _ = this.update(cx, |app, cx| {
                if let Some(p) = &mut app.pages
                    && p.framing
                        .requested
                        .as_ref()
                        .is_some_and(|r| Arc::ptr_eq(r, &req))
                {
                    p.framing.detail = tex;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn region(&self) -> Option<Region> {
        let dim = self.page.size;
        if let Some(rect) = self.framing.draft {
            return self
                .framing
                .anchor
                .filter(|r| r.project(dim) == rect)
                .or_else(|| Region::new(rect, dim));
        }
        self.framing
            .saved
            .filter(|r| !self.file.frames() || (self.mode.adjusted() && r.reference() == dim))
    }
    pub(super) fn active_crop(&self) -> Option<Rect> {
        self.region().map(|r| r.project(self.page.size))
    }
    pub(super) fn output_book(&self) -> Book {
        match &self.file {
            Book::Pdf(p) => Book::Pdf(p.clone().with_region(self.region())),
            file => file.clone(),
        }
    }
    pub(super) fn reproject_draft(&mut self, dim: (u32, u32)) {
        if self.framing.draft.is_some() && self.page.size != dim {
            let r = self.region();
            self.framing.anchor = r;
            self.framing.draft = r.map(|r| r.project(dim));
        }
    }
    pub(super) fn output_size(&self) -> (u32, u32) {
        self.active_crop().map_or(self.page.size, |r| (r.w, r.h))
    }
    pub(super) fn crop_action(&mut self, c: C) {
        let dim = self.page.size;
        let full = Rect::full(dim);
        let region = self.region();
        let f = &mut self.framing;
        match c {
            C::Edit => {
                f.anchor = region;
                f.draft = Some(region.map_or(full, |r| r.project(dim)));
            }
            C::Clear => {
                f.saved = None;
                f.draft = None
            }
            C::Cancel => f.draft = None,
            C::Done => {
                if f.draft.take().is_some() {
                    f.saved =
                        region.filter(|s| s.project(s.reference()) != Rect::full(s.reference()));
                }
            }
            C::Center(a, b) => {
                let r = Rect::between((0, 0), (dim.0 - 1, dim.1 - 1), (a, b));
                f.draft = Some(Rect {
                    x: (dim.0 - r.w) / 2,
                    y: (dim.1 - r.h) / 2,
                    ..r
                });
            }
        }
        self.scroll.set_offset(Default::default());
    }
    pub(super) fn crop_summary(&self, cx: &mut Cx) -> Div {
        let chosen = self.active_crop();
        row()
            .justify_between()
            .child(
                button(cmd(C::Edit), cx)
                    .px_0()
                    .child(label(if self.file.frames() {
                        tr!("裁剪画面")
                    } else {
                        tr!("裁剪页面")
                    }))
                    .child(hint(chosen.map_or_else(
                        || tr!("原大").into(),
                        |r| format!("{} × {}", r.w, r.h),
                    )))
                    .child(icon("next", 14.)),
            )
            .when(chosen.is_some(), |d| {
                d.child(button(cmd(C::Clear), cx).child(tr!("清除")))
            })
    }
    pub(super) fn crop_panel(&self, app: &Pico, cx: &mut Cx) -> Div {
        let field = |t, n, cx: &mut Cx| app.field(t, P::Page(n), cx);
        let (w, h) = self.page.size;
        let content = col()
            .p(px(20.))
            .gap(px(13.))
            .child(
                row()
                    .justify_between()
                    .child(label(if self.file.frames() {
                        tr!("裁剪选段")
                    } else {
                        tr!("裁剪页面")
                    }))
                    .child(hint(format!("{w} × {h} px"))),
            )
            .child(tabs(
                [
                    (tr!("原大"), 0, 0),
                    ("1:1", 1, 1),
                    ("4:3", 4, 3),
                    ("16:9", 16, 9),
                    ("9:16", 9, 16),
                ]
                .map(|(name, x, y)| (name, cmd(C::Center(x, y)), false)),
                cx,
            ))
            .child(
                row()
                    .gap(px(10.))
                    .child(field(tr!("宽"), N::CropW, cx))
                    .child(field(tr!("高"), N::CropH, cx)),
            )
            .child(
                row()
                    .gap(px(10.))
                    .child(field("X", N::CropX, cx))
                    .child(field("Y", N::CropY, cx)),
            )
            .child(line())
            .child(hint(tr!(
                "拖动画面选取范围，按住 Shift 拖出方形。拖动边角调整大小。"
            )))
            .child(hint(if self.file.frames() {
                tr!("翻帧检查构图。同一个选框将用于所有帧，裁剪后再按长边上限缩小。")
            } else {
                tr!("翻页检查选框。不同大小的页面按比例裁剪，复制、编辑和导出都使用框内区域。")
            }));
        col()
            .w(px(300.))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(app.scroll_panel("frame-crop", content, cx))
            .child(line())
            .child(
                row()
                    .p(px(16.))
                    .gap(px(10.))
                    .child(button(cmd(C::Cancel), cx).child(tr!("取消")))
                    .child(primary(cmd(C::Done), tr!("完成裁剪"), cx).flex_1()),
            )
    }
    pub(super) fn crop_range(&self, n: N) -> (i32, i32, i32) {
        let (w, h) = self.page.size;
        let r = self.framing.draft.unwrap_or(Rect::full((w, h)));
        let (v, min, max) = match n {
            N::CropX => (r.x, 0, w - r.w),
            N::CropY => (r.y, 0, h - r.h),
            N::CropW => (r.w, 1, w),
            N::CropH => (r.h, 1, h),
            _ => unreachable!(),
        };
        (v as i32, min, max as i32)
    }
    pub(super) fn change_crop(&mut self, n: N, v: u32) {
        let Some(r) = &mut self.framing.draft else {
            return;
        };
        let (w, h) = self.page.size;
        match n {
            N::CropX => r.x = v,
            N::CropY => r.y = v,
            N::CropW => r.w = v.clamp(1, w),
            N::CropH => r.h = v.clamp(1, h),
            _ => unreachable!(),
        }
        *r = r.moved(0, 0, (w, h));
    }
    pub(crate) fn drag_crop(
        &mut self,
        drag: Option<Drag>,
        event: &MouseMoveEvent,
        cx: &mut Cx,
    ) -> bool {
        let Some(r) = &mut self.framing.draft else {
            return false;
        };
        let l = self.framing.layout.get();
        let dim = self.page.size;
        let ratio = if event.modifiers.shift {
            (1, 1)
        } else {
            (0, 0)
        };
        let (x, y) = l.pixel(event.position, dim);
        *r = match drag {
            Some(Drag::Select(a, b, _)) => Rect::between((a, b), (x, y), ratio),
            Some(Drag::MoveRect(old, a, b)) => {
                old.moved(x as i32 - a as i32, y as i32 - b as i32, dim)
            }
            Some(Drag::Pull(old, side)) => {
                let (u, v) = l.edge(event.position, dim);
                old.pull(
                    side,
                    if matches!(side, Side::Left | Side::Right) {
                        u
                    } else {
                        v
                    },
                    dim,
                    ratio,
                )
            }
            _ => return false,
        };
        cx.notify();
        true
    }
}
impl Pico {
    pub(super) fn start_frame_crop(&mut self, e: &MouseDownEvent, cx: &mut Cx) {
        if self.busy.is_some() || !self.commit_field(cx) {
            return;
        }
        let Some(p) = &mut self.pages else { return };
        let Some(r) = p.framing.draft else { return };
        let layout = p.framing.layout.get();
        if layout.scale <= 0. {
            return;
        }
        p.playback = None;
        let at = e.position;
        let (x, y) = layout.pixel(at, p.page.size);
        let corners = r.corners();
        let tolerance = (8. / layout.scale).ceil() as u32;
        self.drag = if let Some(side) = layout.crop_grip(r, at) {
            Some(Drag::Pull(r, side))
        } else if let Some(i) = corners
            .iter()
            .position(|&(u, v)| x.abs_diff(u) <= tolerance && y.abs_diff(v) <= tolerance)
        {
            let (u, v) = corners[(i + 2) % 4];
            Some(Drag::Select(u, v, false))
        } else if !layout.image.contains(&at) {
            None
        } else if r != Rect::full(p.page.size) && r.contains(x, y) {
            Some(Drag::MoveRect(r, x, y))
        } else {
            Some(Drag::Select(x, y, false))
        };
        cx.notify()
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl Pages {
    pub(crate) fn has_crop_detail(&self) -> bool {
        self.framing.detail.is_some()
    }
    pub(crate) fn crop_state(&self) -> (Layout, Option<Rect>) {
        (self.framing.layout.get(), self.active_crop())
    }
}
