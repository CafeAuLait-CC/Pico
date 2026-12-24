//! Layout proof for the current set of slices. The preview crops the
//! existing texture. Export reads a single full-resolution section at a time.
use super::*;
use pico::pdf::{Book, Paper, Section};

pub(crate) struct DocumentPages {
    pub active: bool,
    pub(super) long: Option<Arc<files::LongPng>>,
    book: Book,
    page: usize,
    original: Option<Slices>,
    path: Option<PathBuf>,
}
impl Default for DocumentPages {
    fn default() -> Self {
        Self {
            active: false,
            long: None,
            book: Book {
                searchable: None,
                paper: Paper::Portrait,
                margin_mm: 10,
                quality: None,
            },
            page: 0,
            original: None,
            path: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PageAction {
    Show,
    Paginate,
    OpenPage,
    Restore,
    Configure(Book),
    Step(usize),
    Reveal,
}
fn action(a: PageAction) -> A {
    A::Slices(SliceCommand::Pages(a))
}

impl Pico {
    pub(crate) fn begin_pagination(&mut self, png: Arc<files::LongPng>, cx: &mut Cx) {
        self.enter_tool(Tool::Slices);
        self.settings.slices.method = Method::Height;
        self.settings.slices.length = self.size().1.div_ceil(4);
        self.settings.slice_pdf.long = Some(png);
        if self.size().1 > self.size().0 * 4 {
            self.read_at(canvas::ViewFit::Width);
        }
        self.section_action(PageAction::Paginate, cx)
    }
    fn print_sections(&self) -> anyhow::Result<pico::pdf::Sections> {
        let state = &self.settings.slice_pdf;
        let plan = &self.settings.slices;
        if let Some(source) = &state.long {
            anyhow::ensure!(
                self.doc
                    .as_ref()
                    .is_some_and(|d| Arc::ptr_eq(source.preview(), &d.current.image.pixels)),
                tr!("分页预览已修改，请重新打开原图")
            );
            state.book.png_sections(plan, source)
        } else {
            state.book.sections(plan, self.size())
        }
    }
    pub(super) fn section_action(&mut self, a: PageAction, cx: &mut Cx) {
        use PageAction as D;
        self.settings.strip.pause();
        self.settings.strip.active = false;
        let pages = &mut self.settings.slice_pdf;
        pages.active = true;
        match a {
            D::OpenPage => self.extract_section(cx),
            D::Show => pages.page = 0,
            D::Step(i) => {
                pages.page = i;
                if self.read_view.is_some()
                    && let Some(index) = self.highlighted_section()
                    && let Ok(tiles) = self.settings.slices.tiles(self.size())
                {
                    self.reveal_start(tiles[index]);
                }
            }
            D::Configure(book) => pages.book = book,
            D::Reveal => {
                if let Some(p) = &pages.path {
                    cx.reveal_path(p)
                }
            }
            D::Restore => {
                if let Some(old) = pages.original.take() {
                    let s = &mut self.settings.slices;
                    s.method = old.method;
                    s.length = old.length;
                    s.breaks = old.breaks;
                    s.skipped = old.skipped;
                    s.cols = old.cols;
                    s.rows = old.rows;
                    s.gap = old.gap;
                    s.margin = old.margin;
                    self.settings.cuts.sync(s, &mut self.settings.rect);
                    pages.page = 0;
                    self.note.clear();
                }
            }
            D::Paginate => {
                let mut book = pages.book;
                if book.paper != Paper::Landscape {
                    book.paper = Paper::Portrait;
                }
                let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
                self.job(
                    tr!("正在查找分页位置"),
                    move || book.paginate(&src),
                    move |app, plan, cx| {
                        let s = &mut app.settings;
                        let pages = &mut s.slice_pdf;
                        pages.original = (pages.long.is_none() || !s.slices.breaks.is_empty())
                            .then(|| s.slices.clone());
                        pages.page = 0;
                        pages.book = book;
                        let n = plan.breaks.len() + 1;
                        s.slices.method = Method::Height;
                        s.slices.breaks = plan.breaks;
                        s.slices.length = plan.length;
                        s.slices.skipped.clear();
                        app.message(trf!("已排成 {n} 页，可拖动分割线微调"), false, cx)
                    },
                    cx,
                );
            }
        }
    }

    fn extract_section(&mut self, cx: &mut Cx) {
        let plan = match self.print_sections() {
            Ok(p) => p,
            Err(e) => return self.message(e.to_string(), true, cx),
        };
        let item = plan.pages()[self.settings.slice_pdf.page.min(plan.pages().len() - 1)];
        let long = self.settings.slice_pdf.long.clone();
        let doc = self.doc.as_ref().unwrap();
        let source = doc.current.image.clone();
        let path = long
            .as_ref()
            .map_or_else(|| std::path::Path::new(&doc.name), |p| p.path());
        let name = format!(
            "{} · {:03}.png",
            path.file_stem().unwrap_or_default().to_string_lossy(),
            item.index + 1
        );
        self.job(
            tr!("正在读取原图区域"),
            move || {
                let pixels = if let Some(png) = long {
                    png.strip(item.rect.y, item.rect.h)?
                } else {
                    item.rect.crop(&source.pixels)?
                };
                let tex = tasks::texture(&pixels);
                Ok((
                    name,
                    Source {
                        pixels: Arc::new(pixels),
                        svg: None,
                    },
                    tex,
                ))
            },
            Self::show_copy,
            cx,
        );
    }

    pub(super) fn save_sections(&mut self, cx: &mut Cx) {
        let pages = match self.print_sections() {
            Ok(v) => v,
            Err(e) => {
                self.message(e.to_string(), true, cx);
                return;
            }
        };
        let n = pages.pages().len();
        let doc = self.doc.as_ref().unwrap();
        let png = self.settings.slice_pdf.long.clone();
        let input = png
            .as_ref()
            .map(|p| p.path().to_path_buf())
            .or_else(|| doc.path.clone());
        let name = input.clone().unwrap_or_else(|| PathBuf::from(&doc.name));
        let pixels = doc.current.image.pixels.clone();
        self.prompt_output(
            &name,
            input.clone(),
            tr!("分页"),
            "pdf",
            move |app, path, overwrite, cx| {
                app.run_export(
                    tr!("正在导出 PDF"),
                    n,
                    move |progress| {
                        let bytes = if let Some(png) = png {
                            pages.save_png(&png, &path, overwrite, progress)?
                        } else {
                            pages.save(&pixels, input.as_deref(), &path, overwrite, progress)?
                        };
                        Ok((path, bytes))
                    },
                    move |app, (path, bytes), cx| {
                        app.settings.slice_pdf.path = Some(path);
                        app.message(
                            trf!("已导出 {n} 页 PDF · {:.1} KB", bytes as f64 / 1024.),
                            false,
                            cx,
                        )
                    },
                    cx,
                )
            },
            cx,
        )
    }

    pub(crate) fn highlighted_section(&self) -> Option<usize> {
        let state = &self.settings.slice_pdf;
        if !state.active || self.tool != Tool::Slices {
            return None;
        }
        let pages = state
            .book
            .sections(&self.settings.slices, self.size())
            .ok()?;
        Some(pages.pages()[state.page.min(pages.pages().len() - 1)].index)
    }
    pub(super) fn section_panel(&self, cx: &mut Cx) -> Div {
        use PageAction as D;
        let state = &self.settings.slice_pdf;
        let book = state.book;
        let plan = &self.settings.slices;
        let mut d = col().gap(px(10.)).child(
            row()
                .gap(px(6.))
                .child(border_button(action(D::Paginate), tr!("长图自动分页 · A4"), cx).flex_1())
                .when(state.original.is_some(), |d| {
                    d.child(button(action(D::Restore), cx).child(tr!("恢复原分割")))
                }),
        );
        match self.print_sections() {
            Err(e) => d = d.child(hint(e.to_string())),
            Ok(pages) => {
                let n = pages.pages().len();
                let i = state.page.min(n - 1);
                let section = pages.pages()[i];
                d = d
                    .child(
                        row()
                            .justify_between()
                            .child(
                                button(action(D::Step(i.saturating_sub(1))), cx)
                                    .id("slice-pdf-prev")
                                    .child(icon("prev", 15.))
                                    .when(i == 0, |d| d.opacity(0.35)),
                            )
                            .child(label(trf!(
                                "{} / {n} 页  ·  {} × {} px",
                                i + 1,
                                section.rect.w,
                                section.rect.h
                            )))
                            .child(
                                button(action(D::Step((i + 1).min(n - 1))), cx)
                                    .id("slice-pdf-next")
                                    .child(icon("next", 15.))
                                    .when(i + 1 == n, |d| d.opacity(0.35)),
                            ),
                    )
                    .child(self.page_preview(section))
                    .child(border_button(
                        action(D::OpenPage),
                        tr!("在新窗口编辑本页"),
                        cx,
                    ));
                if matches!(book.paper, Paper::Portrait | Paper::Landscape)
                    && plan.method == Method::Height
                {
                    d = d.child(hint(tr!(
                        "各页等宽、顶部对齐。修改纸张或页边距后可重新自动分页。"
                    )))
                }
            }
        }
        d.child(ui::export::pdf_options(book, |b| action(D::Configure(b)), cx).gap(px(8.)))
            .when(state.path.is_some(), |d| {
                d.child(border_button(
                    action(D::Reveal),
                    tr!("显示上次导出的 PDF"),
                    cx,
                ))
            })
    }
    fn page_preview(&self, section: Section) -> Div {
        let img = self.base.as_ref().unwrap().data.clone();
        let (iw, ih) = self
            .settings
            .slice_pdf
            .long
            .as_ref()
            .map_or_else(|| self.size(), |p| p.original());
        div()
            .h(px(132.))
            .flex_none()
            .w_full()
            .bg(rgb(theme::canvas()))
            .p(px(6.))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, _| {
                        let page = section.layout;
                        let (w, h) = page.paper;
                        let scale = (f64::from(f32::from(area.size.width)) / w)
                            .min(f64::from(f32::from(area.size.height)) / h);
                        let unit = |value: f64| px((value * scale) as f32);
                        let origin = area.center() - point(unit(w), unit(h)) / 2.;
                        window.paint_quad(fill(
                            Bounds::new(origin, size(unit(w), unit(h))),
                            rgb(0xffffff),
                        ));
                        let p = origin
                            + point(unit(page.origin.0), unit(h - page.origin.1 - page.size.1));
                        let target = Bounds::new(p, size(unit(page.size.0), unit(page.size.1)));
                        let r = section.rect;
                        let z = page.size.0 / f64::from(r.w);
                        let from = p - point(unit(f64::from(r.x) * z), unit(f64::from(r.y) * z));
                        let full = Bounds::new(
                            from,
                            size(unit(f64::from(iw) * z), unit(f64::from(ih) * z)),
                        );
                        window.with_content_mask(Some(ContentMask { bounds: target }), |w| {
                            _ = w.paint_image(full, full, Corners::default(), img, 0, false);
                        })
                    },
                )
                .size_full(),
            )
    }
}
