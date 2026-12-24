//! Copy or duplicate the intended edit, keeping its controls and undo branch
//! intact. Masks and before/after overlays are inspection aids, not output.
use super::*;

enum Snapshot {
    Ready(Source),
    Edit(Source, Box<Edit>),
    Piece(Arc<pico::alpha::Pieces>, usize),
}
impl Snapshot {
    fn render(self) -> Result<Source> {
        match self {
            Self::Ready(src) => Ok(src),
            Self::Edit(src, op) => src.edited(*op),
            Self::Piece(parts, i) => parts.extract(i),
        }
    }
}
impl Pico {
    pub(crate) fn copy_selection(&self) -> bool {
        self.tool == Tool::Crop && self.pending.is_some()
            || self.selected_cut().is_some()
            || self.settings.pieces.is_some()
    }
    fn snapshot(&mut self, cx: &mut Context<Self>) -> Option<Snapshot> {
        if let Some(sheet) = &self.settings.pieces {
            let (items, i) = sheet.selected();
            return Some(Snapshot::Piece(items, i));
        }
        if self.icon_preview() && !self.before {
            return Some(Snapshot::Ready(self.preview.as_ref()?.image.clone()));
        }
        let source = self.doc.as_ref()?.current.image.clone();
        if let Some(r) = self.selected_cut() {
            return Some(Snapshot::Edit(source, Box::new(Edit::Crop(r))));
        }
        if self.tool == Tool::Compare {
            return self.comparison_result(cx).map(Snapshot::Ready);
        }
        if (self.pending.is_some() || self.tool == Tool::Variants && !self.before)
            && !self.mask
            && let Some(preview) = self
                .preview
                .as_ref()
                .filter(|p| p.revision == self.revision && p.exported.is_none())
        {
            return Some(Snapshot::Ready(preview.image.clone()));
        }
        Some(match self.pending.clone() {
            Some(edit) => Snapshot::Edit(source, Box::new(edit)),
            None => Snapshot::Ready(source),
        })
    }
    pub(crate) fn scan_pieces(&mut self, cx: &mut Context<Self>) {
        if self.settings.pieces.is_some()
            || self.tool != Tool::Alpha
            || self.settings.alpha.output != pico::alpha::Output::Image
        {
            return;
        }
        let Some(source) = self.snapshot(cx) else {
            return;
        };
        self.job(
            tr!("正在分离图形"),
            move || pico::alpha::Pieces::scan(source.render()?.pixels),
            |app, items, cx| {
                let count = items.bounds().len();
                app.before = false;
                app.split = None;
                app.inspect = false;
                app.pick_target = false;
                app.settings.pieces = Some(ui::pieces::Sheet::new(items));
                app.inspector_scroll.set_offset(Point::default());
                app.message(trf!("已分离 {count} 个图形"), false, cx)
            },
            cx,
        );
    }
    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot(cx) else {
            return;
        };
        let selection = self.copy_selection();
        let output = Export {
            clear_hidden: self.tool == Tool::Export
                && self.export.clear_hidden
                && self.export.supports_cleanup(),
            ..Default::default()
        };
        self.job(
            tr!("正在复制"),
            move || output.encode(&snapshot.render()?.pixels),
            move |app, bytes, cx| {
                cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                    ImageFormat::Png,
                    bytes,
                )));
                app.message(
                    if selection {
                        tr!("已复制选区，可移动选框继续复制")
                    } else {
                        tr!("已复制 PNG 到剪贴板")
                    },
                    false,
                    cx,
                )
            },
            cx,
        )
    }

    pub(crate) fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot(cx) else {
            return;
        };
        let name = &self.doc.as_ref().unwrap().name;
        let stem = Path::new(name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let suffix = if self.copy_selection() {
            tr!("选区")
        } else {
            tr!("副本")
        };
        self.job(
            tr!("正在制作副本"),
            move || {
                let src = snapshot.render()?;
                let ext = if src.svg.is_some() { "svg" } else { "png" };
                let tex = texture(&src.pixels);
                Ok((format!("{stem} {suffix}.{ext}"), src, tex))
            },
            Self::show_copy,
            cx,
        )
    }
    pub(crate) fn open_copy(&mut self, name: String, source: Source, cx: &mut Context<Self>) {
        self.job(
            tr!("正在制作副本"),
            move || {
                let tex = texture(&source.pixels);
                Ok((name, source, tex))
            },
            Self::show_copy,
            cx,
        )
    }
    pub(crate) fn show_copy(&mut self, page: (String, Source, Texture), cx: &mut Context<Self>) {
        let task = open_editor(cx, vec![], Some(page));
        cx.spawn(async move |app, cx| {
            if let Err(e) = task.await {
                _ = app.update(cx, |app, cx| app.message(e.to_string(), true, cx));
            }
        })
        .detach()
    }
}

