//! Encode off the UI thread, with at most one live export job per window.
//! A previous preview can stay on screen while editing. It must never be
//! returned by Save or Copy Data URL after any of the controls have changed.
use super::*;

fn encoded(
    cfg: Export,
    source: Source,
    revision: u64,
    cache: &mut files::TraceCache,
) -> Result<Preview> {
    let (bytes, image) = cfg.preview_cached(&source, cache)?;
    let texture = texture(&image.pixels);
    Ok(Preview {
        image,
        texture,
        exported: Some(Arc::new(bytes)),
        revision,
    })
}

impl Pico {
    pub(crate) fn edit_output(&mut self, cx: &mut Context<Self>) {
        if self.encoded_preview().is_none() || self.export.format == Format::Pdf {
            return;
        }
        let Some(preview) = &self.preview else { return };
        let Some(doc) = &self.doc else { return };
        let stem = Path::new(&doc.name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let ext = self.export.format.ext();
        let name = if self.icon_preview() {
            format!("{stem} · {}px.png", preview.image.pixels.width())
        } else {
            trf!("{stem} · 转换.{ext}")
        };
        self.open_copy(name, preview.image.clone(), cx)
    }
    pub(crate) fn live_format(&self) -> bool {
        matches!(
            self.export.format,
            Format::Png | Format::Jpeg | Format::WebP | Format::Svg | Format::Svgz
        )
    }
    pub(crate) fn live_export(&self) -> bool {
        self.tool == Tool::Export
            && self.live_format()
            && if self.export.format.is_svg() {
                self.settings.live_svg
            } else {
                self.settings.live_export
            }
    }
    pub(crate) fn encoded_preview(&self) -> Option<&Arc<files::Encoded>> {
        self.preview
            .as_ref()
            .filter(|v| v.revision == self.revision)?
            .exported
            .as_ref()
    }
    pub(super) fn install_export_preview(&mut self, p: Preview, cx: &mut Context<Self>) {
        let size = p.image.pixels.dimensions();
        if let Some(old) = self.preview.replace(p) {
            cx.drop_image(old.texture.data, None);
        }
        if !self.live_export() || size != self.size() {
            self.split = None;
            self.before = false;
        }
        if !self.live_export() && !self.proof_active() {
            let summary = self.encoded_preview().unwrap().summary();
            self.message(summary, false, cx);
        }
        cx.notify();
    }
    pub(crate) fn icon_preview(&self) -> bool {
        self.tool == Tool::Export
            && (self.export.format == Format::Icns
                || self.export.format == Format::Ico && self.export.icon_set)
            && self.encoded_preview().is_some()
    }
    pub(crate) fn preview_icon(&mut self, side: u32, cx: &mut Context<Self>) {
        if !self.icon_preview() {
            return;
        }
        let data = self.encoded_preview().unwrap().clone();
        let revision = self.revision;
        self.job(
            tr!("正在读取图标"),
            move || {
                let image = data.icon(side)?;
                let texture = texture(&image.pixels);
                Ok(Preview {
                    image,
                    texture,
                    revision,
                    exported: Some(data),
                })
            },
            |app, p, cx| {
                app.fit();
                app.install_export_preview(p, cx)
            },
            cx,
        );
    }
    pub(crate) fn preview_file(&mut self, cx: &mut Context<Self>) {
        let cfg = self.export;
        let src = self.doc.as_ref().unwrap().current.image.clone();
        let revision = self.revision;
        self.job(
            tr!("正在生成预览"),
            move || encoded(cfg, src, revision, &mut Default::default()),
            Self::install_export_preview,
            cx,
        )
    }
    pub(crate) fn queue_export(&mut self, cx: &mut Context<Self>) {
        if self.export_running || self.encoded_preview().is_some() {
            return;
        }
        self.export_running = true;
        let revision = self.revision;
        let delay = cx.background_executor().timer(Duration::from_millis(180));
        cx.spawn(async move |this, cx| {
            delay.await;
            let Ok(Some((cfg, source, mut cache))) = this.update(cx, |app, cx| {
                if !app.live_export() || app.revision != revision {
                    app.export_running = false;
                    if app.live_export() {
                        app.queue_export(cx)
                    }
                    return None;
                }
                Some((
                    app.export,
                    app.doc.as_ref()?.current.image.clone(),
                    std::mem::take(&mut app.settings.trace_cache),
                ))
            }) else {
                return;
            };
            let (result, cache) = cx
                .background_spawn(async move {
                    (
                        guarded(|| encoded(cfg, source, revision, &mut cache)),
                        cache,
                    )
                })
                .await;
            _ = this.update(cx, |app, cx| {
                app.export_running = false;
                if !app.live_export() {
                    return;
                }
                if app.export.format.is_svg() && cfg.format.is_svg() {
                    app.settings.trace_cache = cache
                }
                if app.revision != revision {
                    app.queue_export(cx);
                    return;
                }
                match result {
                    Ok(p) => app.install_export_preview(p, cx),
                    Err(err) => {
                        if let Some(old) = app.preview.take() {
                            cx.drop_image(old.texture.data, None);
                        }
                        app.before = false;
                        app.split = None;
                        app.message(err.to_string(), true, cx)
                    }
                }
            });
        })
        .detach();
    }
}
