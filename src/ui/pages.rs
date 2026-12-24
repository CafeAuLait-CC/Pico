//! Pick individual PDF pages or stills from animated images.
mod clip;
mod effects;
use effects::Change;
mod framing;
mod sheet;
pub(crate) use framing::CropCmd;
use pico::frames::Effect as FrameEffect;
mod playback;
mod source;
use self::Action as D;
use super::*;
use FieldName as N;
pub(crate) use clip::Setting;
use pico::pdf_input::{Options, Pdf};
use source::Book;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode {
    Stills,
    Motion,
    Sheet,
}
impl Mode {
    fn adjusted(self) -> bool {
        self != Self::Stills
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FieldName {
    Columns,
    Gap,
    Current,
    Dpi,
    First,
    Last,
    Stride,
    Edge,
    Limit,
    CropX,
    CropY,
    CropW,
    CropH,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    Step(i32),
    Mark(bool),
    Jump(usize),
    Dpi(u32),
    Transparent,
    Only(bool),
    As(Format),
    Mode(Mode),
    Cutout,
    ClearEffect,
    RemoveEffect(usize),
    Crop(CropCmd),
    Set(Setting),
    Export,
}
struct Page {
    gif: GifProof,
    texture: Texture,
    size: (u32, u32),
    still: Option<Arc<pico::frames::Still>>,
}
pub(crate) struct Pages {
    pub(super) scroll: ScrollHandle,
    file: Book,
    current: usize,
    first: usize,
    last: usize,
    stride: usize,
    format: Format,
    mode: Mode,
    sheet: pico::frames::Sheet,
    clip: pico::frames::Clip,
    limit_kib: Option<u32>,
    effect: Option<FrameEffect>,
    effects: effects::History,
    framing: framing::Framing,
    options: Options,
    page: Page,
    output: Option<PathBuf>,
    seeking: Option<Arc<AtomicBool>>,
    playback: Option<playback::Playback>,
    play_pos: Option<usize>,
}

impl Pages {
    fn new(file: Book, options: Options, page: Page) -> Self {
        Self {
            scroll: ScrollHandle::new(),
            current: 1,
            first: 1,
            last: file.count(),
            stride: 1,
            file,
            format: Format::Png,
            mode: Mode::Stills,
            sheet: Default::default(),
            effect: None,
            effects: Default::default(),
            framing: Default::default(),
            clip: Default::default(),
            limit_kib: None,
            options,
            page,
            output: None,
            seeking: None,
            playback: None,
            play_pos: None,
        }
    }
    pub(crate) fn range(&self, n: N) -> (i32, i32, i32) {
        let count = self.file.count() as i32;
        match n {
            N::CropX | N::CropY | N::CropW | N::CropH => self.crop_range(n),
            N::Current => (self.current as i32, 1, count),
            N::Dpi => (self.options.dpi as i32, 36, 600),
            N::First => (self.first as i32, 1, count),
            N::Last => (self.last as i32, 1, count),
            N::Columns => (self.sheet.columns as i32, 0, count),
            N::Gap => (self.sheet.gap as i32, 0, 2048),
            N::Limit => (self.limit_kib.unwrap_or(0) as i32, 0, 262144),
            N::Edge => (self.clip.edge.unwrap_or(0) as i32, 0, 32768),
            N::Stride => (self.stride as i32, 1, count),
        }
    }
    pub(crate) fn stop(&self) {
        if let Some(s) = &self.seeking {
            s.store(true, Ordering::Release)
        }
    }
    pub(crate) fn title(&self) -> String {
        self.file.title()
    }
}
impl Pico {
    pub(crate) fn open_sequence(&mut self, path: PathBuf, name: String, cx: &mut Cx) {
        use pico::frames::{self, Input};
        enum Opened {
            Picture(Source, Texture),
            Sequence(Book, Page),
        }
        let source = path.clone();
        self.open_job(
            Some(path.clone()),
            move || {
                Ok(match frames::open(&source)? {
                    Input::Still(src) => {
                        let tex = tasks::texture(&src.pixels);
                        Opened::Picture(src, tex)
                    }
                    Input::Frames(f) => {
                        let file = Book::Frames(frames::Navigator::new(f)?);
                        let page = file.preview(1, Options::default(), Default::default(), None)?;
                        Opened::Sequence(file, page)
                    }
                })
            },
            move |app, input, cx| match input {
                Opened::Picture(src, tex) => app.install_file(Some(path), name, src, tex, cx),
                Opened::Sequence(file, page) => {
                    crate::menu::recent::remember(&path, cx);
                    app.entry.blur();
                    app.drag = None;
                    app.close_pages(cx);
                    app.pages = Some(Pages::new(file, Options::default(), page));
                }
            },
            cx,
        );
    }
    pub(crate) fn open_pdf(&mut self, path: PathBuf, cx: &mut Cx) {
        self.entry.blur();
        self.drag = None;
        self.job(
            tr!("正在打开 PDF"),
            move || {
                let file = Book::Pdf(Pdf::open(&path)?);
                let options = Options::default();
                let page = file.preview(1, options, Default::default(), None)?;
                Ok((file, options, page, path))
            },
            |app, (file, opts, page, path), cx| {
                crate::menu::recent::remember(&path, cx);
                app.close_pages(cx);
                app.pages = Some(Pages::new(file, opts, page));
            },
            cx,
        );
    }
    pub(crate) fn close_pages(&mut self, cx: &mut Cx) {
        if let Some(mut p) = self.pages.take() {
            p.page.gif.release(cx);
            p.release_detail(cx);
            cx.drop_image(p.page.texture.data, None)
        }
        self.field = None;
        self.note.clear();
        self.error = false;
    }
    fn refresh_page(&mut self, i: usize, config: Options, cx: &mut Cx) {
        let Some(p) = &mut self.pages else { return };
        if p.options == config && p.current == i {
            return;
        }
        let file = p.file.clone();
        let effect = p.active_effect();
        let cancel = Arc::new(AtomicBool::new(false));
        p.seeking = file.frames().then(|| cancel.clone());
        self.job(
            if file.frames() {
                tr!("正在提取画面")
            } else {
                tr!("正在渲染页面")
            },
            move || file.preview(i, config, cancel, effect.as_ref()),
            move |app, page, cx| {
                if let Some(p) = &mut app.pages {
                    p.page.gif.release(cx);
                    cx.drop_image(p.page.texture.data.clone(), None);
                    p.seeking = None;
                    p.reproject_draft(page.size);
                    p.page = page;
                    p.current = i;
                    p.options = config;
                }
                app.note.clear();
                app.error = false;
            },
            cx,
        )
    }
    pub(crate) fn page_number(&mut self, n: N, value: u32, cx: &mut Cx) {
        let Some(p) = &mut self.pages else { return };
        let (current, mut opts) = (p.current, p.options);
        self.note.clear();
        self.error = false;
        match n {
            N::CropX | N::CropY | N::CropW | N::CropH => p.change_crop(n, value),
            N::Columns => p.sheet.columns = value,
            N::Gap => p.sheet.gap = value,
            N::Limit => p.limit_kib = (value > 0).then_some(value),
            N::Edge => p.clip.edge = (value > 0).then_some(value),
            N::Stride => p.stride = value as usize,
            N::First => {
                p.first = value as usize;
                p.last = p.last.max(p.first);
            }
            N::Last => {
                p.last = value as usize;
                p.first = p.first.min(p.last);
            }
            N::Current => self.refresh_page(value as usize, opts, cx),
            N::Dpi => {
                opts.dpi = value;
                self.refresh_page(current, opts, cx);
            }
        }
        cx.notify()
    }
    pub(crate) fn pages_action(&mut self, a: Command, window: &mut Window, cx: &mut Cx) {
        use Command::Pages as Cmd;
        let Some(p) = &mut self.pages else { return };
        let paused = p.playback.take().is_some();
        let mode = p.mode;
        if !matches!(a, A::Before | A::Reset) {
            p.play_pos = None
        }
        let (i, n, mut opt) = (p.current, p.file.count(), p.options);
        self.note.clear();
        self.error = false;
        match a {
            A::Before | A::Reset if paused => (),
            Cmd(D::Crop(cmd)) if p.mode.adjusted() || !p.file.frames() => p.crop_action(cmd),
            A::Apply if p.framing.draft.is_some() => p.crop_action(CropCmd::Done),
            A::Reset if p.framing.draft.is_some() => p.crop_action(CropCmd::Cancel),
            A::Nudge(dx, dy) if p.framing.draft.is_some() => {
                if let Some(r) = &mut p.framing.draft {
                    *r = r.moved(dx, dy, p.page.size)
                }
            }
            A::PasteAdjustment if p.framing.draft.is_some() => {
                self.message(tr!("请先完成裁剪"), false, cx)
            }
            A::Before if p.file.frames() => self.play_pages(cx),
            A::Focus(param @ P::Page(_)) => {
                self.field = Some(Field {
                    param,
                    text: self.value_text(param),
                    selected: true,
                })
            }
            Cmd(D::Mark(first)) => {
                self.page_number(if first { N::First } else { N::Last }, i as u32, cx)
            }
            Cmd(D::Jump(index)) => self.refresh_page(index.clamp(1, n), opt, cx),
            Cmd(D::Dpi(dpi)) => self.page_number(N::Dpi, dpi, cx),
            Cmd(D::Step(dx)) | A::Nudge(dx, 0) => {
                self.refresh_page(i.saturating_add_signed(dx as isize).clamp(1, n), opt, cx)
            }
            Cmd(D::Transparent) => {
                opt.transparent = !opt.transparent;
                self.refresh_page(i, opt, cx);
            }
            Cmd(D::Only(one)) => {
                (p.first, p.last) = if one { (i, i) } else { (1, n) };
            }
            Cmd(D::Mode(mode)) if p.file.frames() => {
                if p.mode.adjusted() != mode.adjusted() && p.effect.is_some() {
                    self.change_effect(mode, Change::View, cx)
                } else {
                    p.mode = mode
                }
            }
            A::Undo | A::Redo if p.mode.adjusted() && p.framing.draft.is_none() => self
                .change_effect(
                    mode,
                    if a == A::Undo {
                        Change::Undo
                    } else {
                        Change::Redo
                    },
                    cx,
                ),
            Cmd(D::Cutout) if p.mode.adjusted() => self.change_effect(mode, Change::Background, cx),
            Cmd(D::RemoveEffect(i)) if p.mode.adjusted() => {
                self.change_effect(mode, Change::Remove(i), cx)
            }
            Cmd(D::ClearEffect) if p.mode.adjusted() => self.change_effect(mode, Change::Clear, cx),
            A::PasteAdjustment if p.mode.adjusted() => self.paste_effect(cx),
            Cmd(D::Set(setting)) => p.set_clip(setting),
            Cmd(D::Export) | A::Save | A::Tool(Tool::Export) if p.mode == Mode::Motion => {
                self.choose_clip(cx)
            }
            Cmd(D::Export) | A::Save | A::Tool(Tool::Export) if p.mode == Mode::Sheet => {
                self.make_sheet(cx)
            }
            Cmd(D::As(f)) => p.format = f,
            Cmd(D::Export) | A::Save | A::Tool(Tool::Export) => self.choose_pages(cx),
            A::Apply | A::Duplicate | A::Copy => {
                enum Output {
                    Clipboard(Vec<u8>),
                    Image(Source, Texture),
                }
                let effect = p.active_effect();
                let file = p.output_book();
                let name = file.name(i);
                let clear_hidden = p.mode.adjusted();
                let crop = p.active_crop().filter(|_| file.frames());
                let still = p.page.still.clone();
                let dpi = (!file.frames()).then_some(opt.dpi as u16);
                self.job(
                    tr!("正在导入图片"),
                    move || {
                        let pixels = if let (Some(effect), Some(frame)) = (effect, still.as_ref()) {
                            effect.apply(&frame.image)?
                        } else {
                            file.pixels(i, opt, still)?
                        };
                        let pixels = Arc::new(if let Some(c) = crop {
                            c.crop(&pixels)?
                        } else {
                            pixels
                        });
                        if a == A::Copy {
                            return Ok(Output::Clipboard(
                                Export {
                                    clear_hidden,
                                    ..Default::default()
                                }
                                .encode(&pixels)?,
                            ));
                        }
                        let tex = tasks::texture(&pixels);
                        Ok(Output::Image(Source { pixels, svg: None }, tex))
                    },
                    move |app, result, cx| {
                        let (src, tex) = match result {
                            Output::Clipboard(bytes) => {
                                cx.write_to_clipboard(ClipboardItem::new_image(
                                    &Image::from_bytes(ImageFormat::Png, bytes),
                                ));
                                app.message(tr!("已复制 PNG 到剪贴板"), false, cx);
                                return;
                            }
                            Output::Image(src, tex) => (src, tex),
                        };
                        if a == A::Duplicate {
                            app.show_copy((name, src, tex), cx);
                            return;
                        }
                        app.close_pages(cx);
                        app.doc = Some(Document::generated(name, src));
                        app.saved = None;
                        app.tool = Tool::Browse;
                        app.export = Export {
                            dpi,
                            ..Default::default()
                        };
                        app.set_base_and_original(tex, cx);
                    },
                    cx,
                );
            }
            A::Open => self.run_file(A::Open, window, cx),
            A::Reveal => {
                if let Some(path) = &p.output {
                    if path.is_file() {
                        cx.reveal_path(path)
                    } else {
                        cx.open_with_system(path)
                    }
                }
            }
            A::Reset => self.close_pages(cx),
            A::Close => self.close_pages(cx),
            _ => {}
        }
        cx.notify()
    }
    fn choose_pages(&mut self, cx: &mut Cx) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr!("选择输出文件夹").into()),
        });
        self.busy = Some(tr!("正在选择位置"));
        cx.spawn(async move |this, cx| {
            let answer = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(dir) = paths.into_iter().next() {
                            app.export_pages(dir, cx)
                        }
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(crate) fn export_pages(&mut self, dir: PathBuf, cx: &mut Cx) {
        let Some(p) = &mut self.pages else { return };
        let options = p.options;
        let format = p.format;
        let file = p.output_book();
        let range = p.first..=p.last;
        let step = p.stride;
        let total = (p.last - p.first) / step + 1;
        let unit = if file.frames() {
            tr!("帧")
        } else {
            tr!("页")
        };
        self.page_export(
            total,
            unit,
            move |progress| file.export(&dir, range, step, options, format, progress),
            cx,
        )
    }

    fn page_export(
        &mut self,
        total: usize,
        unit: &'static str,
        export: impl FnOnce(&mut dyn FnMut(usize) -> bool) -> anyhow::Result<(PathBuf, usize)>
        + Send
        + 'static,
        cx: &mut Cx,
    ) {
        if let Some(p) = &mut self.pages {
            p.output = None
        }
        self.run_export(
            tr!("正在导出"),
            total,
            export,
            move |app, (path, n), cx| {
                if let Some(p) = &mut app.pages {
                    p.output = Some(path);
                }
                let result = if n < total {
                    tr!("已停止，导出")
                } else {
                    tr!("已导出")
                };
                app.message(format!("{result} {n} {unit}"), false, cx)
            },
            cx,
        )
    }
}

impl Pages {
    fn timeline(&self, cx: &mut Cx) -> Div {
        let n = self.file.count();
        let (first, last, current) = (self.first, self.last, self.current);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let copy = bounds.clone();
        row()
            .px(px(20.))
            .pt(px(8.))
            .gap(px(12.))
            .child(hint("1"))
            .child(
                div()
                    .flex_1()
                    .h(px(24.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, e: &MouseDownEvent, window, cx| {
                            let b = copy.get();
                            let t = (f32::from(e.position.x - b.origin.x - px(5.))
                                / (f32::from(b.size.width) - 10.).max(1.))
                            .clamp(0., 1.);
                            app.dispatch(
                                A::Pages(D::Jump(1 + (t * (n - 1) as f32).round() as usize)),
                                window,
                                cx,
                            );
                        }),
                    )
                    .child(
                        gpui::canvas(
                            move |b, _, _| bounds.set(b),
                            move |b, _, window, _| {
                                let x = |i: usize| {
                                    b.origin.x
                                        + px(5.)
                                        + (b.size.width - px(10.))
                                            * ((i - 1) as f32 / (n - 1) as f32)
                                };
                                let y = b.center().y;
                                for (from, to, color) in
                                    [(1, n, theme::line()), (first, last, theme::accent())]
                                {
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                point(x(from) - px(2.), y - px(1.5)),
                                                size(x(to) - x(from) + px(4.), px(3.)),
                                            ),
                                            rgb(color),
                                        )
                                        .corner_radii(px(2.)),
                                    );
                                }
                                if n < 60 {
                                    for i in 1..=n {
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                point(x(i) - px(0.5), y - px(4.)),
                                                size(px(1.), px(8.)),
                                            ),
                                            rgb(if i >= first && i <= last {
                                                theme::accent()
                                            } else {
                                                theme::muted()
                                            }),
                                        ));
                                    }
                                }
                                for (r, c) in [(6., theme::ink()), (3.5, theme::paper())] {
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                point(x(current) - px(r), y - px(r)),
                                                size(px(2. * r), px(2. * r)),
                                            ),
                                            rgb(c),
                                        )
                                        .corner_radii(px(r)),
                                    );
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(hint(n.to_string()))
    }
    pub fn render(&self, app: &Pico, header: Div, cx: &mut Cx) -> Div {
        use Command::Pages as Cmd;
        let n = self.file.count();
        let i = self.current;
        let fmt = self.format;
        let opts = self.options;
        let detail = self.framing.detail.is_some();
        let tex = self
            .framing
            .detail
            .as_ref()
            .unwrap_or(&self.page.texture)
            .clone();
        let display = self.page.gif.image(
            &tex,
            self.mode == Mode::Motion
                && self.clip.format == pico::animation::Format::TransparentGif,
        );
        let (w, h) = self.page.size;
        let valid = pico::edit::check_size(self.output_size()).is_ok();
        let frames = self.file.frames();
        let matte = (self.mode == Mode::Motion && self.clip.format == pico::animation::Format::Gif)
            .then_some(self.clip.matte);
        let unit = if frames { tr!("帧") } else { tr!("页") };
        let total = (self.last - self.first) / self.stride + 1;
        let total = if self.mode.adjusted() {
            self.clip.steps(total)
        } else {
            total
        };
        let panel = col()
            .flex_none()
            .p(px(20.))
            .gap(px(11.))
            .when_some(self.page.still.as_ref().map(|s| s.milliseconds), |d, ms| {
                d.child(
                    row()
                        .justify_between()
                        .child(hint(format!("{w} × {h} px")))
                        .child(hint(trf!("当前帧 {ms:.0} ms"))),
                )
                .child(tabs(
                    [
                        (
                            tr!("取帧"),
                            Cmd(D::Mode(Mode::Stills)),
                            self.mode == Mode::Stills,
                        ),
                        (
                            tr!("另存动图"),
                            Cmd(D::Mode(Mode::Motion)),
                            self.mode == Mode::Motion,
                        ),
                        (
                            tr!("拼帧图"),
                            Cmd(D::Mode(Mode::Sheet)),
                            self.mode == Mode::Sheet,
                        ),
                    ],
                    cx,
                ))
            })
            .when(!frames, |d| {
                d.child(label(tr!("页面分辨率")))
                    .child(tabs(
                        [("72", 72), ("96", 96), ("144", 144), ("300", 300)]
                            .map(|(label, dpi)| (label, Cmd(D::Dpi(dpi)), dpi == opts.dpi)),
                        cx,
                    ))
                    .child(
                        row()
                            .gap(px(12.))
                            .child(app.field("DPI", P::Page(N::Dpi), cx))
                            .child(hint(format!("{w} × {h} px"))),
                    )
                    .when(!valid, |d| {
                        d.child(
                            hint(tr!("页面过大，请裁剪或降低分辨率。"))
                                .text_color(rgb(theme::red())),
                        )
                    })
                    .child(check(
                        tr!("保留透明背景"),
                        Cmd(D::Transparent),
                        opts.transparent,
                        cx,
                    ))
                    .child(hint(tr!("透明背景只影响页面未绘制的区域。")))
                    .child(self.crop_summary(cx))
            })
            .when(!frames, |d| d.child(line()))
            .child(
                row()
                    .justify_between()
                    .child(label(if frames {
                        tr!("帧范围")
                    } else {
                        tr!("导出为图片")
                    }))
                    .child(button(Cmd(D::Only(true)), cx).child(if frames {
                        tr!("当前帧")
                    } else {
                        tr!("当前页")
                    }))
                    .child(text_button(Cmd(D::Only(false)), tr!("全部"), cx)),
            )
            .child(
                row()
                    .gap(px(12.))
                    .child(app.field(tr!("从"), P::Page(N::First), cx))
                    .child(app.field(tr!("至"), P::Page(N::Last), cx)),
            )
            .when(n > 1, |d| {
                d.child(
                    row()
                        .mt(px(-10.))
                        .gap(px(12.))
                        .child(
                            button(Cmd(D::Mark(true)), cx)
                                .flex_1()
                                .child(tr!("[  设为起点")),
                        )
                        .child(
                            button(Cmd(D::Mark(false)), cx)
                                .flex_1()
                                .child(tr!("设为终点  ]")),
                        ),
                )
            })
            .when(frames, |d| {
                d.child(
                    row()
                        .gap(px(10.))
                        .child(app.field(tr!("每"), P::Page(N::Stride), cx))
                        .child(hint(tr!("帧选取一张"))),
                )
            })
            .when(self.mode == Mode::Motion, |d| {
                d.child(self.clip_options(app, cx))
            })
            .when(self.mode == Mode::Sheet, |d| {
                d.child(self.sheet_options(app, total, cx))
            })
            .when(!self.mode.adjusted(), |d| {
                d.child(tabs(
                    [
                        ("PNG", Format::Png),
                        ("JPEG", Format::Jpeg),
                        ("WebP", Format::WebP),
                    ]
                    .map(|(t, f)| (t, Cmd(D::As(f)), fmt == f)),
                    cx,
                ))
                .when((frames || opts.transparent) && fmt == Format::Jpeg, |d| {
                    d.child(hint(tr!("JPEG 会将透明区域合成到白底。")))
                })
                .child(hint(if frames {
                    tr!("按原帧号保存到新的子文件夹。")
                } else {
                    tr!("按原页码保存到新的子文件夹。")
                }))
            })
            .when(self.output.is_some(), |d| {
                d.child(text_button(A::Reveal, tr!("打开输出文件夹"), cx))
            });
        let sidebar = col()
            .w(px(300.))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(app.scroll_panel("page-options", panel, cx))
            .child(line())
            .child(
                row()
                    .p(px(16.))
                    .gap(px(8.))
                    .child(
                        button(A::Apply, cx)
                            .child(if frames {
                                tr!("编辑当前帧")
                            } else {
                                tr!("编辑当前页")
                            })
                            .when(!valid, |d| d.opacity(0.4)),
                    )
                    .child(
                        if let Some(p) = &app.progress {
                            border_button(A::StopExport, p.button(), cx)
                        } else {
                            primary(
                                Cmd(D::Export),
                                if self.mode == Mode::Sheet {
                                    tr!("生成帧图")
                                } else if self.mode.adjusted() {
                                    tr!("导出动图")
                                } else {
                                    tr!("导出图片")
                                },
                                cx,
                            )
                            .child(format!("· {total} {unit}…"))
                        }
                        .flex_1(),
                    ),
            );
        let sidebar = if self.framing.draft.is_some() && app.progress.is_none() {
            self.crop_panel(app, cx)
        } else {
            sidebar
        };
        let status = if let Some(p) = &app.progress {
            p.status(app.busy.unwrap_or_default())
        } else if self.seeking.is_some() && app.busy == Some(tr!("正在提取画面")) {
            tr!("正在提取画面 · Esc 停止").to_string()
        } else if let Some(b) = app.busy {
            b.to_owned()
        } else if self.playback.is_some()
            && self.play_pos.is_none()
            && self.mode.adjusted()
            && self.clip.order != pico::frames::Order::Forward
        {
            tr!("正在准备画面 · Esc 停止").into()
        } else if self.framing.draft.is_some() && app.note.is_empty() {
            tr!("拖动框选 · 方向键微调 · 回车完成 · Esc 取消").into()
        } else if app.note.is_empty() {
            if frames {
                tr!("空格播放或暂停 · 左右键切换画面 · 回车打开")
            } else {
                tr!("左右方向键翻页 · 回车打开")
            }
            .into()
        } else {
            app.note.clone()
        };
        let draft = self.framing.draft;
        let crop = self
            .active_crop()
            .filter(|_| draft.is_none())
            .unwrap_or_else(|| Rect::full((w, h)));
        let layout = self.framing.layout.clone();
        let preview = col()
            .h_full()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .min_h_0()
                    .flex_1()
                    .bg(rgb(theme::canvas()))
                    .p(px(24.))
                    .when(draft.is_some(), |d| {
                        d.cursor(CursorStyle::Crosshair).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|app, event: &MouseDownEvent, _, cx| {
                                app.start_frame_crop(event, cx)
                            }),
                        )
                    })
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |area, _, window, _| {
                                let s = (f32::from(area.size.width) / crop.w as f32)
                                    .min(f32::from(area.size.height) / crop.h as f32);
                                let dim = size(px(s * crop.w as f32), px(s * crop.h as f32));
                                let b = Bounds::new(
                                    area.center() - point(dim.width, dim.height) / 2.,
                                    dim,
                                );
                                if let Some(matte) = matte {
                                    window.paint_quad(fill(
                                        b,
                                        rgb(u32::from_be_bytes([0, matte[0], matte[1], matte[2]])),
                                    ));
                                } else if !tex.opaque {
                                    crate::canvas::checker(window, area, b, None);
                                }
                                let src = Bounds::new(
                                    b.origin - point(px(s * crop.x as f32), px(s * crop.y as f32)),
                                    size(px(s * w as f32), px(s * h as f32)),
                                );
                                _ = window.paint_image(
                                    b,
                                    if detail { b } else { src },
                                    Corners::default(),
                                    display,
                                    0,
                                    false,
                                );
                                if let Some(rect) = draft {
                                    layout.set(crate::canvas::Layout {
                                        image: b,
                                        viewport: area,
                                        scale: s,
                                        device_scale: window.scale_factor(),
                                    });
                                    crate::canvas::selection(window, b, rect, s, true);
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
            .when(n > 1, |d| d.child(self.timeline(cx)))
            .child(
                row()
                    .h(px(38.))
                    .px(px(20.))
                    .child(hint(status).truncate().text_color(rgb(if app.error {
                        theme::red()
                    } else {
                        theme::muted()
                    }))),
            );
        col()
            .size_full()
            .child(
                header
                    .gap(px(10.))
                    .child(button(A::Reset, cx).child(if draft.is_some() {
                        tr!("取消裁剪")
                    } else {
                        tr!("返回")
                    }))
                    .child(separator())
                    .child(div().flex_1().min_w_0().truncate().child(self.title()))
                    .when(frames, |d| {
                        d.child(button(A::Before, cx).child(if self.playback.is_some() {
                            tr!("暂停")
                        } else {
                            tr!("播放选段")
                        }))
                    })
                    .child(
                        button(Cmd(D::Step(-1)), cx)
                            .child(trf!("上一{unit}"))
                            .when(i == 1, |d| d.opacity(0.35)),
                    )
                    .child(
                        row()
                            .w(px(70.))
                            .child(app.field("", P::Page(N::Current), cx).h(px(30.))),
                    )
                    .child(hint(format!("/ {n}")))
                    .child(
                        button(Cmd(D::Step(1)), cx)
                            .child(trf!("下一{unit}"))
                            .when(i == n, |d| d.opacity(0.35)),
                    ),
            )
            .child(row().flex_1().min_h_0().child(preview).child(sidebar))
    }
}
