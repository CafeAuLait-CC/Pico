use super::*;
use BatchCommand as B;
use pico::batch::Adjustment;

#[derive(Clone)]
pub(super) struct Choice {
    pub edit: Adjustment,
    pub enabled: bool,
    pub index: Option<usize>,
}

impl BatchView {
    pub(super) fn collect_steps(&mut self, doc: Option<&Document>, pending: Option<&Edit>) {
        let Some(doc) = doc else {
            self.steps.clear();
            return;
        };
        let mut choices = Vec::new();
        for (index, step) in doc.past.iter().chain([&doc.current]).enumerate() {
            if Arc::ptr_eq(&step.image.pixels, &doc.original.pixels) {
                choices.clear()
            }
            if let Some(op) = &step.adjustment {
                choices.push(Choice {
                    edit: op.clone(),
                    enabled: false,
                    index: Some(index),
                });
            }
        }
        if let Some(edit) = pending
            && !matches!(edit, Edit::Key(_) | Edit::Fit(_))
            && let Some(op) = Adjustment::capture(edit, doc.current.image.pixels.dimensions())
        {
            choices.push(Choice {
                edit: op,
                enabled: true,
                index: None,
            })
        }
        let same = choices.len() == self.steps.len()
            && self
                .steps
                .iter()
                .zip(&choices)
                .all(|(a, b)| a.edit == b.edit && a.index == b.index);
        if !same {
            self.show_steps = choices.last().is_some_and(|c| c.index.is_none());
            self.steps = choices;
        }
    }
    pub(super) fn enabled_steps(&self) -> Vec<Adjustment> {
        self.steps
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.edit.clone())
            .collect()
    }
    pub(super) fn steps_panel(&self, cx: &mut Cx) -> Div {
        let n = self.steps.iter().filter(|s| s.enabled).count();
        col()
            .gap(px(6.))
            .child(
                button(A::Batch(B::ExpandSteps), cx)
                    .px_0()
                    .child(icon(if self.show_steps { "down" } else { "next" }, 14.))
                    .child(label(tr!("复用编辑步骤")))
                    .child(spacer())
                    .child(hint(trf!("已选 {n} 项"))),
            )
            .children(
                self.steps
                    .iter()
                    .filter(|s| s.enabled)
                    .filter_map(|s| s.edit.cover())
                    .map(|cover| {
                        let (w, h) = cover.size;
                        hint(trf!(
                            "定点遮盖 {} 处 · 仅限 {w} × {h} 像素。位置固定，请逐张预览核对。",
                            cover.areas.len()
                        ))
                        .text_color(rgb(theme::ink()))
                    }),
            )
            .when(self.show_steps, |d| {
                d.child(hint(tr!(
                    "先按顺序执行勾选的操作，再处理背景、尺寸与水印。这里只显示可复用的步骤。"
                )))
                .children(self.steps.iter().enumerate().map(|(i, choice)| {
                    check(
                        choice.edit.label(),
                        A::Batch(B::Step(i)),
                        choice.enabled,
                        cx,
                    )
                    .child(spacer())
                    .child(hint(choice.index.map_or_else(
                        || {
                            if self.loaded.is_some() {
                                trf!("方案 {:02}", i + 1)
                            } else {
                                tr!("当前预览").into()
                            }
                        },
                        |k| trf!("历史 {k:02}"),
                    )))
                }))
                .children(
                    self.steps
                        .iter()
                        .filter(|s| s.enabled)
                        .filter_map(|s| s.edit.vector_rules())
                        .map(|rules| {
                            let marks = rules.items();
                            col()
                                .gap(px(6.))
                                .children(marks.iter().take(4).map(|r| {
                                    let chip = |c| {
                                        div()
                                            .size(px(15.))
                                            .rounded(px(3.))
                                            .border_1()
                                            .border_color(rgb(theme::line()))
                                            .bg(rgb(number(c)))
                                    };
                                    row()
                                        .gap(px(6.))
                                        .child(chip(r.from))
                                        .child(hint(format!("#{}", controls::hex(r.from))))
                                        .child(hint("→"))
                                        .child(chip(r.to))
                                        .child(hint(format!("#{}", controls::hex(r.to))))
                                        .child(spacer())
                                        .child(hint(format!("{}%", r.opacity)))
                                }))
                                .when(marks.len() > 4, |d| {
                                    d.child(hint(trf!("共 {} 个原色", marks.len())))
                                })
                        }),
                )
                .when(
                    self.steps
                        .iter()
                        .any(|s| s.enabled && s.edit.vector_rules().is_some()),
                    |d| {
                        d.child(hint(tr!(
                            "只替换匹配的原色。位图和没有匹配色的 SVG 会列入失败项。"
                        )))
                    },
                )
            })
            .child(line())
    }
    pub(super) fn close_proof(&mut self, cx: &mut Cx) {
        if let Some(proof) = self.proof.take() {
            cx.drop_image(proof.thumb.tex.data, None);
            if let Some(t) = proof.original {
                cx.drop_image(t.tex.data, None)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum View {
    Original,
    Pair,
    #[default]
    Output,
}

pub(super) struct Proof {
    pub mode: View,
    pub original: Option<Thumb>,
    image: Source,
    copied: bool,
    pub row: usize,
    pub thumb: Thumb,
    pub caption: String,
    pub name: String,
}

impl Pico {
    pub(super) fn proof(&mut self, i: usize, cx: &mut Cx) {
        let Some(state) = self.batch.as_mut() else {
            return;
        };
        if !state.clean && !state.valid_watermark() {
            return;
        }
        let Some(row) = state.rows.get(i) else { return };
        let path = row.input.clone();
        let plan = state.plan;
        let clean = state.clean;
        let edits = state.enabled_steps();
        let stamp = state.stamp.clone().filter(|_| state.use_stamp);
        let naming = state.names.current();
        let mode = state.proof.as_ref().map(|p| p.mode).unwrap_or_default();
        state.close_proof(cx);
        state.message = tr!("正在生成导出预览…").into();
        self.job(
            tr!("正在预览"),
            move || {
                if clean {
                    let result = pico::cleanup::read(&path)?;
                    let length = result.bytes.len();
                    let image = files::decode(result.bytes, false)?;
                    let caption = trf!(
                        "原图副本 · {}  ·  {} → {} 字节",
                        result.format.ext().to_uppercase(),
                        result.original,
                        length
                    );
                    return Ok(Proof {
                        mode: View::Output,
                        original: None,
                        image: image.clone(),
                        copied: false,
                        row: i,
                        thumb: Thumb {
                            gif: Default::default(),
                            size: image.pixels.dimensions(),
                            tex: tasks::texture(&image.pixels),
                        },
                        caption,
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    });
                }
                let src = files::open(&path)?;
                let original = Some(Thumb::from_source(&src, 2048)?);
                let stamp = stamp.map(|s| naming.watermark(&s, &path, i)).transpose()?;
                let output = plan.process_source(src, &edits, stamp.as_ref())?;
                let (file, preview) = plan.export.preview(&output)?;
                let size = preview.pixels.dimensions();
                let info = if plan.export.format == Format::Pdf {
                    tr!("PDF 页面").to_string()
                } else if file.compression.is_some() {
                    plan.export.format.ext().to_uppercase()
                } else {
                    format!(
                        "{}  ·  {} × {} px",
                        plan.export.format.ext().to_uppercase(),
                        size.0,
                        size.1
                    )
                };
                Ok(Proof {
                    mode,
                    original,
                    image: preview.clone(),
                    copied: false,
                    row: i,
                    thumb: Thumb {
                        gif: Default::default(),
                        size,
                        tex: tasks::texture(&preview.pixels),
                    },
                    caption: format!("{info}  ·  {}", file.summary()),
                    name: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                })
            },
            |app, proof, _| {
                if let Some(state) = &mut app.batch {
                    state.message.clear();
                    state.proof = Some(proof);
                }
            },
            cx,
        );
    }
}

impl Pico {
    pub(crate) fn proof_command(&mut self, a: Command, cx: &mut Cx) -> bool {
        let Some(state) = self.batch.as_ref() else {
            return false;
        };
        let Some(proof) = state.proof.as_ref() else {
            return false;
        };
        match a {
            A::Nudge(x, y) => {
                if let Some(next) = proof.row.checked_add_signed(if x + y > 0 { 1 } else { -1 })
                    && next < state.rows.len()
                {
                    self.proof(next, cx);
                }
            }
            A::Before => self.batch_command(
                B::View(if proof.mode == View::Original {
                    View::Output
                } else {
                    View::Original
                }),
                cx,
            ),
            A::Split => self.batch_command(
                B::View(if proof.mode == View::Pair {
                    View::Output
                } else {
                    View::Pair
                }),
                cx,
            ),
            A::Duplicate => {
                let ext = if proof.image.svg.is_some() {
                    "svg"
                } else {
                    "png"
                };
                self.open_copy(
                    trf!(
                        "{} · 预览.{ext}",
                        std::path::Path::new(&proof.name)
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                    ),
                    proof.image.clone(),
                    cx,
                )
            }
            A::Copy => {
                let pixels = proof.image.pixels.clone();
                self.job(
                    tr!("正在复制"),
                    move || Export::default().encode(&pixels),
                    |app, bytes, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                            ImageFormat::Png,
                            bytes,
                        )));
                        if let Some(p) = app.batch.as_mut().and_then(|s| s.proof.as_mut()) {
                            p.copied = true
                        }
                    },
                    cx,
                )
            }
            _ => return false,
        }
        true
    }
}

