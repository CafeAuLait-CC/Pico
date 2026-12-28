use super::*;
use BatchCommand as B;
use pico::collage::scaled;

pub(super) struct Thumb {
    pub(super) gif: GifProof,
    pub(super) size: (u32, u32),
    pub(super) tex: Texture,
}
impl Thumb {
    pub(super) fn release(mut self, cx: &mut Cx) {
        self.gif.release(cx);
        cx.drop_image(self.tex.data, None)
    }
    fn load(path: PathBuf, maximum: u32, correction: Correction) -> anyhow::Result<Self> {
        if correction == Correction::default() {
            let thumb = files::thumbnail(&path, maximum)?;
            return Ok(Self {
                gif: Default::default(),
                size: thumb.original,
                tex: tasks::texture(&thumb.pixels),
            });
        }
        let src = correction.apply(files::open(&path)?)?;
        Self::from_source(&src, maximum)
    }
    pub(super) fn from_source(src: &Source, maximum: u32) -> anyhow::Result<Self> {
        let (w, h) = src.pixels.dimensions();
        let edge = w.max(h).min(maximum);
        let preview = pico::edit::resize(
            &src.pixels,
            (scaled(w, edge, w.max(h)), scaled(h, edge, w.max(h))),
            false,
        )?;
        Ok(Self {
            gif: Default::default(),
            size: (w, h),
            tex: tasks::texture(&preview),
        })
    }
}
impl Row {
    pub(super) fn release(mut self, cx: &mut Cx) {
        self.release_thumb(cx)
    }
    pub(super) fn release_thumb(&mut self, cx: &mut Cx) {
        if let Some(Ok(t)) = self.thumb.take() {
            t.release(cx)
        }
    }
}
impl Pico {
    pub(crate) fn start_thumbnails(&mut self, cx: &mut Cx) {
        if self.thumbs_loading {
            return;
        }
        self.thumbs_loading = true;
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some((path, page, correction))) = this.update(cx, |app, _| {
                    let next = app.batch.as_ref().and_then(|s| {
                        let pair = s.review.as_ref().and_then(|r| r.pair()).or_else(|| {
                            s.magnified().then_some([s.scroll.seam, s.scroll.seam + 1])
                        });
                        if let Some(pair) = pair {
                            for (slot, cached) in
                                [&s.book_page, &s.scroll.other].into_iter().enumerate()
                            {
                                let r = &s.rows[pair[slot]];
                                if (slot == 0 && s.cached_correction != Correction::default())
                                    || cached.as_ref().is_none_or(|(p, _)| p != &r.input)
                                {
                                    return Some((
                                        r.input.clone(),
                                        Some(slot),
                                        Correction::default(),
                                    ));
                                }
                            }
                        }
                        // Share a single detailed preview between the three
                        // collection modes. During playback use only the queue.
                        if s.rows.len() <= 128
                            && let Some(r) = s.rows.get(s.page)
                        {
                            let correction = match s.mode {
                                Mode::Book => Some(s.correction),
                                Mode::Motion
                                    if s.motion.paused()
                                        && s.rows.len() >= 2
                                        && r.thumb.as_ref().is_some_and(
                                            |t| matches!(t,Ok(t) if t.size.0.max(t.size.1)>256),
                                        ) =>
                                {
                                    Some(Correction::default())
                                }
                                _ => None,
                            };
                            if let Some(c) = correction
                                && (s.cached_correction != c
                                    || s.book_page.as_ref().is_none_or(|(p, _)| p != &r.input))
                            {
                                return Some((r.input.clone(), Some(0), c));
                            }
                        }
                        let limit = if s.mode != Mode::Convert { 128 } else { 32 };
                        s.rows
                            .iter()
                            .take(limit)
                            .find(|r| r.thumb.is_none())
                            .map(|r| (r.input.clone(), None, Correction::default()))
                    });
                    if next.is_none() {
                        app.thumbs_loading = false
                    }
                    next
                }) else {
                    break;
                };
                let input = path.clone();
                let result = cx
                    .background_spawn(async move {
                        match std::panic::catch_unwind(|| {
                            Thumb::load(input, if page.is_some() { 1600 } else { 256 }, correction)
                        }) {
                            Ok(Ok(t)) => Ok(t),
                            Ok(Err(e)) => Err(format!("{e:#}")),
                            Err(_) => Err(tr!("无法生成缩略图").into()),
                        }
                    })
                    .await;
                if this
                    .update(cx, |app, cx| {
                        if let Some(s) = &mut app.batch
                            && let Some(row) = s.rows.iter_mut().find(|r| r.input == path)
                        {
                            if let Some(slot) = page {
                                let dest = if slot == 0 {
                                    s.cached_correction = correction;
                                    &mut s.book_page
                                } else {
                                    &mut s.scroll.other
                                };
                                if let Some((_, Ok(old))) = dest.replace((path, result)) {
                                    old.release(cx);
                                }
                            } else {
                                row.thumb = Some(result);
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn run_join(&mut self, cx: &mut Cx) {
        let Some(s) = &mut self.batch else { return };
        let sheet = match s.sheet() {
            Ok(v) => v,
            Err(err) => {
                s.message = err;
                return;
            }
        };
        let inputs: Vec<_> = s.rows.iter().map(|r| r.input.clone()).collect();
        s.running = true;
        s.stop = false;
        s.cancel = Arc::new(AtomicBool::new(false));
        s.current = 0;
        s.message.clear();
        let cancel = s.cancel.clone();
        let (tx, rx) = async_channel::unbounded();
        let job = cx.background_spawn(async move {
            std::panic::catch_unwind(|| -> anyhow::Result<_> {
                let source = sheet.render(&inputs, |i| {
                    let _ = tx.try_send(i + 1);
                    !cancel.load(Ordering::Relaxed)
                })?;
                let texture = tasks::texture(&source.pixels);
                Ok((source, texture))
            })
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr!("拼图生成失败"))))
        });
        cx.spawn(async move |this, cx| {
            while let Ok(index) = rx.recv().await {
                _ = this.update(cx, |app, cx| {
                    if let Some(s) = &mut app.batch {
                        s.current = index;
                        cx.notify()
                    }
                });
            }
            let result = job.await;
            let Ok(Some(window)) = this.update(cx, |app, cx| {
                let s = app.batch.as_mut()?;
                cx.notify();
                if s.stop {
                    s.running = false;
                    s.message = tr!("已停止拼接").into();
                    return None;
                }
                match result {
                    Ok((src, tex)) => Some(open_editor(
                        cx,
                        vec![],
                        Some((tr!("拼图.png").into(), src, tex)),
                    )),
                    Err(err) => {
                        s.running = false;
                        s.message = format!("{err:#}");
                        None
                    }
                }
            }) else {
                return;
            };
            let result = window.await;
            _ = this.update(cx, |app, cx| {
                if let Some(s) = &mut app.batch {
                    s.running = false;
                    s.message = match result {
                        Ok(_) => tr!("已在新窗口打开拼图").into(),
                        Err(e) => e.to_string(),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
impl BatchView {
    pub(super) fn set_layout(&mut self, layout: Layout) {
        if (self.design.layout == Layout::Justified) != (layout == Layout::Justified) {
            std::mem::swap(&mut self.design.edge, &mut self.other_width);
        }
        self.design.layout = layout;
    }
    pub(crate) fn sheet(&self) -> Result<Sheet, String> {
        if self.rows.is_empty() {
            return Err(tr!("拖入图片，按列表顺序拼接").into());
        }
        if self.rows.len() > 128 {
            return Err(tr!("一次最多拼接 128 张图片").into());
        }
        let mut sizes = Vec::with_capacity(self.rows.len());
        for (i, r) in self.rows.iter().enumerate() {
            match &r.thumb {
                Some(Ok(t)) => sizes.push(t.size),
                Some(Err(e)) => return Err(trf!("第 {} 张图片无法打开\n{e}", i + 1)),
                None => return Err(trf!("读取图片  {} / {}", sizes.len(), self.rows.len())),
            }
        }
        if self.scroll.enabled {
            self.scroll.spec.arrange(self.design, &sizes)
        } else {
            self.design.arrange(&sizes).map(|mut sheet| {
                self.frame_tiles(&mut sheet);
                sheet
            })
        }
        .map_err(|e| format!("{e:#}"))
    }
    pub(super) fn mode_tabs(&self, cx: &mut Cx) -> Div {
        tabs(
            [
                (
                    tr!("批量转换"),
                    A::Batch(B::Mode(Mode::Convert)),
                    self.mode == Mode::Convert,
                ),
                (
                    tr!("拼接图片"),
                    A::Batch(B::Mode(Mode::Join)),
                    self.mode == Mode::Join,
                ),
                (
                    tr!("合成 PDF"),
                    A::Batch(B::Mode(Mode::Book)),
                    self.mode == Mode::Book,
                ),
                (
                    tr!("制作动图"),
                    A::Batch(B::Mode(Mode::Motion)),
                    self.mode == Mode::Motion,
                ),
            ],
            cx,
        )
        .w(px(338.))
    }

    fn join_preview(&self, cx: &mut Cx) -> Div {
        let pane = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_center()
            .items_center()
            .p(px(20.))
            .gap(px(14.))
            .bg(rgb(theme::canvas()));
        let sheet = match self.sheet() {
            Ok(s) => s,
            Err(e) => return pane.child(hint(e)),
        };
        let pane = self.frame_events(pane, cx);
        let framing = self.adjust_grid().then(|| self.framing.canvas.clone());
        let pane = pane.when(
            framing.is_some() && sheet.tiles.iter().any(|t| t.crop.is_some()),
            |p| p.cursor(self.frame_cursor()),
        );
        let (w, h) = sheet.size;
        let across = self.scroll.spec.horizontal;
        let focus = self
            .magnified()
            .then(|| sheet.tiles[self.scroll.seam + 1].dest);
        let textures: Vec<_> = self
            .rows
            .iter()
            .filter_map(|r| {
                if focus.is_some() {
                    let first = if self.cached_correction == Correction::default() {
                        self.book_page.as_ref()
                    } else {
                        None
                    };
                    for (path, t) in [first, self.scroll.other.as_ref()].into_iter().flatten() {
                        if path == &r.input
                            && let Ok(t) = t
                        {
                            return Some(t.tex.data.clone());
                        }
                    }
                }
                r.thumb.as_ref()?.as_ref().ok().map(|t| t.tex.data.clone())
            })
            .collect();
        let captions: Vec<_> = sheet
            .tiles
            .iter()
            .zip(&self.rows)
            .enumerate()
            .filter_map(|(i, (tile, row))| {
                let strip = tile.strip?;
                Some((strip, strip.text(&row.input, i, self.rows.len())))
            })
            .collect();
        pane.child(
            gpui::canvas(
                |_, _, _| {},
                move |area, _, window, cx| {
                    let sx = f32::from(area.size.width) / w as f32;
                    let sy = f32::from(area.size.height) / h as f32;
                    let scale = match focus {
                        None => sx.min(sy),
                        Some(_) if across => sy,
                        _ => sx,
                    };
                    let size_px = |w: u32, h: u32| size(px(w as f32 * scale), px(h as f32 * scale));
                    let full = size_px(w, h);
                    let origin = area.center()
                        - match focus {
                            None => point(full.width / 2., full.height / 2.),
                            Some(r) if across => point(px(r.x as f32 * scale), full.height / 2.),
                            Some(r) => point(full.width / 2., px(r.y as f32 * scale)),
                        };
                    if let Some(layout) = framing {
                        layout.set((scale > 0.).then_some((origin, scale)));
                    }
                    if scale <= 0. {
                        return;
                    }
                    // Round shared boundaries once in device pixels. Fractional
                    // content masks can show hairlines between adjacent tiles.
                    let density = window.scale_factor();
                    let snap = |a: Pixels| px((f32::from(a) * density).round() / density);
                    let position = |x: u32, y: u32| {
                        point(
                            snap(origin.x + px(x as f32 * scale)),
                            snap(origin.y + px(y as f32 * scale)),
                        )
                    };
                    let frame =
                        |x, y, w, h| Bounds::from_corners(position(x, y), position(x + w, y + h));
                    window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                        let canvas = frame(0, 0, w, h);
                        if let Some(c) = sheet.background {
                            window.paint_quad(fill(canvas, rgb(number(c))));
                        } else {
                            crate::canvas::checker(window, area, canvas, None);
                        }
                        for (strip, label) in captions {
                            let Rect { x, y, w, h } = strip.area;
                            let bounds = frame(x, y, w, h);
                            if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                                continue;
                            }
                            let em = px(strip.em as f32 * scale);
                            if em < px(1.) {
                                continue;
                            }
                            let run = TextRun {
                                len: label.len(),
                                font: window.text_style().font(),
                                color: rgb(number(strip.color)).into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            };
                            let shape = |em| {
                                window.text_system().shape_line(
                                    label.clone().into(),
                                    em,
                                    std::slice::from_ref(&run),
                                    None,
                                )
                            };
                            let mut line = shape(em);
                            let limit = bounds.size.width - em;
                            if line.width > limit {
                                line = shape(em * (limit / line.width));
                            }
                            let at = bounds.origin
                                + point((bounds.size.width - line.width) / 2., px(0.));
                            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                                _ = line.paint(
                                    at,
                                    bounds.size.height,
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        }
                        for (tile, tex) in sheet.tiles.into_iter().zip(textures) {
                            let Rect { x, y, w, h } = tile.dest;
                            let bounds = frame(x, y, w, h);
                            if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                                continue;
                            }
                            if !area.intersects(&bounds) {
                                continue;
                            }
                            let image = if let Some(crop) = tile.crop {
                                let f = f32::from(bounds.size.width) / crop.w as f32;
                                let fy = f32::from(bounds.size.height) / crop.h as f32;
                                Bounds::new(
                                    bounds.origin
                                        - point(px(crop.x as f32 * f), px(crop.y as f32 * fy)),
                                    size(px(tile.input.0 as f32 * f), px(tile.input.1 as f32 * fy)),
                                )
                            } else {
                                bounds
                            };
                            window.with_content_mask(Some(ContentMask { bounds }), |w| {
                                let r =
                                    px(Sheet::radius(sheet.rounding, tile.dest.w, tile.dest.h)
                                        * scale)
                                    .min(bounds.size.width.min(bounds.size.height) / 2.);
                                _ = w.paint_image(bounds, image, Corners::all(r), tex, 0, false);
                            });
                        }
                    });
                    if focus.is_some() && across {
                        for y in [area.top() - px(14.), area.bottom() + px(2.)] {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(area.center().x - px(1.), y),
                                    size(px(2.), px(12.)),
                                ),
                                rgb(theme::accent()),
                            ));
                        }
                    } else if focus.is_some() {
                        for x in [area.left() - px(14.), area.right() + px(2.)] {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(x, area.center().y - px(1.)),
                                    size(px(12.), px(2.)),
                                ),
                                rgb(theme::accent()),
                            ));
                        }
                    }
                },
            )
            .flex_1()
            .w_full(),
        )
        .child(hint(format!("{w} × {h} px")))
    }

