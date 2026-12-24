use super::*;
pub(crate) mod browse;
mod draft;
pub(crate) use draft::Draft;
mod export_preview;
mod progress;
mod reduced;
pub(crate) mod sizes;
mod snapshot;
use anyhow::{Context as _, Result};
pub(crate) use progress::Progress;
use std::{path::Path, time::Duration};

pub(super) fn texture(src: &RgbaImage) -> Texture {
    // The GPU copy is independent of the full-resolution edit/export buffer.
    let (w, h) = src.dimensions();
    let long = w.max(h);
    let data = if long > 4096 {
        let edge = |x: u32| ((x * 4096 + long / 2) / long).max(1);
        pico::edit::resize(src, (edge(w), edge(h)), false).expect("validated image dimensions")
    } else {
        src.clone()
    };
    let histogram = Arc::new(pico::tone::Histogram::measure(src));
    let opaque = histogram.0.iter().sum::<u64>() == w as u64 * h as u64 * 255;
    Texture {
        mask_stats: None,
        data: upload(data),
        opaque,
        histogram,
        swatches: Default::default(),
    }
}

pub(super) fn upload(mut data: RgbaImage) -> Arc<RenderImage> {
    for p in data.as_chunks_mut::<4>().0 {
        p.swap(0, 2)
    }
    Arc::new(RenderImage::new([image::Frame::new(data)]))
}

pub(crate) fn guarded<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(anyhow::anyhow!(tr!("处理失败，请更换图片或参数"))))
}

fn processed(
    src: Source,
    op: Edit,
    mask: Option<MaskView>,
    selection: &mut pico::brush::SelectionCache,
) -> Result<(Source, Texture)> {
    let mut image = render_edit(src.clone(), op, mask.is_some(), selection)?;
    let stats = mask.map(|_| pico::trim::MaskStats::measure(&image.pixels));
    if let Some([r, g, b]) = mask.and_then(MaskView::tint) {
        pico::mask::tint(&src.pixels, Arc::make_mut(&mut image.pixels), [r, g, b])?;
    }
    let mut tex = texture(&image.pixels);
    tex.mask_stats = stats;
    Ok((image, tex))
}

fn render_edit(
    src: Source,
    op: Edit,
    mask: bool,
    selection: &mut pico::brush::SelectionCache,
) -> Result<Source> {
    selection.bind(&src.pixels);
    Ok(match (mask, op) {
        (true, Edit::Remap(p)) => Source {
            pixels: Arc::new(p.apply(&src.pixels, true)),
            svg: None,
        },
        (_, Edit::Outside(o)) => Source {
            pixels: Arc::new(o.preview(&src.pixels, mask, selection)?),
            svg: None,
        },
        (_, Edit::Brush(b)) => Source {
            pixels: Arc::new(b.preview(&src.pixels, mask, selection)?),
            svg: None,
        },
        (_, Edit::Key(key)) => Source {
            pixels: Arc::new(key.preview(&src.pixels, &Refinement::default(), mask, selection)?),
            svg: None,
        },
        (_, Edit::ReplaceBackground(key, refine, photo)) => {
            let front = key.preview(&src.pixels, &refine, mask, selection)?;
            let pixels = if mask {
                front
            } else {
                photo.behind(front, Some(selection))?
            };
            Source {
                pixels: Arc::new(pixels),
                svg: None,
            }
        }
        (_, Edit::Refine(key, refine)) => Source {
            pixels: Arc::new(key.preview(&src.pixels, &refine, mask, selection)?),
            svg: None,
        },
        (_, op) => src.edited(op)?,
    })
}

