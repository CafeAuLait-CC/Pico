use super::*;

impl Pico {
    pub(crate) fn open_job<T: Send + 'static>(
        &mut self,
        path: Option<PathBuf>,
        read: impl FnOnce() -> Result<T> + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.job(
            tr!("正在打开"),
            move || Ok(read()),
            move |app, result, cx| {
                match result {
                    Ok(value) => finish(app, value, cx),
                    Err(e) => {
                        let (Some(path), Some(&size)) =
                            (path, e.downcast_ref::<files::LargeImage>())
                        else {
                            app.message(format!("{e:#}"), true, cx);
                            return;
                        };
                        // A load may have come from Finder. Present the sheet only
                        // on the window that requested it, even after a focus switch.
                        let id = cx.entity_id();
                        cx.defer(move |cx| {
                            let Some(owner) = cx
                                .windows()
                                .into_iter()
                                .filter_map(|w| w.downcast::<Pico>())
                                .find(|w| w.entity(cx).is_ok_and(|e| e.entity_id() == id))
                            else {
                                return;
                            };
                            _ = owner.update(cx, |app, window, cx| {
                                app.reduced_prompt(path, Some(size), window, cx)
                            });
                        });
                    }
                }
            },
            cx,
        )
    }

    pub(super) fn reduced_prompt(
        &mut self,
        path: PathBuf,
        large: Option<files::LargeImage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = if let Some(files::LargeImage(w, h)) = large {
            trf!("{w} × {h} 超过编辑上限，缩小打开副本？")
        } else {
            tr!("选择副本的长边上限").to_owned()
        };
        let long = large.is_some_and(|files::LargeImage(w, h)| {
            h > w
                && path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        });
        let mut choices = vec![tr!("4096 像素"), tr!("2048 像素")];
        if long {
            choices.push(tr!("原图分页"));
        }
        choices.push(tr!("取消"));
        let prompt = window.prompt(
            PromptLevel::Info,
            &title,
            Some(if long {
                tr!("可以缩小后编辑，或用原分辨率分页导出 PDF。原文件保持不变。")
            } else {
                tr!("保持比例，不放大小图。SVG 将转为位图，动图只取静态画面。原文件保持不变。")
            }),
            &choices,
            cx,
        );
        cx.spawn(async move |this, cx| match prompt.await {
            Ok(i @ 0..=1) => {
                _ = this.update(cx, |app, cx| app.open_reduced(path, [4096, 2048][i], cx));
            }
            Ok(2) if long => {
                _ = this.update(cx, |app, cx| app.open_long_png(path, cx));
            }
            _ => {}
        })
        .detach();
    }

    pub(super) fn open_long_png(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.job(
            tr!("正在读取长图"),
            move || {
                let png = Arc::new(files::LongPng::open(&path)?);
                let src = Source {
                    pixels: png.preview().clone(),
                    svg: None,
                };
                let tex = texture(&src.pixels);
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                Ok((png, trf!("{stem} · 分页预览.png"), src, tex))
            },
            |app, (png, name, src, tex), cx| {
                if app.doc.is_none() {
                    app.install_file(None, name, src, tex, cx);
                    app.begin_pagination(png, cx);
                } else {
                    let task = open_editor(cx, vec![], Some((name, src, tex)));
                    cx.spawn(async move |this, cx| {
                        if let Err(e) = task
                            .await
                            .and_then(|w| w.update(cx, |app, _, cx| app.begin_pagination(png, cx)))
                        {
                            _ = this.update(cx, |app, cx| app.message(e.to_string(), true, cx));
                        }
                    })
                    .detach()
                }
            },
            cx,
        )
    }

    fn open_reduced(&mut self, path: PathBuf, edge: u32, cx: &mut Context<Self>) {
        self.job(
            tr!("正在缩小图片"),
            move || {
                let thumb = files::reduced(&path, edge)?;
                let (w, h) = thumb.pixels.dimensions();
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                let name = format!("{stem} · {w}×{h}.png");
                let src = Source {
                    pixels: Arc::new(thumb.pixels),
                    svg: None,
                };
                let tex = texture(&src.pixels);
                Ok((name, src, tex))
            },
            |app, (name, src, tex), cx| {
                if app.doc.is_some() {
                    app.show_copy((name, src, tex), cx);
                } else {
                    app.doc = Some(Document::generated(name, src));
                    app.set_base_and_original(tex, cx);
                    app.enter_tool(Tool::Browse);
                }
            },
            cx,
        );
    }
}