fn picture(thumb: &Thumb, label: Option<&str>) -> Div {
    positioned(thumb, label, None)
}
pub(super) fn positioned(
    thumb: &Thumb,
    label: Option<&str>,
    track: Option<Rc<Cell<Bounds<Pixels>>>>,
) -> Div {
    magnified(thumb, label, track, None)
}
pub(super) fn magnified(
    thumb: &Thumb,
    label: Option<&str>,
    track: Option<Rc<Cell<Bounds<Pixels>>>>,
    focus: Option<(f32, f32)>,
) -> Div {
    let tex = thumb.tex.clone();
    let (w, h) = thumb.size;
    col()
        .flex_1()
        .min_w_0()
        .h_full()
        .items_center()
        .gap(px(12.))
        .child(
            div().flex_1().w_full().min_h_0().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, _| {
                        let unit = (f32::from(area.size.width) / w as f32)
                            .min(f32::from(area.size.height) / h as f32);
                        let dim = size(px(w as f32 * unit), px(h as f32 * unit));
                        let mut b =
                            Bounds::new(area.center() - point(dim.width, dim.height) / 2., dim);
                        if let Some((x, y)) = focus {
                            let dim = size(dim.width * 4., dim.height * 4.);
                            let dx = |extent: Pixels, available: Pixels, at: f32| {
                                if extent <= available {
                                    (available - extent) / 2.
                                } else {
                                    (available / 2. - extent * at).clamp(available - extent, px(0.))
                                }
                            };
                            let origin = area.origin
                                + point(
                                    dx(dim.width, area.size.width, x),
                                    dx(dim.height, area.size.height, y),
                                );
                            b = Bounds::new(origin, dim);
                        }
                        if let Some(track) = track {
                            track.set(b)
                        }
                        if !tex.opaque {
                            crate::canvas::checker(window, area, b, None)
                        }
                        window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                            _ = window.paint_image(b, b, Corners::default(), tex.data, 0, false);
                        });
                    },
                )
                .size_full(),
            ),
        )
        .when_some(label, |d, name| {
            d.child(hint(format!("{name}  ·  {w} × {h} px")))
        })
}