impl Pico {
    pub(crate) fn choose_folder(
        &mut self,
        prompt: &'static str,
        save: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        self.busy = Some(tr!("选择输出文件夹"));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(dir) = paths.into_iter().next() {
                            save(app, dir, cx)
                        }
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach()
    }
    pub(super) fn job<T: Send + 'static>(
        &mut self,
        label: &'static str,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.busy = Some(label);
        cx.notify();
        let task = cx.background_spawn(async move { guarded(work) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(value) => finish(this, value, cx),
                    Err(e) => this.message(format!("{e:#}"), true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn schedule(&mut self, cx: &mut Context<Self>) {
        if self.rendering || self.preview_op().is_none() {
            return;
        }
        self.rendering = true;
        let mut seen = self.revision;
        let delay = cx.background_executor().timer(Duration::from_millis(42));
        cx.spawn(async move |this, cx| {
            delay.await;
            // The small display-only render has its own worker. Coalesce full
            // rasters until the gesture settles or a commit needs a result.
            while let Ok(Some(revision)) = this.update(cx, |app, _| {
                (app.revision != seen
                    && app.draft.active()
                    && app.drag.is_some()
                    && app.apply_after_preview.is_none())
                .then_some(app.revision)
            }) {
                seen = revision;
                cx.background_executor()
                    .timer(Duration::from_millis(42))
                    .await;
            }
            let Ok(Some((source, op, mask, revision, cached, mut selection))) =
                this.update(cx, |app, _| {
                    let op = app.preview_op()?;
                    Some((
                        app.doc.as_ref()?.current.image.clone(),
                        op,
                        app.mask.then_some(app.settings.mask_view),
                        app.revision,
                        app.settings.layer.clone(),
                        std::mem::take(&mut app.settings.selection_cache),
                    ))
                })
            else {
                _ = this.update(cx, |app, cx| {
                    app.rendering = false;
                    if let Some(next) = app.apply_after_preview.take() {
                        app.busy = None;
                        app.apply(Some(next), cx);
                    }
                    cx.notify()
                });
                return;
            };
            let (result, selection) = cx
                .background_spawn(async move {
                    let result = guarded(|| {
                        if let Edit::Stamp(stamp) = op {
                            let dim = source.pixels.dimensions();
                            let layer = match cached {
                                Some(layer) if layer.matches(dim, &stamp) => layer,
                                _ => Arc::new(stamp.layer(dim)?),
                            };
                            let pixels = Arc::new(layer.composite(&source.pixels, &stamp));
                            let tex = texture(&pixels);
                            return Ok(((Source { pixels, svg: None }, tex), Some(layer)));
                        }
                        processed(source, op, mask, &mut selection).map(|pair| (pair, None))
                    });
                    (result, selection)
                })
                .await;
            _ = this.update(cx, |app, cx| {
                app.rendering = false;
                if (app.tool == Tool::Local && !app.settings.refine.strokes.is_empty())
                    || (app.tool == Tool::Key && (app.pending.is_some() || app.mask))
                {
                    app.settings.selection_cache = selection;
                }
                if revision != app.revision {
                    app.schedule(cx);
                } else {
                    app.draft.clear(cx);
                    let commit = app.apply_after_preview.take();
                    if commit.is_some() {
                        app.busy = None;
                    }
                    match result {
                        Ok(((image, texture), layer)) => {
                            app.settings.layer = layer;
                            let p = Preview {
                                image,
                                texture,
                                revision,
                                exported: None,
                            };
                            if let Some(old) = app.preview.replace(p) {
                                cx.drop_image(old.texture.data, None)
                            }
                            if let Some(next) = commit {
                                app.apply(Some(next), cx);
                            } else if app.split.is_some()
                                && app.display_size()
                                    != app.preview.as_ref().unwrap().image.pixels.dimensions()
                            {
                                app.split = None;
                            }
                        }
                        Err(err) => {
                            if let Some(old) = app.preview.take() {
                                cx.drop_image(old.texture.data, None);
                            }
                            app.before = false;
                            app.split = None;
                            app.message(err.to_string(), true, cx)
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply(&mut self, next: Option<Command>, cx: &mut Context<Self>) {
        let Some(op) = self.pending.clone() else {
            return;
        };
        let kind = op.clone();
        let finish = move |this: &mut Self, (image, tex), cx: &mut Context<Self>| {
            let label = kind.label();
            if matches!(&kind, Edit::Fit(_) | Edit::Sheet(_))
                && let Some(print) = this.settings.print
            {
                this.export.dpi = Some(print.dpi);
            }
            this.doc.as_mut().unwrap().apply_edit(image, &kind);
            let keep = this.size() == this.settings.sizing.size
                && !matches!(
                    kind,
                    Edit::Resize(..)
                        | Edit::Fit(_)
                        | Edit::Sheet(_)
                        | Edit::Crop(_)
                        | Edit::VectorCrop(_)
                        | Edit::CropTo { .. }
                );
            let view = (this.zoom, this.pan);
            let mark = matches!(
                kind,
                Edit::Marks(_) | Edit::VectorMarks(_) | Edit::ReviseMarks(_)
            )
            .then(|| this.settings.mark.clone());
            this.set_base(tex, cx);
            if let Some(mut mark) = mark {
                if mark.shape == Shape::Number && mark.ready() {
                    mark.number = (mark.number + 1).min(999)
                }
                mark.points.clear();
                mark.label.clear();
                this.settings.mark = mark;
                this.settings.vector_marks = this
                    .doc
                    .as_ref()
                    .unwrap()
                    .current
                    .annotations()
                    .is_some_and(|g| g.vector());
            }
            if keep {
                (this.zoom, this.pan) = view;
            }
            match next {
                Some(Command::Direct(request)) => this.direct_preview(request, cx),
                Some(Command::Tool(t)) => this.switch_tool(t, cx),
                Some(Command::Quick(tool, action)) => {
                    this.switch_tool(tool, cx);
                    this.quick_tool(tool, action, cx);
                }
                Some(Command::Transform(t)) => {
                    this.pending = Some(Edit::Transform(t));
                    this.apply(None, cx)
                }
                Some(Command::Save) => this.save(false, cx),
                Some(Command::QuickSave) => this.save(true, cx),
                _ => this.message(trf!("已应用{label}"), false, cx),
            }
        };
        if !self.mask
            && self
                .preview
                .as_ref()
                .is_some_and(|p| p.revision == self.revision && p.exported.is_none())
        {
            let p = self.preview.take().unwrap();
            finish(self, (p.image, p.texture), cx);
        } else if !self.mask && self.rendering && self.preview_op().is_some() {
            // Reuse the latest in-flight render, even if it is still waiting
            // for the slider debounce. Block edits until the commit finishes.
            self.drag = None;
            self.busy = Some(tr!("正在应用"));
            self.apply_after_preview = Some(next.unwrap_or(Command::Apply));
            cx.notify();
        } else {
            let src = self.doc.as_ref().unwrap().current.image.clone();
            let mut selection = std::mem::take(&mut self.settings.selection_cache);
            self.job(
                tr!("正在应用"),
                move || processed(src, op, None, &mut selection),
                finish,
                cx,
            );
        }
    }

    pub(super) fn jump(&mut self, i: usize, cx: &mut Context<Self>) {
        let old_size = self.size();
        let d = self.doc.as_ref().unwrap();
        if i == d.past.len() {
            return;
        }
        let Some(src) = d.steps().nth(i).map(|s| s.image.clone()) else {
            return;
        };
        self.job(
            tr!("正在恢复"),
            move || Ok(texture(&src.pixels)),
            move |app, tex, cx| {
                let view = (app.zoom, app.pan);
                let offset = app.inspector_scroll.offset();
                app.doc.as_mut().unwrap().jump(i);
                app.set_base(tex, cx);
                if app.tool == Tool::History {
                    app.inspector_scroll.set_offset(offset);
                }
                if app.size() == old_size {
                    (app.zoom, app.pan) = view;
                }
            },
            cx,
        );
    }

    pub(super) fn confirm(&mut self, action: Command, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = window.prompt(
            PromptLevel::Warning,
            tr!("放弃尚未导出的修改？"),
            Some(tr!("如需保留，请先取消并导出图片。")),
            &[
                PromptButton::Cancel(tr!("取消").into()),
                PromptButton::Other(tr!("放弃修改").into()),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(1) = prompt.await {
                _ = this.update_in(cx, |this, window, cx| this.run_file(action, window, cx));
            }
        })
        .detach();
    }

    pub(super) fn run_file(&mut self, a: Command, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            Command::Close => window.remove_window(),
            Command::Example => self.load(
                None,
                tr!("雪山 · 示例.svg").into(),
                || files::decode(EXAMPLE.to_vec(), true),
                cx,
            ),
            Command::Open | Command::OpenReduced | Command::OpenLongPng => {
                let reduced = a != Command::Open;
                let dialog = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: !reduced,
                    multiple: !reduced,
                    prompt: Some(
                        match a {
                            Command::OpenLongPng => tr!("PNG 长图分页"),
                            Command::OpenReduced => tr!("缩小打开副本"),
                            _ => tr!("打开图片"),
                        }
                        .into(),
                    ),
                });
                self.busy = Some(tr!("选择图片"));
                cx.spawn_in(window, async move |this, cx| {
                    let answer = dialog.await;
                    _ = this.update_in(cx, |app, window, cx| {
                        app.busy = None;
                        cx.notify();
                        match answer {
                            Ok(Ok(Some(paths))) if reduced => {
                                if let Some(path) = paths.into_iter().next() {
                                    if a == Command::OpenLongPng {
                                        app.open_long_png(path, cx);
                                    } else {
                                        app.reduced_prompt(path, None, window, cx);
                                    }
                                }
                            }
                            Ok(Ok(Some(paths))) => {
                                app.dropped(&ExternalPaths(paths.into()), window, cx)
                            }
                            Ok(Err(err)) => app.message(err.to_string(), true, cx),
                            _ => {}
                        }
                    });
                })
                .detach();
            }
            Command::Paste => {
                if let Some(item) = cx.read_from_clipboard() {
                    let mut markup = None;
                    for entry in item.entries {
                        match entry {
                            ClipboardEntry::Image(i) => {
                                self.load(
                                    None,
                                    tr!("剪贴板.png").into(),
                                    move || files::decode(i.bytes, i.format == ImageFormat::Svg),
                                    cx,
                                );
                                return;
                            }
                            ClipboardEntry::ExternalPaths(paths) => {
                                if paths.0.len() > 1 {
                                    self.add_batch(paths.0.to_vec(), cx);
                                    return;
                                }
                                if let Some(path) = paths.0.first() {
                                    self.open(path.clone(), cx);
                                    return;
                                }
                            }
                            ClipboardEntry::String(text) => markup = Some(text.into_text()),
                        }
                    }
                    if let Some(text) = markup {
                        self.load(
                            None,
                            tr!("剪贴板").into(),
                            move || pico::transfer::parse(&text),
                            cx,
                        );
                        return;
                    }
                }
                self.message(tr!("剪贴板里没有图片"), true, cx)
            }
            _ => {}
        }
    }

    pub(super) fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if path.is_dir() {
            self.add_batch(vec![path], cx);
            return;
        }
        #[cfg(target_os = "macos")]
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            self.open_pdf(path, cx);
            return;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        #[cfg(target_os = "macos")]
        if path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "png" | "gif" | "webp" | "apng"
            )
        }) {
            self.open_sequence(path, name, cx);
            return;
        }
        self.load(Some(path.clone()), name, move || files::open(&path), cx)
    }
    pub(super) fn dropped(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        if !self.commit_field(cx) {
            return;
        }
        self.popup = None;
        self.close_search(cx);
        self.close_qr();
        self.blank = None;
        #[cfg(target_os = "macos")]
        if self.pages.is_some() {
            self.close_pages(cx)
        }
        if paths.0.len() > 1 || self.batch.is_some() || paths.0.first().is_some_and(|p| p.is_dir())
        {
            self.add_batch(paths.0.to_vec(), cx);
            return;
        }
        let Some(path) = paths.0.first().cloned() else {
            return;
        };
        self.replace_or_open(path, None, window, cx)
    }
    fn replace_or_open(
        &mut self,
        path: PathBuf,
        folder: Option<browse::Folder>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.dirty() {
            self.open_at(path, folder, cx);
            return;
        }
        let prompt = window.prompt(
            PromptLevel::Warning,
            tr!("当前图片还有未导出的修改"),
            Some(tr!("在新窗口打开可以保留当前的编辑。")),
            &[tr!("取消"), tr!("在新窗口打开"), tr!("放弃修改并替换")],
            cx,
        );
        cx.spawn(async move |this, cx| match prompt.await {
            Ok(1) => cx.update(|cx| windows::new_window(vec![path], cx)),
            Ok(2) => {
                _ = this.update(cx, |app, cx| app.open_at(path, folder, cx));
            }
            _ => {}
        })
        .detach()
    }
    pub(super) fn set_base_and_original(&mut self, tex: Texture, cx: &mut Context<Self>) {
        self.sheet_layout = None;
        if let Some(old) = self.original.replace(tex.clone())
            && !self
                .base
                .as_ref()
                .is_some_and(|b| Arc::ptr_eq(&old.data, &b.data))
        {
            cx.drop_image(old.data, None)
        }
        self.set_base(tex, cx);
    }
    pub(super) fn install_file(
        &mut self,
        path: Option<PathBuf>,
        name: String,
        source: Source,
        tex: Texture,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = &path {
            menu::recent::remember(p, cx);
        }
        self.folder = self
            .browse_next
            .take()
            .filter(|f| path.as_ref() == Some(f.current()));
        self.doc = Some(Document::new(path, name, source));
        self.saved = None;
        self.tool = Tool::Browse;
        self.previous_tool = Tool::Browse;
        self.export = Export::default();
        self.set_base_and_original(tex, cx);
    }
    fn load(
        &mut self,
        path: Option<PathBuf>,
        name: String,
        read: impl FnOnce() -> Result<Source> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.open_job(
            path.clone(),
            move || {
                let source = read()?;
                let tex = texture(&source.pixels);
                Ok((source, tex))
            },
            move |app, (source, tex), cx| app.install_file(path, name, source, tex, cx),
            cx,
        )
    }
    fn install_photo(&mut self, pixels: Arc<RgbaImage>, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.settings.photo {
            p.pixels = pixels
        } else {
            self.settings.photo = Some(Photo::new(pixels))
        }
        self.mask = false;
        self.pick_target = false;
        self.changed(cx)
    }
    pub(super) fn paste_photo(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return self.message(tr!("请先复制一张背景图"), true, cx);
        };
        self.job(
            tr!("正在粘贴背景图"),
            move || crate::overlay::single_image(item),
            |app, src, cx| app.install_photo(src.pixels, cx),
            cx,
        );
    }
    pub(super) fn load_photo(&mut self, logo: bool, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if self.tool == Tool::Overlay && self.batch.is_none() {
                    tr!("添加贴图")
                } else if logo {
                    tr!("用作水印")
                } else {
                    tr!("选作背景")
                }
                .into(),
            ),
        });
        self.busy = Some(if logo {
            tr!("选择水印图片")
        } else {
            tr!("选择背景图")
        });
        self.pick_target = false;
        cx.spawn(async move |this, cx| {
            let response = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                cx.notify();
                match response {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            app.job(
                                tr!("正在读取图片"),
                                move || files::open(&path),
                                move |app, src, cx| {
                                    if let Some(b) = &mut app.batch
                                        && logo
                                    {
                                        let stamp = b.edit_stamp();
                                        stamp.logo = Some(src.pixels);
                                        stamp.svg = src.svg;
                                        b.enable_watermark();
                                        cx.notify();
                                        return;
                                    }
                                    let size = app.size();
                                    let s = &mut app.settings;
                                    if logo && app.tool == Tool::Overlay {
                                        s.stamp = pico::stamp::Stamp::from_source(size, src);
                                        s.overlay_input = None;
                                        s.overlay_history = Default::default();
                                        s.vector_marks = false;
                                    } else if logo {
                                        s.stamp.logo = Some(src.pixels);
                                        s.stamp.svg = src.svg;
                                    } else {
                                        return app.install_photo(src.pixels, cx);
                                    }
                                    app.changed(cx)
                                },
                                cx,
                            )
                        }
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }
    pub(super) fn copy_text(&mut self, as_url: bool, cx: &mut Context<Self>) {
        let cfg = self.export;
        let cache = self.encoded_preview().cloned();
        let src = self.doc.as_ref().unwrap().current.image.clone();
        self.job(
            tr!("正在编码"),
            move || {
                let bytes = match cache {
                    Some(v) => v,
                    None => Arc::new(cfg.encode_source(&src)?),
                };
                cfg.format.text(&bytes.data, as_url)
            },
            move |app, text, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                app.message(
                    if as_url {
                        tr!("已复制图片数据链接")
                    } else {
                        tr!("已复制 SVG 源码")
                    },
                    false,
                    cx,
                )
            },
            cx,
        )
    }
    fn comparison_result(&mut self, cx: &mut Context<Self>) -> Option<Source> {
        if let Some(p) = self
            .preview
            .as_ref()
            .filter(|p| p.revision == self.revision)
        {
            Some(p.image.clone())
        } else {
            self.message(tr!("请先选择参考图并等待对比完成"), false, cx);
            None
        }
    }
    pub(super) fn save(&mut self, quick: bool, cx: &mut Context<Self>) {
        let comparison = self.tool == Tool::Compare;
        let src = if comparison {
            let Some(p) = self.comparison_result(cx) else {
                return;
            };
            p
        } else {
            self.doc.as_ref().unwrap().current.image.clone()
        };
        let cfg = if comparison {
            Export::default()
        } else {
            self.export
        };
        let ext = cfg.format.ext();
        let suffix = if comparison { tr!("对比") } else { "Pico" };
        enum Destination {
            Chosen(PathBuf, bool),
            Beside(PathBuf),
        }
        let write = move |app: &mut Self, target: Destination, cx: &mut Context<Self>| {
            let cached = app.encoded_preview().cloned();
            app.job(
                tr!("正在导出"),
                move || {
                    let bytes = match cached {
                        Some(bytes) => bytes,
                        None => Arc::new(cfg.encode_source(&src)?),
                    };
                    let path = match target {
                        Destination::Chosen(path, overwrite) => {
                            files::save(&path, &bytes.data, overwrite)
                                .context(tr!("无法写入所选位置"))?;
                            path
                        }
                        Destination::Beside(input) => {
                            let naming = pico::batch::Naming {
                                pattern: trf!("{{原名}}-{suffix}"),
                                ..Default::default()
                            };
                            let name = naming
                                .stem(&input, 0)
                                .context(tr!("无法快速命名，请用「另存为」"))?;
                            let folder = input.parent().unwrap_or(Path::new("."));
                            files::save_numbered(folder, &name, cfg.format, &bytes.data)
                                .context(tr!("无法写入原目录，请用「另存为」选择其他位置"))?
                        }
                    };
                    Ok((path, bytes.summary()))
                },
                move |app, (path, info), cx| {
                    if !comparison {
                        app.doc.as_mut().unwrap().saved();
                    }
                    let label = if quick {
                        trf!(
                            "已导出 {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        )
                    } else {
                        tr!("已导出").into()
                    };
                    app.saved = Some(path);
                    app.message(format!("{label}  ·  {info}"), false, cx)
                },
                cx,
            );
        };
        if quick && let Some(path) = self.doc.as_ref().and_then(|doc| doc.path.clone()) {
            write(self, Destination::Beside(path), cx);
        } else {
            self.choose_output(
                suffix,
                ext,
                move |app, path, overwrite, cx| {
                    write(app, Destination::Chosen(path, overwrite), cx)
                },
                cx,
            );
        }
    }

    fn choose_output(
        &mut self,
        suffix: &str,
        ext: &'static str,
        save: impl FnOnce(&mut Self, PathBuf, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let doc = self.doc.as_ref().unwrap();
        let path = doc.path.as_deref().unwrap_or(Path::new(&doc.name));
        let path = path.to_owned();
        let original = doc.path.clone();
        self.prompt_output(&path, original, suffix, ext, save, cx);
    }
    pub(crate) fn prompt_output(
        &mut self,
        path: &Path,
        original: Option<PathBuf>,
        suffix: &str,
        ext: &'static str,
        save: impl FnOnce(&mut Self, PathBuf, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let default_dir = std::env::current_dir().unwrap_or_default();
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(&default_dir);
        let name = format!("{stem}-{suffix}.{ext}");
        let dialog = cx.prompt_for_new_path(dir, Some(&name));
        self.busy = Some(tr!("选择保存位置"));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = dialog.await;
            _ = this.update(cx, move |app, cx| {
                app.busy = None;
                cx.notify();
                let mut path = match answer {
                    Ok(Ok(Some(p))) => p,
                    Ok(Err(e)) => {
                        app.message(e.to_string(), true, cx);
                        return;
                    }
                    _ => return,
                };
                let mut overwrite = true;
                if path.extension().is_none() {
                    path.set_extension(ext);
                    overwrite = false;
                }
                if !path.extension().is_some_and(|x| {
                    x.eq_ignore_ascii_case(ext) || ext == "jpg" && x.eq_ignore_ascii_case("jpeg")
                }) {
                    app.message(trf!("请选择 .{ext} 后缀，或更改导出格式"), true, cx);
                    return;
                }
                if let Some(original) = &original
                    && path.exists()
                    && original.canonicalize().ok() == path.canonicalize().ok()
                {
                    app.message(tr!("请另存为新文件，以保留原图"), true, cx);
                    return;
                }
                save(app, path, overwrite, cx);
            });
        })
        .detach();
    }
}
