use super::*;
use pico::tone::{Curve, curve::INPUT};

fn marker(graph: Bounds<Pixels>, index: usize, curve: Curve) -> Point<Pixels> {
    point(
        graph.left() + graph.size.width * (INPUT[index] as f32 / 255.),
        graph.bottom() - graph.size.height * (curve.0[index] as f32 / 255.),
    )
}

fn draw_curve(b: Bounds<Pixels>, selected: usize, curve: Curve, w: &mut Window) {
    let field = theme::choose(0xf6f6f7, 0x1b1b1e);
    w.paint_quad(fill(b, rgb(field)));
    for i in 1..4 {
        let t = i as f32 / 4.;
        let h = Bounds::new(
            point(b.left(), b.top() + b.size.height * t),
            size(b.size.width, px(1.)),
        );
        let v = Bounds::new(
            point(b.left() + b.size.width * t, b.top()),
            size(px(1.), b.size.height),
        );
        for line in [v, h] {
            w.paint_quad(fill(line, rgb(theme::line())));
        }
    }
    let mut diagonal = PathBuilder::stroke(px(1.));
    diagonal.move_to(point(b.left(), b.bottom()));
    diagonal.line_to(point(b.right(), b.top()));
    if let Ok(path) = diagonal.build() {
        w.paint_path(path, rgba(theme::choose(0x33333750, 0xffffff45)));
    }
    let mut plot = PathBuilder::stroke(px(1.8));
    let table = curve.table();
    for (idx, &value) in table.iter().enumerate() {
        let loc = point(
            b.left() + b.size.width * (idx as f32 / 255.),
            b.bottom() - b.size.height * (value as f32 / 255.),
        );
        if idx == 0 {
            plot.move_to(loc)
        } else {
            plot.line_to(loc)
        }
    }
    if let Ok(path) = plot.build() {
        w.paint_path(path, rgb(theme::ink()));
    }
    for i in 0..INPUT.len() {
        let c = marker(b, i, curve);
        let dot = Bounds::new(c - point(px(4.), px(4.)), size(px(8.), px(8.)));
        let active = i == selected;
        let border = if active {
            theme::accent()
        } else {
            theme::ink()
        };
        w.paint_quad(
            fill(dot.dilate(px(if active { 2. } else { 1.5 })), rgb(border)).corner_radii(px(6.)),
        );
        w.paint_quad(fill(dot, rgb(theme::paper())).corner_radii(px(4.)));
        if active {
            w.paint_quad(fill(dot.dilate(px(-2.)), rgb(border)).corner_radii(px(2.)));
        }
    }
}

impl Pico {
    pub(crate) fn curve_move(&mut self, b: Bounds<Pixels>, y: Pixels, offset: f32, cx: &mut Cx) {
        let val = ((f32::from(b.bottom() - y) + offset) * 255. / f32::from(b.size.height).max(1.))
            .round()
            .clamp(0., 255.) as i32;
        let s = &self.settings;
        if s.tone.curves.0[s.curve_channel].0[s.curve_point] as i32 != val {
            self.set_number(P::CurveValue, val, cx);
        }
    }
    fn curve_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Cx) {
        if self.busy.is_some() || !self.commit_field(cx) {
            return;
        }
        let s = &mut self.settings;
        let graph = s.curve_bounds.get();
        let curve = s.tone.curves.0[s.curve_channel];
        let x = f32::from(e.position.x - graph.left()) / f32::from(graph.size.width).max(1.);
        let idx = (x * 4.).round().clamp(0., 4.) as usize;
        s.curve_point = idx;
        if e.click_count >= 2 {
            self.set_number(P::CurveValue, INPUT[idx] as i32, cx);
            return;
        }
        // Picking a knob must not nudge its value by a few pixels.
        let at = marker(graph, idx, curve);
        let dy = f32::from(e.position.y - at.y);
        let offset = if f32::from(e.position.x - at.x).hypot(dy) <= 9. {
            dy
        } else {
            0.
        };
        self.drag = Some(Drag::Curve(graph, offset));
        self.curve_move(graph, e.position.y, offset, cx);
        cx.notify();
    }
    pub(super) fn curve_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let channel = s.curve_channel;
        let selected = s.curve_point;
        let curve = s.tone.curves.0[channel];
        let store = s.curve_bounds.clone();
        let point_name = [
            tr!("黑场"),
            tr!("暗部"),
            tr!("中间调"),
            tr!("亮部"),
            tr!("白场"),
        ][selected];
        col()
            .gap(px(11.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("通道")))
                    .child(spacer())
                    .children(
                        [tr!("整体"), tr!("红"), tr!("绿"), tr!("蓝")]
                            .into_iter()
                            .enumerate()
                            .map(|(i, t)| {
                                button(A::CurveChannel(i), cx)
                                    .h(px(26.))
                                    .min_w(px(38.))
                                    .px(px(7.))
                                    .when(i == channel, |d| {
                                        d.bg(rgb(theme::selected()))
                                            .text_color(rgb(theme::ink()))
                                            .font_weight(FontWeight::MEDIUM)
                                    })
                                    .child(t)
                                    .when(s.tone.curves.0[i] != Curve::LINEAR, |d| {
                                        d.child(
                                            div()
                                                .size(px(4.))
                                                .rounded_full()
                                                .bg(rgb(theme::accent())),
                                        )
                                    })
                            }),
                    ),
            )
            .child(
                div()
                    .id("tone-curve")
                    .h(px(194.))
                    .w_full()
                    .flex_none()
                    .cursor(CursorStyle::ResizeUpDown)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::curve_down))
                    .child(
                        gpui::canvas(
                            move |b, _, _| store.set(b.dilate(px(-7.))),
                            move |b, _, w, _| draw_curve(b.dilate(px(-7.)), selected, curve, w),
                        )
                        .size_full(),
                    ),
            )
            .child(
                row()
                    .gap(px(12.))
                    .child(label(format!("{point_name}  {}", INPUT[selected])))
                    .child(hint("→"))
                    .child(self.field(tr!("输出"), P::CurveValue, cx)),
            )
            .when(channel == 0, |d| {
                d.child(
                    row().gap(px(5.)).children(
                        [
                            (tr!("提暗部"), Curve::LIFT),
                            (tr!("柔和"), Curve::SOFT),
                            (tr!("增对比"), Curve::CONTRAST),
                            (tr!("压高光"), Curve::LIGHTS),
                        ]
                        .map(|(name, c)| {
                            border_button(A::CurveShape(c), name, cx)
                                .px_0()
                                .flex_1()
                                .h(px(28.))
                                .text_size(px(12.))
                                .when(curve == c, |d| {
                                    d.bg(rgb(theme::selected())).text_color(rgb(theme::ink()))
                                })
                        }),
                    ),
                )
            })
            .child(hint(tr!("上下拖动控制点，双击恢复该点。")))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        border_button(A::CurveShape(Curve::LINEAR), tr!("还原当前"), cx).flex_1(),
                    )
                    .child(border_button(A::ResetCurves, tr!("还原全部曲线"), cx).flex_1()),
            )
    }
}
