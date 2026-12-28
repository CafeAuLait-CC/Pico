//! Reuse the editor's IME-enabled search field. Font names are loaded off
//! the UI thread and only visible rows shape a type sample.
use super::*;
use pico::markup::fonts::catalog;

pub(crate) struct FontSearch {
    pub list: UniformListScrollHandle,
    current: usize,
}
pub(super) fn results(text: &str) -> Vec<usize> {
    catalog()
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.matches(text).then_some(i))
        .collect()
}

pub(crate) fn face_button(family: &str, cx: &mut Cx) -> impl IntoElement {
    let name = if family.is_empty() {
        tr!("默认字体")
    } else {
        family
    };
    button(A::Fonts, cx)
        .border_1()
        .border_color(rgb(theme::line()))
        .gap(px(7.))
        .justify_start()
        .child(hint(tr!("字体")))
        .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
        .child(icon("down", 13.))
}

impl Pico {
    pub(crate) fn choose_font(&mut self, cx: &mut Cx) {
        let current = if let Some(s) = &self.batch {
            if !s.watermark_open || s.active() {
                return;
            }
            s.watermark_font()
        } else if self.tool == Tool::Mark {
            &self.settings.mark.family
        } else if self.tool == Tool::Stamp {
            &self.settings.stamp.family
        } else {
            return;
        }
        .to_owned();
        self.job(
            tr!("正在读取本机字体"),
            move || {
                Ok(catalog()
                    .iter()
                    .position(|f| f.name == current)
                    .unwrap_or_default())
            },
            |app, index, cx| {
                app.find_tool(false, cx);
                let search = app.finder.as_mut().unwrap();
                let list = UniformListScrollHandle::new();
                list.scroll_to_item(index, ScrollStrategy::Center);
                search.selected = index;
                search.fonts = Some(FontSearch {
                    list,
                    current: index,
                });
            },
            cx,
        );
    }
    pub(crate) fn pick_font(&mut self, index: usize, cx: &mut Cx) {
        let Some(f) = catalog().get(index) else {
            return;
        };
        if let Some(s) = &mut self.batch {
            if s.watermark_open && !s.active() {
                s.edit_stamp().family.clone_from(&f.name);
                cx.notify();
            }
            return;
        }
        if self.tool == Tool::Mark {
            let mark = &mut self.settings.mark;
            mark.family.clone_from(&f.name);
            if mark.shape == Shape::Text && mark.ready() {
                let size = self.size();
                self.settings.mark.contain_caption(size);
            }
        } else if self.tool == Tool::Stamp {
            self.settings.stamp.family.clone_from(&f.name);
        } else {
            return;
        }
        self.changed(cx)
    }
    pub(super) fn font_panel(&self, search: &Search, fonts: &FontSearch, cx: &mut Cx) -> Div {
        let list = results(&self.entry.text);
        let count = list.len();
        let current = fonts.current;
        let selected = search.selected;
        let sample = search
            .parked
            .text
            .trim()
            .chars()
            .take(20)
            .collect::<String>();
        let sample = if sample.is_empty() {
            tr!("海岬  Pico  032").to_owned()
        } else {
            sample.replace('\n', " ")
        };
        col()
            .w(px(inspector_width()))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(
                col()
                    .p(px(14.))
                    .gap(px(8.))
                    .flex_none()
                    .child(
                        row()
                            .justify_between()
                            .child(label(tr!("本机字体")))
                            .child(button(A::Reset, cx).child(tr!("取消  Esc"))),
                    )
                    .child(self.caption_field(cx)),
            )
            .child(
                div()
                    .min_h_0()
                    .flex_1()
                    .px(px(10.))
                    .when(count == 0, |d| {
                        d.child(hint(tr!("没有找到匹配的字体。")).p(px(8.)))
                    })
                    .when(count > 0, |d| {
                        d.child(
                            uniform_list(
                                "font-families",
                                count,
                                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .map(|i| {
                                            let id = list[i];
                                            let f = &catalog()[id];
                                            let value = if f.name == f.label || f.name.is_empty() {
                                                f.label.clone()
                                            } else {
                                                format!("{}  ·  {}", f.label, f.name)
                                            };
                                            row()
                                                .id(("font", id))
                                                .role(Role::Button)
                                                .aria_label(value.clone())
                                                .w_full()
                                                .min_w_0()
                                                .h(px(56.))
                                                .rounded(px(5.))
                                                .cursor_pointer()
                                                .px(px(10.))
                                                .when(i == selected, |d| {
                                                    d.bg(rgb(theme::selected()))
                                                })
                                                .when(i != selected, |d| {
                                                    d.hover(|v| v.bg(rgb(theme::panel())))
                                                })
                                                .child(
                                                    col()
                                                        .gap(px(2.))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(hint(value).truncate())
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(px(16.))
                                                                .when(!f.name.is_empty(), |d| {
                                                                    d.font_family(f.name.clone())
                                                                })
                                                                .child(sample.clone()),
                                                        ),
                                                )
                                                .when(current == id, |d| {
                                                    d.child(glyph("check", 15., theme::accent()))
                                                })
                                                .on_click(cx.listener(move |app, _, w, cx| {
                                                    app.dispatch(A::FontPick(id), w, cx)
                                                }))
                                        })
                                        .collect::<Vec<_>>()
                                }),
                            )
                            .track_scroll(&fonts.list)
                            .size_full(),
                        )
                    }),
            )
            .child(line())
            .child(
                hint(tr!("↑ ↓ 选择    Return 使用    Esc 取消"))
                    .p(px(16.))
                    .flex_none(),
            )
    }
}
