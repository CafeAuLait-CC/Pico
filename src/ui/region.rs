use super::*;

impl Pico {
    pub(super) fn paint_options(&self, cx: &mut Cx) -> Div {
        use Treatment::*;
        let p = self.settings.paint;
        let section = col()
            .gap(px(10.))
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        popup::choice(
                            "paint-picker",
                            tr!("处理方式"),
                            [
                                (tr!("马赛克"), Mosaic),
                                (tr!("模糊"), Blur),
                                (tr!("遮盖"), Cover),
                                (tr!("擦除"), Erase),
                                (tr!("修补"), if p == Sample { Sample } else { Repair }),
                                (tr!("局部调色"), Adjust),
                            ]
                            .map(|(t, n)| (t, A::Paint(n), p == n)),
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(action(A::Spotlight, cx).child(tr!("突出选区"))),
            )
            .when(matches!(p, Repair | Sample), |d| {
                d.child(tabs(
                    [
                        (tr!("自动插值"), A::Paint(Repair), p == Repair),
                        (tr!("取样修补"), A::Paint(Sample), p == Sample),
                    ],
                    cx,
                ))
            })
            .when(!matches!(p, Repair | Sample), |d| {
                d.child(check(
                    tr!("仅处理选区外"),
                    A::Outside,
                    self.settings.outside,
                    cx,
                ))
            });
        if p == Sample {
            let s = &self.settings;
            return section
                .child(
                    row()
                        .justify_between()
                        .child(label(s.donor.map_or_else(
                            || tr!("点原图取样").into(),
                            |(x, y)| trf!("取样点   {x}, {y}"),
                        )))
                        .when(s.donor.is_some(), |d| {
                            d.child(button(A::ClonePick, cx).child(if s.resample {
                                tr!("取消取样")
                            } else {
                                tr!("重新取样")
                            }))
                        }),
                )
                .child(self.slider(tr!("不透明度"), P::CloneOpacity, cx))
                .child(hint(if s.resample || s.donor.is_none() {
                    tr!("点击要借用的纹理，再选取待修补区域。")
                } else if s.clone_sample().is_some_and(|v| (v.dx, v.dy) == (0, 0)) {
                    tr!("取样点与修补位置相同，请按 ⌘ 点击其他位置。")
                } else if self.tool == Tool::Region {
                    tr!("取样点对齐首个选框中心，其他选框沿用相同偏移。⌘ 点击重新取样。")
                } else {
                    tr!("取样点对齐第一笔起点。⌘ 点击更换整组选区的取样点。")
                }));
        }
        if p == Adjust {
            let tone = self.settings.tone;
            return section
                .child(line())
                .child(tabs(
                    [
                        (tr!("提亮"), 5, 0),
                        (tr!("压暗"), -5, 0),
                        (tr!("黑白"), 0, -100),
                        (tr!("还原"), 0, 0),
                    ]
                    .map(|(title, ev, saturation)| {
                        (
                            title,
                            A::LocalPreset(ev, saturation),
                            tone == Tone {
                                ev,
                                saturation,
                                ..Default::default()
                            },
                        )
                    }),
                    cx,
                ))
                .child(self.slider(tr!("曝光"), P::Ev, cx))
                .child(self.slider(tr!("对比度"), P::Contrast, cx))
                .child(self.slider(tr!("阴影"), P::Shadows, cx))
                .child(self.slider(tr!("高光"), P::Highlights, cx))
                .child(self.slider(tr!("饱和度"), P::Saturation, cx))
                .child(self.slider(tr!("色温"), P::Warmth, cx));
        }
        section
            .when(matches!(p, Mosaic | Blur), |d| {
                d.child(self.slider(tr!("强度"), P::Strength, cx))
            })
            .when(p == Cover, |d| d.child(self.palette(cx)))
            .child(hint(match p {
                Repair => tr!("参考选区外的颜色修补小污点，适合纸张、天空等平滑背景。"),
                Cover => tr!("请放大检查实色遮盖的边缘和范围。"),
                _ if self.settings.outside => tr!("选中内容保持原样。隐藏敏感内容请用实色遮盖。"),
                _ => tr!("隐藏敏感内容时建议用实色遮盖。"),
            }))
    }
    pub(super) fn brush_options(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let tool = s.stroke_tool;
        let wand = tool == StrokeTool::Wand;
        col()
            .gap(px(10.))
            .child(tabs(
                [
                    (tr!("画笔"), StrokeTool::Brush),
                    (tr!("圈选"), StrokeTool::Lasso),
                    (tr!("多边形"), StrokeTool::Polygon),
                    (
                        tr!("形状"),
                        if matches!(tool, StrokeTool::Marquee(_)) {
                            tool
                        } else {
                            StrokeTool::Marquee(true)
                        },
                    ),
                    (tr!("魔棒"), StrokeTool::Wand),
                ]
                .map(|(t, k)| (t, A::StrokeTool(k), tool == k)),
                cx,
            ))
            .when(tool == StrokeTool::Brush, |d| {
                d.child(self.slider(tr!("画笔直径"), P::BrushSize, cx))
                    .child(self.slider(tr!("边缘柔度"), P::Softness, cx))
            })
            .map(|d| {
                if let StrokeTool::Marquee(oval) = tool {
                    d.child(
                        row()
                            .child(label(tr!("选区形状")))
                            .child(spacer())
                            .children([(tr!("矩形"), false), (tr!("椭圆"), true)].map(
                                |(text, kind)| {
                                    button(A::StrokeTool(StrokeTool::Marquee(kind)), cx)
                                        .h(px(27.))
                                        .when(oval == kind, |d| {
                                            d.bg(rgb(theme::selected()))
                                                .text_color(rgb(theme::ink()))
                                        })
                                        .child(
                                            div()
                                                .w(px(16.))
                                                .h(px(12.))
                                                .border_1()
                                                .border_color(rgb(theme::ink()))
                                                .when(kind, |d| d.rounded_full()),
                                        )
                                        .child(text)
                                },
                            )),
                    )
                    .child(self.slider(tr!("边缘柔度"), P::ShapeSoftness, cx))
                    .when(s.last_shape(self.tool).is_some(), |d| {
                        d.child(check(tr!("同步调整上一块"), A::LiveShape, s.live_shape, cx))
                    })
                    .child(hint(if oval {
                        tr!("按住 Shift 拖动可画正圆。")
                    } else {
                        tr!("按住 Shift 拖动可画正方形。")
                    }))
                } else {
                    d
                }
            })
            .when(tool == StrokeTool::Lasso, |d| {
                d.child(hint(tr!("松开自动闭合，Esc 取消这一笔。")))
            })
            .when(tool == StrokeTool::Polygon, |d| {
                let count = s.polygon.points.len();
                d.child(hint(tr!(
                    "逐点点击，拖动顶点可微调。按住 Shift 限制为水平或垂直。"
                )))
                .when(count > 0, |d| {
                    d.child(
                        row()
                            .child(label(trf!("{count} 个顶点")))
                            .child(spacer())
                            .child(button(A::Undo, cx).child(tr!("退一步"))),
                    )
                })
            })
            .when(!wand, |d| {
                d.child(check(tr!("只涂相近色"), A::LimitBrush, s.limit_brush, cx))
            })
            .when(wand || s.limit_brush, |d| {
                d.child(self.slider(
                    if wand {
                        tr!("魔棒容差")
                    } else {
                        tr!("笔触容差")
                    },
                    P::BrushTolerance,
                    cx,
                ))
                .child(hint(if wand {
                    tr!("点击相连色块，左右拖动调容差。Shift 点击临时反向。")
                } else {
                    tr!("每笔都从起点取色，容差只影响新笔画。")
                }))
            })
            .when(wand, |d| {
                if let Some(Footprint::Wand(region)) = s.refine.strokes.last().map(|p| &p.shape) {
                    d.child(
                        row()
                            .justify_between()
                            .child(check(tr!("同步调整上一块"), A::LiveWand, s.live_wand, cx))
                            .child(hint(
                                region
                                    .ready_count()
                                    .map_or_else(|| tr!("计算中…").into(), |n| format!("{n} px")),
                            )),
                    )
                } else {
                    d
                }
            })
    }
    pub(super) fn local_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        col()
            .gap(px(17.))
            .child(tabs(
                [
                    (tr!("涂选"), A::Brush(1), s.brush == 1),
                    (tr!("恢复"), A::Brush(2), s.brush == 2),
                ],
                cx,
            ))
            .child(self.brush_options(cx))
            .child(
                row()
                    .justify_between()
                    .child(check(tr!("显示掩码"), A::Mask, self.mask, cx))
                    .child(hint(trf!("{} 笔", s.refine.strokes.len()))),
            )
            .when(self.mask, |d| d.child(self.mask_buttons(cx)))
            .child(line())
            .child(self.paint_options(cx))
            .child(hint(tr!(
                "所有笔画共用处理方式。⌘Z 撤销上一笔，按住 Option 拖动画布。"
            )))
    }
    pub(super) fn region_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        col()
            .gap(px(17.))
            .when(s.reading.returning.is_some(), |d| {
                d.child(border_button(
                    A::Read(read::ReadCommand::Back),
                    tr!("放弃局部调整，返回选行"),
                    cx,
                ))
            })
            .child(self.paint_options(cx))
            .when(
                s.paint == Treatment::Cover && !s.outside && s.regions.active,
                |d| {
                    d.child(
                        row()
                            .gap(px(6.))
                            .child(
                                border_button(A::CopyAdjustment(None), tr!("复制遮盖框"), cx)
                                    .flex_1(),
                            )
                            .child(
                                border_button(
                                    A::Batch(batch::BatchCommand::FixedCover),
                                    tr!("批量遮盖…"),
                                    cx,
                                )
                                .flex_1(),
                            ),
                    )
                },
            )
            .map(|d| {
                #[cfg(target_os = "macos")]
                let d = d.child(
                    row()
                        .gap(px(9.))
                        .child(
                            border_button(
                                A::Locate(pico::privacy::Kind::Face),
                                tr!("框选人脸"),
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(
                            border_button(
                                A::Locate(pico::privacy::Kind::Code),
                                tr!("框选条码"),
                                cx,
                            )
                            .flex_1(),
                        ),
                );
                d
            })
            .child(line())
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("选区 · 像素")))
                    .when(s.regions.active, |d| {
                        d.child(hint(trf!("共 {} 处", s.regions.others.len() + 1)))
                            .child(button(A::Undo, cx).child(tr!("移除当前")))
                    }),
            )
            .child(self.coords(cx))
            .when(!s.regions.others.is_empty(), |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(button(A::CycleRegion(true), cx).child(tr!("上一处")))
                        .child(hint(tr!("Tab 切换")))
                        .child(button(A::CycleRegion(false), cx).child(tr!("下一处"))),
                )
            })
            .child(hint(tr!(
                "拖动追加选区，点击选区再调整。所有选区共用同一处理方式，导出前请检查有无遗漏。"
            )))
    }
}
