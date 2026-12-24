use super::*;
use Command as A;

impl Pico {
    pub(crate) fn select_mapping(&mut self, color: Color, cx: &mut Cx) {
        let s = &mut self.settings;
        s.sample = color;
        s.target = s.remap.find(color).and_then(|p| p.to).unwrap_or(color);
        s.picker = s.picker.map(|h| Hsv::from_rgb(s.target, h.h));
        self.pick_target = false;
        self.note.clear();
        self.error = false;
        cx.notify();
    }
    pub(crate) fn update_mapping(&mut self, to: Option<Color>, cx: &mut Cx) {
        let s = &mut self.settings;
        if let Err(err) = s.remap.change(s.sample, to) {
            self.message(err.to_string(), true, cx);
            return;
        }
        if let Some(c) = to {
            s.target = c;
            s.picker = s.picker.map(|h| Hsv::from_rgb(c, h.h));
        }
        self.pick_target = false;
        self.changed(cx)
    }
    pub(super) fn remap_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let current = s.remap.find(s.sample);
        let pairs = s.remap.pairs();
        let clear = current.is_some_and(|p| p.to.is_none());
        col()
            .gap(px(11.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("原色")))
                    .child(hint(tr!("点击图片或主色取样"))),
            )
            .child(
                row()
                    .gap(px(9.))
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(px(5.))
                            .bg(rgb(number(s.sample)))
                            .border_1()
                            .border_color(rgb(theme::line())),
                    )
                    .child(self.field("#", P::Sample, cx))
                    .child(
                        button(A::MapRemove, cx)
                            .when(current.is_none(), |d| d.opacity(0.35))
                            .child(tr!("恢复原色")),
                    ),
            )
            .child(self.source_swatches(false, cx))
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("替换为")))
                    .child(check(tr!("透明"), A::MapErase, clear, cx))
                    .child(
                        button(A::MapSwap, cx)
                            .when(current.is_none() || clear, |d| d.opacity(0.35))
                            .child(tr!("互换两色")),
                    ),
            )
            .when(!clear, |d| d.child(self.palette(cx)))
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("替换列表")))
                    .child(hint(format!("{} / 12", pairs.len()))),
            )
            .when(pairs.is_empty(), |d| {
                d.child(hint(tr!("选定目标色会加入列表。再取一种原色可继续添加。")))
            })
            .when(!pairs.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .children(pairs.iter().map(|p| {
                            plain_button(A::MapSelect(p.from), cx)
                                .px(px(2.))
                                .w(px(38.))
                                .h(px(28.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(if p.from == s.sample {
                                    rgb(theme::accent())
                                } else {
                                    rgba(0)
                                })
                                .hover(|d| d.border_color(rgb(theme::ink())))
                                .child(
                                    row()
                                        .w_full()
                                        .h(px(21.))
                                        .rounded(px(3.))
                                        .overflow_hidden()
                                        .border_1()
                                        .border_color(rgba(0x00000024))
                                        .child(div().flex_1().h_full().bg(rgb(number(p.from))))
                                        .child(if let Some(to) = p.to {
                                            div().flex_1().h_full().bg(rgb(number(to)))
                                        } else {
                                            col()
                                                .flex_1()
                                                .h_full()
                                                .justify_center()
                                                .items_center()
                                                .bg(rgb(theme::panel()))
                                                .child(icon("minus", 11.))
                                        }),
                                )
                        })),
                )
            })
            .child(self.slider(tr!("颜色容差"), P::MapTolerance, cx))
            .child(self.slider(tr!("容差过渡"), P::MapFeather, cx))
            .child(
                row()
                    .justify_between()
                    .child(check(tr!("保留明暗"), A::MapShade, s.remap.shade, cx))
                    .child(check(tr!("显示掩码"), A::Mask, self.mask, cx)),
            )
            .when(self.mask, |d| d.child(self.mask_buttons(cx)))
            .child(hint(tr!(
                "按最接近的原色一次匹配，各组互不叠加。左边是原色，右边是结果。"
            )))
    }
}
