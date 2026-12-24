//! Inspect two independent samples without changing the active tool.
use super::*;
use pico::colors::contrast::{Contrast, ratio};

#[derive(Clone, Copy)]
pub(crate) struct Pair {
    pub active: bool,
    pub values: [Value; 2],
    next: usize,
    dark: bool,
}
impl Default for Pair {
    fn default() -> Self {
        Self {
            active: false,
            values: [[63, 63, 63, 255], [255; 4]],
            next: 0,
            dark: false,
        }
    }
}
impl Pair {
    pub(crate) fn take(&mut self, v: Value) {
        self.values[self.next] = v;
        self.next = 1 - self.next;
    }
    pub(super) fn select(&mut self, background: bool) {
        self.next = usize::from(background)
    }
    pub(super) fn matte(&mut self, dark: bool) {
        self.dark = dark
    }
    fn result(self) -> Contrast {
        Contrast::new(
            self.values[0],
            self.values[1],
            if self.dark { [0; 3] } else { [255; 3] },
        )
    }
    pub(super) fn summary(self) -> String {
        let [fg, bg] = self.values;
        let matte = if bg[3] == 255 {
            ""
        } else if self.dark {
            tr!(" · 黑底")
        } else {
            tr!(" · 白底")
        };
        trf!(
            "文字 {} · 背景 {}{} · 对比度 {}",
            code(fg),
            code(bg),
            matte,
            display(self.result().ratio)
        )
    }
    pub(super) fn panel(self, cx: &mut Cx) -> Div {
        let c = self.result();
        let fg = rgb(number(c.foreground));
        let bg = rgb(number(c.background));
        let target = |b| A::Swatches(Action::Slot(b));
        let matte = |b| A::Swatches(Action::Matte(b));
        let colors = colors(cx).to_vec();
        col()
            .gap(px(11.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("文字与背景")))
                    .child(
                        button(A::Swatches(Action::Swap), cx)
                            .h(px(24.))
                            .child(tr!("互换")),
                    ),
            )
            .child(
                row()
                    .gap(px(7.))
                    .children(self.values.into_iter().enumerate().map(|(i, v)| {
                        let [r, g, b, _] = v;
                        plain_button(target(i == 1), cx)
                            .flex_1()
                            .h(px(58.))
                            .border_1()
                            .border_color(rgb(if self.next == i {
                                theme::accent()
                            } else {
                                theme::line()
                            }))
                            .px(px(8.))
                            .justify_start()
                            .child(
                                col()
                                    .gap(px(3.))
                                    .child(
                                        row()
                                            .gap(px(7.))
                                            .child(
                                                div()
                                                    .size(px(15.))
                                                    .rounded(px(3.))
                                                    .bg(rgb(number([r, g, b])))
                                                    .border_1()
                                                    .border_color(rgba(theme::swatch_edge())),
                                            )
                                            .child(label(if i == 0 {
                                                tr!("文字")
                                            } else {
                                                tr!("背景")
                                            })),
                                    )
                                    .child(hint(code(v))),
                            )
                    })),
            )
            .child(hint(if self.next == 0 {
                tr!("点击图片或色板取文字色。")
            } else {
                tr!("点击图片或色板取背景色。")
            }))
            .when(!colors.is_empty(), |d| {
                d.child(row().gap(px(6.)).children(colors.into_iter().map(|v| {
                    let [r, g, b, _] = v;
                    let c = rgb(number([r, g, b]));
                    plain_button(A::Swatches(Action::Sample(v)), cx)
                        .px_0()
                        .size(px(25.))
                        .bg(c)
                        .border_1()
                        .border_color(rgba(theme::swatch_edge()))
                        .hover(move |d| d.bg(c).border_color(rgb(theme::ink())))
                        .tooltip(move |_, cx| cx.new(|_| Tip(code(v).into())).into())
                })))
            })
            .when(self.values[1][3] != 255, |d| {
                d.child(tabs(
                    [
                        (tr!("衬白底"), matte(false), !self.dark),
                        (tr!("衬黑底"), matte(true), self.dark),
                    ],
                    cx,
                ))
            })
            .child(
                col()
                    .bg(bg)
                    .text_color(fg)
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgba(theme::swatch_edge()))
                    .p(px(14.))
                    .gap(px(7.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .line_height(px(30.))
                            .child(tr!("海岬  Aa  123")),
                    )
                    .child(div().text_size(px(13.)).child(tr!("灯塔和远处的帆船"))),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(display(c.ratio)),
                    )
                    .child(
                        button(A::Swatches(Action::Report), cx)
                            .child(icon("copy", 14.))
                            .child(tr!("复制结果")),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .child(hint(tr!("普通文字")))
                    .child(label(grade(c.ratio, 4.5, 7.))),
            )
            .child(
                row()
                    .justify_between()
                    .child(hint(tr!("大号文字")))
                    .child(label(grade(c.ratio, 3., 4.5))),
            )
            .when_some(c.suggestion(), |d, v| {
                let [r, g, b] = v;
                let sample = [r, g, b, 255];
                d.child(line())
                    .child(hint(trf!(
                        "建议文字色 · {}",
                        display(ratio(v, c.background))
                    )))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(
                                button(A::Swatches(Action::Copy(sample)), cx)
                                    .flex_1()
                                    .justify_start()
                                    .child(
                                        div()
                                            .size(px(21.))
                                            .rounded(px(4.))
                                            .bg(rgb(number(v)))
                                            .border_1()
                                            .border_color(rgba(theme::swatch_edge())),
                                    )
                                    .child(code(sample))
                                    .child(icon("copy", 14.)),
                            )
                            .child(border_button(
                                A::Swatches(Action::Keep(sample)),
                                tr!("加入色板"),
                                cx,
                            )),
                    )
            })
            .child(hint(tr!(
                "按 WCAG 2.2 文字对比度阈值检查。请在笔画内部取色，避开抗锯齿边缘。"
            )))
    }
}
fn grade(ratio: f64, aa: f64, aaa: f64) -> &'static str {
    if ratio >= aaa {
        tr!("通过 AAA")
    } else if ratio >= aa {
        tr!("通过 AA")
    } else {
        tr!("低于 AA")
    }
}
fn display(r: f64) -> String {
    format!("{:.2} ∶ 1", (r * 100.).floor() / 100.)
}
