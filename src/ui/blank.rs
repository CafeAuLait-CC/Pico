use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Blank {
    pub width: u32,
    pub height: u32,
    pub background: Option<Color>,
}
impl Blank {
    pub fn new(size: Option<(u32, u32)>) -> Self {
        let (width, height) = size.unwrap_or((1080, 1080));
        Self {
            width,
            height,
            background: None,
        }
    }
    fn make(self) -> anyhow::Result<Source> {
        pico::edit::check_size((self.width, self.height))?;
        let fill = self.background.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
        Ok(Source {
            pixels: Arc::new(RgbaImage::from_pixel(
                self.width,
                self.height,
                image::Rgba(fill),
            )),
            svg: None,
        })
    }
    fn paper(self) -> Div {
        col()
            .w(px(275.))
            .h(px(300.))
            .items_center()
            .justify_center()
            .gap(px(20.))
            .child(
                div().w_full().h(px(210.)).child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |area, _, window, _| {
                            let (w, h) = (self.width as f32, self.height as f32);
                            let s = (f32::from(area.size.width) / w)
                                .min(f32::from(area.size.height) / h);
                            let dim = size(px((w * s).max(1.)), px((h * s).max(1.)));
                            let b =
                                Bounds::new(area.center() - point(dim.width, dim.height) / 2., dim);
                            if let Some(c) = self.background {
                                window.paint_quad(fill(b, rgb(number(c))));
                            } else {
                                crate::canvas::checker(window, area, b, None);
                            }
                            window.paint_quad(outline(b, rgba(0x11111423), BorderStyle::Solid));
                        },
                    )
                    .size_full(),
                ),
            )
            .child(hint(format!("{} × {} px", self.width, self.height)))
    }

    pub fn render(self, app: &Pico, cx: &mut Cx) -> Div {
        let dim = (self.width, self.height);
        let c = self.background;
        let choices = [
            (tr!("方图"), 1080, 1080),
            (tr!("横屏"), 1920, 1080),
            (tr!("竖屏"), 1080, 1920),
            (tr!("图标"), 512, 512),
        ];
        let valid = pico::edit::check_size(dim).is_ok();
        let options = col()
            .gap(px(16.))
            .w(px(316.))
            .child(
                row()
                    .justify_between()
                    .mb(px(8.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr!("新建画布")),
                    )
                    .child(text_button(A::MakeQr, tr!("生成二维码…"), cx)),
            )
            .child(tabs(
                choices.map(|(name, x, y)| (name, A::BlankSize(x, y), dim == (x, y))),
                cx,
            ))
            .child(
                row()
                    .gap(px(6.))
                    .child(app.field(tr!("宽"), P::BlankW, cx))
                    .child(
                        button(A::SwapCanvas, cx)
                            .aria_label(tr!("交换画布宽高"))
                            .child("⇄"),
                    )
                    .child(app.field(tr!("高"), P::BlankH, cx)),
            )
            .child(line())
            .child(label(tr!("背景")))
            .child(tabs(
                [
                    (tr!("透明"), A::BlankFill(None), c.is_none()),
                    (
                        tr!("白色"),
                        A::BlankFill(Some([255; 3])),
                        c == Some([255; 3]),
                    ),
                    (tr!("黑色"), A::BlankFill(Some([0; 3])), c == Some([0; 3])),
                ],
                cx,
            ))
            .child(
                row()
                    .gap(px(9.))
                    .child(
                        button(A::BlankFill(Some([250, 246, 238])), cx)
                            .aria_label(tr!("米白色"))
                            .size(px(30.))
                            .bg(rgb(0xfaf6ee))
                            .border_1()
                            .border_color(rgb(theme::line())),
                    )
                    .child(
                        button(A::BlankFill(Some([233, 236, 241])), cx)
                            .aria_label(tr!("浅灰色"))
                            .size(px(30.))
                            .bg(rgb(0xe9ecf1))
                            .border_1()
                            .border_color(rgb(theme::line())),
                    )
                    .child(
                        button(A::BlankFill(Some([38, 49, 70])), cx)
                            .aria_label(tr!("深蓝色"))
                            .size(px(30.))
                            .bg(rgb(0x263146))
                            .border_1()
                            .border_color(rgb(theme::line())),
                    )
                    .child(app.field(tr!("色值  #"), P::BlankColor, cx)),
            )
            .child(div().h(px(23.)).child(if app.error || app.busy.is_some() {
                hint(app.busy.unwrap_or(&app.note).to_string()).text_color(rgb(if app.error {
                    theme::red()
                } else {
                    theme::muted()
                }))
            } else if !valid {
                hint(tr!("画布总像素最多 6400 万，请缩小尺寸。")).text_color(rgb(theme::red()))
            } else if app.doc.is_some() {
                hint(tr!("将在新窗口打开，当前图片保持不变。"))
            } else {
                hint(tr!("输入色值可自定义背景色。"))
            }))
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        border_button(A::Reset, tr!("取消"), cx)
                            .h(px(36.))
                            .px(px(20.)),
                    )
                    .child(
                        primary(A::Apply, tr!("创建画布"), cx)
                            .flex_1()
                            .when(!valid, |d| d.opacity(0.4)),
                    ),
            );
        row()
            .size_full()
            .justify_center()
            .gap(px(58.))
            .bg(rgb(theme::landing()))
            .child(self.paper())
            .child(options)
    }
}

impl Pico {
    pub(crate) fn blank_action(&mut self, a: Command, cx: &mut Cx) {
        let Some(blank) = &mut self.blank else { return };
        self.note.clear();
        self.error = false;
        match a {
            A::BlankSize(w, h) => {
                blank.width = w;
                blank.height = h;
            }
            A::SwapCanvas => std::mem::swap(&mut blank.width, &mut blank.height),
            A::BlankFill(c) => blank.background = c,
            A::Focus(p @ (P::BlankW | P::BlankH | P::BlankColor)) => {
                self.field = Some(Field {
                    param: p,
                    text: self.value_text(p),
                    selected: true,
                });
            }
            A::Reset | A::Close => {
                self.blank = None;
                self.field = None;
            }
            A::Apply => {
                let settings = *blank;
                self.job(
                    tr!("正在创建画布"),
                    move || {
                        let image = settings.make()?;
                        let tex = tasks::texture(&image.pixels);
                        Ok((image, tex))
                    },
                    |app, (src, tex), cx| {
                        app.blank = None;
                        let name = tr!("未命名.png").into();
                        if app.doc.is_none() {
                            app.doc = Some(Document::generated(name, src));
                            app.set_base_and_original(tex, cx);
                            app.enter_tool(Tool::Mark);
                        } else {
                            let result = open_editor(cx, vec![], Some((name, src, tex)));
                            cx.spawn(async move |app, cx| match result.await {
                                Ok(window) => {
                                    _ = window.update(cx, |app, _, cx| {
                                        app.enter_tool(Tool::Mark);
                                        cx.notify()
                                    });
                                }
                                Err(e) => {
                                    _ = app
                                        .update(cx, |app, cx| app.message(e.to_string(), true, cx));
                                }
                            })
                            .detach();
                        }
                    },
                    cx,
                )
            }
            _ => {}
        }
        cx.notify();
    }
}
