use super::*;

impl Pico {
    pub(super) fn mark_panel(&self, cx: &mut Cx) -> Div {
        use Shape::*;
        let m = &self.settings.mark;
        let moving = self.settings.moving_mark;
        let revising = self.settings.revising.as_ref();
        let base_svg = revising.map_or_else(
            || {
                self.doc
                    .as_ref()
                    .is_some_and(|d| d.current.image.svg.is_some())
            },
            |g| g.has_svg(),
        );
        col()
            .gap(px(13.))
            .when(revising.is_some(), |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(label(tr!("修改已有标注")))
                        .child(button(A::Reset, cx).h(px(22.)).child(tr!("取消修改"))),
                )
            })
            .when(
                revising.is_none()
                    && self.pending.is_none()
                    && self.entry.text.is_empty()
                    && self
                        .doc
                        .as_ref()
                        .is_some_and(|d| d.current.annotations().is_some()),
                |d| d.child(border_button(A::ReopenMarks, tr!("重新编辑上一组标注"), cx)),
            )
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        radios(
                            [
                                (tr!("绘制"), A::MoveMark(false), !moving),
                                (tr!("选择移动"), A::MoveMark(true), moving),
                            ],
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(
                        button(A::DeleteMark, cx)
                            .child(tr!("删除"))
                            .when(!m.ready(), |d| d.opacity(0.35)),
                    ),
            )
            .when(base_svg, |d| {
                d.child(check(
                    tr!("保留矢量标注"),
                    A::VectorMarks,
                    self.settings.vector_marks,
                    cx,
                ))
                .when(self.settings.vector_marks, |d| {
                    d.child(
                        hint(tr!("SVG 中仍保留标注下的原图，请勿用标注遮挡敏感信息。"))
                            .text_color(rgb(theme::red())),
                    )
                })
            })
            .when(moving && m.ready(), |d| {
                d.child(
                    row()
                        .gap(px(6.))
                        .child(border_button(A::DuplicateMark, tr!("复制一份"), cx).flex_1())
                        .child(border_button(A::MarkOrder(true), tr!("置顶"), cx).flex_1())
                        .child(border_button(A::MarkOrder(false), tr!("置底"), cx).flex_1()),
                )
            })
            .when(!moving, |d| {
                let shapes = [
                    (tr!("箭头"), "arrow", Arrow),
                    (tr!("矩形"), "box", Box),
                    (tr!("椭圆"), "ellipse", Ellipse),
                    (tr!("直线"), "line", Line),
                    (tr!("画笔"), "mark", Pen),
                    (tr!("荧光笔"), "marker", Marker),
                    (tr!("编号"), "number", Number),
                    (tr!("文字"), "text", Text),
                    (tr!("放大镜"), "find", Lens),
                ];
                d.child(row().children(shapes.map(|(name, symbol, shape)| {
                    let active = m.shape == shape;
                    button(A::Shape(shape), cx)
                        .px_0()
                        .flex_1()
                        .h(px(28.))
                        .aria_label(name)
                        .aria_selected(active)
                        .debug_selector(move || format!("mark-{symbol}"))
                        .when(active, |d| d.bg(rgb(theme::selected())))
                        .tooltip(move |_, cx| cx.new(|_| Tip(name.into())).into())
                        .child(glyph(
                            symbol,
                            18.,
                            if active {
                                theme::accent()
                            } else {
                                theme::text()
                            },
                        ))
                })))
            })
            .when(m.shape == Arrow, |d| {
                use pico::markup::Ends::*;
                d.child(popup::choice(
                    "arrow-picker",
                    tr!("箭头方向"),
                    [
                        (tr!("正向"), End),
                        (tr!("反向"), Start),
                        (tr!("双向"), Both),
                    ]
                    .map(|(t, e)| (t, A::Ends(e), m.ends == e)),
                    cx,
                ))
            })
            .when(
                matches!(m.shape, Line | Arrow) || matches!(m.shape, Box | Ellipse) && !m.filled,
                |d| {
                    use pico::markup::Pattern::*;
                    d.child(popup::choice(
                        "stroke-picker",
                        tr!("线条样式"),
                        [
                            (tr!("实线"), Solid),
                            (tr!("虚线"), Dash),
                            (tr!("点线"), Dot),
                        ]
                        .map(|(t, v)| (t, A::Pattern(v), m.pattern == v)),
                        cx,
                    ))
                },
            )
            .when(matches!(m.shape, Arrow | Line | Ellipse | Box), |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(check(tr!("标出尺寸"), A::Measure, m.measure.is_some(), cx))
                        .when_some(m.measurement(), |d, value| d.child(hint(value))),
                )
                .when(m.measure.is_some(), |d| {
                    d.child(self.slider(tr!("尺寸字号"), P::MeasureSize, cx))
                })
            })
            .when(m.shape == Text, |d| {
                d.child(self.caption_field(cx))
                    .child(search::fonts::face_button(&m.family, cx))
                    .child(
                        row()
                            .gap(px(12.))
                            .child(
                                popup::choice(
                                    "caption-picker",
                                    tr!("文字样式"),
                                    [
                                        (tr!("普通"), 0),
                                        (tr!("描边"), 1),
                                        (tr!("底色"), 2),
                                        (tr!("引线"), 3),
                                    ]
                                    .map(|(name, n)| {
                                        (
                                            name,
                                            A::CaptionStyle(n),
                                            n == if m.leader {
                                                3
                                            } else if m.boxed {
                                                2
                                            } else if m.filled {
                                                1
                                            } else {
                                                0
                                            },
                                        )
                                    }),
                                    cx,
                                )
                                .flex_1(),
                            )
                            .child(check(tr!("粗体"), A::Bold, m.bold, cx)),
                    )
                    .when(m.label.contains('\n'), |d| {
                        use pico::markup::Align::*;
                        d.child(radios(
                            [
                                (tr!("左对齐"), Left),
                                (tr!("居中"), Center),
                                (tr!("右对齐"), Right),
                            ]
                            .map(|(t, v)| (t, A::AlignCaption(v), m.align == v)),
                            cx,
                        ))
                    })
                    .when(!m.leader, |d| {
                        d.child(
                            row()
                                .gap(px(8.))
                                .child(
                                    border_button(A::PlaceCaption(false), tr!("画布居中"), cx)
                                        .flex_1(),
                                )
                                .child(
                                    border_button(A::PlaceCaption(true), tr!("底部居中"), cx)
                                        .flex_1(),
                                ),
                        )
                    })
            })
            .when(m.shape == Lens, |d| {
                d.child(self.slider(tr!("镜片直径"), P::LensDiameter, cx))
                    .child(self.slider(tr!("放大倍数"), P::LensFactor, cx))
                    .child(check(
                        tr!("标出原位置并连线"),
                        A::Connector,
                        m.lens.connector,
                        cx,
                    ))
            })
            .when(m.shape == Number, |d| {
                d.child(
                    row()
                        .gap(px(8.))
                        .child(self.field(tr!("编号"), P::StartNumber, cx))
                        .when(!moving, |r| r.child(hint(tr!("点击自动递增")))),
                )
            })
            .child(hint(if moving {
                if m.shape == Text && m.leader {
                    tr!("拖动端点调整指向，拖动文字左上角调整文字位置。")
                } else if m.shape == Lens {
                    tr!("拖动两个圆心分别调整取样点和镜片位置。")
                } else {
                    tr!("按 Tab 切换标注，拖动端点或角可调整。按 V 返回绘制。")
                }
            } else {
                match m.shape {
                    Text if m.leader => tr!("从要指向的位置拖出文字框，单击可自动放置。"),
                    Text => tr!("Shift + Return 换行，点击图片放置文字。"),
                    Number => tr!("点击图片放置编号。"),
                    Lens => tr!("从细节处拖出放大镜，单击可原地放大。"),
                    Pen | Marker => tr!("拖动画笔，松开后可继续画下一笔。"),
                    Arrow | Line => tr!("拖动绘制，按住 Shift 对齐到 45° 倍数。"),
                    _ => tr!("按住 Shift 拖出正方形或正圆。"),
                }
            }))
            .child(line())
            .child(self.palette(cx))
            .when(matches!(m.shape, Box | Ellipse), |d| {
                d.child(check(tr!("填充形状"), A::Filled, m.filled, cx))
            })
            .child(if matches!(m.shape, Text | Number) {
                self.slider(tr!("大小"), P::LabelSize, cx)
            } else {
                self.slider(tr!("线宽"), P::PenWidth, cx)
            })
            .child(self.slider(tr!("不透明度"), P::InkOpacity, cx))
    }
    pub(super) fn overlay_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings.stamp;
        col()
            .gap(px(13.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        border_button(
                            A::LoadLogo,
                            if s.logo.is_some() {
                                tr!("替换图片…")
                            } else {
                                tr!("选择图片…")
                            },
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(border_button(A::PasteOver, tr!("粘贴新图"), cx).flex_1()),
            )
            .when_some(s.lift, |d, l| {
                d.child(tabs(
                    [
                        (tr!("复制"), A::LiftCut(false), !l.cut),
                        (tr!("移动"), A::LiftCut(true), l.cut),
                    ],
                    cx,
                ))
                .child(
                    row()
                        .justify_between()
                        .child(hint(if l.cut {
                            tr!("原位置变透明")
                        } else {
                            tr!("保留原位置的内容")
                        }))
                        .child(button(A::LiftOrigin, cx).child(tr!("回到原位"))),
                )
            })
            .when(s.logo.is_none(), |d| {
                d.child(border_button(A::MakeQr, tr!("生成二维码…"), cx))
            })
            .when(s.logo.is_some() && !s.modules && s.lift.is_none(), |d| {
                d.child(tabs(
                    [
                        (tr!("等比缩放"), A::ProjectOverlay(false), s.quad.is_none()),
                        (tr!("四角透视"), A::ProjectOverlay(true), s.quad.is_some()),
                    ],
                    cx,
                ))
            })
            .child(hint(if s.quad.is_some() {
                tr!("拖动四个角贴合画面。切回等比缩放会恢复原构图。透视结果为位图。")
            } else {
                tr!("拖动四角缩放，拖动图片自动对齐中心。按住 Shift 暂停吸附。")
            }))
            .when_some(s.logo.as_ref(), |d, logo| {
                d.child(line())
                    .when(s.modules, |d| {
                        let pitch = s.width_px.unwrap_or(logo.width()) / logo.width();
                        d.child(label(tr!("二维码")))
                            .child(self.slider(tr!("每格像素"), P::ModulePitch, cx))
                            .child(hint(if pitch < 4 {
                                tr!("格子较小，建议每格至少 4 像素。请在导出后试扫。")
                            } else {
                                tr!("保留四格白边，按整格调整大小。导出后请试扫。")
                            }))
                    })
                    .when(!s.modules && s.lift.is_none(), |d| {
                        use pico::stamp::Cutout as C;
                        let (mode, trim) = self
                            .settings
                            .overlay_input
                            .as_ref()
                            .map_or((C::Keep, false), |i| (i.mode, i.trim));
                        d.child(tabs(
                            [
                                (tr!("原图"), C::Keep),
                                (tr!("去底色"), C::Edge),
                                (tr!("签名"), C::Ink),
                                #[cfg(target_os = "macos")]
                                (tr!("主体"), C::Subject),
                            ]
                            .map(|(label, choice)| {
                                (label, A::PrepareOverlay(choice, trim), mode == choice)
                            }),
                            cx,
                        ))
                        .child(check(
                            tr!("裁掉透明边"),
                            A::PrepareOverlay(mode, !trim),
                            trim,
                            cx,
                        ))
                        .when(mode != C::Keep, |d| {
                            d.child(hint(match mode {
                                C::Ink => tr!("去掉浅色纸张与阴影，保留笔迹颜色。"),
                                C::Edge => tr!("去除与边缘相连的底色，保留内部同色细节。"),
                                _ => tr!("只保留本机识别到的主体，请检查边缘。"),
                            }))
                        })
                    })
                    .when(!s.modules, |d| {
                        d.child(
                            row()
                                .justify_between()
                                .child(label(
                                    if self.settings.overlay_input.as_ref().is_some_and(|i| i.trim)
                                    {
                                        tr!("裁边后尺寸")
                                    } else {
                                        tr!("原始尺寸")
                                    },
                                ))
                                .child(hint(format!("{} × {} px", logo.width(), logo.height()))),
                        )
                        .when(s.quad.is_none(), |d| {
                            d.child(
                                row()
                                    .gap(px(8.))
                                    .child(
                                        border_button(A::OverlaySize(false), tr!("原始大小"), cx)
                                            .flex_1(),
                                    )
                                    .child(
                                        border_button(A::OverlaySize(true), tr!("适应画面"), cx)
                                            .flex_1(),
                                    ),
                            )
                            .child(self.slider(tr!("宽度上限 · 像素"), P::OverlayWidth, cx))
                            .child(self.slider(
                                tr!("旋转角度"),
                                P::StampAngle,
                                cx,
                            ))
                        })
                        .child(self.slider(tr!("不透明度"), P::StampOpacity, cx))
                        .when(s.lift.is_none(), |d| {
                            d.child(blend_options(s.blend, A::StampBlend, cx))
                        })
                        .child(check(
                            tr!("水平镜像"),
                            A::FlipOverlay,
                            s.flip,
                            cx,
                        ))
                    })
                    .when(
                        s.quad.is_none()
                            && s.blend == pico::stamp::Blend::Normal
                            && s.svg.is_some()
                            && self
                                .doc
                                .as_ref()
                                .is_some_and(|d| d.current.image.svg.is_some()),
                        |d| {
                            d.child(check(
                                tr!("保留矢量贴图"),
                                A::VectorMarks,
                                self.settings.vector_marks,
                                cx,
                            ))
                            .when(self.settings.vector_marks, |d| {
                                d.child(
                                    hint(tr!(
                                        "SVG 中仍保留贴图下的原图。隐藏敏感信息请使用实色遮盖。"
                                    ))
                                    .text_color(rgb(theme::red())),
                                )
                            })
                        },
                    )
                    .when_some(self.stamp_bounds(), |d, r| {
                        d.child(line())
                            .child(
                                row()
                                    .justify_between()
                                    .child(hint(format!("{} × {} px", r.w, r.h)))
                                    .child(button(A::CopyOverlay, cx).child(tr!("只复制贴图"))),
                            )
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(self.field("X", P::StampX, cx))
                                    .child(self.field("Y", P::StampY, cx)),
                            )
                    })
            })
    }
    pub(super) fn stamp_panel(&self, cx: &mut Cx) -> Div {
        let stamp = &self.settings.stamp;
        let (x, y) = stamp.anchor;
        col()
            .gap(px(12.))
            .when(stamp.logo.is_none(), |d| {
                d.child(self.caption_field(cx))
                    .child(search::fonts::face_button(&stamp.family, cx))
                    .child(self.palette(cx))
            })
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        border_button(
                            A::LoadLogo,
                            if stamp.logo.is_some() {
                                tr!("更换图片…")
                            } else {
                                tr!("使用图片水印…")
                            },
                            cx,
                        )
                        .flex_1(),
                    )
                    .when(stamp.logo.is_some(), |d| {
                        d.child(border_button(A::UseText, tr!("改用文字"), cx).flex_1())
                    }),
            )
            .child(line())
            .child(tabs(
                [
                    (tr!("单个"), A::RepeatStamp(false), !stamp.tile),
                    (tr!("平铺"), A::RepeatStamp(true), stamp.tile),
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
                    .map(|(t, n)| (t, A::AlignStamp(true, n), x == n)),
                    cx,
                ))
                .child(tabs(
                    [
                        (tr!("顶部"), 0),
                        (tr!("中间"), 500_000),
                        (tr!("底部"), 1_000_000),
                    ]
                    .map(|(t, n)| (t, A::AlignStamp(false, n), y == n)),
                    cx,
                ))
                .child(self.slider(tr!("边距"), P::StampMargin, cx))
                .when(self.stamp_bounds().is_some(), |d| {
                    d.child(
                        row()
                            .gap(px(8.))
                            .child(self.field("X", P::StampX, cx))
                            .child(self.field("Y", P::StampY, cx)),
                    )
                })
            })
            .when(stamp.tile, |d| {
                d.child(self.slider(tr!("间距"), P::StampGap, cx))
            })
            .child(self.slider(tr!("相对宽度"), P::StampWidth, cx))
            .child(self.slider(tr!("旋转角度"), P::StampAngle, cx))
            .child(self.slider(tr!("不透明度"), P::StampOpacity, cx))
            .child(blend_options(stamp.blend, A::StampBlend, cx))
            .child(hint(tr!(
                "预览时点击顶部「批量」，可以给多张图片添加同一水印。"
            )))
    }
}

pub(super) fn blend_options(
    blend: pico::stamp::Blend,
    cmd: impl Fn(pico::stamp::Blend) -> A,
    cx: &mut Cx,
) -> Div {
    use pico::stamp::Blend::*;
    col()
        .gap(px(6.))
        .child(tabs(
            [
                (tr!("正常"), Normal),
                (tr!("正片叠底"), Multiply),
                (tr!("滤色"), Screen),
            ]
            .map(|(text, b)| (text, cmd(b), b == blend)),
            cx,
        ))
        .when(blend != Normal, |d| {
            d.child(hint(if blend == Multiply {
                tr!("压暗叠加，白色不改变不透明底图。")
            } else {
                tr!("提亮叠加，黑色不改变不透明底图。")
            }))
        })
}
