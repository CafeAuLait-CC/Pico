use super::*;
mod sizes;
pub(super) fn format_picker(
    selected: Format,
    command: impl Fn(Format) -> A,
    cx: &mut Cx,
) -> Stateful<Div> {
    use Format::*;
    popup::choice(
        "format-picker",
        tr!("文件格式"),
        [
            ("PNG", Png),
            ("JPEG", Jpeg),
            ("WebP", WebP),
            if selected == Svgz {
                ("SVGZ", Svgz)
            } else {
                ("SVG", Svg)
            },
            ("PDF", Pdf),
            ("BMP", Bmp),
            ("TIFF", Tiff),
            ("ICO", Ico),
            ("ICNS", Icns),
            #[cfg(target_os = "macos")]
            ("HEIC", Heic),
        ]
        .map(|(t, f)| (t, command(f), f == selected)),
        cx,
    )
}
impl Pico {
    fn detail_controls(&self, cx: &mut Cx) -> Div {
        let proof = self.settings.proof;
        let locations = self.settings.loss.as_ref().map(|m| m.centers.len());
        let title = row().justify_between().child(label(tr!("细节对照")));
        let title = match (self.encoded_preview(), locations, proof.spot) {
            (None, _, _) => title,
            (_, Some(0), _) => title.child(hint(tr!("可见像素一致"))),
            (_, Some(n), Some(i)) => title.child(
                row()
                    .gap(px(5.))
                    .when(n > 1, |d| {
                        d.child(
                            button(A::CheckLoss(true), cx)
                                .h(px(24.))
                                .child(icon("prev", 14.)),
                        )
                    })
                    .child(hint(trf!("差异 {} / {n}", i + 1)))
                    .when(n > 1, |d| {
                        d.child(
                            button(A::CheckLoss(false), cx)
                                .h(px(24.))
                                .child(icon("next", 14.)),
                        )
                    }),
            ),
            _ => title.child(
                button(A::CheckLoss(false), cx)
                    .h(px(24.))
                    .text_size(px(12.))
                    .child(tr!("定位差异")),
            ),
        };
        col().gap(px(6.)).child(title).child(tabs(
            [(tr!("关闭"), 0), ("1×", 1), ("2×", 2), ("4×", 4)]
                .map(|(name, n)| (name, A::ProofScale(n), proof.scale == n)),
            cx,
        ))
    }
    pub(super) fn export_panel(&self, cx: &mut Cx) -> Div {
        use Format::*;
        let cfg = self.export;
        let f = cfg.format;
        let trace = cfg.trace;
        let hidden = self.base.as_ref().unwrap().histogram.hidden_rgb();
        let vector = f.is_svg()
            && self
                .doc
                .as_ref()
                .is_some_and(|doc| doc.current.image.svg.is_some());
        let passthrough = vector && cfg.retain_vectors;
        col()
            .gap(px(11.))
            .child(
                row()
                    .gap(px(10.))
                    .child(format_picker(f, A::Format, cx).flex_1())
                    .child(
                        action(A::CompareSizes, cx)
                            .h(px(21.))
                            .text_size(px(12.))
                            .child(if self.settings.sizes.is_some() {
                                tr!("收起比较")
                            } else {
                                tr!("比较体积")
                            }),
                    ),
            )
            .when_some(self.settings.sizes.as_ref(), |d, t| {
                d.child(t.panel(cx))
                    .when(self.detail_available(), |d| {
                        d.child(self.detail_controls(cx))
                    })
                    .child(line())
            })
            .child(line())
            .when(f == Pdf, |d| d.child(pdf_options(cfg.pdf, A::Pdf, cx)))
            .when(f == Png, |d| {
                d.child(label(tr!("PNG 压缩")))
                    .child(radios(
                        [
                            (tr!("快速无损"), PngMode::Fast),
                            (tr!("优化无损"), PngMode::Optimize),
                            (tr!("索引色"), PngMode::Indexed),
                        ]
                        .map(|(t, m)| (t, A::Png(m), cfg.png == m)),
                        cx,
                    ))
                    .when(cfg.png == PngMode::Indexed, |d| {
                        d.child(self.slider(tr!("颜色上限"), P::PaletteSize, cx))
                    })
            })
            .when(f == WebP, |d| {
                d.child(tabs(
                    [
                        (tr!("无损"), A::WebpLossy(false), !cfg.lossy_webp),
                        (tr!("有损压缩"), A::WebpLossy(true), cfg.lossy_webp),
                    ],
                    cx,
                ))
            })
            .when(cfg.quality_control(), |d| {
                d.child(self.slider(
                    if cfg.limit().is_some() {
                        tr!("最高质量")
                    } else {
                        tr!("图像质量")
                    },
                    P::Quality,
                    cx,
                ))
            })
            .when(cfg.supports_limit(), |d| {
                d.child(check(
                    tr!("限制文件大小"),
                    A::ToggleLimit,
                    cfg.limit().is_some(),
                    cx,
                ))
                .when(cfg.limit().is_some(), |d| {
                    d.child(row().child(self.field(tr!("上限 · KB"), P::Limit, cx)))
                        .child(check(
                            tr!("必要时等比缩小"),
                            A::Shrink,
                            cfg.may_shrink(),
                            cx,
                        ))
                })
            })
            .when(f.uses_matte() && !self.base.as_ref().unwrap().opaque, |d| {
                d.child(label(tr!("透明区域底色"))).child(self.palette(cx))
            })
            .when(f == Ico, |d| {
                d.child(check(tr!("多尺寸图标"), A::IconSet, cfg.icon_set, cx))
            })
            .when(f.is_svg(), |d| {
                d.child(check(
                    tr!("压缩为 SVGZ"),
                    A::Format(if f == Svgz { Svg } else { Svgz }),
                    f == Svgz,
                    cx,
                ))
            })
            .when(vector, |d| {
                d.child(check(
                    tr!("保留原 SVG 矢量"),
                    A::RetainVectors,
                    cfg.retain_vectors,
                    cx,
                ))
            })
            .when(f.is_svg() && !passthrough, |d| {
                d.child(label(tr!("位图描摹")))
                    .child(tabs(
                        [
                            (
                                tr!("彩色"),
                                A::Trace(TraceMode::Color),
                                trace.mode == TraceMode::Color,
                            ),
                            (
                                tr!("单色"),
                                A::Trace(TraceMode::Mono),
                                trace.mode == TraceMode::Mono,
                            ),
                            (
                                tr!("像素原色"),
                                A::Trace(TraceMode::Exact),
                                trace.mode == TraceMode::Exact,
                            ),
                        ],
                        cx,
                    ))
                    .when(trace.mode == TraceMode::Mono, |d| {
                        d.child(mono_sources(trace.source, A::TraceSource, cx))
                    })
                    .when(trace.mode != TraceMode::Exact, |d| {
                        d.when(trace.mode == TraceMode::Color, |d| {
                            d.child(self.slider(tr!("颜色数量"), P::Colors, cx))
                        })
                        .when(
                            trace.mode == TraceMode::Mono && trace.source != MonoSource::Coverage,
                            |d| d.child(self.slider(cutoff(trace.source), P::Binary, cx)),
                        )
                        .child(self.slider(tr!("去除杂点"), P::Speckle, cx))
                        .when(
                            trace.mode == TraceMode::Color && !self.base.as_ref().unwrap().opaque,
                            |d| {
                                d.child(check(
                                    tr!("分层保留半透明"),
                                    A::LayerAlpha,
                                    trace.layered,
                                    cx,
                                ))
                                .when(!trace.layered, |d| {
                                    d.child(self.slider(tr!("透明度阈值"), P::TraceAlpha, cx))
                                })
                            },
                        )
                        .child(contours(trace.contour, A::Contour, cx))
                    })
            })
            .when(
                f.is_svg() && (passthrough || trace.mode == TraceMode::Mono),
                |d| {
                    d.child(check(
                        tr!("跟随文字颜色"),
                        A::CurrentColor,
                        cfg.current_color,
                        cx,
                    ))
                },
            )
            .when(
                f.is_svg() && !passthrough && trace.mode == TraceMode::Mono && !cfg.current_color,
                |d| d.child(label(tr!("路径颜色"))).child(self.palette(cx)),
            )
            .child(hint(self.export_info(passthrough)))
            .when(self.live_format(), |d| {
                d.child(check(
                    tr!("自动更新预览"),
                    A::LiveExport,
                    self.live_export(),
                    cx,
                ))
            })
            .when(!self.live_export(), |d| {
                d.child(border_button(A::PreviewFile, tr!("预览导出效果"), cx))
            })
            .when(self.live_export() && self.export_running, |d| {
                d.child(hint(tr!("正在更新预览…")))
            })
            .when_some(self.encoded_preview(), |d, b| {
                d.child(label(b.summary())).when(f != Pdf, |d| {
                    d.child(border_button(
                        A::EditOutput,
                        if f.is_svg() {
                            tr!("在新窗口编辑 SVG")
                        } else if self.icon_preview() {
                            tr!("在新窗口编辑此尺寸")
                        } else {
                            tr!("在新窗口编辑导出副本")
                        },
                        cx,
                    ))
                })
            })
            .when(self.icon_preview(), |d| {
                let sizes = if f == Icns {
                    [
                        ("16", 16),
                        ("32", 32),
                        ("64", 64),
                        ("128", 128),
                        ("256", 256),
                        ("512", 512),
                        ("1024", 1024),
                    ]
                } else {
                    [
                        ("16", 16),
                        ("24", 24),
                        ("32", 32),
                        ("48", 48),
                        ("64", 64),
                        ("128", 128),
                        ("256", 256),
                    ]
                };
                let side = self.preview.as_ref().unwrap().image.pixels.width();
                d.child(label(tr!("预览尺寸 · px")))
                    .child(tabs(
                        sizes.map(|(t, n)| (t, A::PreviewIcon(n), side == n)),
                        cx,
                    ))
                    .child(hint(tr!("⌘C 复制当前尺寸的 PNG，另存为会保留整套图标。")))
            })
            .when(
                self.settings.sizes.is_none() && self.detail_available(),
                |d| d.child(self.detail_controls(cx)),
            )
            .child(line())
            .child(self.disclosure(
                Section::Export,
                tr!("更多导出选项"),
                match (
                    f.supports_density().then_some(cfg.dpi).flatten(),
                    cfg.supports_cleanup() && cfg.clear_hidden,
                ) {
                    (Some(dpi), true) => trf!("{dpi} dpi · 清除隐藏色"),
                    (Some(dpi), false) => format!("{dpi} dpi"),
                    (None, true) => tr!("清除隐藏色").into(),
                    _ if f.is_svg() => tr!("源码、Data URL").into(),
                    _ if f.supports_density() => tr!("分辨率、Data URL").into(),
                    _ => "Data URL".into(),
                },
                cx,
            ))
            .when(self.settings.expanded.contains(&Section::Export), |d| {
                d.when(
                    cfg.supports_cleanup() && (hidden > 0 || cfg.clear_hidden),
                    |d| {
                        d.child(check(
                            tr!("清除全透明像素的颜色"),
                            A::ClearHidden,
                            cfg.clear_hidden,
                            cx,
                        ))
                        .when(hidden > 0, |d| {
                            d.child(hint(trf!("涉及 {hidden} 个像素，原图保持不变。")))
                        })
                    },
                )
                .when(f.supports_density(), |d| {
                    d.child(self.density_options(cfg, false, cx))
                })
                .child(
                    row()
                        .gap(px(5.))
                        .when(f.is_svg(), |d| {
                            d.child(
                                text_button(A::CopyText(false), tr!("复制 SVG 源码"), cx)
                                    .flex_1()
                                    .px_0(),
                            )
                        })
                        .child(
                            text_button(A::CopyText(true), tr!("复制 Data URL"), cx)
                                .flex_1()
                                .px_0(),
                        ),
                )
            })
            .when(
                self.doc.as_ref().is_some_and(|doc| doc.path.is_some()),
                |d| {
                    d.child(border_button(
                        A::QuickSave,
                        tr!("在原目录导出副本  ⌥⌘S"),
                        cx,
                    ))
                },
            )
            .when(self.saved.is_some(), |d| {
                d.child(
                    button(A::Reveal, cx)
                        .text_color(rgb(theme::ink()))
                        .child(tr!("显示上次导出的文件")),
                )
            })
    }
    fn export_info(&self, passthrough: bool) -> &'static str {
        use Format::*;
        let cfg = self.export;
        let trace = cfg.trace;
        match cfg.format {
            Png if cfg.may_shrink() => {
                tr!("先减少颜色，降到 16 色或所设上限后，仍超出限制才等比缩小。")
            }
            Png if cfg.limit().is_some() => {
                tr!("保持原尺寸，自动减少颜色。低于 16 色需手动指定颜色上限。")
            }
            Png if cfg.png == PngMode::Indexed => {
                tr!("最多保留 256 种颜色，适合图标和插图。渐变和半透明细节可能变化，请先预览。")
            }
            Png if cfg.png == PngMode::Optimize => tr!("自动选择图像通道和无损调色板，编码稍慢。"),
            Png => tr!("无损压缩，保留透明通道。"),
            Pdf => tr!("当前图片将导出为单页 PDF。多张图片可在批量窗口合并。"),
            Jpeg | WebP if cfg.may_shrink() => {
                tr!("质量降至 70 或所设上限后，若文件仍过大则等比缩小。")
            }
            Jpeg | WebP if cfg.limit().is_some() => tr!("保持尺寸，自动降低质量以满足大小限制。"),
            Jpeg => tr!("有损压缩，适合照片。"),
            #[cfg(target_os = "macos")]
            Heic => tr!("使用本机 HEIC 编码器，透明区域将合成到底色。"),
            WebP if cfg.lossy_webp => tr!("压缩颜色信息，保留透明通道。"),
            WebP => tr!("无损 WebP，保留透明通道。"),
            Svg | Svgz if cfg.current_color && (passthrough || trace.mode == TraceMode::Mono) => {
                tr!("使用 currentColor 统一为单色。预览为黑色，内联到网页后跟随文字颜色。")
            }
            Svg | Svgz if passthrough => {
                tr!("保留当前矢量图形与渐变，文字转为轮廓。关闭后可按像素重新描摹。")
            }
            Svg | Svgz if trace.mode == TraceMode::Exact => {
                tr!(
                    "原色路径保留每个像素的边界与透明度，适合少色图标和像素画。文件大小取决于色块数量。"
                )
            }
            Svg | Svgz if trace.mode == TraceMode::Mono && trace.source == MonoSource::Coverage => {
                tr!("忽略原色，按透明度分层描摹。适合保留图标阴影和半透明笔触。")
            }
            Svg | Svgz if trace.mode == TraceMode::Mono && trace.source == MonoSource::Alpha => {
                tr!("按透明度提取轮廓，忽略原色。适合白色图标和抠图剪影。")
            }
            Svg | Svgz if self.size().0 * self.size().1 > 4_194_304 => {
                tr!("将缩小至约 419 万像素描摹，保留原画布尺寸。")
            }
            Svg | Svgz
                if trace.mode == TraceMode::Color
                    && trace.layered
                    && !self.base.as_ref().unwrap().opaque =>
            {
                tr!("用矢量蒙版近似半透明区域，适合阴影和叠色图形。描摹耗时会增加。")
            }
            Svg | Svgz if trace.contour == files::Contour::Compact => {
                tr!("精简曲线会合并平滑段、减少小数位，可能略去细节。")
            }
            Svg | Svgz if trace.mode == TraceMode::Color && !self.base.as_ref().unwrap().opaque => {
                tr!("透明度低于阈值的像素将留空，其余像素转为不透明路径。")
            }
            Svg | Svgz => tr!("将当前图像描摹为路径，适合图标和插画。"),
            Icns => tr!("macOS 图标，包含 16 至 1024 像素的标准和 Retina 尺寸，居中补透明边。"),
            Ico if cfg.icon_set => tr!("自动适配 16 至 256 像素的七种尺寸，居中补透明边。"),
            Ico => tr!("按原尺寸输出，最大 256 × 256。"),
            Tiff => tr!("无损位图，保留透明通道。"),
            Bmp => tr!("将透明区域填充为所选底色。"),
        }
    }
}
pub(super) fn contours(
    selected: files::Contour,
    action: impl Fn(files::Contour) -> A,
    cx: &mut Cx,
) -> Div {
    use files::Contour::*;
    tabs(
        [
            (tr!("曲线"), Smooth),
            (tr!("精简"), Compact),
            (tr!("折线"), Polygon),
            (tr!("像素"), Pixel),
        ]
        .map(|(t, m)| (t, action(m), selected == m)),
        cx,
    )
}
pub(super) fn pdf_options(
    b: pico::pdf::Book,
    action: impl Fn(pico::pdf::Book) -> A,
    cx: &mut Cx,
) -> Div {
    use pico::pdf::{Book, Paper};
    let option = |t: &'static str, c: Book| (t, action(c), c == b);
    col()
        .gap(px(14.))
        .flex_none()
        .child(label(tr!("页面大小")))
        .child(tabs(
            [(tr!("随图片"), Paper::Image), (tr!("A4 自动"), Paper::Auto)]
                .map(|(t, paper)| option(t, Book { paper, ..b })),
            cx,
        ))
        .child(tabs(
            [
                (tr!("A4 纵向"), Paper::Portrait),
                (tr!("A4 横向"), Paper::Landscape),
            ]
            .map(|(t, paper)| option(t, Book { paper, ..b })),
            cx,
        ))
        .child(label(tr!("页边距 · 毫米")))
        .child(tabs(
            [("0", 0), ("5", 5), ("10", 10), ("20", 20)]
                .map(|(t, margin_mm)| option(t, Book { margin_mm, ..b })),
            cx,
        ))
        .child(line())
        .child(label(tr!("图像质量")))
        .child(tabs(
            [
                (tr!("小文件"), Some(70)),
                (tr!("高清"), Some(90)),
                (tr!("无损"), None),
            ]
            .map(|(t, quality)| option(t, Book { quality, ..b })),
            cx,
        ))
        .when(cfg!(target_os = "macos"), |d| {
            use pico::ocr::Language as L;
            let enabled = b.searchable.is_some();
            d.child(check(
                tr!("可搜索文字层"),
                action(Book {
                    searchable: (!enabled).then_some(L::Chinese),
                    ..b
                }),
                enabled,
                cx,
            ))
            .when(enabled, |d| {
                d.child(tabs(
                    [
                        (tr!("自动"), L::Auto),
                        (tr!("中英文"), L::Chinese),
                        (tr!("英文"), L::English),
                    ]
                    .map(|(title, l)| {
                        option(
                            title,
                            Book {
                                searchable: Some(l),
                                ..b
                            },
                        )
                    }),
                    cx,
                ))
                .child(hint(tr!(
                    "在本机识别每页可见文字。结果可复制，可能有误，分享前请检查。"
                )))
            })
        })
        .child(hint(if b.searchable.is_some() {
            tr!("一图一页，透明区域使用白底。")
        } else {
            tr!("一图一页，透明区域使用白底。文字作为图片保存。")
        }))
}

