use super::*;
use pico::sizing::Padding;
pub(super) fn padding_tabs(pad: Padding, action: impl Fn(Padding) -> A, cx: &mut Cx) -> Div {
    use Padding::*;
    let blurred = matches!(pad, Blur { .. });
    tabs(
        [
            (tr!("透明"), Clear),
            (tr!("白色"), White),
            (tr!("黑色"), Black),
            (tr!("镜像"), Mirror),
            (tr!("虚化"), if blurred { pad } else { Padding::SOFT }),
        ]
        .map(|(t, opt)| (t, action(opt), opt == pad)),
        cx,
    )
}
impl Pico {
    #[cfg(target_os = "macos")]
    pub(crate) fn frame_portrait(&mut self, people: pico::crop::Portrait, cx: &mut Cx) {
        let s = &mut self.settings;
        if s.ratio.0 == 0 {
            s.ratio = (1, 1);
            s.ratio_choice = RatioChoice::Preset;
        }
        s.trim = None;
        s.rect = people.frame(s.ratio);
        s.people = Some(people);
        self.fit();
        self.changed(cx);
    }
    fn portrait_controls(&self, people: &pico::crop::Portrait, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let n = people.boxes().len();
        let clipped = people
            .subject()
            .corners()
            .iter()
            .any(|&(x, y)| !s.rect.contains(x, y));
        col()
            .gap(px(9.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("人像构图")))
                    .child(button(A::StopFraming, cx).child(tr!("转为手动"))),
            )
            .when(n > 1, |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(button(A::FrameFaces(-1), cx).child(tr!("上一位")))
                        .child(hint(
                            people
                                .index
                                .map_or(tr!("全部").into(), |i| format!("{} / {n}", i + 1)),
                        ))
                        .child(button(A::FrameFaces(1), cx).child(tr!("下一位")))
                        .child(button(A::FrameFaces(0), cx).child(tr!("合照"))),
                )
            })
            .child(self.slider(tr!("人像框占比"), P::HeadSize, cx))
            .child(
                row()
                    .justify_between()
                    .child(
                        button(
                            if matches!(s.ratio_choice, RatioChoice::Pixels(_)) {
                                A::CropPixels(512, 512)
                            } else {
                                A::Ratio(1, 1)
                            },
                            cx,
                        )
                        .child(tr!("方形头像")),
                    )
                    .child(
                        button(
                            if matches!(s.ratio_choice, RatioChoice::Pixels(_)) {
                                A::CropPixels(295, 413)
                            } else {
                                A::PhotoRatio
                            },
                            cx,
                        )
                        .child(tr!("证件照 5∶7")),
                    ),
            )
            .when(clipped, |d| {
                d.child(
                    hint(tr!("选框未包含全部人像区域，请检查比例。")).text_color(rgb(theme::red())),
                )
            })
            .child(line())
    }
    pub(super) fn crop_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let ratio = s.ratio;
        let presets = [
            (tr!("自由"), 0, 0),
            ("1:1", 1, 1),
            ("4:3", 4, 3),
            ("16:9", 16, 9),
            ("3:2", 3, 2),
            ("4:5", 4, 5),
            ("3:4", 3, 4),
            ("9:16", 9, 16),
        ];
        let tab = |(name, x, y)| {
            (
                name,
                A::Ratio(x, y),
                s.ratio_choice == RatioChoice::Preset && ratio == (x, y),
            )
        };
        let source = s.ratio_choice == RatioChoice::Original;
        let custom = s.ratio_choice == RatioChoice::Custom;
        let fixed = matches!(s.ratio_choice, RatioChoice::Pixels(_));
        let modes = tabs(
            [
                (tr!("按比例"), A::CropMode(false), !fixed),
                (tr!("固定输出"), A::CropMode(true), fixed),
            ],
            cx,
        );
        let inputs = if fixed {
            let (x, y) = s.ratio;
            let invalid = pico::edit::check_size(s.ratio).is_err();
            let larger = x > s.rect.w || y > s.rect.h;
            col()
                .gap(px(10.))
                .child(modes)
                .child(
                    row()
                        .justify_between()
                        .child(label(tr!("输出尺寸 · px")))
                        .child(button(A::FlipRatio, cx).child(tr!("交换宽高"))),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(self.field(tr!("宽"), P::RatioW, cx))
                        .child(hint("×"))
                        .child(self.field(tr!("高"), P::RatioH, cx)),
                )
                .child(tabs(
                    [
                        ("512 × 512", 512, 512),
                        ("1280 × 720", 1280, 720),
                        ("295 × 413", 295, 413),
                    ]
                    .map(|(name, a, b)| (name, A::CropPixels(a, b), (x, y) == (a, b))),
                    cx,
                ))
                .child(if invalid {
                    hint(tr!("输出超过 6400 万像素，请减小宽高。")).text_color(rgb(theme::red()))
                } else if larger && self.doc.as_ref().unwrap().current.image.svg.is_none() {
                    hint(tr!("选区小于输出尺寸，放大后可能模糊。"))
                } else {
                    hint(tr!("拖动调整构图，应用时缩放到指定宽高。"))
                })
        } else {
            col()
                .gap(px(10.))
                .child(modes)
                .child(
                    row()
                        .gap(px(12.))
                        .child(
                            popup::choice(
                                "ratio-picker",
                                tr!("裁剪比例"),
                                presets.into_iter().map(tab).chain([
                                    (tr!("原图"), A::OriginalRatio, source),
                                    (tr!("自定"), A::CustomRatio, custom),
                                ]),
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(action(A::FlipRatio, cx).child(tr!("交换宽高"))),
                )
                .when(custom, |d| {
                    d.child(
                        row()
                            .gap(px(6.))
                            .child(self.field(tr!("宽比"), P::RatioW, cx))
                            .child(hint("∶"))
                            .child(self.field(tr!("高比"), P::RatioH, cx)),
                    )
                })
        };
        let geometry = col()
            .gap(px(12.))
            .child(inputs)
            .map(|d| {
                #[cfg(target_os = "macos")]
                if s.people.is_none() {
                    return d.child(border_button(A::FindFaces, tr!("按人脸构图"), cx));
                }
                d
            })
            .child(line())
            .when_some(s.people.as_ref(), |d, p| {
                d.child(self.portrait_controls(p, cx))
            })
            .when(fixed, |d| d.child(label(tr!("原图选区 · px"))))
            .child(self.coords(cx))
            .when(self.pending.is_some(), |d| {
                d.child(border_button(
                    A::TransferMask(Tool::Overlay),
                    tr!("复制选区为贴图"),
                    cx,
                ))
            })
            .when(!fixed, |d| {
                d.child(hint(if self.pending.is_some() {
                    tr!("拖动调整。可在顶部「批量」中复用当前裁剪框。")
                } else {
                    tr!("拖动选区、边或角调整，方向键微调。")
                }))
            })
            .when(
                self.doc.as_ref().unwrap().current.image.svg.is_some(),
                |d| d.child(clip_option(A::VectorCrop, s.vector_crop, cx)),
            )
            .child(line());
        col()
            .gap(px(12.))
            .child(geometry)
            .child(label(tr!("自动裁边")))
            .child(
                row()
                    .gap(px(8.))
                    .child(border_button(A::AutoTrim(false), tr!("透明边缘"), cx).flex_1())
                    .child(border_button(A::AutoTrim(true), tr!("纯色边缘"), cx).flex_1()),
            )
            .when_some(s.trim.as_ref(), |d, t| {
                d.child(self.slider(
                    if t.color.is_some() {
                        tr!("颜色容差")
                    } else {
                        tr!("透明阈值")
                    },
                    P::TrimThreshold,
                    cx,
                ))
                .child(self.slider(tr!("保留边距"), P::TrimMargin, cx))
                .child(border_button(
                    A::Batch(super::batch::BatchCommand::TrimSample),
                    tr!("按此参数批量裁边…"),
                    cx,
                ))
            })
            .child(line())
            .child(label(tr!("旋转与翻转")))
            .child(
                row().justify_between().children(
                    [
                        (tr!("左转"), "left", Transform::Left),
                        (tr!("右转"), "right", Transform::Right),
                        (tr!("水平"), "horizontal", Transform::FlipH),
                        (tr!("垂直"), "vertical", Transform::FlipV),
                    ]
                    .map(|(title, name, op)| {
                        button(A::Transform(op), cx)
                            .px(px(5.))
                            .text_size(px(12.))
                            .child(icon(name, 16.))
                            .child(title)
                    }),
                ),
            )
    }
    pub(super) fn size_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let (w, h) = self.size();
        let blocks = col().gap(px(12.));

        let z = s.sizing;
        if let Some(p) = s.print {
            return self.print_panel(p, cx);
        }
        blocks
            .child(self.print_units(cx))
            .child(label(tr!("输出尺寸 · 像素")))
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field(tr!("宽"), P::Width, cx))
                    .child(self.field(tr!("高"), P::Height, cx)),
            )
            .child(tabs(
                [
                    (tr!("等比"), SizeMode::Proportional),
                    (tr!("铺满"), SizeMode::Cover),
                    (tr!("留边"), SizeMode::Contain),
                    (tr!("拉伸"), SizeMode::Stretch),
                ]
                .map(|(t, m)| (t, A::SizeMode(m), z.mode == m)),
                cx,
            ))
            .when(z.mode == SizeMode::Proportional, |d| {
                d.child(tabs(
                    [
                        ("25%", 25),
                        ("50%", 50),
                        (tr!("原大"), 100),
                        (tr!("2 倍"), 200),
                        (tr!("4 倍"), 400),
                    ]
                    .map(|(t, n)| {
                        (
                            t,
                            A::Scale(n),
                            z.size == ((w * n / 100).max(1), (h * n / 100).max(1)),
                        )
                    }),
                    cx,
                ))
            })
            .when(z.mode == SizeMode::Stretch, |d| {
                d.child(hint(tr!("宽和高独立缩放，可能改变原图比例。")))
            })
            .when(matches!(z.mode, SizeMode::Cover | SizeMode::Contain), |d| {
                d.when_some(z.travel((w, h)), |d, (horizontal, _)| {
                    d.child(self.slider(
                        if horizontal {
                            tr!("水平位置")
                        } else {
                            tr!("垂直位置")
                        },
                        P::Position,
                        cx,
                    ))
                    .child(hint(tr!("在图上拖动调整构图，按住 Option 拖动平移画布。")))
                })
                .when(z.mode == SizeMode::Contain, |d| {
                    d.child(label(tr!("留边方式")))
                        .child(padding_tabs(z.padding, A::Padding, cx))
                        .when(matches!(z.padding, Padding::Blur { .. }), |d| {
                            d.child(self.slider(tr!("背景虚化"), P::PaddingBlur, cx))
                                .child(self.slider(tr!("背景压暗"), P::PaddingShade, cx))
                        })
                        .when(z.padding.raster(), |d| {
                            d.child(hint(if z.travel((w, h)).is_some() {
                                tr!("镜像与虚化只填充留边，结果将转为位图。")
                            } else {
                                tr!("选择其他比例的常用尺寸可预览留边。")
                            }))
                        })
                })
            })
            .child(line())
            .child(label(tr!("常用尺寸")))
            .child(tabs(
                [
                    (tr!("头像"), 512, 512, true),
                    (tr!("方图"), 1080, 1080, false),
                    (tr!("横屏"), 1920, 1080, false),
                    (tr!("竖屏"), 1080, 1920, false),
                ]
                .map(|(t, x, y, c)| {
                    (
                        t,
                        A::Preset(x, y, c),
                        z.size == (x, y)
                            && z.circle == c
                            && matches!(z.mode, SizeMode::Cover | SizeMode::Contain),
                    )
                }),
                cx,
            ))
            .child(check(tr!("圆形裁剪"), A::Circle, z.circle, cx))
            .child(line())
            .child(self.disclosure(
                Section::Resize,
                tr!("缩放选项"),
                if z.nearest {
                    tr!("像素图模式")
                } else if z.vector_clip && z.can_clip() {
                    tr!("矢量裁剪")
                } else {
                    tr!("高质量")
                },
                cx,
            ))
            .when(s.expanded.contains(&Section::Resize), |d| {
                d.when(
                    z.can_clip() && self.doc.as_ref().unwrap().current.image.svg.is_some(),
                    |d| d.child(clip_option(A::VectorCrop, z.vector_clip, cx)),
                )
                .child(check(tr!("像素图模式"), A::Nearest, z.nearest, cx))
                .child(hint(if z.nearest {
                    tr!("使用最近邻缩放，保留清晰的像素块。")
                } else if self.doc.as_ref().unwrap().current.image.svg.is_some() {
                    tr!("按新的尺寸重新渲染 SVG，放大时保留矢量细节。")
                } else {
                    tr!("使用 Lanczos 高质量缩放。")
                }))
            })
    }
}

pub(super) fn clip_option(cmd: A, on: bool, cx: &mut Cx) -> Div {
    col()
        .gap(px(7.))
        .child(check(tr!("矢量裁剪"), cmd, on, cx))
        .when(on, |d| {
            d.child(
                hint(tr!("SVG 会保留裁剪区域外的图形。请勿用来隐藏敏感内容。"))
                    .text_color(rgb(theme::red())),
            )
        })
}
