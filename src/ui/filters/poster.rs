use super::*;
use pico::poster::Poster;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Inks {
    Select(usize),
    Add,
    Remove,
    Start,
    Mono,
    Blue,
    Main,
    Paste,
    Saved,
    Copy,
}

fn opaque_colors(entries: &[[u8; 4]]) -> Vec<Color> {
    let mut list = vec![];
    for &[r, g, b, a] in entries {
        if a != 0 && !list.contains(&[r, g, b]) {
            list.push([r, g, b]);
        }
    }
    list
}

impl Pico {
    pub(crate) fn poster_action(&mut self, action: Inks, cx: &mut Cx) {
        use Inks::*;
        let s = &self.settings;
        let colors = &s.poster.colors;
        let mut index = 0;
        let replacement = match action {
            Copy => {
                let text = colors
                    .iter()
                    .map(|&c| format!("#{}", controls::hex(c)))
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                return self.message(trf!("已复制 {} 种颜色", colors.len()), false, cx);
            }
            Select(i) => {
                if i >= colors.len() {
                    return;
                }
                index = i;
                None
            }
            Add => {
                if colors.len() >= 8 {
                    return self.message(tr!("最多可使用 8 种颜色"), true, cx);
                }
                let c = self
                    .dominant()
                    .iter()
                    .map(|pin| pin.color)
                    .chain([
                        [255; 3],
                        [0; 3],
                        [128; 3],
                        [232, 86, 33],
                        [31, 49, 86],
                        [254, 201, 62],
                        [136, 112, 193],
                        [186, 216, 250],
                    ])
                    .find(|c| !colors.contains(c))
                    .unwrap();
                let mut v = colors.clone();
                index = v.len();
                v.push(c);
                Some(v)
            }
            Remove => {
                if colors.len() <= 2 {
                    return self.message(tr!("至少保留两种颜色"), true, cx);
                }
                let mut v = colors.clone();
                v.remove(s.ink_index);
                index = s.ink_index.min(v.len() - 1);
                Some(v)
            }
            Start => Some(Poster::default().colors),
            Mono => Some(vec![[0; 3], [255; 3]]),
            Blue => Some(vec![
                [18, 35, 70],
                [54, 86, 145],
                [126, 159, 195],
                [198, 218, 235],
                [252, 249, 239],
            ]),
            Main => Some(self.dominant().iter().map(|pin| pin.color).collect()),
            Saved => Some(opaque_colors(swatches::colors(cx))),
            Paste => {
                let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) else {
                    return self.message(tr!("请先复制 HEX 色值或 CSS 变量"), true, cx);
                };
                match pico::colors::palette::append(&[], &text) {
                    Ok(v) => Some(opaque_colors(&v)),
                    Err(e) => return self.message(e.to_string(), true, cx),
                }
            }
        };
        let s = &mut self.settings;
        if let Some(colors) = replacement {
            if colors.len() < 2 {
                return self.message(tr!("需要至少两个不同的可见颜色"), true, cx);
            }
            s.poster.colors = colors;
        }
        self.pick_target = false;
        s.ink_index = index;
        s.picker = s.picker.map(|h| Hsv::from_rgb(s.poster.colors[index], h.h));
        if matches!(action, Select(_)) {
            self.error = false;
            self.note.clear();
            cx.notify();
        } else {
            self.changed(cx)
        }
    }
    pub(super) fn poster_panel(&self, cx: &mut Cx) -> Div {
        use Inks::*;
        let s = &self.settings;
        let colors = &s.poster.colors;
        let group = |items: [(&'static str, Inks); 3], cx: &mut Cx| {
            row().gap(px(5.)).children(
                items.map(|(name, a)| border_button(A::InkSet(a), name, cx).px_0().flex_1()),
            )
        };
        col()
            .gap(px(10.))
            .child(group(
                [
                    (tr!("黑白"), Mono),
                    (tr!("蓝印"), Blue),
                    (tr!("海报"), Start),
                ],
                cx,
            ))
            .child(group(
                [
                    (tr!("图片主色"), Main),
                    (tr!("共享色板"), Saved),
                    (tr!("粘贴色值"), Paste),
                ],
                cx,
            ))
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(trf!("颜色  {} / 8", colors.len())))
                    .child(
                        row().gap(px(3.)).children(
                            [
                                (tr!("添加"), Add, colors.len() < 8),
                                (tr!("移除"), Remove, colors.len() > 2),
                                (tr!("复制"), Copy, true),
                            ]
                            .map(|(name, a, on)| {
                                button(A::InkSet(a), cx)
                                    .px(px(4.))
                                    .h(px(22.))
                                    .when(!on, |v| v.opacity(0.4))
                                    .child(name)
                            }),
                        ),
                    ),
            )
            .child(
                row()
                    .gap(px(3.))
                    .children(colors.iter().enumerate().map(|(i, &c)| {
                        let hex = format!("#{}", controls::hex(c));
                        plain_button(A::InkSet(Select(i)), cx)
                            .h(px(36.))
                            .flex_1()
                            .px(px(2.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(if i == s.ink_index {
                                rgb(theme::ink())
                            } else {
                                rgba(0)
                            })
                            .child(
                                div()
                                    .size_full()
                                    .rounded(px(3.))
                                    .bg(rgb(number(c)))
                                    .border_1()
                                    .border_color(rgba(theme::swatch_edge())),
                            )
                            .tooltip(move |_, cx| cx.new(|_| Tip(hex.clone().into())).into())
                    })),
            )
            .child(self.palette(cx))
            .child(line())
            .child(self.slider(tr!("网点强度"), P::Dither, cx))
            .when(s.poster.dither > 0, |d| {
                d.child(self.slider(tr!("网点大小"), P::Grain, cx))
            })
            .child(hint(if s.poster.dither == 0 {
                tr!("选中色块可改色。拖动网点强度，用疏密不同的色点表现中间色。")
            } else {
                tr!("按 ⌘1 查看网点细节。透明度沿用原图。")
            }))
    }
}
