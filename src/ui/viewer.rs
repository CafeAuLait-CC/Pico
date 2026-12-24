//! A read-only canvas. Keep the editing viewport parked while inspecting
//! the current result. A folder change gets its own fit instead.
use super::*;
mod strip;

pub(crate) struct Viewer {
    strip: Option<strip::Strip>,
    original: std::sync::Weak<RgbaImage>,
    zoom: f32,
    read: Option<canvas::Reading>,
    pan: Point<Pixels>,
    before: bool,
    split: Option<f32>,
}

impl Pico {
    pub(crate) fn viewing(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.pages.is_some() {
            return false;
        }
        self.viewer.is_some() && self.qr.is_none() && self.blank.is_none() && self.batch.is_none()
    }
    fn leave_viewer(&mut self, cx: &mut Cx) {
        let Some(mut v) = self.viewer.take() else {
            return;
        };
        if let Some(s) = &mut v.strip {
            s.clear(cx)
        }
        self.drag = None;
        if self
            .doc
            .as_ref()
            .is_some_and(|d| v.original.ptr_eq(&Arc::downgrade(&d.original.pixels)))
        {
            self.zoom = v.zoom;
            self.read_view = v.read;
            self.pan = v.pan;
            self.before = v.before;
            self.split = v.split;
        } else {
            self.before = false;
            self.split = None;
            self.fit()
        }
    }
    pub(crate) fn viewer_command(&mut self, a: A, cx: &mut Cx) -> bool {
        if a == A::Viewer && self.viewer.is_none() {
            let Some(doc) = &self.doc else { return false };
            self.viewer = Some(Viewer {
                strip: None,
                original: Arc::downgrade(&doc.original.pixels),
                zoom: self.zoom,
                read: self.read_view,
                pan: self.pan,
                before: self.before,
                split: self.split,
            });
            self.drag = None;
            self.info = None;
            self.inspect = false;
            self.pick_target = false;
            self.before = false;
            self.split = None;
            self.fit();
            self.note.clear();
            self.error = false;
            cx.notify();
            return true;
        }
        if self.viewer.is_none() {
            return false;
        }
        match a {
            A::Viewer | A::Reset | A::Apply => {
                self.leave_viewer(cx);
                cx.notify();
                true
            }
            A::FilmStep(forward) => {
                if let Some(strip) = self.viewer.as_mut().and_then(|v| v.strip.as_mut()) {
                    strip.step(forward, cx)
                }
                true
            }
            A::Filmstrip
            | A::FilmSelect(_)
            | A::Neighbor(_)
            | A::RefreshFolder
            | A::ReadAt(_)
            | A::Zoom(_)
            | A::Before
            | A::Split
            | A::PixelGrid
            | A::VectorView
            | A::Backdrop
            | A::Copy
            | A::Duplicate
            | A::Open
            | A::Close
            | A::ShowOriginal => false,
            // Never pass arrow or deletion keys to the parked tool.
            A::Nudge(..) | A::DeleteMark | A::CycleRegion(_) => true,
            _ => {
                self.leave_viewer(cx);
                cx.notify();
                false
            }
        }
    }

    pub(super) fn viewer_bar(&self, doc: &Document, cx: &mut Cx) -> Div {
        let (w, h) = self.display_size();
        let text = if let Some(label) = self.busy {
            label.to_string()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else if self.before && self.split.is_none() {
            tr!("调整前").into()
        } else {
            doc.name.clone()
        };
        row()
            .flex_none()
            .h(px(44.))
            .px(px(12.))
            .gap(px(6.))
            .border_t_1()
            .border_color(rgb(theme::line()))
            .child(
                button(A::Viewer, cx)
                    .child(icon("prev", 14.))
                    .aria_label(tr!("退出看图模式"))
                    .child(if self.tool == Tool::Browse {
                        tr!("返回浏览")
                    } else {
                        tr!("返回编辑")
                    }),
            )
            .child(separator())
            .when(doc.path.is_some(), |d| {
                let active = self.viewer.as_ref().is_some_and(|v| v.strip.is_some());
                d.child(
                    button(A::Filmstrip, cx)
                        .child(tr!("缩略图"))
                        .px(px(6.))
                        .when(active, |d| d.bg(rgb(theme::selected()))),
                )
                .child(button(A::Neighbor(false), cx).child(icon("prev", 15.)))
                .when_some(self.folder.as_ref(), |d, f| {
                    d.child(hint(f.position()).flex_none())
                })
                .child(button(A::Neighbor(true), cx).child(icon("next", 15.)))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_ellipsis_middle()
                    .when(self.error, |d| d.text_color(rgb(theme::red())))
                    .child(text),
            )
            .child(hint(format!("{w} × {h} px")).flex_none())
            .child(separator())
            .child(
                button(A::Split, cx)
                    .child(icon("compare", 16.))
                    .child(if self.before {
                        tr!("返回")
                    } else {
                        tr!("对比")
                    }),
            )
            .child(button(A::Zoom(-10), cx).child(icon("minus", 14.)))
            .child(
                button(A::Zoom(100), cx).child(if let Some(view) = self.read_view {
                    view.label().to_owned()
                } else if self.zoom == 0. {
                    tr!("实际大小").to_owned()
                } else {
                    format!(
                        "{:.0}%",
                        self.zoom * self.layout.get().device_scale.max(1.) * 100.
                    )
                }),
            )
            .child(button(A::Zoom(10), cx).child(icon("plus", 14.)))
            .child({
                let (action, title) = self.fit_action();
                button(action, cx).child(title)
            })
    }
}