impl Proof {
    pub(super) fn view(&self, n: usize, header: Div, cx: &mut Cx) -> Div {
        let i = self.row;
        let mode = self.mode;
        col()
            .size_full()
            .child(
                header
                    .gap(px(12.))
                    .child(button(A::Batch(B::Back), cx).child(tr!("返回列表")))
                    .child(separator())
                    .child(div().flex_1().min_w_0().truncate().child(self.name.clone()))
                    .when(self.original.is_some(), |d| {
                        d.child(
                            div().w(px(222.)).child(tabs(
                                [
                                    (tr!("原图"), View::Original),
                                    (tr!("并排"), View::Pair),
                                    (tr!("导出预览"), View::Output),
                                ]
                                .map(|(t, v)| (t, A::Batch(B::View(v)), v == mode)),
                                cx,
                            )),
                        )
                    })
                    .child(spacer())
                    .when(i > 0, |d| {
                        d.child(button(A::Batch(B::Proof(i - 1)), cx).child(tr!("上一张")))
                    })
                    .child(hint(format!("{} / {n}", i + 1)))
                    .when(i + 1 < n, |d| {
                        d.child(button(A::Batch(B::Proof(i + 1)), cx).child(tr!("下一张")))
                    }),
            )
            .child(
                row()
                    .size_full()
                    .min_h_0()
                    .flex_1()
                    .gap(px(24.))
                    .bg(rgb(theme::canvas()))
                    .p(px(24.))
                    .when(mode != View::Output, |d| {
                        d.when_some(self.original.as_ref(), |d, t| {
                            d.child(picture(t, Some(tr!("原图"))))
                        })
                    })
                    .when(mode != View::Original, |d| {
                        d.child(picture(
                            &self.thumb,
                            (mode == View::Pair).then_some(tr!("导出预览")),
                        ))
                    }),
            )
            .child(
                row()
                    .h(px(52.))
                    .px(px(20.))
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(trf!("输出  ·  {}", self.caption)),
                    )
                    .child(hint(if self.copied {
                        tr!("已复制 PNG")
                    } else {
                        tr!("未写入文件")
                    }))
                    .child(button(A::Copy, cx).child(tr!("复制结果")))
                    .child(border_button(A::Duplicate, tr!("编辑结果"), cx)),
            )
    }
}
