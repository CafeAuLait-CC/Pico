use super::*;
mod curve;

impl Pico {
    pub(super) fn tone_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let tone = s.tone;
        let base = self.base.as_ref().unwrap();
        let tex = if self.before && self.split.is_none() {
            if self.preview.is_some() {
                base
            } else {
                self.original.as_ref().unwrap()
            }
        } else {
            self.preview.as_ref().map_or(base, |p| &p.texture)
        };
        let manual = s.level_controls;
        let hist = if manual { base } else { tex }.histogram.clone();
        let controls = if s.tone_tab == ToneTab::Color {
            [
                (tr!("饱和度"), P::Saturation),
                (tr!("色温"), P::Warmth),
                (tr!("色调"), P::Tint),
                (tr!("色相"), P::Hue),
                (tr!("不透明度"), P::Opacity),
            ]
        } else {
            [
                (tr!("亮度"), P::Light),
                (tr!("对比度"), P::Contrast),
                (tr!("高光"), P::Highlights),
                (tr!("阴影"), P::Shadows),
                (tr!("中间调"), P::Gamma),
            ]
        };
        let body = col()
            .gap(px(13.))
            .child(
                row()
                    .gap(px(6.))
                    .child(label(if manual {
                        tr!("输入亮度")
                    } else {
                        tr!("亮度分布")
                    }))
                    .child(spacer())
                    .child(check(
                        tr!("自动色阶"),
                        A::Levels,
                        tone.automatic_levels(),
                        cx,
                    ))
                    .child(
                        button(A::ManualLevels, cx)
                            .px(px(6.))
                            .h(px(25.))
                            .when(manual, |d| d.bg(rgb(theme::selected())))
                            .when(tone.fixed_levels, |d| d.text_color(rgb(theme::accent())))
                            .child(if manual { tr!("收起") } else { tr!("手动") }),
                    ),
            )
            .child(self.histogram(hist, cx))
            .when(manual, |d| {
                d.child(
                    row()
                        .gap(px(6.))
                        .child(self.field(tr!("黑场"), P::BlackPoint, cx))
                        .child(self.field(tr!("白场"), P::WhitePoint, cx))
                        .child(button(A::ResetLevels, cx).px(px(4.)).child(tr!("还原"))),
                )
            })
            .child(tabs(
                [
                    (
                        tr!("明暗"),
                        A::ToneTab(ToneTab::Light),
                        s.tone_tab == ToneTab::Light,
                    ),
                    (
                        tr!("色彩"),
                        A::ToneTab(ToneTab::Color),
                        s.tone_tab == ToneTab::Color,
                    ),
                    (
                        tr!("分色"),
                        A::ToneTab(ToneTab::Mixer),
                        s.tone_tab == ToneTab::Mixer,
                    ),
                    (
                        tr!("曲线"),
                        A::ToneTab(ToneTab::Curve),
                        s.tone_tab == ToneTab::Curve,
                    ),
                ],
                cx,
            ));
        if s.tone_tab == ToneTab::Curve {
            return body.child(self.curve_panel(cx));
        }
        if s.tone_tab == ToneTab::Mixer {
            return body.child(self.mixer_panel(cx));
        }
        body.when(s.tone_tab == ToneTab::Color, |d| {
            d.child(
                row()
                    .gap(px(6.))
                    .child(label(tr!("白平衡")))
                    .child(spacer())
                    .child(border_button(A::AutoNeutral, tr!("自动"), cx))
                    .child(
                        border_button(
                            A::PickTarget,
                            if self.pick_target {
                                tr!("取消取样")
                            } else {
                                tr!("灰点取样")
                            },
                            cx,
                        )
                        .when(self.pick_target, |d| d.bg(rgb(theme::selected()))),
                    ),
            )
            .when(self.pick_target, |d| {
                d.child(hint(tr!("点击画面中应为灰白色且保留细节的区域。")))
            })
            .when_some(tone.balance, |d, c| {
                d.child(
                    row()
                        .gap(px(8.))
                        .child(div().rounded(px(4.)).size(px(18.)).bg(rgb(number(c))))
                        .child(hint(trf!("参考色  #{}", controls::hex(c))))
                        .child(spacer())
                        .child(button(A::ClearNeutral, cx).child(tr!("清除校正"))),
                )
            })
        })
        .when(s.tone_tab == ToneTab::Light, |d| {
            d.child(self.slider(tr!("曝光"), P::Ev, cx))
        })
        .children(controls.map(|(t, p)| self.slider(t, p, cx)))
        .child(line())
        .child(
            row()
                .justify_between()
                .child(check(tr!("黑白"), A::Mono, tone.mono, cx))
                .child(check(tr!("反相"), A::Negative, tone.invert, cx)),
        )
    }
}
impl Pico {
    fn mixer_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let colors = [
            (tr!("红色"), 0xd84538),
            (tr!("橙色"), 0xf38429),
            (tr!("黄色"), 0xf7c638),
            (tr!("绿色"), 0x5b9c49),
            (tr!("青色"), 0x36aecc),
            (tr!("蓝色"), 0x3e64d4),
            (tr!("紫色"), 0x904dc0),
            (tr!("洋红"), 0xd74692),
        ];
        let active = s.band;
        let tone = s.tone;
        col()
            .gap(px(16.))
            .child(
                row().justify_between().child(label(tr!("选择色系"))).child(
                    border_button(
                        A::PickTarget,
                        if self.pick_target {
                            tr!("取消取样")
                        } else {
                            tr!("从图上选取")
                        },
                        cx,
                    )
                    .when(self.pick_target, |d| d.bg(rgb(theme::selected()))),
                ),
            )
            .child(
                row()
                    .justify_between()
                    .children(colors.into_iter().enumerate().map(|(i, (_, color))| {
                        let changed = tone.mixer.bands[i] != Default::default();
                        col()
                            .items_center()
                            .gap(px(3.))
                            .child(
                                plain_button(A::Band(i), cx)
                                    .size(px(27.))
                                    .px_0()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(rgb(if i == active {
                                        theme::ink()
                                    } else {
                                        theme::paper()
                                    }))
                                    .hover(|d| d.border_color(rgb(theme::muted())))
                                    .child(div().size(px(19.)).rounded_full().bg(rgb(color))),
                            )
                            .child(
                                div()
                                    .size(px(4.))
                                    .rounded_full()
                                    .when(changed, |d| d.bg(rgb(theme::ink()))),
                            )
                    })),
            )
            .child(
                row()
                    .justify_between()
                    .child(label(colors[active].0))
                    .child(button(A::ResetBand(false), cx).child(tr!("还原此色系"))),
            )
            .child(self.slider(tr!("色相偏移"), P::BandHue, cx))
            .child(self.slider(tr!("饱和度"), P::BandSat, cx))
            .child(self.slider(tr!("明度"), P::BandLight, cx))
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(check(
                        tr!("只保留此色"),
                        A::Solo,
                        tone.mixer.solo.is_some(),
                        cx,
                    ))
                    .child(button(A::ResetBand(true), cx).child(tr!("还原全部色系"))),
            )
            .child(hint(if tone.mono {
                tr!("已开启黑白。要显示色彩，请在明暗面板关闭黑白。")
            } else {
                tr!("色系下的小圆点表示已调整。相邻色系之间平滑过渡。")
            }))
    }
}

