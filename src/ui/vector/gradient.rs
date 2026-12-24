use super::*;
use crate::ui::picker;
use pico::vector::StopPaint;

impl Pico {
    pub(super) fn gradient_panel(&self, paints: &Repaint, stop: StopPaint, cx: &mut Cx) -> Div {
        let group = stop.group;
        let gradients = paints.gradients();
        let n = gradients.len();
        let ramp = &gradients[group];
        let k = ramp.count();
        let kind = if ramp.radial {
            tr!("径向渐变")
        } else {
            tr!("线性渐变")
        };
        let stops = Rc::new(
            (0..k)
                .filter_map(|i| paints.stop(ramp.id(i)?))
                .collect::<Vec<_>>(),
        );
        let shifted = stops.iter().any(|s| s.original_offset != s.offset);
        col()
            .gap(px(8.))
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(format!("{kind}  {} / {n}", group + 1)))
                    .when(n > 1, |d| {
                        d.child(
                            row()
                                .gap(px(4.))
                                .child(
                                    button(A::ColorStop((group + n - 1) % n, 0), cx)
                                        .child(tr!("上一组")),
                                )
                                .child(
                                    button(A::ColorStop((group + 1) % n, 0), cx)
                                        .child(tr!("下一组")),
                                ),
                        )
                    }),
            )
            .child(bar(stops, stop, cx))
            .child(
                row()
                    .justify_between()
                    .child(hint(trf!("色标  {} / {k}", stop.index + 1)))
                    .when(shifted, |d| {
                        d.child(button(A::ResetOffsets, cx).child(tr!("还原位置")))
                    })
                    .child(
                        row()
                            .gap(px(4.))
                            .child(
                                button(A::ColorStop(group, (stop.index + k - 1) % k), cx)
                                    .child(tr!("上一个")),
                            )
                            .child(
                                button(A::ColorStop(group, (stop.index + 1) % k), cx)
                                    .child(tr!("下一个")),
                            ),
                    ),
            )
            .child(self.slider(tr!("色标位置"), P::PaintOffset, cx))
    }
}

fn bar(stops: Rc<Vec<StopPaint>>, selected: StopPaint, cx: &mut Cx) -> Div {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let at = bounds.clone();
    let choices = stops.clone();
    div()
        .debug_selector(|| "gradient-bar".to_string())
        .h(px(24.))
        .w_full()
        .flex_none()
        .cursor_pointer()
        .px(px(7.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, e: &MouseDownEvent, window, cx| {
                if app.busy.is_some() || !app.commit_field(cx) {
                    return;
                }
                let b = at.get();
                let x = (e.position.x - b.origin.x) / b.size.width;
                let width = f32::from(b.size.width).max(1.);
                // Favour the active handle when two stops overlap. Anchor the
                // drag to the handle, so a click near it never moves a stop.
                let closest = if (x - selected.offset).abs() * width <= 6. {
                    &selected
                } else {
                    choices
                        .iter()
                        .min_by(|a, b| (x - a.offset).abs().total_cmp(&(x - b.offset).abs()))
                        .unwrap()
                };
                app.dispatch(A::ColorStop(closest.group, closest.index), window, cx);
                if (x - closest.offset).abs() * width <= 8. {
                    app.settings.paint_history.end_drag();
                    let start = f32::from(e.position.x) - width * closest.offset;
                    app.drag = Some(Drag::Slider(P::PaintOffset, start, width, 0, 1000));
                }
            }),
        )
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    bounds.set(b);
                    crate::canvas::checker(window, b, b, None);
                    let x = |t: f32| b.origin.x + b.size.width * t;
                    let color = |s: &StopPaint| {
                        rgba((number(s.rgb) << 8) | (s.alpha * 255.).round() as u32)
                    };
                    let span = |a: f32, z: f32| {
                        Bounds::new(point(x(a), b.origin.y), size(x(z) - x(a), b.size.height))
                    };
                    let first = stops.first().unwrap();
                    let last = stops.last().unwrap();
                    if first.offset > 0. {
                        window.paint_quad(fill(span(0., first.offset), color(first)));
                    }
                    if last.offset < 1. {
                        window.paint_quad(fill(span(last.offset, 1.), color(last)));
                    }
                    let mut start = first;
                    for s in stops.iter().skip(1) {
                        if s.offset > start.offset
                            && (x(s.offset) - x(start.offset) >= px(0.5) || s.index == last.index)
                        {
                            picker::fill_bar(
                                window,
                                span(start.offset, s.offset),
                                90.,
                                color(start),
                                color(s),
                            );
                            start = s;
                        } else if s.offset == start.offset {
                            start = s
                        }
                    }
                    let center = |s: &StopPaint| point(x(s.offset), b.center().y);
                    if stops.len() <= 32 {
                        for s in &*stops {
                            if s.id != selected.id {
                                picker::ring(window, center(s), s.rgb)
                            }
                        }
                    }
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                center(&selected) - point(px(9.), px(9.)),
                                size(px(18.), px(18.)),
                            ),
                            rgb(theme::accent()),
                        )
                        .corner_radii(px(9.)),
                    );
                    picker::ring(window, center(&selected), selected.rgb);
                },
            )
            .size_full(),
        )
}
