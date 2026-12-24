//! Window-local proof colors. None means the transparency checkerboard.
use super::*;
impl Pico {
    pub(crate) fn dismiss_backdrop(&mut self, cx: &mut Cx) {
        self.backdrop_menu = false;
        if self
            .field
            .as_ref()
            .is_some_and(|f| f.param == P::PreviewColor)
        {
            self.field = None;
        }
        self.note.clear();
        self.error = false;
        cx.notify()
    }

    pub(super) fn backdrop_button(&self, cx: &mut Cx) -> Stateful<Div> {
        button(A::BackdropMenu, cx)
            .h(px(26.))
            .gap(px(4.))
            .when(self.backdrop_menu, |d| d.bg(rgb(theme::selected())))
            .when_some(self.backdrop, |d, c| {
                d.child(
                    div()
                        .size(px(13.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgba(0x00000022))
                        .bg(rgb(c)),
                )
            })
            .child(match self.backdrop {
                None => tr!("棋盘格"),
                Some(0xffffff) => tr!("白色底"),
                Some(0x27272a) => tr!("深色底"),
                _ => tr!("纯色底"),
            })
            .child(icon("down", 12.))
    }

    pub(super) fn backdrop_panel(&self, cx: &mut Cx) -> Div {
        let presets = [
            0x000000, 0x808080, 0xd6d6d8, 0xffecd6, 0xe85433, 0x8e51af, 0x2676df, 0x243352,
        ];
        let panel = col()
            .absolute()
            .bottom(px(40.))
            .right(px(16.))
            .w(px(264.))
            .bg(rgb(theme::paper()))
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(theme::line()))
            .shadow_md()
            .p(px(13.))
            .gap(px(11.))
            .occlude()
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("透明区域底色")))
                    .child(hint(tr!("仅预览"))),
            )
            .child(tabs(
                [
                    (tr!("棋盘格"), None),
                    (tr!("白色"), Some(0xffffff)),
                    (tr!("深色"), Some(0x27272a)),
                ]
                .map(|(s, c)| (s, A::PreviewOn(c), self.backdrop == c)),
                cx,
            ))
            .child(row().justify_between().children(presets.map(|c| {
                button(A::PreviewOn(Some(c)), cx)
                    .size(px(26.))
                    .p(px(2.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if self.backdrop == Some(c) {
                        rgb(theme::ink())
                    } else {
                        rgba(0)
                    })
                    .child(
                        div()
                            .size_full()
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgba(0x00000014))
                            .bg(rgb(c)),
                    )
            })))
            .child(
                row()
                    .gap(px(9.))
                    .child(hint(tr!("自定")))
                    .child(self.field("#", P::PreviewColor, cx))
                    .child(
                        button(A::CustomPreview, cx)
                            .size(px(34.))
                            .p(px(3.))
                            .border_1()
                            .border_color(rgb(theme::line()))
                            .child(div().size_full().rounded(px(4.)).bg(rgb(number(
                                self.typed_preview().unwrap_or(self.custom_backdrop),
                            )))),
                    ),
            )
            .when(self.error, |d| {
                d.child(hint(self.note.clone()).text_color(rgb(theme::red())))
            });
        div()
            .absolute()
            .inset_0()
            .child(div().absolute().inset_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, _, cx| {
                    app.dismiss_backdrop(cx);
                    cx.stop_propagation()
                }),
            ))
            .child(panel)
    }
}
