use super::*;
use BatchCommand as B;
use Number as N;

impl BatchView {
    pub(super) fn fit(&self) -> Sizing {
        self.plan.fit.or(self.sizing).unwrap_or(Sizing {
            mode: SizeMode::Contain,
            ..Sizing::new((1080, 1080))
        })
    }
    pub(crate) fn matte(&self) -> Color {
        self.plan.matte.unwrap_or([255; 3])
    }
    pub(super) fn valid_output(&mut self) -> bool {
        if !self.clean
            && let Some(z) = self.plan.fit
            && let Err(e) = pico::edit::check_size(z.size)
        {
            self.message = e.to_string();
            return false;
        }
        (self.clean || self.valid_watermark()) && self.valid_names()
    }
    pub(super) fn size_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        let field = |label, n, cx: &mut Cx| editor.batch_number(label, n, cx);
        let tab = |t: &'static str, c: B, on: bool| (t, A::Batch(c), on);
        let cfg = self.plan.export;
        let z = self.fit();
        let sized = self.plan.fit.is_some();
        let set = |z| A::Batch(B::Fit(Some(z)));
        col()
            .gap(px(10.))
            .child(tabs(
                [
                    tab(tr!("等比缩放"), B::Fit(None), !sized),
                    tab(tr!("固定宽高"), B::Fit(Some(z)), sized),
                ],
                cx,
            ))
            .when(self.plan.fit.is_none(), |d| {
                let p = &self.plan;
                d.child(tabs(
                    [
                        (tr!("长边"), Axis::Long),
                        (tr!("短边"), Axis::Short),
                        (tr!("宽度"), Axis::Width),
                        (tr!("高度"), Axis::Height),
                    ]
                    .map(|(t, v)| tab(t, B::Axis(v), p.axis == v)),
                    cx,
                ))
                .child(field(
                    if p.enlarge {
                        tr!("统一尺寸 · 像素")
                    } else {
                        tr!("尺寸上限 · 像素")
                    },
                    N::Edge,
                    cx,
                ))
                .child(tabs(
                    [
                        (tr!("原大"), None),
                        ("800", Some(800)),
                        ("1280", Some(1280)),
                        ("1920", Some(1920)),
                        ("2560", Some(2560)),
                    ]
                    .map(|(t, x)| tab(t, B::Side(x), x == self.plan.max_side)),
                    cx,
                ))
                .child(check(
                    tr!("允许放大小图"),
                    A::Batch(B::Enlarge),
                    p.enlarge,
                    cx,
                ))
                .child(hint(if p.max_side.is_none() {
                    tr!("原大保留原始尺寸，填写数值后等比缩放。")
                } else if p.enlarge && cfg.may_shrink() {
                    tr!("先统一尺寸。受文件大小限制，部分图片可能再次缩小。")
                } else if p.enlarge {
                    tr!("按指定边等比缩放。位图放大后可能变模糊。")
                } else {
                    tr!("只按比例缩小，较小的图片保持原大。")
                }))
            })
            .when(sized, |d| {
                let size = z.size;
                let invalid = pico::edit::check_size(size).is_err();
                d.child(
                    row()
                        .gap(px(6.))
                        .child(editor.field(tr!("宽"), P::Batch(N::FitW), cx))
                        .child(hint("×"))
                        .child(editor.field(tr!("高"), P::Batch(N::FitH), cx))
                        .child(hint("px")),
                )
                .child(tabs(
                    [
                        (tr!("方形"), (1080, 1080), false),
                        (tr!("横屏"), (1920, 1080), false),
                        (tr!("竖屏"), (1080, 1920), false),
                        (tr!("头像"), (512, 512), true),
                    ]
                    .map(|(t, dim, circle)| {
                        (
                            t,
                            set(Sizing {
                                size: dim,
                                circle,
                                mode: if circle { SizeMode::Cover } else { z.mode },
                                ..z
                            }),
                            dim == size && z.circle == circle,
                        )
                    }),
                    cx,
                ))
                .child(tabs(
                    [
                        (tr!("完整留边"), SizeMode::Contain),
                        (tr!("裁切铺满"), SizeMode::Cover),
                    ]
                    .map(|(t, m)| (t, set(Sizing { mode: m, ..z }), z.mode == m)),
                    cx,
                ))
                .child(
                    row()
                        .gap(px(14.))
                        .child(check(
                            tr!("圆形"),
                            set(Sizing {
                                circle: !z.circle,
                                size: (size.0, size.0),
                                ..z
                            }),
                            z.circle,
                            cx,
                        ))
                        .child(check(
                            tr!("最近邻缩放"),
                            set(Sizing {
                                nearest: !z.nearest,
                                ..z
                            }),
                            z.nearest,
                            cx,
                        )),
                )
                .when(z.mode == SizeMode::Contain, |d| {
                    d.child(label(tr!("留边方式")))
                        .child(crate::ui::crop::padding_tabs(
                            z.padding,
                            |padding| set(Sizing { padding, ..z }),
                            cx,
                        ))
                        .when(
                            matches!(z.padding, pico::sizing::Padding::Blur { .. }),
                            |d| {
                                d.child(field(tr!("背景虚化 · %"), N::PaddingBlur, cx))
                                    .child(field(tr!("背景压暗 · %"), N::PaddingShade, cx))
                            },
                        )
                })
                .when(
                    z.can_clip() && cfg.format.is_svg() && cfg.retain_vectors,
                    |d| {
                        d.child(crate::ui::crop::clip_option(
                            set(Sizing {
                                vector_clip: !z.vector_clip,
                                ..z
                            }),
                            z.vector_clip,
                            cx,
                        ))
                    },
                )
                .child(field(tr!("构图位置 · %"), N::Anchor, cx))
                .child(tabs(
                    [
                        (tr!("左 / 上"), 0),
                        (tr!("居中"), 50),
                        (tr!("右 / 下"), 100),
                    ]
                    .map(|(t, pos)| (t, set(Sizing { position: pos, ..z }), z.position == pos)),
                    cx,
                ))
                .child(hint(if invalid {
                    tr!("总像素超过 6400 万，请减小宽高。")
                } else if cfg.may_shrink() {
                    tr!("受文件大小限制，部分图片可能再次缩小。")
                } else if z.circle {
                    tr!("圆形以宽度为直径，会裁去四角。")
                } else if z.mode == SizeMode::Cover {
                    tr!("画面会裁切。请预览检查主体位置。")
                } else {
                    tr!("保留完整画面，宽高比不同会留边。")
                }))
            })
            .child(check(
                tr!("给透明区域填色"),
                A::Batch(B::Matte(if self.plan.matte.is_some() {
                    None
                } else {
                    Some([255; 3])
                })),
                self.plan.matte.is_some(),
                cx,
            ))
            .when_some(self.plan.matte, |d, color| {
                d.child(
                    row()
                        .gap(px(9.))
                        .child(
                            div()
                                .size(px(22.))
                                .bg(rgb(number(color)))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(theme::line())),
                        )
                        .child(editor.field(tr!("底色  #"), P::BatchMatte, cx)),
                )
            })
    }
}
