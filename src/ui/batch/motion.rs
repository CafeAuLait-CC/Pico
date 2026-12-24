//! Play cached thumbnails on the editor's clock. The encoder always opens
//! the originals, retaining source SVG resolution and RGBA for APNG.
use super::*;
use pico::animation::{Animation, Format, Play};
use std::time::Duration;

#[derive(Default)]
pub(super) struct State {
    pub(super) spec: Animation,
    pub(super) limit_kib: Option<u32>,
    pub(super) path: Option<PathBuf>,
    timer: Option<Task<()>>,
    returning: bool,
}
impl State {
    pub(super) fn paused(&self) -> bool {
        self.timer.is_none()
    }
    pub(super) fn stop(&mut self) {
        self.returning = false;
        self.timer = None;
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Format(Format),
    Play(Play),
    Cover(bool),
    Matte(Color),
    Toggle,
    Inherit,
    ResetTiming,
    Reveal,
}
fn action(a: Action) -> A {
    A::Batch(BatchCommand::Motion(a))
}

impl BatchView {
    pub(crate) fn pause_motion(&mut self) -> bool {
        self.motion.timer.take().is_some()
    }
    fn detailed_frame(&self) -> Option<&Thumb> {
        if !self.motion.paused() || self.cached_correction != Correction::default() {
            return None;
        }
        let row = self.rows.get(self.page)?;
        let (path, t) = self.book_page.as_ref()?;
        let t = t.as_ref().ok()?;
        (path == &row.input && t.size == row.thumb.as_ref()?.as_ref().ok()?.size).then_some(t)
    }
    fn delay(&self) -> u16 {
        self.motion
            .spec
            .delay_for(self.rows.get(self.page).and_then(|r| r.delay))
    }
    fn total_ms(&self) -> u32 {
        let n = self.rows.len();
        let spec = self.motion.spec;
        (0..spec.count(n))
            .filter_map(|i| spec.index(i, n))
            .map(|i| u32::from(spec.delay_for(self.rows[i].delay)))
            .sum()
    }
    pub(super) fn motion_action(&mut self, a: Action, cx: &mut Cx) {
        self.message.clear();
        let playing = self.motion.timer.take().is_some();
        let spec = &mut self.motion.spec;
        match a {
            Action::Format(f) => spec.format = f,
            Action::Play(p) => {
                spec.play = p;
                self.motion.returning = false;
            }
            Action::Inherit => {
                if let Some(r) = self.rows.get_mut(self.page) {
                    r.delay = None
                }
            }
            Action::ResetTiming => {
                for r in &mut self.rows {
                    r.delay = None
                }
            }
            Action::Cover(v) => spec.cover = v,
            Action::Matte(c) => spec.matte = c,
            Action::Reveal => {
                if let Some(p) = &self.motion.path {
                    cx.reveal_path(p)
                }
            }
            Action::Toggle if playing => {}
            Action::Toggle => {
                let n = self.rows.len();
                if !(2..=128).contains(&n) {
                    self.message = tr!("请选择 2 至 128 张图片").into();
                    return;
                }
                if self.rows.iter().any(|r| !matches!(r.thumb, Some(Ok(_)))) {
                    self.message = tr!("请等图片读完，或移除读取失败的图片").into();
                    return;
                }
                if spec.play == Play::Once && self.page + 1 == n {
                    self.page = 0
                }
                let mut step = if self.motion.returning
                    && spec.play == Play::Bounce
                    && (1..n - 1).contains(&self.page)
                {
                    spec.count(n) - self.page
                } else {
                    self.page
                };
                self.motion.timer = Some(cx.spawn(async move |this, cx| {
                    loop {
                        let Ok(Some(delay)) = this.update(cx, |app, _| {
                            let state = app.batch.as_ref()?;
                            Some(state.delay())
                        }) else {
                            return;
                        };
                        cx.background_executor()
                            .timer(Duration::from_millis(u64::from(delay)))
                            .await;
                        let next = this.update(cx, |app, cx| {
                            let s = app.batch.as_mut()?;
                            if s.mode != Mode::Motion || s.running || s.rows.len() != n {
                                return None;
                            }
                            let spec = s.motion.spec;
                            step += 1;
                            cx.notify();
                            if step == spec.count(n) {
                                if spec.play == Play::Once {
                                    s.motion.timer = None;
                                    app.start_thumbnails(cx);
                                    return None;
                                }
                                step = 0;
                            }
                            s.page = spec.index(step, n)?;
                            s.motion.returning = step >= n;
                            Some(())
                        });
                        if !matches!(next, Ok(Some(()))) {
                            return;
                        }
                    }
                }));
            }
        }
    }
    pub(super) fn motion_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        let m = self.motion.spec;
        col()
            .p(px(18.))
            .gap(px(12.))
            .child(label(tr!("动图格式")))
            .child(tabs(
                [
                    ("GIF", Format::Gif),
                    (tr!("透明 GIF"), Format::TransparentGif),
                    ("APNG", Format::Apng),
                    ("WebP", Format::WebP),
                ]
                .map(|(t, f)| (t, action(Action::Format(f)), m.format == f)),
                cx,
            ))
            .when(m.format == Format::WebP, |d| {
                d.child(hint(tr!("无损压缩，保留半透明边缘。")))
            })
            .when(m.format == Format::TransparentGif, |d| {
                d.child(hint(tr!(
                    "透明度低于 50% 的像素留空，其余不透明。半透明请用 APNG 或 WebP。"
                )))
            })
            .when(m.format == Format::Gif, |d| {
                d.child(
                    row()
                        .gap(px(14.))
                        .child(hint(tr!("透明区域底色")))
                        .child(spacer())
                        .child(
                            tabs(
                                [(tr!("白色"), [255; 3]), (tr!("黑色"), [0; 3])]
                                    .map(|(t, c)| (t, action(Action::Matte(c)), m.matte == c)),
                                cx,
                            )
                            .w(px(132.)),
                        ),
                )
            })
            .child(line())
            .child(label(tr!("播放方式")))
            .child(tabs(
                [
                    (tr!("循环"), Play::Loop),
                    (tr!("单次"), Play::Once),
                    (tr!("往返"), Play::Bounce),
                ]
                .map(|(t, p)| (t, action(Action::Play(p)), m.play == p)),
                cx,
            ))
            .child(editor.batch_number(tr!("默认时长 · 毫秒"), Number::Delay, cx))
            .when_some(self.rows.get(self.page), |d, r| {
                let ms = self.delay();
                d.child(
                    row()
                        .child(label(trf!("第 {} 帧", self.page + 1)))
                        .when(r.delay.is_some(), |d| {
                            d.child(button(action(Action::Inherit), cx).child(tr!("恢复默认")))
                        })
                        .child(spacer())
                        .child(
                            row().w(px(86.)).child(
                                editor
                                    .field("", P::Batch(Number::FrameDelay), cx)
                                    .h(px(28.)),
                            ),
                        ),
                )
                .when(ms != r.delay.unwrap_or(m.delay_ms), |d| {
                    d.child(hint(trf!("GIF 取整后为 {ms} 毫秒。")))
                })
            })
            .when(
                self.rows.iter().filter(|r| r.delay.is_some()).count() > 1,
                |d| d.child(button(action(Action::ResetTiming), cx).child(tr!("全部改用默认时长"))),
            )
            .child(line())
            .child(editor.batch_number(tr!("长边上限 · px"), Number::AnimationEdge, cx))
            .child(editor.batch_number(tr!("大小上限 · KB"), Number::MotionLimit, cx))
            .child(hint(tr!("0 不限。超出上限会等比缩小，不删帧。")))
            .child(tabs(
                [(tr!("完整显示"), false), (tr!("居中裁切"), true)]
                    .map(|(t, v)| (t, action(Action::Cover(v)), m.cover == v)),
                cx,
            ))
            .child(hint(tr!("按首图比例统一画幅。每个文件只取第一帧。")))
            .when(self.motion.path.is_some(), |d| {
                d.child(border_button(
                    action(Action::Reveal),
                    tr!("显示上次导出的动图"),
                    cx,
                ))
            })
    }

