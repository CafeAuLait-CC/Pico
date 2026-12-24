use super::*;
use pico::qr::Matrix;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
struct Options {
    high: bool,
    ink: Color,
    scale: u32,
}

pub(crate) struct Maker {
    parked: entry::Entry,
    options: Options,
    preview: Option<Arc<Matrix>>,
    request: Option<(String, bool)>,
    job: Option<Task<()>>,
    error: Option<String>,
}
impl Pico {
    pub(crate) fn open_qr(&mut self, cx: &mut Cx) {
        self.drag = None;
        self.note.clear();
        self.error = false;
        self.blank
            .get_or_insert_with(|| super::blank::Blank::new(None));
        self.qr = Some(Maker {
            parked: std::mem::take(&mut self.entry),
            options: Options {
                high: false,
                ink: [0; 3],
                scale: 12,
            },
            preview: None,
            request: None,
            job: None,
            error: None,
        });
        self.entry.qr = true;
        self.entry.multiline = true;
        self.entry.active = true;
        cx.notify()
    }
    pub(crate) fn close_qr(&mut self) {
        if let Some(maker) = self.qr.take() {
            self.entry = maker.parked;
        }
    }
    pub(crate) fn refresh_qr(&mut self, cx: &mut Cx) {
        let Some(maker) = &mut self.qr else { return };
        if maker
            .request
            .as_ref()
            .is_some_and(|(prev, high)| prev == &self.entry.text && *high == maker.options.high)
        {
            return;
        }
        maker.request = Some((self.entry.text.clone(), maker.options.high));
        maker.job = None;
        maker.preview = None;
        maker.error = None;
        self.note.clear();
        self.error = false;
        cx.notify();
        let text = self.entry.text.clone();
        if text.trim().is_empty() {
            return;
        }
        let opt = maker.options;
        maker.job = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(90))
                .await;
            let result = cx
                .background_spawn(async move {
                    tasks::guarded(|| Matrix::encode(&text, opt.high).map(Arc::new))
                })
                .await;
            _ = this.update(cx, |app, cx| {
                let Some(maker) = &mut app.qr else { return };
                match result {
                    Ok(value) => maker.preview = Some(value),
                    Err(e) => maker.error = Some(e.to_string()),
                }
                cx.notify()
            });
        }));
    }
    pub(crate) fn qr_action(&mut self, a: Command, cx: &mut Cx) {
        let Some(qr) = self.qr.as_mut() else { return };
        match a {
            A::Reset | A::Close | A::Blank => {
                self.close_qr();
                if a != A::Blank {
                    self.blank = None;
                }
                self.error = false;
                self.note.clear();
            }
            A::QrScale(scale) => qr.options.scale = scale,
            A::QrInk(ink) => {
                qr.options.ink = ink;
            }
            A::QrHigh => {
                qr.options.high = !qr.options.high;
                self.refresh_qr(cx)
            }
            A::QrOverlay => {
                let opt = qr.options;
                let text = self.entry.text.clone();
                self.place_overlay(
                    tr!("正在添加二维码"),
                    move |canvas| {
                        let code = Matrix::encode(&text, opt.high)?;
                        pico::stamp::Stamp::qr(canvas, &code, opt.ink, opt.scale)
                    },
                    cx,
                )
            }
            A::Apply | A::Copy => {
                let text = self.entry.text.clone();
                let opt = qr.options;
                self.job(
                    tr!("正在生成二维码"),
                    move || {
                        let src = Matrix::encode(&text, opt.high)?.render(opt.scale, opt.ink)?;
                        if a == A::Copy {
                            return Ok(Output::Png(Export::default().encode(&src.pixels)?));
                        }
                        let tex = tasks::texture(&src.pixels);
                        Ok(Output::Open(src, tex))
                    },
                    move |app, result, cx| match result {
                        Output::Png(bytes) => {
                            cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                                ImageFormat::Png,
                                bytes,
                            )));
                            app.message(tr!("已复制二维码 PNG"), false, cx);
                        }
                        Output::Open(src, tex) => {
                            app.close_qr();
                            app.blank = None;
                            let name = tr!("二维码.svg").to_string();
                            if app.doc.is_none() {
                                app.doc = Some(Document::generated(name, src));
                                app.set_base_and_original(tex, cx);
                                app.enter_tool(Tool::Size);
                            } else {
                                app.show_copy((name, src, tex), cx)
                            }
                        }
                    },
                    cx,
                );
            }
            _ => {}
        }
        cx.notify();
    }
}
enum Output {
    Png(Vec<u8>),
    Open(Source, Texture),
}

