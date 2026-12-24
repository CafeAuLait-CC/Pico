use super::*;
mod grade;
mod poster;
pub(crate) use poster::Inks;

impl Pico {
    pub(super) fn filters(&self, cx: &mut Cx) -> Div {
        use Effect::*;
        let s = &self.settings;
        let f = s.effect;
        let options = match f {
            Denoise => col()
                .gap(px(12.))
                .child(self.slider(tr!("降噪强度"), P::Noise, cx))
                .child(hint(tr!(
                    "弱化细碎噪点，保留颜色反差大的边缘。建议按 ⌘1 查看细节。"
                ))),
            Vignette => col()
                .gap(px(12.))
                .child(tabs(
                    [
                        (tr!("压暗边缘"), A::BrightEdge(false), !s.vignette.brighten),
                        (tr!("提亮边缘"), A::BrightEdge(true), s.vignette.brighten),
                    ],
                    cx,
                ))
                .child(self.slider(tr!("强度"), P::Fade, cx))
                .child(self.slider(tr!("中心留白"), P::Inner, cx))
                .child(border_button(A::Recenter, tr!("恢复居中"), cx))
                .child(hint(tr!("点击或拖动画面，调整光照中心。"))),
            Duotone => self.duotone(cx),
            Poster => self.poster_panel(cx),
            Grade => self.grade_panel(cx),
            _ => col()
                .gap(px(12.))
                .child(self.slider(
                    match f {
                        Blur => tr!("模糊半径"),
                        Mosaic => tr!("色块大小"),
                        _ => tr!("锐化强度"),
                    },
                    P::Strength,
                    cx,
                ))
                .child(hint(if f == Sharpen {
                    tr!("适合细节偏软的照片。用 ⌘1 检查锐化边缘。")
                } else {
                    tr!("只想处理部分区域时，可使用「局部」工具。")
                })),
        };
        col()
            .gap(px(10.))
            .child(popup::choice(
                "filter-picker",
                tr!("效果"),
                [
                    (tr!("锐化"), Sharpen),
                    (tr!("降噪"), Denoise),
                    (tr!("模糊"), Blur),
                    (tr!("马赛克"), Mosaic),
                    (tr!("暗角"), Vignette),
                    (tr!("双色调"), Duotone),
                    (tr!("参考调色"), Grade),
                    (tr!("限定色板"), Poster),
                ]
                .map(|(t, k)| (t, A::Effect(k), f == k)),
                cx,
            ))
            .child(line())
            .child(options)
    }

    fn duotone(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        col()
            .gap(px(12.))
            .child(self.two_stops(s.duo.dark, s.duo.light, [tr!("暗部"), tr!("亮部")], cx))
            .child(self.slider(tr!("混合强度"), P::Mix, cx))
    }
    pub(super) fn two_stops(
        &self,
        start: Color,
        end: Color,
        names: [&'static str; 2],
        cx: &mut Cx,
    ) -> Div {
        let s = &self.settings;
        let grad = |a, b| {
            linear_gradient(
                90.,
                linear_color_stop(rgb(number(a)), 0.),
                linear_color_stop(rgb(number(b)), 1.),
            )
            .color_space(ColorSpace::Srgb)
        };
        let choices = if self.tool == Tool::Key {
            [
                (0xffdb78, 0xd83521),
                (0x283858, 0x89bbed),
                (0x642b64, 0xf68a4e),
                (0x712219, 0xf4d4aa),
                (0x25252d, 0xceced1),
            ]
        } else if self.tool == Tool::Frame {
            [
                (0xb1c9e8, 0xfff1d7),
                (0xfae2d8, 0xf8f0ea),
                (0xf1f1f1, 0xbbbdca),
                (0x354359, 0x151925),
                (0xffffff, 0xededed),
            ]
        } else {
            [
                (0x202743, 0xffdbaa),
                (0x361938, 0xfab6a4),
                (0x101b3c, 0xd3efff),
                (0x391e1b, 0xfff4d7),
                (0x202024, 0xf9f9fa),
            ]
        };
        col()
            .gap(px(12.))
            .child(label(tr!("配色")))
            .child(row().gap(px(6.)).children(choices.map(|(lo, hi)| {
                let (lo, hi) = (color(lo), color(hi));
                button(A::Pair(lo, hi), cx)
                    .flex_1()
                    .p(px(3.))
                    .border_1()
                    .border_color(rgb(if (lo, hi) == (start, end) {
                        theme::accent()
                    } else {
                        theme::line()
                    }))
                    .child(div().size_full().rounded(px(3.)).bg(grad(lo, hi)))
            })))
            .child(div().h(px(20.)).rounded(px(4.)).bg(grad(start, end)))
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        tabs(
                            [
                                (names[0], A::DuoEnd(false), !s.edit_light),
                                (names[1], A::DuoEnd(true), s.edit_light),
                            ],
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(button(A::SwapPair, cx).child(tr!("互换"))),
            )
            .child(self.palette(cx))
    }
}
