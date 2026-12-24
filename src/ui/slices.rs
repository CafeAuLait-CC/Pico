use super::*;
mod free;
mod pages;
pub(crate) use pages::{DocumentPages, PageAction};
mod motion;
pub(crate) use free::{Cuts, Gesture};
pub(crate) use motion::{Motion, State};
use pico::slices::{Method, Slices};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SliceCommand {
    Method(Method),
    Grid(u32, u32),
    Format(Format),
    Output(bool),
    Pages(PageAction),
    Motion(Motion),
    Gaps,
    Solid(bool),
    Detect,
    Next(bool),
    Remove,
    Clone,
    Merge,
    SelectAll,
    Snap,
    Restore,
    Reveal,
    Save,
}

impl Pico {
    pub(crate) fn slices_action(&mut self, cmd: SliceCommand, cx: &mut Cx) {
        if self.tool != Tool::Slices {
            return;
        }
        use SliceCommand as S;
        let (w, h) = self.size();
        let plan = &mut self.settings.slices;
        match cmd {
            S::Motion(a) => self.strip_action(a, cx),
            S::Save if self.settings.slice_pdf.active => self.save_sections(cx),
            S::Pages(action) => self.section_action(action, cx),
            S::Output(motion) => {
                self.settings.slice_pdf.active = false;
                self.settings.strip.pause();
                self.settings.strip.active = motion;
            }
            S::Save if self.settings.strip.active => self.save_strip(cx),
            S::Gaps => self.settings.cuts.detecting = !self.settings.cuts.detecting,
            S::Solid(solid) => self.settings.cuts.gaps.solid = solid,
            S::Detect => {
                if plan.method == Method::Free {
                    self.detect_cuts(cx)
                }
            }
            S::Next(back) => self.select_cut(back),
            S::Remove => self.remove_cut(),
            S::Clone => self.clone_cut(cx),
            S::Merge => self.merge_cuts(),
            S::Method(mode) => {
                plan.method = mode;
                if mode == Method::Free {
                    self.settings.cuts.sync(plan, &mut self.settings.rect);
                }
                plan.length = if mode == Method::Width { w } else { h }
                    .div_ceil(3)
                    .clamp(1, 1080);
                plan.breaks.clear();
                plan.skipped.clear();
            }
            S::Grid(cols, rows) => {
                plan.cols = cols;
                plan.rows = rows;
                plan.breaks.clear();
                plan.skipped.clear();
            }
            S::Format(format) => plan.format = format,
            S::SelectAll => plan.skipped.clear(),
            S::Reveal => {
                if let Some(dir) = &self.settings.slice_folder {
                    cx.reveal_path(dir)
                }
            }
            S::Restore => plan.breaks.clear(),
            S::Snap => {
                let original = plan.clone();
                let pixels = self.doc.as_ref().unwrap().current.image.pixels.clone();
                self.job(
                    tr!("正在查找留白"),
                    move || original.snap(&pixels),
                    |app, cuts, cx| {
                        let dim = app.size();
                        let plan = &mut app.settings.slices;
                        let moved = plan
                            .borders(dim)
                            .unwrap_or_default()
                            .iter()
                            .zip(&cuts)
                            .filter(|(a, b)| a != b)
                            .count();
                        if moved > 0 {
                            plan.breaks = cuts;
                            app.message(trf!("已调整 {moved} 条分割线"), false, cx)
                        } else {
                            app.message(tr!("分割线已在留白处，或附近没有留白"), false, cx)
                        }
                    },
                    cx,
                );
            }
            S::Save => {
                let tiles = match plan.tiles((w, h)) {
                    Ok(t) => t,
                    Err(e) => {
                        self.message(e.to_string(), true, cx);
                        return;
                    }
                };
                if tiles.is_empty() && plan.method == Method::Free {
                    self.message(tr!("请先在画布上拖动框选"), false, cx);
                    return;
                }
                if tiles.len() <= plan.skipped.len() {
                    self.message(tr!("请选择要导出的区域"), true, cx);
                    return;
                }
                let total = tiles.len() - plan.skipped.len();
                let png = self.settings.slice_pdf.long.clone();
                if let Some(source) = &png
                    && (plan.method != Method::Height
                        || !self.doc.as_ref().is_some_and(|d| {
                            Arc::ptr_eq(source.preview(), &d.current.image.pixels)
                        }))
                {
                    self.message(
                        tr!("原图分页需要按高度分割，请检查图片和分割方式"),
                        true,
                        cx,
                    );
                    return;
                }
                self.choose_folder(
                    tr!("选择切片存放位置"),
                    move |app, folder, cx| {
                        let plan = app.settings.slices.clone();
                        let doc = app.doc.as_ref().unwrap();
                        let name = doc.name.clone();
                        let pixels = doc.current.image.pixels.clone();
                        app.export_series(
                            total,
                            move |progress| {
                                if let Some(png) = png {
                                    plan.save_png_strips(&png, &folder, progress)
                                } else {
                                    plan.save_with_progress(&pixels, &folder, &name, progress)
                                }
                            },
                            |app, folder| app.settings.slice_folder = Some(folder),
                            cx,
                        )
                    },
                    cx,
                );
            }
        }
        cx.notify()
    }
    pub(super) fn slices_panel(&self, cx: &mut Cx) -> Div {
        use SliceCommand as S;
        let plan = &self.settings.slices;
        let tiles = plan.tiles(self.size());
        col()
            .gap(px(14.))
            .when_some(self.settings.slice_pdf.long.as_ref(), |d, src| {
                let (w, h) = src.original();
                d.child(label(trf!("原图 {w} × {h}")))
                    .child(hint(tr!("按预览图高度分割，导出图片或 PDF 使用原始像素。")))
            })
            .when(self.settings.slice_pdf.long.is_none(), |d| {
                d.child(label(tr!("分割方式"))).child(tabs(
                    [
                        (tr!("宫格"), Method::Grid),
                        (tr!("按高度"), Method::Height),
                        (tr!("按宽度"), Method::Width),
                        (tr!("自由"), Method::Free),
                    ]
                    .map(|(label, m)| (label, A::Slices(S::Method(m)), plan.method == m)),
                    cx,
                ))
            })
            .when(plan.method == Method::Grid, |d| {
                d.child(
                    row()
                        .gap(px(8.))
                        .child(self.field(tr!("列"), P::Cols, cx))
                        .child(self.field(tr!("行"), P::Rows, cx)),
                )
                .child(tabs(
                    [
                        ("2 × 2", 2, 2),
                        ("3 × 3", 3, 3),
                        (tr!("横三格"), 3, 1),
                        (tr!("竖三格"), 1, 3),
                    ]
                    .map(|(t, x, y)| {
                        (
                            t,
                            A::Slices(S::Grid(x, y)),
                            (plan.cols, plan.rows) == (x, y),
                        )
                    }),
                    cx,
                ))
            })
            .when(plan.method == Method::Grid, |d| {
                d.child(
                    row()
                        .gap(px(8.))
                        .child(self.field(tr!("间距"), P::SliceGap, cx))
                        .child(self.field(tr!("外边距"), P::SliceMargin, cx)),
                )
            })
            .when(matches!(plan.method, Method::Height | Method::Width), |d| {
                d.child(row().child(self.field(
                    match (plan.method, plan.breaks.is_empty()) {
                        (Method::Height, true) => tr!("每张高度"),
                        (Method::Height, false) => tr!("等距基准高度"),
                        (_, true) => tr!("每张宽度"),
                        (_, false) => tr!("等距基准宽度"),
                    },
                    P::Length,
                    cx,
                )))
                .when(tiles.as_ref().is_ok_and(|t| t.len() > 1), |d| {
                    d.child(
                        row()
                            .gap(px(8.))
                            .child(border_button(A::Slices(S::Snap), tr!("对齐留白"), cx).flex_1())
                            .when(!plan.breaks.is_empty(), |d| {
                                d.child(button(A::Slices(S::Restore), cx).child(tr!("恢复等距")))
                            }),
                    )
                })
                .child(hint(if plan.breaks.is_empty() {
                    tr!("拖动分割线，或自动对齐留白。")
                } else {
                    tr!("拖动微调，修改基准值会重新等距切分。")
                }))
            })
            .child(line())
            .when(plan.method == Method::Free, |d| {
                d.child(self.free_panel(cx))
            })
            .when(plan.method != Method::Free, |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(label(tr!("选中区域")))
                        .when(!plan.skipped.is_empty(), |d| {
                            d.child(button(A::Slices(S::SelectAll), cx).child(tr!("全选")))
                        }),
                )
                .child(hint(match tiles {
                    Ok(t) => trf!(
                        "已选 {} / {} 张，点击画面中的格子切换。",
                        t.len().saturating_sub(plan.skipped.len()),
                        t.len()
                    ),
                    Err(err) => err.to_string(),
                }))
            })
            .child(line())
            .child(tabs(
                [
                    (
                        tr!("多张图片"),
                        A::Slices(S::Output(false)),
                        !self.settings.strip.active && !self.settings.slice_pdf.active,
                    ),
                    (
                        tr!("多页 PDF"),
                        A::Slices(S::Pages(PageAction::Show)),
                        self.settings.slice_pdf.active,
                    ),
                    (
                        tr!("制作动图"),
                        A::Slices(S::Output(true)),
                        self.settings.strip.active,
                    ),
                ]
                .into_iter()
                .take(if self.settings.slice_pdf.long.is_some() {
                    2
                } else {
                    3
                }),
                cx,
            ))
            .when(self.settings.strip.active, |d| {
                d.child(self.strip_panel(cx))
            })
            .when(self.settings.slice_pdf.active, |d| {
                d.child(self.section_panel(cx))
            })
            .when(
                !self.settings.strip.active && !self.settings.slice_pdf.active,
                |d| {
                    d.child(tabs(
                        [
                            ("PNG", Format::Png),
                            ("JPEG", Format::Jpeg),
                            ("WebP", Format::WebP),
                        ]
                        .map(|(t, f)| (t, A::Slices(S::Format(f)), plan.format == f)),
                        cx,
                    ))
                    .when(plan.format == Format::Jpeg, |d| {
                        d.child(self.slider(tr!("图像质量"), P::SliceQuality, cx))
                            .child(hint(tr!("透明区域使用白色底色。")))
                    })
                    .child(hint(if plan.method == Method::Free {
                        tr!("新建文件夹，按框选顺序编号，保留原始像素尺寸。")
                    } else {
                        tr!("在所选位置新建文件夹，按从左到右、从上到下的顺序编号。")
                    }))
                    .when(self.settings.slice_folder.is_some(), |d| {
                        d.child(border_button(
                            A::Slices(S::Reveal),
                            tr!("显示切片文件夹"),
                            cx,
                        ))
                    })
                },
            )
    }
}

