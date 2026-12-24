use super::*;
use pico::{animation::Format as Output, frames::Order, mask::Color};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Setting {
    Format(Output),
    Speed(u16),
    Loop,
    Order(Order),
    Matte(Color),
}

fn change(s: Setting) -> A {
    A::Pages(D::Set(s))
}

impl Pages {
    pub(super) fn set_clip(&mut self, setting: Setting) {
        match setting {
            Setting::Format(f) => self.clip.format = f,
            Setting::Speed(p) => self.clip.speed_percent = p,
            Setting::Order(o) => self.clip.order = o,
            Setting::Loop => self.clip.looping = !self.clip.looping,
            Setting::Matte(rgb) => self.clip.matte = rgb,
        }
    }

    pub(super) fn order_options(&self, cx: &mut Cx) -> Div {
        let clip = self.clip;
        col()
            .gap(px(10.))
            .child(tabs(
                [
                    (tr!("正放"), Order::Forward),
                    (tr!("倒放"), Order::Reverse),
                    (tr!("往返"), Order::Bounce),
                ]
                .map(|(t, o)| (t, change(Setting::Order(o)), clip.order == o)),
                cx,
            ))
            .child(check(
                tr!("循环播放"),
                change(Setting::Loop),
                clip.looping,
                cx,
            ))
    }

    pub(super) fn clip_options(&self, app: &Pico, cx: &mut Cx) -> Div {
        let clip = self.clip;
        let dims = clip
            .animation()
            .fit(self.output_size())
            .ok()
            .map(|s| s.size);
        col()
            .gap(px(12.))
            .when(self.last - self.first < self.stride, |d| {
                d.child(hint(tr!("请至少选取两帧。")).text_color(rgb(theme::red())))
            })
            .when(self.stride > 1, |d| {
                d.child(hint(tr!("跳过的帧时长会合并到上一帧。")))
            })
            .child(self.crop_summary(cx))
            .child(self.effect_options(cx))
            .child(label(tr!("播放速度")))
            .child(tabs(
                [("0.5×", 50), ("1×", 100), ("1.5×", 150), ("2×", 200)]
                    .map(|(t, v)| (t, change(Setting::Speed(v)), v == clip.speed_percent)),
                cx,
            ))
            .child(self.order_options(cx))
            .child(line())
            .child(tabs(
                [
                    ("APNG", Output::Apng),
                    ("WebP", Output::WebP),
                    ("GIF", Output::Gif),
                    (tr!("透明 GIF"), Output::TransparentGif),
                ]
                .map(|(t, f)| (t, change(Setting::Format(f)), f == clip.format)),
                cx,
            ))
            .when(clip.format == Output::WebP, |d| {
                d.child(hint(tr!("无损压缩，保留半透明边缘。")))
            })
            .when(clip.format == Output::TransparentGif, |d| {
                d.child(hint(tr!(
                    "透明度低于 50% 的像素留空，其余不透明。半透明请用 APNG 或 WebP。"
                )))
            })
            .when(clip.format == Output::Gif, |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(hint(tr!("透明区域底色")))
                        .child(
                            tabs(
                                [(tr!("白色"), [255; 3]), (tr!("黑色"), [0; 3])]
                                    .map(|(t, c)| (t, change(Setting::Matte(c)), clip.matte == c)),
                                cx,
                            )
                            .w(px(136.)),
                        ),
                )
            })
            .child(app.field(tr!("长边上限"), P::Page(N::Edge), cx))
            .when_some(dims, |d, (w, h)| {
                d.child(hint(trf!("{w} × {h} px · 0 保留原尺寸")))
            })
            .child(app.field(tr!("大小上限 · KB"), P::Page(N::Limit), cx))
            .child(hint(tr!(
                "0 不限。超出上限会等比缩小，保留选段帧数和时长。"
            )))
    }
}

impl Pico {
    pub(super) fn choose_clip(&mut self, cx: &mut Cx) {
        let Some(p) = &self.pages else { return };
        let Book::Frames(nav) = &p.file else { return };
        let seq = nav.file().clone();
        let clip = p.clip;
        let limit_kib = p.limit_kib;
        let effect = p.active_effect();
        let crop = p.active_crop();
        let range = p.first..=p.last;
        let stride = p.stride;
        let total = clip.steps((p.last - p.first) / stride + 1);
        if total < 2 {
            self.message(tr!("动图至少需要两帧，请调整范围或取帧间隔"), true, cx);
            return;
        }
        let original = seq.path().to_owned();
        self.prompt_output(
            &original,
            Some(original.clone()),
            tr!("剪辑"),
            clip.format.ext(),
            move |app, path, overwrite, cx| {
                if let Some(p) = &mut app.pages {
                    p.output = None;
                }
                app.run_export(
                    tr!("正在导出动图"),
                    total,
                    move |progress| {
                        let report = seq.save_clip_to(
                            range,
                            stride,
                            pico::frames::AdjustedClip { clip, effect, crop },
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
                        if let Some(p) = &mut app.pages {
                            p.output = Some(path);
                        }
                        app.message(motion_result(report), false, cx);
                    },
                    cx,
                )
            },
            cx,
        );
    }
}
