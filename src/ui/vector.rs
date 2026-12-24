use super::*;
mod gradient;
use pico::vector::Repaint;

const PER_PAGE: usize = 32;

impl Pico {
    pub(super) fn vector_panel(&self, paints: &Repaint, cx: &mut Cx) -> Div {
        let index = self.settings.swatch;
        let page = index / PER_PAGE;
        let all = paints.colors();
        let pages = all.len().div_ceil(PER_PAGE);
        let (source, count) = all[index];
        let id = self.settings.paint_slot;
        let (chosen, alpha) = paints.at(source, id);
        let selected = id.and_then(|id| paints.stop(id));
        let overrides = paints.individual(source);
        let start = page * PER_PAGE;
        let end = (start + PER_PAGE).min(all.len());
        col()
            .gap(px(12.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("原图颜色")))
                    .child(button(A::VectorBackground, cx).child(tr!("去底色")))
                    .when(!paints.gradients().is_empty() && selected.is_none(), |d| {
                        d.child(
                            button(A::ColorStop(0, 0), cx)
                                .child(trf!("渐变 · {} 组", paints.gradients().len())),
                        )
                    })
                    .child(hint(trf!("{} 色", all.len()))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children((start..end).map(|i| {
                        let c = all[i].0;
                        let (new, p) = paints.at(c, if i == index { id } else { None });
                        let opacity = u32::from(p);
                        plain_button(A::Swatch(i), cx)
                            .px_0()
                            .gap_0()
                            .size(px(28.))
                            .p(px(2.))
                            .border_1()
                            .border_color(if i == index {
                                rgb(theme::accent())
                            } else {
                                rgba(0)
                            })
                            .hover(|s| s.border_color(rgb(theme::ink())))
                            .child(
                                row()
                                    .size_full()
                                    .rounded(px(4.))
                                    .overflow_hidden()
                                    .bg(rgb(number(c)))
                                    .border_1()
                                    .border_color(rgba(theme::swatch_edge()))
                                    .when(c != new || opacity < 100, |d| {
                                        d.child(spacer()).child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                move |area, _, window, _| {
                                                    crate::canvas::checker(
                                                        window, area, area, None,
                                                    );
                                                    window.paint_quad(fill(
                                                        area,
                                                        rgba(
                                                            (number(new) << 8)
                                                                | (opacity * 255 / 100),
                                                        ),
                                                    ));
                                                },
                                            )
                                            .flex_1()
                                            .h_full(),
                                        )
                                    }),
                            )
                    })),
            )
            .when(pages > 1, |d| {
                d.child(
                    row()
                        .justify_between()
                        .when(page > 0, |r| {
                            r.child(button(A::Swatch(start - 1), cx).child(tr!("上一页")))
                        })
                        .child(hint(format!("{} / {pages}", page + 1)))
                        .when(page + 1 < pages, |r| {
                            r.child(button(A::Swatch(end), cx).child(tr!("下一页")))
                        }),
                )
            })
            .child(
                row()
                    .justify_between()
                    .child(format!("#{}", controls::hex(source)))
                    .when(id.is_some(), |d| {
                        d.child(label(tr!("单处")))
                            .child(button(A::Swatch(index), cx).child(tr!("切到同色")))
                    })
                    .when(id.is_none(), |d| {
                        d.child(hint(if overrides > 0 {
                            trf!("共 {count} 处 · 单改 {overrides} 处")
                        } else {
                            trf!("{count} 处")
                        }))
                    }),
            )
            .when_some(selected, |d, stop| {
                d.child(self.gradient_panel(paints, stop, cx))
            })
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("替换为")))
                    .child(button(A::HidePaint, cx).child(if alpha == 0 {
                        tr!("显示此色")
                    } else {
                        tr!("隐藏此色")
                    }))
                    .when(
                        chosen != source || alpha < 100 || (id.is_none() && overrides > 0),
                        |d| d.child(button(A::RestorePaint, cx).child(tr!("恢复原色"))),
                    ),
            )
            .child(self.palette(cx))
            .child(self.slider(tr!("不透明度"), P::PaintOpacity, cx))
            .when(paints.adjusted(), |d| {
                if paints.has_individual_edits() {
                    d.child(hint(tr!("包含单处修改，当前换色仅适用于这张图。")))
                } else {
                    d.child(
                        row()
                            .justify_between()
                            .child(button(A::CopyAdjustment(None), cx).child(tr!("复制换色参数")))
                            .child(
                                button(A::Batch(batch::BatchCommand::Vector), cx)
                                    .child(tr!("批量换色…")),
                            ),
                    )
                }
            })
            .child(line())
            .child(hint(if selected.is_some() {
                tr!("点击选择色标，拖动调整位置。引用此渐变的图形会一起变化。")
            } else if id.is_some() {
                tr!("仅调整点中的填充或描边。点击色板或普通点击画面，回到同色调整。")
            } else if !paints.gradients().is_empty() {
                tr!("⌘ 点击填充、描边或渐变可单独调整。也可点上方「渐变」选择色标。")
            } else if overrides > 0 {
                tr!("修改同色将覆盖此颜色的单处调整。⌘ 点击原图可单独修改一处。")
            } else {
                tr!("点击画面选取同色。⌘ 点击只改一处填充或描边。隐藏后可能露出下层图形。")
            }))
    }
}