    pub(super) fn motion_preview(&self, cx: &mut Cx) -> Div {
        let m = self.motion.spec;
        let n = self.rows.len();
        let panel = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(theme::canvas()))
            .items_center()
            .justify_center()
            .p(px(16.))
            .gap(px(12.));
        if n < 2 {
            return panel.child(hint(tr!("添加至少两张图片制作动图")));
        }
        if n > 128 {
            return panel.child(hint(tr!("最多使用 128 张图片")));
        }
        let page = self.page.min(n - 1);
        let (Some(Ok(first)), Some(Ok(current))) = (&self.rows[0].thumb, &self.rows[page].thumb)
        else {
            return panel.child(hint(
                if self.rows.iter().any(|r| matches!(r.thumb, Some(Err(_)))) {
                    tr!("请移除读取失败的图片")
                } else {
                    tr!("正在准备帧预览…")
                },
            ));
        };
        let current = self.detailed_frame().unwrap_or(current);
        let Ok(fit) = m.fit(first.size) else {
            return panel.child(hint(tr!("图片尺寸无效")));
        };
        let Ok(place) = fit.placement(current.size) else {
            return panel.child(hint(tr!("无法计算画幅")));
        };
        let (w, h) = fit.size;
        let (iw, ih) = current.size;
        let data = current
            .gif
            .image(&current.tex, m.format == Format::TransparentGif);
        let total = m.count(n);
        let tab = |i| A::Batch(BatchCommand::Page(i));
        panel
            .child(hint(trf!(
                "{w} × {h} px   ·   {total} 帧   ·   {:.3} 秒",
                f64::from(self.total_ms()) / 1000.
            )))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, _| {
                        let z = (f32::from(area.size.width) / w as f32)
                            .min(f32::from(area.size.height) / h as f32);
                        let extent = size(px(w as f32 * z), px(h as f32 * z));
                        let canvas = Bounds::new(
                            area.center() - point(extent.width, extent.height) / 2.,
                            extent,
                        );
                        crate::canvas::checker(
                            window,
                            area,
                            canvas,
                            (m.format == Format::Gif).then(|| number(m.matte)),
                        );
                        let (src, dst) = (place.from, place.to);
                        let sx = dst.w as f32 * z / src.w as f32;
                        let sy = dst.h as f32 * z / src.h as f32;
                        let origin = canvas.origin
                            + point(
                                px(dst.x as f32 * z - src.x as f32 * sx),
                                px(dst.y as f32 * z - src.y as f32 * sy),
                            );
                        let img = Bounds::new(origin, size(px(iw as f32 * sx), px(ih as f32 * sy)));
                        window.with_content_mask(Some(ContentMask { bounds: canvas }), |w| {
                            _ = w.paint_image(img, img, Corners::default(), data, 0, false);
                        });
                    },
                )
                .flex_1()
                .w_full(),
            )
            .child(
                row()
                    .gap(px(4.))
                    .child(
                        button(tab(page.saturating_sub(1)), cx)
                            .id("prev-frame")
                            .child(icon("prev", 15.)),
                    )
                    .child(
                        primary(
                            action(Action::Toggle),
                            if self.motion.timer.is_some() {
                                tr!("暂停")
                            } else {
                                tr!("播放")
                            },
                            cx,
                        )
                        .w(px(62.))
                        .h(px(30.)),
                    )
                    .child(
                        button(tab((page + 1).min(n - 1)), cx)
                            .id("next-frame")
                            .child(icon("next", 15.)),
                    )
                    .child(hint(format!("{} / {n}", page + 1))),
            )
            .child(hint(format!(
                "{} ms  ·  {}",
                self.delay(),
                if self.motion.paused() {
                    tr!("空格播放")
                } else {
                    tr!("缩略预览，空格暂停")
                }
            )))
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl BatchView {
    pub(crate) fn paused_detail(&self) -> Option<(u32, u32)> {
        self.detailed_frame().map(|t| t.size)
    }
    pub(crate) fn playback(&self) -> (usize, bool) {
        (self.page, self.motion.timer.is_some())
    }
}