impl Pico {
    /// Capture the current controls even if the debounce timer hasn't fired.
    /// Saving a selection never commits an edit or changes the saved revision.
    pub(crate) fn output_mask(&mut self, action: Command, cx: &mut Context<Self>) {
        let Some(op) = self.preview_op() else { return };
        let Some(doc) = self.doc.as_ref() else { return };
        let source = doc.current.image.clone();
        // A tinted on-canvas preview cannot be reused as the grayscale mask.
        let preview = self
            .preview
            .as_ref()
            .filter(|p| p.revision == self.revision && self.settings.mask_view == MaskView::Gray)
            .map(|p| p.image.clone());
        let input = source.clone();
        let mask = move || match preview {
            Some(p) => Ok(p),
            None => render_edit(input, op, true, &mut Default::default()),
        };
        if action == Command::TransferMask(Tool::Overlay) && self.mask_origin.is_none() {
            self.job(
                tr!("正在提取贴图"),
                move || {
                    let (rect, pixels) =
                        pico::trim::extract(&source.pixels, &mask()?.pixels, false)?;
                    pico::stamp::Stamp::from_selection(source.pixels.dimensions(), rect, pixels)
                },
                Self::use_overlay,
                cx,
            );
            return;
        }
        if let Command::TransferMask(tool @ (Tool::Local | Tool::Key)) = action {
            if self.mask_origin.is_none() && tool != self.tool {
                self.job(
                    tr!("正在提取选区"),
                    move || Stroke::from_mask(&mask()?.pixels),
                    move |app, stroke, cx| app.use_mask(tool, stroke, cx),
                    cx,
                );
            }
            return;
        }
        let render = move || -> Result<Vec<u8>> {
            let image = mask()?;
            if let Command::CopyCutout(outside) = action {
                let part = pico::trim::cutout(&source.pixels, &image.pixels, outside)?;
                return Export::default().encode(&part);
            }
            let (w, h) = image.pixels.dimensions();
            let gray: Vec<u8> = image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0])
                .collect();
            let mut bytes = Vec::new();
            let mut png = png::Encoder::new(&mut bytes, w, h);
            png.set_color(png::ColorType::Grayscale);
            let mut writer = png.write_header()?;
            writer.write_image_data(&gray)?;
            writer.finish()?;
            Ok(bytes)
        };
        if action == Command::SaveMask {
            self.choose_output(
                tr!("蒙版"),
                "png",
                move |app, path, overwrite, cx| {
                    app.job(
                        tr!("正在保存蒙版"),
                        move || {
                            files::save(&path, &render()?, overwrite)
                                .context(tr!("无法写入蒙版"))?;
                            Ok(path)
                        },
                        |app, path, cx| {
                            app.saved = Some(path);
                            app.message(tr!("已保存蒙版 PNG"), false, cx)
                        },
                        cx,
                    )
                },
                cx,
            )
        } else {
            let label = match action {
                Command::CopyCutout(false) => tr!("已复制选中图像，自动裁去透明边缘"),
                Command::CopyCutout(true) => tr!("已复制选区外图像，自动裁去透明边缘"),
                _ => tr!("已复制蒙版"),
            };
            self.job(
                tr!("正在复制"),
                render,
                move |app, bytes, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                        ImageFormat::Png,
                        bytes,
                    )));
                    app.message(label, false, cx);
                },
                cx,
            )
        }
    }
}

impl Settings {
    fn swap_slices(&mut self, old: &mut Settings) {
        std::mem::swap(&mut self.cuts, &mut old.cuts);
        std::mem::swap(&mut self.slices, &mut old.slices);
        std::mem::swap(&mut self.slice_folder, &mut old.slice_folder);
    }
}
impl Pico {
    pub(crate) fn lift_crop(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let src = doc.current.image.pixels.clone();
        let rect = self.settings.rect;
        self.job(
            tr!("正在提取贴图"),
            move || pico::stamp::Stamp::from_selection(src.dimensions(), rect, rect.crop(&src)?),
            Self::use_overlay,
            cx,
        )
    }
    fn use_overlay(&mut self, stamp: pico::stamp::Stamp, cx: &mut Context<Self>) {
        self.park_selection(Tool::Overlay);
        self.settings.stamp = stamp;
        self.changed(cx);
        self.message(tr!("拖动调整贴图，Esc 返回原选区"), false, cx);
    }
    fn park_selection(&mut self, tool: Tool) {
        let next = Settings::new(self.size());
        let mut old = std::mem::replace(&mut self.settings, next);
        self.settings.swap_slices(&mut old);
        old.selection_cache = Default::default();
        self.settings.mask_view = old.mask_view;
        self.mask_origin = Some(Box::new((self.tool, old)));
        self.mask = false;
        self.inspect = false;
        self.pick_target = false;
        self.drag = None;
        self.enter_tool(tool);
    }
    fn use_mask(&mut self, tool: Tool, stroke: Stroke, cx: &mut Context<Self>) {
        self.park_selection(tool);
        self.settings.brush = 1;
        self.settings.refine.seed = Seed::Blank;
        self.settings.refine.strokes.push(Arc::new(stroke));
        self.changed(cx);
        self.message(tr!("沿用选区，Esc 返回原设置"), false, cx);
    }
    pub(crate) fn return_mask(&mut self, cx: &mut Context<Self>) {
        let Some(origin) = self.mask_origin.take() else {
            return;
        };
        let (tool, mut old) = *origin;
        self.settings.swap_slices(&mut old);
        self.settings = old;
        self.tool = tool;
        self.mask = tool != Tool::Crop;
        self.drag = None;
        self.inspector_scroll.set_offset(Point::default());
        self.changed(cx);
    }
}
