//! A small, in-memory palette shared by all editor windows.
use super::*;
mod contrast;
pub(crate) use contrast::Pair;
type Value = [u8; 4];
#[derive(Default, Clone)]
pub(crate) struct Swatches(Vec<Value>, Option<Vec<Value>>);
impl Global for Swatches {}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Action {
    Save,
    Paste,
    Sheet,
    Clear,
    Undo,
    Contrast(bool),
    Sample(Value),
    Keep(Value),
    Swap,
    Slot(bool),
    Matte(bool),
    Report,
    Remove(Value),
    Copy(Value),
    CopyAll(bool),
    Use(Value),
}

pub(crate) use pico::colors::palette::code;
fn replace(entries: Vec<Value>, cx: &mut Cx) {
    if colors(cx) != entries {
        let previous = colors(cx).to_vec();
        cx.set_global(Swatches(entries, Some(previous)));
        cx.refresh_windows();
    }
}

pub(super) fn colors(cx: &App) -> &[Value] {
    cx.try_global::<Swatches>().map_or(&[], |s| &s.0)
}

impl Pico {
    pub(crate) fn remember(&mut self, color: Value, cx: &mut Cx) {
        let mut entries = colors(cx).to_vec();
        if entries.contains(&color) {
            self.message(trf!("{} 已在色板中", code(color)), false, cx);
            return;
        }
        if entries.len() == 8 {
            self.message(
                if self.inspect {
                    tr!("色板已满，请先移除颜色")
                } else {
                    tr!("色板已满，按 I 可移除颜色")
                },
                true,
                cx,
            );
            return;
        }
        entries.push(color);
        replace(entries, cx);
        self.message(trf!("已收集 {}", code(color)), false, cx);
    }
    pub(crate) fn swatch_action(&mut self, a: Action, cx: &mut Cx) {
        let (text, label) = match a {
            Action::Paste => {
                let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
                    return self.message(tr!("请先复制 HEX 色值或 CSS 变量"), true, cx);
                };
                match pico::colors::palette::append(colors(cx), &text) {
                    Ok(list) => {
                        let n = list.len() - colors(cx).len();
                        replace(list, cx);
                        self.message(
                            if n == 0 {
                                tr!("这些颜色已在色板中").into()
                            } else {
                                trf!("已添加 {n} 种颜色")
                            },
                            false,
                            cx,
                        );
                    }
                    Err(e) => self.message(e.to_string(), true, cx),
                }
                return;
            }
            Action::Clear => return replace(vec![], cx),
            Action::Undo => {
                if let Some(previous) = cx.try_global::<Swatches>().and_then(|s| s.1.clone()) {
                    replace(previous, cx)
                }
                return;
            }
            Action::Sheet => {
                let entries = colors(cx).to_vec();
                self.job(
                    tr!("正在制作色卡"),
                    move || {
                        let image = files::decode(pico::colors::palette::sheet(&entries)?, true)?;
                        let tex = tasks::texture(&image.pixels);
                        Ok((tr!("色卡.svg").to_owned(), image, tex))
                    },
                    Self::show_copy,
                    cx,
                );
                return;
            }
            Action::Contrast(on) => {
                self.inspect = true;
                self.pick_target = false;
                self.drag = None;
                self.contrast.active = on;
                return;
            }
            Action::Swap => return self.contrast.values.swap(0, 1),
            Action::Slot(bg) => return self.contrast.select(bg),
            Action::Matte(dark) => return self.contrast.matte(dark),
            Action::Sample(v) => return self.contrast.take(v),
            Action::Keep(v) => return self.remember(v, cx),
            Action::Report => (self.contrast.summary(), tr!("对比度").into()),
            Action::Save => {
                let [r, g, b] = self.target();
                return self.remember([r, g, b, 255], cx);
            }
            Action::Remove(c) => {
                let entries = colors(cx).iter().copied().filter(|v| *v != c).collect();
                replace(entries, cx);
                return;
            }
            Action::Copy(c) => (code(c), code(c)),
            Action::CopyAll(css) => {
                let entries = colors(cx);
                if entries.is_empty() {
                    return;
                }
                let mut lines = vec![];
                for (i, c) in entries.iter().enumerate() {
                    let value = code(*c);
                    lines.push(if css {
                        format!("  --color-{}: {value};", i + 1)
                    } else {
                        value
                    })
                }
                let text = lines.join("\n");
                let text = if css {
                    format!(":root {{\n{text}\n}}")
                } else {
                    text
                };
                (text, trf!("{} 种颜色", entries.len()))
            }
            Action::Use([r, g, b, _]) => return self.set_color([r, g, b], cx),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.message(trf!("已复制 {label}"), false, cx)
    }
    pub(super) fn saved_colors(&self, cx: &mut Cx) -> Div {
        let saved = colors(cx).to_vec();
        row()
            .gap(px(5.))
            .child(hint(tr!("色板")))
            .children(saved.into_iter().map(|value| {
                let [r, g, b, _] = value;
                let color = rgb(number([r, g, b]));
                plain_button(A::Swatches(Action::Use(value)), cx)
                    .px_0()
                    .size(px(20.))
                    .bg(color)
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgba(theme::swatch_edge()))
                    .hover(move |s| s.bg(color).border_color(rgb(theme::ink())))
                    .tooltip(move |_, cx| {
                        cx.new(|_| Tip(trf!("使用 RGB  #{}", controls::hex([r, g, b])).into()))
                            .into()
                    })
            }))
            .child(spacer())
            .child(
                button(A::Swatches(Action::Save), cx)
                    .h(px(24.))
                    .px(px(2.))
                    .child(icon("plus", 14.)),
            )
    }

    pub(super) fn inspect_panel(&self, probe: Option<&detail::Probe>, cx: &mut Cx) -> Div {
        let saved = colors(cx).to_vec();
        let c = probe.map(|p| p.sample);
        let value = c.map_or_else(|| "—".to_owned(), code);
        let rgb_text = c.map_or_else(
            || tr!("将指针移到图片上").to_owned(),
            |[r, g, b, a]| format!("RGB  {r}  {g}  {b}    A  {a}"),
        );
        let status = trf!("色板    {} / 8", saved.len());
        col()
            .flex_none()
            .w(px(inspector_width()))
            .h_full()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(
                row()
                    .px(px(20.))
                    .h(px(54.))
                    .flex_none()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr!("放大取色")),
                    )
                    .child(text_button(A::Inspect, tr!("返回"), cx)),
            )
            .child(
                col()
                    .id("sample-list")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .px(px(20.))
                    .child(
                        col()
                            .flex_none()
                            .gap(px(14.))
                            .pb(px(16.))
                            .child(
                                row()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .size(px(53.))
                                            .rounded(px(6.))
                                            .border_1()
                                            .border_color(rgba(theme::swatch_edge()))
                                            .bg(rgb(c.map_or(theme::panel(), |[r, g, b, _]| {
                                                number([r, g, b])
                                            }))),
                                    )
                                    .child(
                                        col()
                                            .gap(px(5.))
                                            .child(
                                                div()
                                                    .text_size(px(18.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(value),
                                            )
                                            .child(hint(rgb_text)),
                                    ),
                            )
                            .child(tabs(
                                [
                                    (
                                        tr!("收集颜色"),
                                        A::Swatches(Action::Contrast(false)),
                                        !self.contrast.active,
                                    ),
                                    (
                                        tr!("对比度"),
                                        A::Swatches(Action::Contrast(true)),
                                        self.contrast.active,
                                    ),
                                ],
                                cx,
                            ))
                            .when(self.contrast.active, |d| d.child(self.contrast.panel(cx)))
                            .when(!self.contrast.active, |d| {
                                d.child(self.collection(&saved, status, cx))
                            }),
                    ),
            )
    }

    fn collection(&self, saved: &[Value], status: String, cx: &mut Cx) -> Div {
        let can_undo = cx.try_global::<Swatches>().is_some_and(|s| s.1.is_some());
        let cmd = A::Swatches;
        col()
            .gap(px(9.))
            .child(hint(tr!("单击复制，Shift 点击添加到色板。")))
            .child(line())
            .child(
                row()
                    .gap(px(3.))
                    .child(label(status))
                    .child(spacer())
                    .when(can_undo, |d| {
                        d.child(
                            button(cmd(Action::Undo), cx)
                                .px(px(5.))
                                .child(icon("undo", 14.))
                                .tooltip(|_, cx| {
                                    cx.new(|_| Tip(tr!("切换到上次的色板").into())).into()
                                }),
                        )
                    })
                    .when(!saved.is_empty(), |d| {
                        d.child(text_button(cmd(Action::Clear), tr!("清空"), cx).px(px(5.)))
                    })
                    .child(text_button(cmd(Action::Paste), tr!("粘贴"), cx).px(px(5.))),
            )
            .child(col().gap(px(3.)).children(saved.iter().copied().map(|v| {
                let [r, g, b, _] = v;
                row()
                    .gap(px(4.))
                    .child(
                        button(A::Swatches(Action::Copy(v)), cx)
                            .aria_label(trf!("复制颜色 {}", controls::hex([r, g, b])))
                            .flex_1()
                            .justify_start()
                            .gap(px(12.))
                            .px(px(4.))
                            .child(
                                div()
                                    .size(px(24.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgba(theme::swatch_edge()))
                                    .bg(rgb(number([r, g, b]))),
                            )
                            .child(code(v))
                            .child(spacer())
                            .child(icon("copy", 13.)),
                    )
                    .child(
                        button(A::Swatches(Action::Remove(v)), cx)
                            .aria_label(trf!("移除颜色 {}", controls::hex([r, g, b])))
                            .child(icon("minus", 14.)),
                    )
            })))
            .when(!saved.is_empty(), |d| {
                d.child(
                    row().gap(px(5.)).children(
                        [
                            (Action::CopyAll(false), tr!("复制 HEX")),
                            (Action::CopyAll(true), tr!("复制 CSS")),
                            (Action::Sheet, tr!("制作色卡")),
                        ]
                        .map(|(a, t)| border_button(cmd(a), t, cx).px_0().flex_1()),
                    ),
                )
            })
            .child(hint(tr!(
                "可粘贴 HEX 列表或 CSS 变量。各窗口共享色板，在选色器里点击即可用色。"
            )))
    }
}
