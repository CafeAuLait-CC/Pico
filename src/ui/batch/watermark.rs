//! Only one native text field is live in a window. A dedicated subpanel
//! swaps watermark text in and restores the filename pattern on return.
use super::*;
use BatchCommand as B;
use Number as N;
use Watermark as W;
use pico::stamp::Stamp;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Watermark {
    Edit,
    Done,
    Logo,
    Text,
    Fields,
    Insert(&'static str),
    Color(Color),
    Blend(pico::stamp::Blend),
    Tile(bool),
    Align(bool, u32),
}

fn cmd(w: W) -> A {
    A::Batch(B::Watermark(w))
}

impl Pico {
    pub(super) fn watermark(&mut self, w: W, cx: &mut Cx) {
        let Some(state) = self.batch.as_mut() else {
            return;
        };
        if state.mode != Mode::Convert || state.clean {
            return;
        }
        match w {
            W::Edit => {
                state.watermark_open = true;
                state.options_scroll.set_offset(Default::default());
                let stamp = state.stamp.get_or_insert_default();
                self.entry.load(&stamp.text);
                self.entry.active = stamp.logo.is_none() && stamp.text.is_empty();
                if self.entry.active {
                    state.use_stamp = true;
                }
            }
            W::Done => state.close_watermark(&mut self.entry),
            W::Logo => self.load_photo(true, cx),
            W::Text => {
                let stamp = state.edit_stamp();
                stamp.logo = None;
                stamp.svg = None;
                self.entry.load(&stamp.text);
                self.entry.active = true;
                state.use_stamp = true;
            }
            W::Fields => {
                let stamp = state.edit_stamp();
                stamp.fields = !stamp.fields;
            }
            W::Insert(token) => {
                self.entry.insert(token);
                state.name_changed(&self.entry.text);
                state.enable_watermark();
            }
            W::Blend(mode) => state.edit_stamp().blend = mode,
            W::Color(c) => state.edit_stamp().color = c,
            W::Tile(tile) => state.edit_stamp().tile = tile,
            W::Align(x, v) => {
                let anchor = &mut state.edit_stamp().anchor;
                if x { anchor.0 = v } else { anchor.1 = v }
            }
        }
    }
}

impl BatchView {
    pub(crate) fn edit_stamp(&mut self) -> &mut Stamp {
        self.message.clear();
        self.own_watermark = true;
        self.stamp.get_or_insert_default()
    }
    pub(crate) fn enable_watermark(&mut self) {
        self.use_stamp = true
    }
    pub(crate) fn watermark_font(&self) -> &str {
        self.stamp.as_ref().map_or("", |s| s.family.as_str())
    }
    pub(crate) fn stamp_color(&self) -> Color {
        self.stamp.as_ref().map_or([63; 3], |s| s.color)
    }
    pub(super) fn close_watermark(&mut self, entry: &mut entry::Entry) {
        self.watermark_open = false;
        if self.stamp.as_ref().is_none_or(|s| !s.ready()) {
            self.use_stamp = false;
            self.stamp = None;
        }
        entry.load(&self.names.config.pattern);
        self.options_scroll.set_offset(Default::default());
        self.message.clear()
    }
    pub(super) fn valid_watermark(&mut self) -> bool {
        if !self.use_stamp {
            return true;
        }
        if let Some(s) = self.stamp.as_ref()
            && s.ready()
        {
            if s.logo.is_some() || s.text.chars().count() <= 256 {
                if s.fields && s.logo.is_none() {
                    let naming = self.names.current();
                    for (i, row) in self.rows.iter().enumerate() {
                        if let Err(err) = naming.watermark(s, &row.input, i) {
                            self.message = trf!("第 {} 张 · {err}", i + 1);
                            return false;
                        }
                    }
                }
                return true;
            }
            self.message = tr!("水印文字限 256 个字符").into();
        } else {
            self.message = tr!("请输入水印文字或选择图片").into();
        }
        false
    }
    pub(super) fn watermark_summary(&self, cx: &mut Cx) -> Div {
        if let Some(s) = self.stamp.as_ref() {
            row()
                .gap(px(8.))
                .child(check(
                    tr!("添加水印"),
                    A::Batch(B::UseStamp),
                    self.use_stamp,
                    cx,
                ))
                .child(
                    hint(if s.logo.is_some() {
                        tr!("图片").to_owned()
                    } else {
                        s.text.clone()
                    })
                    .flex_1()
                    .truncate(),
                )
                .child(text_button(cmd(W::Edit), tr!("设置…"), cx))
        } else {
            row()
                .justify_between()
                .child(label(tr!("水印")))
                .child(text_button(cmd(W::Edit), tr!("添加水印…"), cx))
        }
    }
    pub(super) fn watermark_panel(&self, editor: &Pico, cx: &mut Cx) -> Div {
        let Some(stamp) = &self.stamp else {
            return col();
        };
        let logo = stamp.logo.is_some();
        let field = |title, n, cx: &mut Cx| editor.batch_number(title, n, cx);
        let (x, y) = stamp.anchor;
        col()
            .p(px(20.))
            .gap(px(11.))
            .flex_none()
            .child(
                row()
                    .justify_between()
                    .child(check(
                        tr!("添加水印"),
                        A::Batch(B::UseStamp),
                        self.use_stamp,
                        cx,
                    ))
                    .child(border_button(cmd(W::Done), tr!("完成设置"), cx)),
            )
            .child(line())
            .child(tabs(
                [
                    (tr!("文字"), cmd(W::Text), !logo),
                    (tr!("图片…"), cmd(W::Logo), logo),
                ],
                cx,
            ))
            .when(!logo, |d| {
                d.child(editor.caption_field(cx))
                    .child(search::fonts::face_button(&stamp.family, cx))
                    .child(check(
                        tr!("按文件填入字段"),
                        cmd(W::Fields),
                        stamp.fields,
                        cx,
                    ))
                    .when(stamp.fields, |d| {
                        let sample = self
                            .rows
                            .get(self.page)
                            .map_or(std::path::Path::new(tr!("照片/海岬.png")), |r| &r.input);
                        let result = self.names.current().watermark(stamp, sample, self.page);
                        d.child(
                            row().gap(px(4.)).children(
                                [
                                    (tr!("原名"), tr!("{原名}")),
                                    (tr!("序号"), tr!("{序号}")),
                                    (tr!("目录"), tr!("{目录}")),
                                ]
                                .map(|(t, k)| {
                                    border_button(cmd(W::Insert(k)), t, cx)
                                        .child("＋")
                                        .flex_1()
                                        .h(px(28.))
                                }),
                            ),
                        )
                        .child(match result {
                            Ok(s) => hint(trf!("当前  {}", s.text)).truncate(),
                            Err(e) => hint(e.to_string()).text_color(rgb(theme::red())),
                        })
                    })
                    .child(
                        row()
                            .gap(px(8.))
                            .children([[255; 3], [63; 3], [0; 3]].map(|c| {
                                plain_button(cmd(W::Color(c)), cx)
                                    .size(px(22.))
                                    .bg(rgb(number(c)))
                                    .border_1()
                                    .border_color(rgb(theme::line()))
                            }))
                            .child(editor.field(tr!("颜色  #"), P::BatchStamp, cx)),
                    )
            })
            .when_some(stamp.logo.as_ref(), |d, img| {
                d.child(hint(trf!(
                    "{} × {} px · 点「图片」更换",
                    img.width(),
                    img.height()
                )))
            })
            .child(line())
            .child(tabs(
                [
                    (tr!("单个"), cmd(W::Tile(false)), !stamp.tile),
                    (tr!("平铺"), cmd(W::Tile(true)), stamp.tile),
                ],
                cx,
            ))
            .when(!stamp.tile, |d| {
                d.child(tabs(
                    [
                        (tr!("靠左"), 0),
                        (tr!("居中"), 500_000),
                        (tr!("靠右"), 1_000_000),
                    ]
                    .map(|(t, n)| (t, cmd(W::Align(true, n)), x == n)),
                    cx,
                ))
                .child(tabs(
                    [
                        (tr!("顶部"), 0),
                        (tr!("中间"), 500_000),
                        (tr!("底部"), 1_000_000),
                    ]
                    .map(|(t, n)| (t, cmd(W::Align(false, n)), y == n)),
                    cx,
                ))
                .child(field(tr!("边距 %"), N::StampMargin, cx))
            })
            .when(stamp.tile, |d| {
                d.child(field(tr!("平铺间距 %"), N::StampGap, cx))
            })
            .child(field(tr!("相对宽度 %"), N::StampWidth, cx))
            .child(field(tr!("旋转角度 °"), N::StampAngle, cx))
            .child(field(tr!("不透明度 %"), N::StampOpacity, cx))
            .child(crate::ui::markup::blend_options(
                stamp.blend,
                |b| cmd(W::Blend(b)),
                cx,
            ))
            .child(hint(tr!(
                "单个水印可点击定位或拖动。样图按比例缩小，点击「导出预览」核对最终效果。"
            )))
    }
}