    pub(crate) fn canvas_color(&self) -> Color {
        self.design.background.unwrap_or([255; 3])
    }
    fn join_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        use Layout::*;
        let s = self.design;
        let t = |name: &'static str, cmd, on| (name, A::Batch(cmd), on);
        use Number as N;
        let flowing = s.layout == Justified;
        let grid = s.layout == Grid || flowing;
        let shots = self.scroll.enabled;
        col()
            .flex_none()
            .p(px(18.))
            .gap(px(10.))
            .child(label(tr!("排列方式")))
            .child(tabs(
                [
                    t(
                        tr!("竖向"),
                        B::Stitch(false),
                        !shots && s.layout == Vertical,
                    ),
                    t(
                        tr!("横向"),
                        B::Layout(Horizontal),
                        !shots && s.layout == Horizontal,
                    ),
                    t(
                        tr!("网格"),
                        B::Layout(if flowing { Justified } else { Grid }),
                        grid,
                    ),
                    t(tr!("长截图"), B::Stitch(true), shots),
                ],
                cx,
            ))
            .when(shots, |d| d.child(self.stitch_options(editor, cx)))
            .when(grid, |d| {
                d.child(tabs(
                    [
                        t(tr!("等宽方格"), B::Layout(Grid), !flowing),
                        t(tr!("等高分行"), B::Layout(Justified), flowing),
                    ],
                    cx,
                ))
                .child(editor.batch_number(
                    if flowing {
                        tr!("每行约几张")
                    } else {
                        tr!("每行图片数")
                    },
                    N::Columns,
                    cx,
                ))
                .child(tabs(
                    [("2", 2), ("3", 3), ("4", 4), ("5", 5), ("6", 6)]
                        .map(|(name, n)| t(name, B::Columns(n), s.columns == n)),
                    cx,
                ))
                .when(!flowing, |d| {
                    d.child(tabs(
                        [(tr!("完整显示"), false), (tr!("铺满方格"), true)]
                            .map(|(name, fill)| t(name, B::Fill(fill), s.fill == fill)),
                        cx,
                    ))
                })
                .when(!flowing && s.fill, |d| {
                    d.child(
                        row()
                            .justify_between()
                            .child(hint(tr!("拖动调整，双击居中")))
                            .child(text_button(A::Batch(B::CenterTiles), tr!("全部居中"), cx)),
                    )
                })
                .when(flowing, |d| {
                    d.child(hint(tr!("保留完整画面。按比例自动分行，两侧对齐。")))
                })
                .child(label(tr!("图片题注")))
                .child(tabs(
                    [
                        (tr!("无"), Legend::Off),
                        (tr!("编号"), Legend::Number),
                        (tr!("文件名"), Legend::Name),
                        (tr!("两者"), Legend::Both),
                    ]
                    .map(|(name, l)| t(name, B::Legend(l), s.legend == l)),
                    cx,
                ))
            })
            .child(line())
            .child(editor.batch_number(
                match s.layout {
                    Horizontal => tr!("统一高度 · 像素"),
                    Vertical => tr!("统一宽度 · 像素"),
                    Grid => tr!("方格边长 · 像素"),
                    Justified => tr!("拼图总宽 · 像素"),
                },
                N::Width,
                cx,
            ))
            .child(tabs(
                [
                    (if grid { tr!("自动") } else { tr!("首图") }, None),
                    ("320", Some(320)),
                    ("640", Some(640)),
                    ("1080", Some(1080)),
                    ("1920", Some(1920)),
                ]
                .map(|(name, edge)| t(name, B::Edge(edge), s.edge == edge)),
                cx,
            ))
            .when(!shots, |d| {
                d.child(editor.batch_number(tr!("间距 · 像素"), N::Gap, cx))
                    .child(tabs(
                        [
                            ("0", 0),
                            ("4", 4),
                            ("8", 8),
                            ("16", 16),
                            ("32", 32),
                            ("64", 64),
                        ]
                        .map(|(name, gap)| t(name, B::Gap(gap), s.gap == gap)),
                        cx,
                    ))
                    .when(s.gap > 0, |d| {
                        d.child(check(
                            tr!("四周保留相同间距"),
                            A::Batch(B::Margin),
                            s.margin,
                            cx,
                        ))
                    })
                    .child(editor.batch_number(tr!("图片圆角 · %"), N::Round, cx))
                    .child(tabs(
                        [
                            ("0", 0),
                            ("2", 2),
                            ("5", 5),
                            ("10", 10),
                            ("25", 25),
                            ("50", 50),
                        ]
                        .map(|(label, r)| t(label, B::Round(r), s.rounding == r)),
                        cx,
                    ))
            })
            .child(
                row()
                    .gap(px(8.))
                    .child(label(tr!("底色")))
                    .child(spacer())
                    .when_some(s.background, |d, c| {
                        d.child(
                            div()
                                .size(px(22.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(theme::line()))
                                .bg(rgb(number(c))),
                        )
                        .child(
                            row()
                                .w(px(100.))
                                .child(editor.field("#", P::BatchCanvas, cx).h(px(28.))),
                        )
                    }),
            )
            .child(tabs(
                [
                    (tr!("白色"), Some([255; 3])),
                    (tr!("黑色"), Some([0; 3])),
                    (tr!("透明"), None),
                ]
                .map(|(name, background)| {
                    t(name, B::Canvas(background), s.background == background)
                }),
                cx,
            ))
            .child(line())
            .child(hint(tr!(
                "调整左侧顺序，确认预览后生成拼图。新窗口中可继续标注、压缩或导出。"
            )))
    }
    pub(super) fn render_join(&self, editor: &Pico, header: Div, cx: &mut Cx) -> Div {
        let count = self.rows.len();
        let book = self.mode == Mode::Book;
        let motion = self.mode == Mode::Motion;
        let total = if motion {
            self.motion.spec.count(count)
        } else {
            count
        };
        let queue = col()
            .h_full()
            .flex_none()
            .w(px(248.))
            .border_r_1()
            .border_color(rgb(theme::line()))
            .child(
                row()
                    .px(px(10.))
                    .h(px(48.))
                    .flex_none()
                    .child(hint(trf!("共 {count} 张")))
                    .child(spacer())
                    .child(text_button(A::Batch(B::Sort), tr!("按名称"), cx))
                    .child(text_button(A::Batch(B::Reverse), tr!("倒序"), cx)),
            )
            .child(line())
            .child(
                col()
                    .id("sheet-inputs")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .children(self.rows.iter().enumerate().map(|(i, row_data)| {
                        let name = row_data
                            .input
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        let thumb = row_data.thumb.as_ref().and_then(|t| t.as_ref().ok());
                        let info = match thumb {
                            Some(_) if motion => {
                                let ms = self.motion.spec.delay_for(row_data.delay);
                                if row_data.delay.is_some() {
                                    trf!("{ms} ms · 单独")
                                } else {
                                    format!("{ms} ms")
                                }
                            }
                            Some(t) => format!("{} × {}", t.size.0, t.size.1),
                            None if row_data.thumb.is_some() => tr!("读取失败").into(),
                            None => "…".into(),
                        };
                        row()
                            .h(px(64.))
                            .flex_none()
                            .px(px(9.))
                            .gap(px(5.))
                            .border_b_1()
                            .border_color(rgb(theme::line()))
                            .when(book || motion, |d| {
                                d.cursor_pointer()
                                    .when(self.page == i, |d| d.bg(rgb(theme::selected())))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |app, ev: &MouseDownEvent, window, cx| {
                                            if ev.button == MouseButton::Left {
                                                app.dispatch(A::Batch(B::Page(i)), window, cx)
                                            }
                                        }),
                                    )
                            })
                            .child(row_data.thumbnail())
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(name))
                                    .child(hint(info).truncate()),
                            )
                            .children(
                                [
                                    ("↑", B::Shift(i, false), i == 0),
                                    ("↓", B::Shift(i, true), i + 1 == count),
                                    ("×", B::Remove(i), false),
                                ]
                                .map(|(label, cmd, disabled)| {
                                    button(A::Batch(cmd).enabled(!disabled), cx)
                                        .px_0()
                                        .w(px(22.))
                                        .h(px(28.))
                                        .child(label)
                                }),
                            )
                            .map(|d| row_data.orderable(d, i, self.running, cx))
                    })),
            );
        let controller = col()
            .w(px(296.))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(editor.scroll_panel(
                "sheet-config",
                if motion {
                    self.motion_options(editor, cx)
                } else if book {
                    self.book_options(editor, cx)
                } else {
                    self.join_options(editor, cx)
                },
                cx,
            ))
            .child(line())
            .child(
                col()
                    .flex_none()
                    .gap(px(8.))
                    .p(px(16.))
                    .when(self.running, |d| {
                        if motion && total > 0 && self.current > total {
                            let n = self.current - 1;
                            return d.child(hint(trf!(
                                "正在压缩 · 第 {} 轮  {} / {total}",
                                n / total + 1,
                                n % total + 1
                            )));
                        }
                        d.child(hint(format!(
                            "{}  {} / {total}",
                            if book || motion {
                                tr!("正在导出")
                            } else if self.scroll.detecting {
                                tr!("正在识别")
                            } else {
                                tr!("正在拼接")
                            },
                            self.current
                        )))
                    })
                    .when(!self.message.is_empty(), |d| {
                        d.child(hint(self.message.clone()))
                    })
                    .child(if self.running {
                        border_button(
                            A::Batch(B::Stop),
                            if self.stop {
                                tr!("正在停止")
                            } else {
                                if book || motion {
                                    tr!("停止导出")
                                } else if self.scroll.detecting {
                                    tr!("停止识别")
                                } else {
                                    tr!("停止拼接")
                                }
                            },
                            cx,
                        )
                    } else if motion {
                        primary(
                            A::Batch(B::Start).enabled((2..=128).contains(&count)),
                            tr!("导出动图…"),
                            cx,
                        )
                    } else if book {
                        primary(
                            A::Batch(B::Start).enabled((1..=128).contains(&count)),
                            tr!("导出 PDF…"),
                            cx,
                        )
                    } else {
                        primary(
                            A::Batch(B::Start).enabled(self.sheet().is_ok()),
                            tr!("生成拼图"),
                            cx,
                        )
                    }),
            );
        col()
            .size_full()
            .when(self.adjust_grid(), |d| {
                d.on_mouse_move(cx.listener(|app, e: &MouseMoveEvent, _, cx| {
                    if let Some(s) = &mut app.batch {
                        s.frame_move(e, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|app, _, _, cx| {
                        if let Some(s) = &mut app.batch {
                            s.frame_end(cx);
                        }
                    }),
                )
            })
            .child(
                header
                    .child(text_button(A::Batch(B::Back), tr!("返回编辑器"), cx))
                    .child(separator())
                    .child(self.mode_tabs(cx))
                    .child(spacer())
                    .child(text_button(A::Batch(B::Clear), tr!("清空"), cx))
                    .child(border_button(A::Batch(B::Add), tr!("添加图片…"), cx)),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .child(queue)
                    .child(if motion {
                        self.motion_preview(cx)
                    } else if book {
                        self.book_preview(cx)
                    } else {
                        self.join_preview(cx)
                    })
                    .child(controller),
            )
    }
}
impl Row {
    pub(super) fn thumbnail(&self) -> Div {
        div()
            .size(px(39.))
            .flex_none()
            .bg(rgb(theme::panel()))
            .rounded(px(4.))
            .overflow_hidden()
            .when_some(self.thumb.as_ref().and_then(|r| r.as_ref().ok()), |d, t| {
                d.child(
                    img(t.tex.data.clone())
                        .object_fit(ObjectFit::Contain)
                        .size_full(),
                )
            })
    }
}