impl Maker {
    pub(super) fn render(&self, app: &Pico, cx: &mut Cx) -> Div {
        let opt = self.options;
        let valid = self.preview.is_some() && !app.entry.text.is_empty();
        let visual = col()
            .w(px(290.))
            .gap(px(14.))
            .items_center()
            .child(
                div()
                    .size(px(278.))
                    .bg(rgb(0xffffff))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(theme::line()))
                    .when_some(self.preview.as_ref(), |d, code| {
                        let code = code.clone();
                        let ink = rgb(number(opt.ink));
                        d.child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |area, _, window, _| {
                                    let scale = window.scale_factor();
                                    let count = code.side() as f32;
                                    let cell = (f32::from(area.size.width) * scale / count)
                                        .floor()
                                        .max(1.);
                                    let half = px(cell * count / (2. * scale));
                                    let start = area.center() - point(half, half);
                                    let coord = |v: Pixels, n: u32| {
                                        px(((f32::from(v) * scale).round() + n as f32 * cell)
                                            / scale)
                                    };
                                    for (x, y, n) in code.runs() {
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                point(coord(start.x, x), coord(start.y, y)),
                                                size(px(cell * n as f32 / scale), px(cell / scale)),
                                            ),
                                            ink,
                                        ));
                                    }
                                },
                            )
                            .size_full(),
                        )
                    })
                    .when(!valid, |d| {
                        d.flex()
                            .items_center()
                            .justify_center()
                            .child(hint(tr!("二维码预览")))
                    }),
            )
            .child(hint(if let Some(code) = self.preview.as_ref() {
                let side = code.side() * opt.scale;
                trf!("{side} × {side} px  ·  含四格白边")
            } else {
                tr!("输入内容后自动预览").into()
            }))
            .when(app.doc.is_some(), |d| {
                d.child(
                    border_button(A::QrOverlay, tr!("贴到当前图片"), cx)
                        .w(px(278.))
                        .h(px(36.))
                        .when(!valid, |d| d.opacity(0.5)),
                )
            });
        let msg = app
            .busy
            .map(String::from)
            .or_else(|| self.error.clone())
            .unwrap_or_else(|| {
                if !app.note.is_empty() {
                    app.note.clone()
                } else if app.doc.is_some() {
                    if app.pending.is_some() {
                        tr!("贴到当前图片会先应用待处理的修改。").into()
                    } else {
                        tr!("创建图片会另开窗口，贴图可拖动位置。").into()
                    }
                } else {
                    tr!("生成后可以继续编辑或导出 SVG。").into()
                }
            });
        let options = col()
            .gap(px(14.))
            .w(px(330.))
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr!("生成二维码")),
                    )
                    .child(text_button(A::Blank, tr!("新建画布"), cx)),
            )
            .child(app.caption_field(cx))
            .child(hint(tr!("Shift + 回车换行。文字仅在本机处理。")))
            .child(line())
            .child(label(tr!("每格像素")))
            .child(tabs(
                [("4", 4), ("8", 8), ("12", 12), ("16", 16)]
                    .map(|(t, n)| (t, A::QrScale(n), opt.scale == n)),
                cx,
            ))
            .child(tabs(
                [
                    (tr!("黑色"), [0; 3]),
                    (tr!("石墨"), [50, 51, 55]),
                    (tr!("藏蓝"), [26, 49, 80]),
                ]
                .map(|(t, c)| (t, A::QrInk(c), opt.ink == c)),
                cx,
            ))
            .child(check(tr!("高纠错等级"), A::QrHigh, opt.high, cx))
            .child(hint(msg).when(app.error || self.error.is_some(), |d| {
                d.text_color(rgb(theme::red()))
            }))
            .child(
                row()
                    .gap(px(8.))
                    .child(border_button(A::Reset, tr!("取消"), cx).h(px(36.)))
                    .child(
                        border_button(A::Copy, tr!("复制 PNG"), cx)
                            .h(px(36.))
                            .when(!valid, |d| d.opacity(0.5)),
                    )
                    .child(
                        primary(A::Apply, tr!("创建图片"), cx)
                            .flex_1()
                            .when(!valid, |d| d.opacity(0.5)),
                    ),
            );
        row()
            .size_full()
            .justify_center()
            .gap(px(58.))
            .bg(rgb(theme::landing()))
            .child(visual)
            .child(options)
    }
}
