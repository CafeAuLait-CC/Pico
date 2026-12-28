use self::Action as D;
use super::*;
use pico::compare::{Mode, Pair, Registration};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    Original,
    Previous,
    Adjacent(bool),
    Choose,
    Paste,
    Show(Mode),
    Align(Option<(i32, i32)>),
    AutoAlign,
    Locate(bool),
    Nudge(i32, i32),
    Share(bool),
    Cut(bool),
    Stack(bool),
    Reverse,
    New,
}
#[derive(Default)]
pub(crate) struct State {
    name: String,
    map: Option<Arc<Registration>>,
    mode: Mode,
    pub threshold: u8,
    changes: Vec<pico::compare::Stats>,
    index: usize,
    pub pair: Pair,
    pub sharing: bool,
}
impl State {
    pub(crate) fn set_threshold(&mut self, t: u8) {
        if self.threshold != t {
            self.threshold = t;
            self.changes.clear();
        }
    }
    pub(crate) fn range(&self, (w, h): (u32, u32), x_axis: bool) -> (i32, i32, i32) {
        let Some(map) = &self.map else {
            return (0, 0, 0);
        };
        let (rw, rh) = map.native();
        let (x, y) = map.offset().unwrap_or_default();
        if x_axis {
            (x, 1 - rw as i32, w as i32 - 1)
        } else {
            (y, 1 - rh as i32, h as i32 - 1)
        }
    }
    fn align(&mut self, at: Option<(i32, i32)>) -> bool {
        if let Some(map) = &self.map
            && map.offset() != at
        {
            self.changes.clear();
            self.map = Some(Arc::new(map.positioned(at)));
            return true;
        }
        false
    }
    pub(crate) fn adjust_axis(&mut self, horizontal: bool, n: i32) {
        if let Some((x, y)) = self.map.as_ref().and_then(|m| m.offset()) {
            self.align(Some(if horizontal { (n, y) } else { (x, n) }));
        }
    }

    pub(crate) fn preview(&self) -> Option<Edit> {
        let mode = if self.sharing {
            Mode::Pair(self.pair)
        } else {
            self.mode
        };
        Some(Edit::Compare(self.map.clone()?, mode, self.threshold))
    }
}