pub(crate) fn overlay(
    state: (&Slices, usize, Option<usize>),
    viewport: Bounds<Pixels>,
    dim: (u32, u32),
    image: Bounds<Pixels>,
    s: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let (plan, active, section) = state;
    let Ok(tiles) = plan.tiles(dim) else { return };
    for (i, r) in tiles.iter().enumerate() {
        let p = image.origin + point(px(r.x as f32 * s), px(r.y as f32 * s));
        let size_px = size(px(r.w as f32 * s), px(r.h as f32 * s));
        let cell = Bounds::new(p, size_px);
        let skip = plan.skipped.contains(&i);
        if skip {
            window.paint_quad(fill(cell, rgba(0x12121899)))
        }
        window.paint_quad(outline(cell, rgba(0xffffffdf), BorderStyle::Solid));
        window.paint_quad(outline(
            Bounds::new(p + point(px(1.), px(1.)), size_px),
            rgba(0x1a1a1b90),
            BorderStyle::Solid,
        ));
        let selected = plan.method == Method::Free && active == i;
        if selected {
            free::handles(window, cell);
        }
        if i > 0 && matches!(plan.method, Method::Height | Method::Width) {
            let center = if plan.method == Method::Height {
                point(cell.center().x, p.y)
            } else {
                point(p.x, cell.center().y)
            };
            let dim = if plan.method == Method::Height {
                size(px(22.), px(6.))
            } else {
                size(px(6.), px(22.))
            };
            let bounds = Bounds::new(center - point(dim.width, dim.height) / 2., dim);
            window.paint_quad(fill(bounds, rgb(theme::ink())).corner_radii(px(2.)));
            window.paint_quad(
                outline(bounds, rgb(theme::paper()), BorderStyle::Solid).corner_radii(px(2.)),
            );
        }
        if size_px.width < px(45.) || size_px.height < px(36.) {
            continue;
        }
        let origin = match plan.method {
            Method::Height if p.x - viewport.origin.x >= px(40.) => p + point(px(-37.), px(7.)),
            Method::Width if p.y - viewport.origin.y >= px(30.) => p + point(px(7.), px(-26.)),
            _ => p + point(px(7.), px(7.)),
        };
        let label = if skip {
            "–".to_owned()
        } else {
            format!("{:02}", i + 1)
        };
        let run = TextRun {
            len: label.len(),
            font: window.text_style().font(),
            color: rgb(theme::paper()).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(label.into(), px(11.), &[run], None);
        window.paint_quad(
            fill(
                Bounds::new(origin, size(px(29.), px(19.))),
                if selected || section == Some(i) {
                    rgb(theme::accent())
                } else {
                    rgb(theme::ink())
                },
            )
            .corner_radii(px(3.)),
        );
        _ = line.paint(
            origin + point((px(29.) - line.width) / 2., px(0.)),
            px(19.),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}
