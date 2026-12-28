use super::*;

impl Pico {
    pub(super) fn key_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let k = s.key;
        let sample = matches!(k.mode, Match::Sample(..));
        let exact = k.mode == Match::White(255);
        let adjust = k.defocus.is_some();
        let transparent = k.target.is_none() && !adjust;
        let replace = k.target.is_some() && !adjust;
        let select = s.expanded.contains(&Section::Selection);
        let show_fill = s.expanded.contains(&Section::Fill);
        let mut summary = Vec::new();
        if s.brush == 0 {
            summary.push(
                match k.scope {
                    Scope::All => tr!("全图"),
                    Scope::Border => tr!("连通边缘"),
                    Scope::Point(..) => tr!("取样区"),
                }
                .to_owned(),
            );
            if sample {
                match k.metric {
                    pico::mask::Metric::Hue => summary.push(tr!("按色相").into()),
                    pico::mask::Metric::Luma => summary.push(tr!("按亮度").into()),
                    _ => {}
                }
                if k.falloff > 0 {
                    summary.push(trf!("过渡 {}%", k.falloff));
                }
            }
        }
        if k.invert {
            summary.push(tr!("已反选").into());
        }
        let quick = row().justify_between().child(
            action(A::AutoBackground, cx)
                .aria_label(if adjust {
                    tr!("选取底色")
                } else {
                    tr!("底色抠图")
                })
                .flex_1()
                .child(glyph("drop", 16., theme::accent()))
                .child(if adjust {
                    tr!("选取底色")
                } else {
                    tr!("底色抠图")
                }),
        );
        #[cfg(target_os = "macos")]
        let quick = quick.child(separator()).child(
            action(A::Subject, cx)
                .aria_label(if adjust {
                    tr!("识别主体")
                } else {
                    tr!("主体抠图")
                })
                .flex_1()
                .child(glyph("person", 17., theme::accent()))
                .child(if adjust {
                    tr!("识别主体")
                } else {
                    tr!("主体抠图")
                }),
        );
        col()
            .gap(px(9.))
            .child(quick)
            .child(line().my(px(4.)))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("选区")).font_weight(FontWeight::SEMIBOLD))
                    .child(
                        check(tr!("预览蒙版"), A::Mask, self.mask, cx)
                            .aria_keyshortcuts("M")
                            .debug_selector(|| "preview-mask".into())
                            .child(hint("M")),
                    ),
            )
            .child(popup::choice(
                "selection-picker",
                tr!("选取区域"),
                [
                    (tr!("近白"), A::Mode(1), s.brush == 0 && !exact && !sample),
                    (tr!("纯白"), A::Mode(0), s.brush == 0 && exact),
                    (
                        if k.ramp.is_some() {
                            tr!("渐变底")
                        } else {
                            tr!("取样色")
                        },
                        A::Mode(2),
                        s.brush == 0 && sample,
                    ),
                    (tr!("涂选"), A::Brush(1), s.brush == 1),
                    (tr!("保护"), A::Brush(2), s.brush == 2),
                ],
                cx,
            ))
            .when(s.brush == 0 && !sample, |d| {
                d.child(hint(tr!("点按图片取色，按住 Shift 可追加颜色。")))
            })
            .map(|d| {
                #[cfg(target_os = "macos")]
                let d = d.when_some(s.subjects.as_ref(), |d, (parts, selected)| {
                    let n = parts.count();
                    d.child(
                        row()
                            .justify_between()
                            .child(label(trf!("保留主体 · {} / {n}", selected.count_ones())))
                            .child(button(A::KeepSubjects(parts.full()), cx).child(tr!("全部"))),
                    )
                    .children((0..n).step_by(6).map(|start| {
                        row()
                            .gap(px(5.))
                            .children((start..(start + 6).min(n)).map(|i| {
                                let on = selected & (1 << i) != 0;
                                button(A::ToggleSubject(i), cx)
                                    .px_0()
                                    .gap(px(2.))
                                    .h(px(28.))
                                    .flex_1()
                                    .border_1()
                                    .border_color(rgb(theme::line()))
                                    .when(on, |d| {
                                        d.bg(rgb(theme::selected()))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(glyph("check", 13., theme::accent()))
                                    })
                                    .child((i + 1).to_string())
                            }))
                    }))
                    .child(hint(tr!(
                        "按从左到右编号。⌘ 点击图中主体只留一个，点编号增减。"
                    )))
                    .when(s.subject_folder.is_some(), |d| {
                        d.child(button(A::RevealSubjects, cx).child(tr!("打开主体文件夹")))
                    })
                    .when(
                        transparent && !k.invert && selected.count_ones() > 1,
                        |d| {
                            d.child(border_button(
                                A::SaveSubjects,
                                tr!("按编号分开导出 PNG…"),
                                cx,
                            ))
                            .child(hint(tr!(
                                "透明底，自动裁边。只套用边缘细调，不含画笔修正。"
                            )))
                        },
                    )
                });
                d
            })
            .when(s.brush != 0, |d| {
                d.when(
                    matches!(s.stroke_tool, StrokeTool::Brush | StrokeTool::Lasso),
                    |d| {
                        d.child(hint(if s.brush == 1 {
                            tr!("在图上涂选需要修改的区域。")
                        } else {
                            tr!("涂抹保护需要保留的细节。")
                        }))
                    },
                )
                .child(self.brush_options(cx))
            })
            .when(s.brush == 0, |d| {
                d.when_some(k.ramp, |d, ramp| {
                    d.child(
                        row()
                            .gap(px(10.))
                            .child(
                                col()
                                    .flex_none()
                                    .size(px(32.))
                                    .rounded(px(5.))
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(rgb(theme::line()))
                                    .children(ramp.0.as_chunks::<2>().0.iter().map(|pair| {
                                        row().children(
                                            pair.iter()
                                                .map(|&c| div().size(px(15.)).bg(rgb(number(c)))),
                                        )
                                    })),
                            )
                            .child(hint(tr!("已匹配渐变。点击图片改用单色。")).flex_1()),
                    )
                })
                .when(sample && k.ramp.is_none(), |d| {
                    d.child(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .size(px(32.))
                                    .rounded(px(5.))
                                    .bg(rgb(number(s.sample)))
                                    .border_1()
                                    .border_color(rgb(theme::line())),
                            )
                            .child(self.field("#", P::Sample, cx))
                            .child(hint(tr!("Shift 加取色"))),
                    )
                    .when(k.extra.iter().any(Option::is_some), |d| {
                        d.child(
                            row()
                                .gap(px(6.))
                                .children(k.extra.iter().enumerate().filter_map(|(i, p)| {
                                    p.map(|pin| {
                                        plain_button(A::RemovePin(i), cx)
                                            .size(px(23.))
                                            .px_0()
                                            .border_1()
                                            .border_color(rgba(theme::swatch_edge()))
                                            .bg(rgb(number(pin.color)))
                                    })
                                }))
                                .child(spacer())
                                .child(hint(tr!("点击移除"))),
                        )
                    })
                })
                .when(!exact, |d| {
                    d.child(if sample {
                        self.slider(
                            match k.metric {
                                pico::mask::Metric::Color => tr!("颜色容差"),
                                pico::mask::Metric::Hue if k.has_neutral_sample() => {
                                    tr!("匹配容差")
                                }
                                pico::mask::Metric::Hue => tr!("色相偏差"),
                                pico::mask::Metric::Luma => tr!("亮度容差"),
                            },
                            P::Tolerance,
                            cx,
                        )
                    } else {
                        self.slider(tr!("白色阈值"), P::Threshold, cx)
                    })
                })
            })
            .when_some(k.protection, |d, p| {
                d.child(
                    row()
                        .gap(px(5.))
                        .child(label(tr!("保护色")))
                        .children(p.colors.into_iter().flatten().map(|c| {
                            plain_button(A::ProtectColor(c), cx)
                                .size(px(23.))
                                .px_0()
                                .border_1()
                                .border_color(rgba(theme::swatch_edge()))
                                .bg(rgb(number(c)))
                        }))
                        .child(spacer())
                        .child(hint(tr!("点按移除"))),
                )
                .child(self.slider(tr!("保护容差"), P::ProtectTolerance, cx))
            })
            .child(self.disclosure(Section::Selection, tr!("选区选项"), summary.join(" · "), cx))
            .when(select, |d| {
                d.when(s.brush == 0, |d| {
                    d.child(popup::choice(
                        "scope-picker",
                        tr!("选取范围"),
                        [
                            (tr!("全图"), A::Scope(0), k.scope == Scope::All),
                            (tr!("连通边缘"), A::Scope(1), k.scope == Scope::Border),
                            (
                                tr!("取样区"),
                                A::Scope(2),
                                matches!(k.scope, Scope::Point(..)),
                            ),
                        ],
                        cx,
                    ))
                    .when(sample && k.ramp.is_none(), |d| {
                        use pico::mask::Metric::*;
                        d.child(self.source_swatches(false, cx))
                            .child(radios(
                                [
                                    (tr!("按颜色"), Color),
                                    (tr!("按色相"), Hue),
                                    (tr!("按亮度"), Luma),
                                ]
                                .map(|(t, m)| (t, A::MatchBy(m), k.metric == m)),
                                cx,
                            ))
                            .when(k.metric == Hue && k.has_neutral_sample(), |d| {
                                d.child(hint(tr!("彩色按色相角度匹配，灰色只匹配明暗相近的灰色。")))
                            })
                    })
                    .when(sample, |d| {
                        d.child(self.slider(tr!("容差过渡"), P::Falloff, cx))
                    })
                })
                .child(check(tr!("反选"), A::Invert, k.invert, cx))
            })
            .when(self.mask, |d| d.child(self.mask_buttons(cx)))
            .child(line().my(px(4.)))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("效果")).font_weight(FontWeight::SEMIBOLD))
                    .when(self.mask, |d| {
                        d.child(border_button(A::Mask, tr!("查看效果  M"), cx))
                    }),
            )
            .child(tabs(
                [
                    (tr!("替换颜色"), A::Transparent(false), replace),
                    (
                        if s.photo.is_some() {
                            tr!("图片背景")
                        } else {
                            tr!("透明抠图")
                        },
                        A::Transparent(true),
                        transparent,
                    ),
                    (tr!("背景调整"), A::Defocus, adjust),
                ],
                cx,
            ))
            .when(transparent, |d| {
                d.child(self.photo_options(self.size(), cx))
            })
            .when(replace && !s.blend_bg, |d| d.child(self.palette(cx)))
            .when(replace && s.blend_bg, |d| {
                let g = s.gradient;
                d.child(tabs(
                    [
                        (tr!("线性"), A::Gradient(false), !g.radial),
                        (tr!("径向"), A::Gradient(true), g.radial),
                    ],
                    cx,
                ))
                .when(!g.radial, |d| {
                    d.child(self.slider(tr!("方向角度"), P::GradientAngle, cx))
                })
                .when(g.radial, |d| {
                    d.child(
                        row()
                            .gap(px(6.))
                            .child(self.field("X %", P::CenterX, cx))
                            .child(self.field("Y %", P::CenterY, cx))
                            .child(button(A::Recenter, cx).child(tr!("居中"))),
                    )
                })
                .child(self.two_stops(g.start, g.end, [tr!("起点"), tr!("终点")], cx))
                .child(hint(tr!("渐变随选区范围调整，不改变原有透明度。")))
            })
            .when(adjust, |d| {
                d.child(hint(tr!("选择底色或识别主体，保留选区外的颜色与细节。")))
                    .child(self.slider(tr!("背景虚化"), P::BgBlur, cx))
                    .child(self.slider(tr!("褪色"), P::BgDesaturate, cx))
                    .child(self.slider(tr!("背景曝光"), P::BgEv, cx))
            })
            .child(self.disclosure(
                Section::Fill,
                if adjust {
                    tr!("效果选项")
                } else if transparent {
                    tr!("抠图选项")
                } else {
                    tr!("填充选项")
                },
                format!(
                    "{}{}{}%",
                    if replace && s.blend_bg {
                        tr!("渐变 · ")
                    } else {
                        ""
                    },
                    if replace && k.preserve_tones {
                        tr!("保留明暗 · ")
                    } else {
                        ""
                    },
                    k.amount
                ),
                cx,
            ))
            .when(show_fill, |d| {
                d.when(replace, |d| {
                    d.child(
                        row()
                            .justify_between()
                            .child(check(tr!("渐变"), A::ToggleFill, s.blend_bg, cx))
                            .child(check(tr!("保留明暗"), A::Shade, k.preserve_tones, cx)),
                    )
                })
                .child(self.slider(
                    if adjust {
                        tr!("效果强度")
                    } else if transparent {
                        tr!("抠图强度")
                    } else {
                        tr!("填充强度")
                    },
                    P::Amount,
                    cx,
                ))
            })
            .child(line())
            .child(self.disclosure(
                Section::Edges,
                tr!("边缘细调"),
                if k.adjusted_edges() {
                    tr!("已调整")
                } else {
                    tr!("贴合、羽化、去杂点")
                },
                cx,
            ))
            .when(s.expanded.contains(&Section::Edges), |d| {
                d.child(check(
                    if adjust {
                        tr!("修正边缘覆盖")
                    } else {
                        tr!("去除边缘残色")
                    },
                    A::Defringe,
                    k.decontaminate,
                    cx,
                ))
                .when(k.decontaminate, |d| {
                    d.child(self.slider(tr!("修边宽度"), P::Fringe, cx))
                })
                .child(check(
                    tr!("忽略全透明像素"),
                    A::SkipHidden,
                    k.skip_hidden,
                    cx,
                ))
                .child(self.slider(tr!("选区扩缩"), P::Grow, cx))
                .child(self.slider(tr!("贴合轮廓"), P::EdgeAlign, cx))
                .when(k.align > 0, |d| {
                    d.child(hint(tr!(
                        "按边界两侧的颜色调整选区。数值为修正范围，细线建议 2 到 4 像素。"
                    )))
                })
                .child(self.slider(tr!("边缘羽化"), P::Feather, cx))
                .child(self.slider(tr!("清理杂点"), P::Radius, cx))
                .child(label(tr!("按面积清理 · 像素数")))
                .child(
                    row()
                        .gap(px(8.))
                        .child(self.field(tr!("去小块"), P::Specks, cx))
                        .child(self.field(tr!("填小孔"), P::Holes, cx)),
                )
                .child(hint(tr!("按 M 检查选区。面积不超过设定值才处理，0 关闭。")))
            })
            .child(self.disclosure(
                Section::KeyTools,
                tr!("更多工具"),
                tr!("多色替换、线稿、透明度"),
                cx,
            ))
            .when(s.expanded.contains(&Section::KeyTools), |d| {
                d.child(
                    row().justify_between().children(
                        [
                            (Tool::Remap, tr!("多色分别替换")),
                            (Tool::Extract, tr!("提取线稿")),
                            (Tool::Alpha, tr!("透明度")),
                        ]
                        .map(|(tool, name)| action(A::Tool(tool), cx).child(name)),
                    ),
                )
            })
    }
    pub(super) fn extract_panel(&self, cx: &mut Cx) -> Div {
        let art = self.settings.line_art;
        let tint = art.tint.is_some();
        let matte = art.matte.is_some();
        col()
            .gap(px(11.))
            .child(tabs(
                [
                    (tr!("纸面线稿"), A::ArtMatte(false), !matte),
                    (tr!("颜色转透明"), A::ArtMatte(true), matte),
                ],
                cx,
            ))
            .when(matte, |d| {
                d.child(hint(tr!(
                    "适合黑底光效、彩底图标。点击取色，从原图指定要去掉的底色。"
                )))
                .child(label(tr!("原图底色")))
                .child(self.palette(cx))
                .child(line())
            })
            .when(!matte, |d| {
                d.child(hint(tr!("从浅色纸上提取签名、印章和手绘图。")))
                    .child(check(tr!("淡化纸面阴影"), A::RemoveShadows, art.shadow, cx))
            })
            .child(self.slider(
                if matte {
                    tr!("透明阈值")
                } else {
                    tr!("滤掉浅色")
                },
                P::Cutoff,
                cx,
            ))
            .child(self.slider(tr!("实色阈值"), P::Solid, cx))
            .when(matte, |d| {
                d.child(hint(tr!(
                    "与底色越接近，像素就越透明。调高透明阈值去除杂色，调低实色阈值加深图案。"
                )))
            })
            .when(!matte, |d| {
                d.child(hint(tr!("提高第一项去纸纹，降低第二项加深笔迹。")))
                    .child(line())
                    .child(tabs(
                        [
                            (tr!("保留笔色"), A::TintArt(false), !tint),
                            (tr!("统一颜色"), A::TintArt(true), tint),
                        ],
                        cx,
                    ))
                    .when(tint, |d| d.child(self.palette(cx)))
            })
            .child(border_button(A::Reset, tr!("取消并返回换色"), cx))
    }
}
