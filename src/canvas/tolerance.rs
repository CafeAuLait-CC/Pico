//! Drag horizontally from a sample to tune its tolerance. Anchor the
//! readout at the seed even when the pointer leaves the image.
use super::*;

impl Pico {
    pub(super) fn drag_tolerance(
        &mut self,
        p: Param,
        start: Point<Pixels>,
        original: u8,
        x: Pixels,
        cx: &mut Context<Self>,
    ) {
        let dx = f32::from(x - start.x);
        // Leave enough play for a normal click or a trackpad tap.
        let delta = ((dx.abs() - 4.).max(0.) * dx.signum() / 2.).round() as i32;
        let (value, min, max) = self.range(p);
        let next = (i32::from(original) + delta).clamp(min, max);
        if value != next {
            self.set_number(p, next, cx)
        }
    }
    pub(super) fn tolerance_label(&self) -> Option<Div> {
        let Drag::Tolerance(p, at, original) = self.drag? else {
            return None;
        };
        let (value, _, max) = self.range(p);
        if value == i32::from(original) {
            return None;
        }
        let bounds = self.layout.get().viewport;
        let pos = at - bounds.origin;
        let x = (pos.x - px(45.))
            .min(bounds.size.width - px(96.))
            .max(px(6.));
        let y = if pos.y < px(62.) {
            pos.y + px(22.)
        } else {
            pos.y - px(56.)
        };
        Some(
            div()
                .absolute()
                .left(x)
                .top(y)
                .w(px(90.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(6.))
                .bg(rgba(0x202124ef))
                .text_color(rgb(0xffffff))
                .text_size(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().flex().justify_between().child(tr!("容差")).child(
                    if p == Param::Tolerance
                        && self.settings.key.metric == pico::mask::Metric::Hue
                        && !self.settings.key.has_neutral_sample()
                    {
                        format!("{value}°")
                    } else {
                        value.to_string()
                    },
                ))
                .child(
                    div().h(px(2.)).bg(rgb(0x646468)).child(
                        div()
                            .h_full()
                            .w(px(70. * value as f32 / max as f32))
                            .bg(rgb(0xffffff)),
                    ),
                ),
        )
    }
}
