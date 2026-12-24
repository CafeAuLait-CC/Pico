use super::*;

impl Pico {
    pub(super) fn outline_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        col()
            .gap(px(17.))
            .child(self.slider(tr!("描边宽度"), P::OutlineWidth, cx))
            .child(self.slider(tr!("不透明度阈值"), P::OutlineThreshold, cx))
            .child(check(
                tr!("只描外轮廓"),
                A::OutlineOuter,
                s.outline.exterior,
                cx,
            ))
            .child(check(
                tr!("扩大画布以容纳描边"),
                A::OutlineExpand,
                s.outline.expand,
                cx,
            ))
            .child(line())
            .child(label(tr!("描边颜色")))
            .child(self.palette(cx))
            .child(hint(tr!(
                "适合透明背景的图标或抠出的主体。提高阈值可忽略半透明阴影。"
            )))
            .child(hint(tr!("应用后可在画布工具添加投影。")))
    }
    pub(super) fn frame_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let (w, h) = self.size();
        col()
            .gap(px(17.))
            .child(
                row()
                    .justify_between()
                    .child(check(tr!("四边分别设置"), A::SplitSides, s.split_sides, cx))
                    .child(button(A::CaptionSpace, cx).child(tr!("预留题注区"))),
            )
            .when(!s.split_sides, |d| {
                d.child(self.slider(tr!("留白宽度"), P::Pad, cx))
            })
            .when(s.split_sides, |d| {
                d.child(
                    col()
                        .gap(px(8.))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(self.field(tr!("左"), P::Side(0), cx))
                                .child(self.field(tr!("右"), P::Side(1), cx)),
                        )
                        .child(
                            row()
                                .gap(px(8.))
                                .child(self.field(tr!("上"), P::Side(2), cx))
                                .child(self.field(tr!("下"), P::Side(3), cx)),
                        ),
                )
            })
            .child(self.slider(tr!("圆角半径"), P::Round, cx))
            .when(
                s.round > 0
                    && !s.cast
                    && s.photo.is_none()
                    && self.doc.as_ref().unwrap().current.image.svg.is_some(),
                |d| d.child(super::crop::clip_option(A::VectorCrop, s.vector_crop, cx)),
            )
            .child(
                row()
                    .justify_between()
                    .child(check(tr!("投影"), A::ToggleShadow, s.cast, cx))
                    .child(button(A::Screenshot, cx).child(tr!("套用截图样式"))),
            )
            .when(s.cast, |d| {
                d.child(self.slider(tr!("不透明度"), P::ShadowOpacity, cx))
                    .child(self.slider(tr!("柔化半径"), P::ShadowBlur, cx))
                    .child(self.slider(tr!("垂直偏移"), P::ShadowOffset, cx))
                    .when(
                        s.pad.iter().any(|&edge| {
                            edge < (s.shadow.blur as u32 * 2 + s.shadow.offset.unsigned_abs())
                        }),
                        |d| d.child(hint(tr!("加宽留白可显示画布边缘的投影。"))),
                    )
            })
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("背景")))
                    .when(s.photo.is_some(), |d| {
                        d.child(button(A::RemovePhoto, cx).child(tr!("移除图片")))
                    }),
            )
            .when(s.photo.is_none(), |d| {
                d.child(tabs(
                    [
                        (
                            tr!("透明"),
                            A::Transparent(true),
                            !s.blend_bg && s.key.target.is_none(),
                        ),
                        (
                            tr!("纯色"),
                            A::Transparent(false),
                            !s.blend_bg && s.key.target.is_some(),
                        ),
                        (tr!("渐变"), A::Gradient(s.gradient.radial), s.blend_bg),
                    ],
                    cx,
                ))
                .when(!s.blend_bg && s.key.target.is_some(), |d| {
                    d.child(self.palette(cx))
                })
                .when(s.blend_bg, |d| {
                    let g = s.gradient;
                    d.child(
                        tabs(
                            [
                                (tr!("线性"), A::Gradient(false), !g.radial),
                                (tr!("径向"), A::Gradient(true), g.radial),
                            ],
                            cx,
                        )
                        .id("gradient-direction"),
                    )
                    .when(!g.radial, |d| {
                        d.child(self.slider(tr!("方向角度"), P::GradientAngle, cx))
                    })
                    .when(g.radial, |d| {
                        d.child(
                            row()
                                .justify_between()
                                .child(hint(tr!("拖动画面设置中心")))
                                .child(button(A::Recenter, cx).child(tr!("居中"))),
                        )
                    })
                    .child(self.two_stops(
                        g.start,
                        g.end,
                        [tr!("起点"), tr!("终点")],
                        cx,
                    ))
                })
            })
            .child(self.photo_options((w + s.pad[0] + s.pad[1], h + s.pad[2] + s.pad[3]), cx))
            .child(hint(tr!(
                "背景透过透明区域和留白显示。可先在换色面板抠图。"
            )))
            .child(hint(trf!(
                "输出  {} × {} px",
                w + s.pad[0] + s.pad[1],
                h + s.pad[2] + s.pad[3]
            )))
    }

    pub(super) fn photo_options(&self, (w, h): (u32, u32), cx: &mut Cx) -> Div {
        let s = &self.settings;
        col()
            .gap(px(10.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        border_button(
                            A::LoadPhoto,
                            if s.photo.is_some() {
                                tr!("更换背景图…")
                            } else {
                                tr!("选择背景图…")
                            },
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(if self.tool == Tool::Key && s.photo.is_some() {
                        button(A::RemovePhoto, cx).child(tr!("移除图片"))
                    } else {
                        button(A::PastePhoto, cx).child(tr!("粘贴背景图"))
                    }),
            )
            .when_some(s.photo.as_ref(), |d, p| {
                let (a, b) = p.pixels.dimensions();
                let wide = u64::from(a) * u64::from(h);
                let high = u64::from(b) * u64::from(w);
                d.child(tabs(
                    [
                        (tr!("铺满"), Fit::Cover),
                        (tr!("完整"), Fit::Contain),
                        (tr!("平铺"), Fit::Tile),
                    ]
                    .map(|(t, f)| (t, A::Place(f), p.fit == f)),
                    cx,
                ))
                .when(p.fit != Fit::Tile && wide != high, |d| {
                    if (wide > high) == (p.fit == Fit::Cover) {
                        d.child(self.slider(tr!("水平位置"), P::PhotoX, cx))
                    } else {
                        d.child(self.slider(tr!("垂直位置"), P::PhotoY, cx))
                    }
                })
                .child(self.slider(tr!("背景模糊"), P::PhotoBlur, cx))
            })
    }
}