impl Pico {
    pub(crate) fn pair_cut(&self) -> bool {
        let s = &self.settings.compare;
        self.tool == Tool::Compare && s.sharing && s.pair.split && s.map.is_some() && !self.before
    }
    pub(crate) fn compare_with(
        &mut self,
        name: String,
        read: impl FnOnce() -> anyhow::Result<Source> + Send + 'static,
        cx: &mut Cx,
    ) {
        let base = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在计算图片差异"),
            move || {
                let m = Registration::new(read()?);
                m.resolve(&base)?;
                Ok(m)
            },
            move |app, map, cx| {
                let state = &mut app.settings.compare;
                state.changes.clear();
                state.name = name;
                state.map = Some(Arc::new(map));
                app.refresh(cx);
            },
            cx,
        )
    }

    fn compare_path(&mut self, path: PathBuf, cx: &mut Cx) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.compare_with(name, move || files::open(&path), cx)
    }

    pub(crate) fn choose_reference(
        &mut self,
        load: impl FnOnce(&mut Self, PathBuf, &mut Cx) + 'static,
        cx: &mut Cx,
    ) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("选择参考图").into()),
        });
        self.busy = Some(tr!("选择参考图"));
        cx.spawn(async move |this, cx| {
            let result = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            load(app, path, cx);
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

    pub(crate) fn compare_action(&mut self, action: Action, cx: &mut Cx) {
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        match action {
            D::Original => {
                let reference = doc.original.clone();
                self.compare_with(tr!("打开时的原图").into(), move || Ok(reference), cx)
            }
            D::Previous => {
                let Some(step) = doc.past.back() else {
                    self.message(tr!("暂无上一步"), false, cx);
                    return;
                };
                let reference = step.image.clone();
                self.compare_with(trf!("上一步 · {}", step.label()), move || Ok(reference), cx)
            }
            D::Adjacent(forward) => {
                let Some(path) = doc.path.clone() else { return };
                let folder = self.folder.clone();
                self.job(
                    tr!("正在查找参考图"),
                    move || {
                        let folder = match folder {
                            Some(v) => v,
                            None => tasks::browse::Folder::load(&path)?,
                        };
                        let file = folder.neighbor(forward)?;
                        Ok((folder, file))
                    },
                    |app, (folder, path), cx| {
                        app.folder = Some(folder);
                        app.compare_path(path, cx)
                    },
                    cx,
                )
            }
            D::Choose => self.choose_reference(Self::compare_path, cx),
            D::Paste => {
                let mut text = None;
                if let Some(items) = cx.read_from_clipboard() {
                    for item in items.entries {
                        match item {
                            ClipboardEntry::Image(i) => {
                                self.compare_with(
                                    tr!("剪贴板").into(),
                                    move || files::decode(i.bytes, i.format == ImageFormat::Svg),
                                    cx,
                                );
                                return;
                            }
                            ClipboardEntry::ExternalPaths(paths) => {
                                if let Some(path) = paths.0.first() {
                                    self.compare_path(path.clone(), cx);
                                    return;
                                }
                            }
                            ClipboardEntry::String(s) => text = Some(s.into_text()),
                        }
                    }
                }
                if let Some(text) = text {
                    self.compare_with(
                        tr!("剪贴板").into(),
                        move || pico::transfer::parse(&text),
                        cx,
                    )
                } else {
                    self.message(tr!("剪贴板里没有图片"), true, cx)
                }
            }
            D::Share(..) | D::Cut(..) | D::Stack(..) | D::Reverse => {
                let s = &mut self.settings.compare;
                match action {
                    D::Share(on) => s.sharing = on,
                    D::Cut(v) => s.pair.split = v,
                    D::Stack(v) => s.pair.stacked = v,
                    D::Reverse => s.pair.reversed = !s.pair.reversed,
                    _ => unreachable!(),
                }
                self.refresh(cx)
            }
            D::Locate(back) => {
                let state = &self.settings.compare;
                if state.sharing {
                    return;
                }
                if !state.changes.is_empty() {
                    self.focus_change(back, false, cx);
                    return;
                }
                let Some(map) = state.map.clone().filter(|m| m.cached().is_some()) else {
                    self.message(tr!("请先选择参考图并等待对比完成"), false, cx);
                    return;
                };
                let t = state.threshold;
                self.job(
                    tr!("正在定位差异"),
                    move || Ok(map.cached().unwrap().changes(t)),
                    move |app, changes, cx| {
                        if changes.is_empty() {
                            app.message(tr!("没有超过当前阈值的差异"), false, cx);
                            return;
                        }
                        app.settings.compare.changes = changes;
                        app.focus_change(back, true, cx)
                    },
                    cx,
                )
            }
            D::AutoAlign => {
                let Some(map) = self.settings.compare.map.clone() else {
                    return;
                };
                let src = doc.current.image.pixels.clone();
                self.job(
                    tr!("正在匹配截图"),
                    move || map.estimate(&src),
                    |app, pos, cx| {
                        app.settings.compare.align(Some(pos));
                        app.refresh(cx);
                        app.message(
                            trf!("已按原始像素对齐，偏移 ({}, {})", pos.0, pos.1),
                            false,
                            cx,
                        )
                    },
                    cx,
                )
            }
            D::Align(pos) => {
                if self.settings.compare.align(pos) {
                    self.refresh(cx)
                }
            }
            D::Nudge(dx, dy) => {
                let dim = self.size();
                let s = &mut self.settings.compare;
                if !s.sharing && s.map.as_ref().is_some_and(|m| m.offset().is_some()) {
                    let (x, left, right) = s.range(dim, true);
                    let (y, top, bottom) = s.range(dim, false);
                    if s.align(Some((
                        (x + dx).clamp(left, right),
                        (y + dy).clamp(top, bottom),
                    ))) {
                        self.refresh(cx)
                    }
                }
            }
            D::Show(mode) => {
                let s = &mut self.settings.compare;
                if let Mode::Pair(pair) = mode {
                    s.sharing = true;
                    s.pair = pair;
                } else {
                    s.sharing = false;
                    s.mode = mode;
                }
                self.refresh(cx)
            }
            D::New => {
                if let Some(p) = self
                    .preview
                    .as_ref()
                    .filter(|p| p.revision == self.revision)
                {
                    let name = if self.settings.compare.sharing {
                        tr!("前后对比")
                    } else {
                        match self.settings.compare.mode {
                            Mode::Highlight => tr!("差异标记"),
                            Mode::Mask => tr!("差异蒙版"),
                            Mode::Overlay => tr!("对比叠图"),
                            Mode::Reference => tr!("参考图"),
                            Mode::Pair(_) => tr!("前后对比"),
                        }
                    };
                    self.open_copy(format!("{name}.png"), p.image.clone(), cx)
                } else {
                    self.message(tr!("请先选择参考图并等待对比完成"), false, cx)
                }
            }
        }
    }
    fn focus_change(&mut self, back: bool, first: bool, cx: &mut Cx) {
        let (w, h) = self.size();
        let state = &mut self.settings.compare;
        let n = state.changes.len();
        let index = match (first, back) {
            (true, false) => 0,
            (true, true) => n - 1,
            (false, false) => (state.index + 1) % n,
            (false, true) => (state.index + n - 1) % n,
        };
        state.index = index;
        let item = state.changes[index];
        let r = item.bounds.unwrap();
        let pad = 16.max(r.w.max(r.h) / 6);
        let x = r.x.saturating_sub(pad);
        let y = r.y.saturating_sub(pad);
        self.zoom_area(Rect {
            x,
            y,
            w: (r.x + r.w + pad).min(w) - x,
            h: (r.y + r.h + pad).min(h) - y,
        });
        self.message(
            trf!(
                "第 {} / {n} 处  ·  {} 像素  ·  ({}, {})  ·  Tab 下一处",
                index + 1,
                item.count,
                r.x,
                r.y
            ),
            false,
            cx,
        )
    }

    pub(super) fn comparison_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings.compare;
        let action = |a| A::Compare(a);
        let body = col()
            .gap(px(13.))
            .child(label(tr!("选择参考图")))
            .child(
                row()
                    .gap(px(7.))
                    .child(border_button(action(D::Choose), tr!("打开图片…"), cx).flex_1())
                    .child(border_button(action(D::Paste), tr!("从剪贴板"), cx).flex_1()),
            )
            .child(
                row()
                    .gap(px(7.))
                    .child(border_button(action(D::Original), tr!("原图"), cx).flex_1())
                    .child(
                        border_button(
                            action(D::Previous)
                                .enabled(!self.doc.as_ref().unwrap().past.is_empty()),
                            tr!("上一步"),
                            cx,
                        )
                        .flex_1(),
                    ),
            )
            .when(self.doc.as_ref().is_some_and(|d| d.path.is_some()), |d| {
                d.child(
                    row()
                        .gap(px(7.))
                        .child(
                            border_button(action(D::Adjacent(false)), tr!("同目录上张"), cx)
                                .flex_1(),
                        )
                        .child(
                            border_button(action(D::Adjacent(true)), tr!("同目录下张"), cx)
                                .flex_1(),
                        ),
                )
            });
        let Some(map) = &s.map else {
            return body
                .child(line())
                .child(hint(tr!(
                    "选择另一版图片检查改动，也可比较当前图片与原图。对比不会改变编辑历史。"
                )))
                .child(hint(tr!("尺寸不同时，参考图会缩放至当前宽高。")));
        };
        let (w, h) = self.size();
        let (rw, rh) = map.native();
        let offset = map.offset();
        let p = s.pair;
        let body = body
            .child(label(s.name.clone()).truncate())
            .child(line())
            .child(tabs(
                [
                    (tr!("检查差异"), action(D::Share(false)), !s.sharing),
                    (tr!("前后对比图"), action(D::Share(true)), s.sharing),
                ],
                cx,
            ));
        if s.sharing {
            let order = match (p.stacked, p.reversed) {
                (false, false) => tr!("左侧参考图，右侧当前图"),
                (false, true) => tr!("左侧当前图，右侧参考图"),
                (true, false) => tr!("上方参考图，下方当前图"),
                (true, true) => tr!("上方当前图，下方参考图"),
            };
            return body
                .child(tabs(
                    [
                        (tr!("并排"), action(D::Cut(false)), !p.split),
                        (tr!("分割"), action(D::Cut(true)), p.split),
                    ],
                    cx,
                ))
                .child(tabs(
                    [
                        (tr!("左右"), action(D::Stack(false)), !p.stacked),
                        (tr!("上下"), action(D::Stack(true)), p.stacked),
                    ],
                    cx,
                ))
                .child(
                    row()
                        .justify_between()
                        .child(hint(order))
                        .child(button(action(D::Reverse), cx).child(tr!("互换"))),
                )
                .when(!p.split, |d| {
                    d.child(self.slider(tr!("白色间距 · 像素"), P::PairGap, cx))
                        .child(hint(if p.stacked {
                            tr!("参考图等比缩放到当前宽度。")
                        } else {
                            tr!("参考图等比缩放到当前高度。")
                        }))
                })
                .when(p.split, |d| {
                    d.child(self.slider(tr!("分界位置 · %"), P::PairCut, cx))
                        .child(hint(tr!("可直接拖动画面设置分界。")))
                        .when_some(offset, |d, (x, y)| {
                            d.child(hint(trf!(
                                "原始像素偏移 ({x}, {y})，超出参考图的区域透明。"
                            )))
                        })
                        .when(offset.is_none() && (rw, rh) != (w, h), |d| {
                            d.child(hint(trf!("参考图已从 {rw} × {rh} 拉伸至 {w} × {h}")))
                        })
                })
                .child(line())
                .child(hint(tr!(
                    "⌘C 复制对比图，⌘S 另存 PNG。原图与参考图不会改变。"
                )))
                .child(border_button(action(D::New), tr!("在新窗口继续编辑"), cx));
        }
        let center = ((w as i32 - rw as i32) / 2, (h as i32 - rh as i32) / 2);
        let body = body
            .child(tabs(
                [
                    (tr!("适应宽高"), action(D::Align(None)), offset.is_none()),
                    (
                        tr!("原始像素"),
                        action(D::Align(Some(offset.unwrap_or_default()))),
                        offset.is_some(),
                    ),
                ],
                cx,
            ))
            .when(offset.is_none(), |d| {
                d.child(border_button(action(D::AutoAlign), tr!("自动对齐截图"), cx))
            })
            .when_some(offset, |d, _| {
                d.child(
                    row()
                        .gap(px(8.))
                        .child(self.field("X", P::DiffX, cx))
                        .child(self.field("Y", P::DiffY, cx)),
                )
                .child(
                    row()
                        .justify_between()
                        .child(button(action(D::Align(Some((0, 0)))), cx).child(tr!("左上对齐")))
                        .child(button(action(D::Align(Some(center))), cx).child(tr!("居中")))
                        .child(button(action(D::AutoAlign), cx).child(tr!("自动对齐"))),
                )
                .child(hint(tr!("方向键移动参考图，Shift 加快。仅统计重叠部分。")))
            })
            .when(offset.is_none() && (rw, rh) != (w, h), |d| {
                d.child(hint(trf!("参考图已从 {rw} × {rh} 缩放至 {w} × {h}")))
            });
        let Some(map) = map.cached() else {
            return body.child(hint(tr!("正在对齐参考图…")));
        };
        let stats = map.above(s.threshold);
        let area = map.overlap;
        let pct = f64::from(stats.count) * 100. / (f64::from(area.w) * f64::from(area.h));
        let ratio = if pct > 0. && pct < 0.01 {
            "< 0.01%".into()
        } else {
            format!("{pct:.2}%")
        };
        body.when(offset.is_some(), |d| {
            d.child(hint(trf!("重叠范围  {} × {} px", area.w, area.h)))
        })
        .child(line())
        .child(tabs(
            [
                (tr!("标红"), Mode::Highlight),
                (tr!("蒙版"), Mode::Mask),
                (tr!("叠加"), Mode::Overlay),
                (tr!("参考图"), Mode::Reference),
            ]
            .map(|(label, m)| (label, action(D::Show(m)), m == s.mode)),
            cx,
        ))
        .child(self.slider(tr!("忽略差异 ≤"), P::DiffThreshold, cx))
        .child(
            row()
                .justify_between()
                .child(label(trf!("变化 {} 像素", stats.count)))
                .child(label(ratio)),
        )
        .when(stats.count > 0, |d| {
            let n = s.changes.len();
            if n == 0 {
                return d.child(border_button(
                    action(D::Locate(false)),
                    tr!("定位差异   Tab"),
                    cx,
                ));
            }
            d.child(
                row()
                    .justify_between()
                    .child(button(action(D::Locate(true)), cx).child(tr!("上一处")))
                    .child(hint(format!("{} / {}", s.index + 1, n)))
                    .child(button(action(D::Locate(false)), cx).child(tr!("下一处")))
                    .child(button(A::Zoom(0), cx).child(tr!("全图"))),
            )
        })
        .child(hint(trf!("最大差异  {} / 255", map.maximum)))
        .when_some(stats.bounds, |d, b| {
            d.child(hint(trf!(
                "变化范围  {} × {}   起点  {}, {}",
                b.w,
                b.h,
                b.x,
                b.y
            )))
        })
        .when(stats.count == 0, |d| {
            d.child(hint(if map.maximum == 0 {
                tr!("未发现可见差异")
            } else {
                tr!("没有超过当前阈值的差异")
            }))
        })
        .child(hint(match s.mode {
            Mode::Pair(_) => unreachable!(),
            Mode::Highlight => tr!("红色为变化像素，灰色为当前图片。"),
            Mode::Mask => tr!("白色为变化区域。⌘C 可复制蒙版。"),
            Mode::Overlay => tr!("两图等比例混合，方便检查位置偏移。"),
            Mode::Reference => tr!("点击顶部「对比」拖动分隔线，左侧为当前图，右侧为参考图。"),
        }))
        .child(border_button(
            action(D::New),
            tr!("在新窗口打开对比结果"),
            cx,
        ))
    }
}