impl Pico {
    pub(crate) fn detail_available(&self) -> bool {
        self.tool == Tool::Export
            && !matches!(self.export.format, Format::Pdf | Format::Ico | Format::Icns)
            && self.preview.as_ref().is_some_and(|p| p.exported.is_some())
    }
    pub(crate) fn proof_active(&self) -> bool {
        self.viewer.is_none() && self.detail_available() && self.settings.proof.scale != 0
    }
    pub(super) fn canvas_and_detail(
        &self,
        probe: Option<detail::Probe>,
        cx: &mut Cx,
    ) -> AnyElement {
        let canvas = self.workspace(probe, cx);
        if !self.proof_active() {
            return canvas.into_any_element();
        }
        let p = self.preview.as_ref().unwrap();
        let doc = self.doc.as_ref().unwrap();
        let source = detail::Layer {
            svg: None,
            tex: self.base.as_ref().unwrap().clone(),
            pixels: doc.current.image.pixels.clone(),
        };
        let result = detail::Layer {
            svg: None,
            tex: p.texture.clone(),
            pixels: p.image.pixels.clone(),
        };
        let (w, h) = result.pixels.dimensions();
        let (u, v) = self.size();
        let proof = self.settings.proof;
        let cache = self.tiles.clone();
        let backdrop = self.backdrop;
        let name = if self.export_running {
            tr!("更新中")
        } else {
            tr!("导出后")
        };
        let title = |text: String| row().flex_1().justify_center().child(hint(text));
        col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(row().flex_1().min_h_0().child(canvas))
            .child(
                row()
                    .h(px(32.))
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(theme::line()))
                    .child(title(trf!("导出前   {u} × {v}")))
                    .child(title(format!("{name}   {w} × {h}   ·   {}×", proof.scale))),
            )
            .child(
                div()
                    .bg(rgb(theme::panel()))
                    .h(detail::Proof::height())
                    .w_full()
                    .flex_none()
                    .overflow_hidden()
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |area, _, window, _| {
                                proof.paint(
                                    area,
                                    [source, result],
                                    &mut cache.borrow_mut(),
                                    backdrop,
                                    window,
                                );
                            },
                        )
                        .size_full(),
                    ),
            )
            .into_any_element()
    }
}

pub(super) fn mono_sources(
    source: MonoSource,
    cmd: impl Fn(MonoSource) -> Command,
    cx: &mut Cx,
) -> Div {
    use MonoSource::*;
    tabs(
        [
            (tr!("深色"), Dark),
            (tr!("浅色"), Light),
            (tr!("透明度"), Alpha),
            (tr!("分层"), Coverage),
        ]
        .map(|(s, v)| (s, cmd(v), v == source)),
        cx,
    )
}
pub(super) fn cutoff(source: MonoSource) -> &'static str {
    if source == MonoSource::Alpha {
        tr!("透明度阈值")
    } else {
        tr!("明暗阈值")
    }
}
