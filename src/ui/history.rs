use super::*;

impl Pico {
    pub(super) fn history_panel(&self, cx: &mut Cx) -> Div {
        let doc = self.doc.as_ref().unwrap();
        let current = doc.past.len();
        let last = current + doc.future.len();
        let steps = doc
            .steps()
            .rev()
            .enumerate()
            .map(|(n, step)| {
                let index = last - n;
                let active = index == current;
                let pixels = &step.image.pixels;
                let (w, h) = pixels.dimensions();
                let jump = button(A::Jump(index), cx)
                    .aria_label(trf!("第 {index} 步，{}，{w} × {h}", step.label()))
                    .aria_selected(active)
                    .flex_1()
                    .min_w_0()
                    .h(px(52.))
                    .justify_start()
                    .gap(px(11.))
                    .when(active, |d| d.bg(rgb(theme::selected())))
                    .when(index > current, |d| {
                        d.child(glyph("redo", 14., theme::muted()))
                    })
                    .child(hint(format!("{index:02}")))
                    .child(
                        col()
                            .child(label(step.label()))
                            .child(hint(format!("{w} × {h} px"))),
                    )
                    .child(spacer())
                    .when(doc.is_exported(step), |d| d.child(hint(tr!("已导出"))))
                    .when(active, |d| d.child(glyph("check", 16., theme::accent())));
                row()
                    .gap(px(3.))
                    .flex_none()
                    .child(jump)
                    .when(step.adjustment.is_some(), |d| {
                        d.child(button(A::CopyAdjustment(Some(index)), cx).child(icon("copy", 15.)))
                    })
            })
            .collect::<Vec<_>>();
        let copied = cx
            .try_global::<crate::actions::Copied>()
            .map(|slot| slot.0.label());
        col()
            .gap(px(10.))
            .child(hint(tr!(
                "点击回到某一步，后续操作仍可重做。应用新修改会移除后续步骤。"
            )))
            .when(doc.current.annotations().is_some(), |d| {
                d.child(border_button(A::ReopenMarks, tr!("重新编辑这组标注"), cx))
            })
            .child(border_button(A::Duplicate, tr!("在新窗口打开当前副本"), cx))
            .child(border_button(
                A::Tool(Tool::Compare),
                tr!("比较图片差异…"),
                cx,
            ))
            .when_some(copied, |d, name| {
                d.child(
                    button(A::PasteAdjustment, cx)
                        .border_1()
                        .border_color(rgb(theme::line()))
                        .child(trf!("粘贴调整 · {name}")),
                )
            })
            .child(line())
            .child(col().gap(px(2.)).children(steps))
    }
}