impl Pico {
    fn histogram(&self, hist: Arc<pico::tone::Histogram>, cx: &mut Cx) -> impl IntoElement {
        let manual = self.settings.level_controls;
        let (lo, hi) = self.settings.tone.points();
        let cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let store = cell.clone();
        div()
            .id("tone-histogram")
            .debug_selector(|| "tone-histogram".to_string())
            .h(px(if manual { 70. } else { 54. }))
            .w_full()
            .flex_none()
            .when(manual, |d| {
                d.cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                        if app.busy.is_some() || !app.commit_field(cx) {
                            return;
                        }
                        let area = cell.get();
                        let x = f32::from(area.origin.x);
                        let width = f32::from(area.size.width).max(1.);
                        let pos = ((f32::from(e.position.x) - x) / width * 255.)
                            .round()
                            .clamp(0., 255.) as i32;
                        let (lo, hi) = app.settings.tone.points();
                        let field = if pos * 2 <= lo as i32 + hi as i32 {
                            P::BlackPoint
                        } else {
                            P::WhitePoint
                        };
                        app.drag = Some(Drag::Slider(field, x, width, 0, 255));
                        app.set_number(field, pos, cx)
                    }),
                )
            })
            .child(
                gpui::canvas(
                    move |b, _, _| store.set(b),
                    move |b, _, w, _| {
                        let max = (*hist.0.iter().max().unwrap()).max(1) as f32;
                        let mut graph = b;
                        if manual {
                            graph.size.height -= px(16.)
                        }
                        w.paint_quad(fill(graph, rgb(theme::choose(0xf5f5f6, 0x1a1a1c))));
                        let width = graph.size.width / 256.;
                        for (i, &n) in hist.0.iter().enumerate() {
                            if n == 0 {
                                continue;
                            }
                            let height = (graph.size.height - px(3.)) * (n as f32 / max).cbrt();
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        graph.origin.x + width * i as f32,
                                        graph.bottom() - height,
                                    ),
                                    size(width + px(0.2), height),
                                ),
                                rgb(theme::choose(0x686870, 0x99999f)),
                            ));
                        }
                        if !manual {
                            return;
                        }
                        let pos = |v: u8| b.left() + b.size.width * (v as f32 / 255.);
                        for (start, end) in [(0, lo), (hi, 255)] {
                            if end > start {
                                w.paint_quad(fill(
                                    Bounds::from_corners(
                                        point(pos(start), graph.top()),
                                        point(pos(end), graph.bottom()),
                                    ),
                                    rgba(theme::choose(0x30303630, 0xffffff24)),
                                ))
                            }
                        }
                        let line_y = graph.bottom() + px(8.);
                        w.paint_quad(fill(
                            Bounds::new(
                                point(b.left(), line_y - px(1.)),
                                size(b.size.width, px(2.)),
                            ),
                            rgb(theme::line()),
                        ));
                        w.paint_quad(fill(
                            Bounds::new(
                                point(pos(lo), line_y - px(1.)),
                                size(pos(hi) - pos(lo), px(2.)),
                            ),
                            rgb(theme::accent()),
                        ));
                        for (v, tint) in [(lo, theme::ink()), (hi, theme::paper())] {
                            let x = pos(v);
                            w.paint_quad(fill(
                                Bounds::new(point(x, graph.top()), size(px(1.), graph.size.height)),
                                rgb(theme::ink()),
                            ));
                            let knob = Bounds::new(
                                point(x - px(5.), line_y - px(5.)),
                                size(px(10.), px(10.)),
                            );
                            w.paint_quad(
                                fill(knob.dilate(px(1.)), rgb(theme::ink())).corner_radii(px(6.)),
                            );
                            w.paint_quad(fill(knob, rgb(tint)).corner_radii(px(5.)));
                        }
                    },
                )
                .size_full(),
            )
    }
}
