use super::*;

pub(super) fn fill_bar(window: &mut Window, b: Bounds<Pixels>, angle: f32, start: Rgba, end: Rgba) {
    let grad = linear_gradient(
        angle,
        linear_color_stop(start, 0.),
        linear_color_stop(end, 1.),
    )
    .color_space(ColorSpace::Srgb);
    window.paint_quad(fill(b, grad));
}
pub(super) fn ring(window: &mut Window, center: Point<Pixels>, color: Color) {
    for (r, c) in [(7., 0x242428), (6., 0xffffff), (4., number(color))] {
        let radius = px(r);
        window.paint_quad(
            fill(
                Bounds::new(
                    center - point(radius, radius),
                    size(radius * 2., radius * 2.),
                ),
                rgb(c),
            )
            .corner_radii(radius),
        );
    }
}

impl Pico {
    pub(crate) fn pick_hsv(&mut self, hue: bool, b: Bounds<Pixels>, p: Point<Pixels>, cx: &mut Cx) {
        let Some(mut color) = self.settings.picker else {
            return;
        };
        let x = ((p.x - b.origin.x) / b.size.width.max(px(1.))).clamp(0., 1.);
        let y = ((p.y - b.origin.y) / b.size.height.max(px(1.))).clamp(0., 1.);
        if hue {
            color.h = x
        } else {
            color.s = x;
            color.v = 1. - y;
        }
        if self.target() != color.rgb() {
            self.set_color(color.rgb(), cx)
        }
        self.settings.picker = Some(color);
        cx.notify();
    }

    pub(super) fn color_map(&self, hue: bool, color: Hsv, cx: &mut Cx) -> impl IntoElement {
        let cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let store = cell.clone();
        div()
            .id(if hue { "hue" } else { "sv" })
            .h(px(if hue { 18. } else { 112. }))
            .w_full()
            .cursor(if hue {
                CursorStyle::ResizeLeftRight
            } else {
                CursorStyle::Crosshair
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                    if app.busy.is_some() || !app.commit_field(cx) {
                        return;
                    }
                    app.entry.blur();
                    app.settings.paint_history.end_drag();
                    app.drag = Some(Drag::ColorMap(hue, cell.get()));
                    app.pick_hsv(hue, cell.get(), e.position, cx)
                }),
            )
            .child(
                gpui::canvas(
                    move |b, _, _| store.set(b),
                    move |b, _, w, _| {
                        let pure = |h| Hsv { h, s: 1., v: 1. }.rgb();
                        let width = b.size.width;
                        let height = b.size.height;
                        let corner = b.origin;
                        if hue {
                            for i in 0..6 {
                                let a = i as f32 / 6.;
                                let z = (i + 1) as f32 / 6.;
                                let start = (corner.x + width * a).round();
                                let end = (corner.x + width * z).round();
                                let bar = Bounds::new(
                                    point(start, corner.y + px(3.)),
                                    size(end - start, height - px(6.)),
                                );
                                fill_bar(w, bar, 90., rgb(number(pure(a))), rgb(number(pure(z))));
                            }
                            ring(
                                w,
                                corner + point(width * color.h, height / 2.),
                                pure(color.h),
                            )
                        } else {
                            fill_bar(w, b, 90., rgb(0xffffff), rgb(number(pure(color.h))));
                            fill_bar(w, b, 180., rgba(0x00000000), rgb(0));
                            ring(
                                w,
                                corner + point(width * color.s, height * (1. - color.v)),
                                color.rgb(),
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
}
