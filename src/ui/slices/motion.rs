use super::*;
use pico::{
    animation::{Animation, Format as Output, Play},
    slices::Strip,
};
use std::time::Duration;

pub(crate) struct State {
    pub active: bool,
    pub spec: Animation,
    pub limit_kib: Option<u32>,
    pub reverse: bool,
    step: usize,
    source_timing: bool,
    timer: Option<Task<()>>,
    gif: GifProof,
    path: Option<PathBuf>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            active: false,
            limit_kib: None,
            spec: Animation {
                format: Output::Apng,
                edge: None,
                delay_ms: 120,
                ..Default::default()
            },
            reverse: false,
            step: 0,
            source_timing: true,
            timer: None,
            gif: Default::default(),
            path: None,
        }
    }
}
impl State {
    pub fn playing(&self) -> bool {
        self.timer.is_some()
    }
    pub fn pause(&mut self) {
        self.timer = None;
    }
    pub fn release(&mut self, cx: &mut Cx) {
        self.pause();
        self.gif.release(cx);
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Motion {
    Format(Output),
    Play(Play),
    Reverse,
    Timing,
    Toggle,
    Step(i32),
    Reveal,
}
fn action(a: Motion) -> A {
    A::Slices(SliceCommand::Motion(a))
}
impl Pico {
    fn sheet_delays(&self) -> Option<&[f64]> {
        self.sheet_layout
            .as_ref()
            .filter(|layout| layout.matches(self.size(), &self.settings.slices))
            .map(|layout| layout.delays.as_slice())
    }
    fn selected_strip(&self) -> anyhow::Result<Strip> {
        let m = &self.settings.strip;
        let strip = self.settings.slices.strip(self.size(), m.spec, m.reverse)?;
        if m.source_timing
            && let Some(times) = self.sheet_delays()
        {
            strip.timed(times)
        } else {
            Ok(strip)
        }
    }
    pub(super) fn strip_action(&mut self, a: Motion, cx: &mut Cx) {
        let count = self.selected_strip().map_or(0, |strip| strip.count());
        let m = &mut self.settings.strip;
        let playing = m.timer.take().is_some();
        match a {
            Motion::Format(format) => m.spec.format = format,
            Motion::Play(play) => {
                m.step = 0;
                m.spec.play = play
            }
            Motion::Timing => m.source_timing = !m.source_timing,
            Motion::Reverse => {
                m.step = 0;
                m.reverse = !m.reverse;
            }
            Motion::Reveal => {
                if let Some(path) = &m.path {
                    cx.reveal_path(path)
                }
            }
            Motion::Step(dx) => {
                m.step = m
                    .step
                    .saturating_add_signed(dx as isize)
                    .min(count.saturating_sub(1))
            }
            Motion::Toggle if playing || count < 2 => {}
            Motion::Toggle => {
                if m.step + 1 >= count {
                    m.step = 0
                }
                m.timer = Some(cx.spawn(async move |this, cx| {
                    loop {
                        let Ok(ms) = this.update(cx, |app, _| {
                            app.selected_strip()
                                .ok()
                                .and_then(|strip| strip.delay_ms(app.settings.strip.step))
                                .unwrap_or(100.)
                                .max(10.)
                        }) else {
                            return;
                        };
                        cx.background_executor()
                            .timer(Duration::from_secs_f64(ms / 1000.))
                            .await;
                        if this
                            .update(cx, |app, cx| {
                                let n = app.selected_strip().map_or(0, |strip| strip.count());
                                let m = &mut app.settings.strip;
                                if app.tool != Tool::Slices
                                    || app.viewer.is_some()
                                    || app.batch.is_some()
                                    || app.busy.is_some()
                                    || !m.active
                                    || n < 2
                                    || (m.step + 1 >= n && m.spec.play == Play::Once)
                                {
                                    m.pause();
                                    cx.notify();
                                    return false;
                                }
                                m.step = (m.step + 1) % n;
                                cx.notify();
                                true
                            })
                            .ok()
                            != Some(true)
                        {
                            return;
                        }
                    }
                }));
            }
        }
    }
    pub(super) fn save_strip(&mut self, cx: &mut Cx) {
        self.settings.strip.pause();
        let strip = match self.selected_strip() {
            Ok(strip) => strip,
            Err(e) => {
                self.message(e.to_string(), true, cx);
                return;
            }
        };
        let Some(doc) = &self.doc else { return };
        let original = doc.path.clone();
        let path = original.clone().unwrap_or_else(|| PathBuf::from(&doc.name));
        let pixels = doc.current.image.pixels.clone();
        let ext = self.settings.strip.spec.format.ext();
        let limit_kib = self.settings.strip.limit_kib;
        self.prompt_output(
            &path,
            original.clone(),
            tr!("动图"),
            ext,
            move |app, path, overwrite, cx| {
                app.run_export(
                    tr!("正在导出动图"),
                    strip.count(),
                    move |progress| {
                        let report = strip.save_to(
                            &pixels,
                            original.as_deref(),
                            pico::animation::Target {
                                path: &path,
                                overwrite,
                                limit_kib,
                            },
                            progress,
                        )?;
                        Ok((path, report))
                    },
                    |app, (path, report), cx| {
                        app.settings.strip.path = Some(path);
                        app.message(motion_result(report), false, cx)
                    },
                    cx,
                )
            },
            cx,
        )
    }
    pub(super) fn strip_panel(&self, cx: &mut Cx) -> Div {
        let m = &self.settings.strip;
        let spec = m.spec;
        let panel = col().gap(px(10.));
        let strip = match self.selected_strip() {
            Ok(s) => s,
            Err(e) => return panel.child(hint(e.to_string())),
        };
        let step = m.step.min(strip.count() - 1);
        let (w, h) = strip.size();
        let (iw, ih) = self.size();
        let r = strip.area(step).unwrap();
        let data = m.gif.image(
            self.base.as_ref().unwrap(),
            spec.format == Output::TransparentGif,
        );
        let matte = (spec.format == Output::Gif).then(|| number(spec.matte));
        panel
            .child(
                row()
                    .justify_center()
                    .gap(px(8.))
                    .child(button(action(Motion::Step(-1)), cx).child(tr!("上一帧")))
                    .child(
                        border_button(
                            action(Motion::Toggle),
                            if m.playing() {
                                tr!("暂停")
                            } else {
                                tr!("播放")
                            },
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(button(action(Motion::Step(1)), cx).child(tr!("下一帧"))),
            )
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
                        crate::canvas::checker(window, area, canvas, matte);
                        let p = canvas.origin
                            + point(
                                px(((w - r.w) / 2) as f32 * z),
                                px(((h - r.h) / 2) as f32 * z),
                            );
                        let clip = Bounds::new(p, size(px(r.w as f32 * z), px(r.h as f32 * z)));
                        let src = Bounds::new(
                            p - point(px(r.x as f32 * z), px(r.y as f32 * z)),
                            size(px(iw as f32 * z), px(ih as f32 * z)),
                        );
                        _ = window.paint_image(clip, src, Corners::default(), data, 0, false);
                    },
                )
                .h(px(128.))
                .w_full()
                .flex_none(),
            )
            .child(
                row()
                    .justify_between()
                    .child(hint(format!("{w} × {h} px")))
                    .child(hint(trf!("{} / {} 帧", step + 1, strip.count()))),
            )
            .child(tabs(
                [
                    ("APNG", Output::Apng),
                    ("WebP", Output::WebP),
                    ("GIF", Output::Gif),
                    (tr!("透明 GIF"), Output::TransparentGif),
                ]
                .map(|(t, f)| (t, action(Motion::Format(f)), spec.format == f)),
                cx,
            ))
            .child(tabs(
                [
                    (tr!("循环"), Play::Loop),
                    (tr!("单次"), Play::Once),
                    (tr!("往返"), Play::Bounce),
                ]
                .map(|(t, p)| (t, action(Motion::Play(p)), spec.play == p)),
                cx,
            ))
            .when(self.sheet_delays().is_some(), |d| {
                d.child(check(
                    tr!("沿用选段帧时长"),
                    action(Motion::Timing),
                    m.source_timing,
                    cx,
                ))
            })
            .when(!m.source_timing || self.sheet_delays().is_none(), |d| {
                d.child(self.field(tr!("每帧时长 · 毫秒"), P::SliceDelay, cx))
            })
            .child(self.field(tr!("大小上限 · KB"), P::SliceLimit, cx))
            .child(hint(tr!("0 不限。超出上限会等比缩小，保留全部帧。")))
            .child(check(
                tr!("倒序播放"),
                action(Motion::Reverse),
                m.reverse,
                cx,
            ))
            .child(hint(trf!(
                "共 {:.2} 秒，按原尺寸居中。{}",
                (0..strip.count())
                    .filter_map(|i| strip.delay_ms(i))
                    .sum::<f64>()
                    / 1000.,
                match spec.format {
                    Output::Gif => tr!("透明区域填充白色。"),
                    Output::TransparentGif => tr!("半透明按 50% 分界。"),
                    _ => tr!("空白区域留透明。"),
                }
            )))
            .when(m.path.is_some(), |d| {
                d.child(button(action(Motion::Reveal), cx).child(tr!("显示上次导出的动图")))
            })
    }
}
