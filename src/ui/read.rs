use super::*;
mod corrections;
mod table;
use pico::ocr::{Find, Language, Line};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ReadCommand {
    Recognize,
    Searchable,
    Table(bool),
    Cell(usize, usize),
    EditLine(usize),
    SaveCell,
    CancelCell,
    TabCell(bool),
    Divide(bool),
    Page(bool, bool),
    Codes(bool),
    Search,
    Add(Find),
    Back,
    Language(Language),
    Correction,
    Toggle(usize),
    Clear,
    Copy,
    Spotlight,
    Cover,
}
#[derive(Clone)]
pub(crate) struct Reading {
    corrections: corrections::Corrections,
    pub search: bool,
    pub table: Option<table::Grid>,
    pub codes: bool,
    pub returning: Option<Rect>,
    lang: Language,
    correction: bool,
    pub lines: Arc<Vec<Line>>,
    pub selected: BTreeSet<usize>,
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            returning: None,
            corrections: Default::default(),
            search: false,
            table: None,
            codes: false,
            lang: Language::Auto,
            correction: true,
            lines: Default::default(),
            selected: Default::default(),
        }
    }
}

impl Reading {
    pub fn clear(&mut self) {
        self.corrections = Default::default();
        self.search = false;
        self.table = None;
        self.lines = Default::default();
        self.selected.clear();
    }
    pub fn toggle(&mut self, i: usize) {
        if i < self.lines.len() && !self.selected.insert(i) {
            self.selected.remove(&i);
        }
    }
    pub fn text(&self) -> String {
        if let Some(t) = &self.table {
            return t.data.text();
        }
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, _)| self.selected.is_empty() || self.selected.contains(i))
            .map(|(_, l)| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn overlay(&self, window: &mut Window, origin: Point<Pixels>, s: f32) {
        if let Some(t) = &self.table {
            return t.overlay(window, origin, s);
        }
        for (i, line) in self.lines.iter().enumerate() {
            let r = line.area;
            let b = Bounds::new(
                origin + point(px(r.x as f32 * s - 2.), px(r.y as f32 * s - 2.)),
                size(px(r.w as f32 * s + 4.), px(r.h as f32 * s + 4.)),
            );
            let selected = self
                .line_edit()
                .map_or_else(|| self.selected.contains(&i), |n| n == i);
            if selected {
                window.paint_quad(fill(b, rgba(0xe44a282b)));
            }
            window.paint_quad(outline(
                b,
                rgba(if selected { 0xe44a28ee } else { 0x64647872 }),
                BorderStyle::Solid,
            ));
        }
    }
}

impl Pico {
    pub(crate) fn finish_recognition_edit(&mut self, cancel: bool, cx: &mut Cx) -> bool {
        if self.tool == Tool::Read && self.settings.reading.editing() {
            if let Err(e) = self.settings.reading.finish(&self.entry.text, cancel) {
                self.entry.active = true;
                self.message(e.to_string(), true, cx);
                return false;
            }
            self.entry = Default::default();
            self.note.clear();
            self.error = false;
            cx.notify();
        }
        true
    }
    pub(crate) fn reading_action(&mut self, action: ReadCommand, cx: &mut Cx) {
        use ReadCommand as R;
        if action == R::Back
            && self.tool == Tool::Region
            && let Some(rect) = self.settings.reading.returning.take()
        {
            let scan = std::mem::take(&mut self.settings.reading);
            let text = std::mem::take(&mut self.entry);
            self.discard(cx);
            self.enter_tool(Tool::Read);
            self.settings.rect = rect;
            self.settings.reading = scan;
            self.entry = text;
            return;
        }
        if self.tool != Tool::Read {
            return;
        }
        let action = if let R::TabCell(back) = action {
            let Some(next) = self.settings.reading.adjacent(back) else {
                return;
            };
            next
        } else {
            action
        };
        if !self.finish_recognition_edit(action == R::CancelCell, cx) {
            return;
        }
        let scan = &mut self.settings.reading;
        match action {
            R::EditLine(i) => {
                if !scan.codes
                    && scan.table.is_none()
                    && let Some(line) = scan.lines.get(i)
                {
                    scan.search = false;
                    scan.corrections.line = Some(i);
                    self.entry.load(&line.text);
                    self.entry.active = true;
                    self.inspector_scroll.set_offset(Point::default());
                }
            }
            R::Cell(i, j) => {
                if let Some(t) = &mut scan.table
                    && let Some(value) = t.focus_cell(i, j)
                {
                    self.entry.load(value);
                    self.entry.active = true;
                    self.inspector_scroll.set_offset(Point::default());
                }
            }
            R::SaveCell | R::CancelCell | R::TabCell(_) => {}
            R::Back => {}
            R::Table(on) => {
                if !on {
                    scan.table = None;
                } else if !scan.codes
                    && let Err(e) = scan.open_table()
                {
                    self.message(e.to_string(), true, cx);
                    return;
                }
                scan.search = false;
                self.entry = Default::default();
                self.note.clear();
                self.error = false;
                self.inspector_scroll.set_offset(Point::default());
            }
            R::Divide(row) => {
                if let Some(g) = &mut scan.table {
                    g.horizontal = row;
                }
            }
            R::Page(rows, forward) => {
                if let Some(g) = &mut scan.table {
                    g.page(rows, forward);
                }
            }
            R::Codes(enabled) => {
                if enabled != scan.codes {
                    scan.clear();
                    self.entry = Default::default();
                    scan.codes = enabled;
                    self.inspector_scroll.set_offset(Point::default());
                }
            }
            R::Search => {
                if scan.codes || scan.table.is_some() || scan.lines.is_empty() {
                    return;
                }
                scan.search = !scan.search;
                self.entry.active = scan.search;
                self.inspector_scroll.set_offset(Point::default());
            }
            R::Add(find) => {
                let hits = find.indices(&scan.lines, &self.entry.text);
                let n = hits.len();
                if n == 0 {
                    self.message(tr!("没有匹配行，原选择已保留"), false, cx)
                } else {
                    scan.selected.extend(hits);
                    let total = scan.selected.len();
                    self.message(
                        trf!("匹配 {n} 行，共选 {total} 行，请检查有无遗漏"),
                        false,
                        cx,
                    )
                }
            }
            R::Language(lang) => {
                scan.lang = lang;
                scan.clear();
            }
            R::Correction => {
                scan.correction = !scan.correction;
                scan.clear();
            }
            R::Clear => scan.selected.clear(),
            R::Toggle(i) => scan.toggle(i),
            R::Cover | R::Spotlight => {
                let dim = self.settings.sizing.size;
                let rects: Vec<_> = scan
                    .selected
                    .iter()
                    .filter_map(|&i| scan.lines.get(i))
                    .map(|line| {
                        let r = line.area;
                        let pad = if scan.codes {
                            r.w.min(r.h).div_ceil(12)
                        } else {
                            r.h.div_ceil(6)
                        };
                        r.expanded(pad.max(2), dim)
                    })
                    .collect();
                if rects.is_empty() {
                    return;
                }
                let mut scan = std::mem::take(scan);
                scan.returning = Some(self.settings.rect);
                let text = std::mem::take(&mut self.entry);
                self.discard(cx);
                self.enter_tool(Tool::Region);
                self.settings.reading = scan;
                self.entry = text;
                if action == R::Spotlight {
                    self.settings.spotlight()
                } else {
                    self.settings.paint = Treatment::Cover;
                }
                self.settings.target = [30, 30, 33];
                for r in rects {
                    self.settings.new_region(r);
                }
                self.changed(cx);
                self.message(
                    if action == R::Spotlight {
                        tr!("已压暗选区外，可调整曝光")
                    } else {
                        tr!("请核对遮盖范围，可拖动四角调整")
                    },
                    false,
                    cx,
                )
            }
            R::Searchable => self.save_text_layer(cx),
            R::Copy => {
                let text = scan.text();
                if text.is_empty() {
                    return;
                }
                let count = if scan.selected.is_empty() {
                    scan.lines.len()
                } else {
                    scan.selected.len()
                };
                let info = if let Some(t) = &scan.table {
                    trf!(
                        "已复制表格 · {} 行 {} 列",
                        t.data.rows().len(),
                        t.data.columns()
                    )
                } else if scan.codes {
                    trf!("已复制 {count} 条内容")
                } else {
                    trf!("已复制 {count} 行文字")
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.message(info, false, cx)
            }
            R::Recognize => {
                let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
                let (region, lang, correct) = (self.settings.rect, scan.lang, scan.correction);
                let codes = scan.codes;
                self.job(
                    if codes {
                        tr!("正在本机读取条码")
                    } else {
                        tr!("正在本机识别文字")
                    },
                    move || {
                        if codes {
                            pico::ocr::codes(&src, region)
                        } else {
                            pico::ocr::recognize(&src, region, lang, correct)
                        }
                    },
                    |app, lines, cx| {
                        app.settings.reading.clear();
                        app.settings.reading.lines = Arc::new(lines);
                        app.entry = Default::default();
                        app.inspector_scroll.set_offset(Point::default());
                        cx.notify()
                    },
                    cx,
                )
            }
        }
        cx.notify()
    }

    fn save_text_layer(&mut self, cx: &mut Cx) {
        let scan = &self.settings.reading;
        if scan.codes || scan.table.is_some() || scan.lines.is_empty() {
            return;
        }
        let lines = scan
            .lines
            .iter()
            .enumerate()
            .filter(|(i, _)| scan.selected.is_empty() || scan.selected.contains(i))
            .map(|(_, line)| line.clone())
            .collect::<Vec<_>>();
        if lines.is_empty() {
            return;
        }
        let n = lines.len();
        let doc = self.doc.as_ref().unwrap();
        let original = doc.path.clone();
        let name = original.clone().unwrap_or_else(|| PathBuf::from(&doc.name));
        let pixels = doc.current.image.pixels.clone();
        self.prompt_output(
            &name,
            original,
            tr!("文字层"),
            "pdf",
            move |app, path, overwrite, cx| {
                app.job(
                    tr!("正在导出文字层"),
                    move || {
                        let pdf = pico::pdf::Book {
                            quality: None,
                            ..Default::default()
                        }
                        .with_text(&pixels, &lines)?;
                        files::save(&path, &pdf, overwrite)
                    },
                    move |app, (), cx| {
                        app.message(trf!("已保存整幅图片，文字层包含 {n} 行"), false, cx)
                    },
                    cx,
                )
            },
            cx,
        )
    }

    pub(super) fn reading_button(&self, cx: &mut Cx) -> Stateful<Div> {
        use ReadCommand as R;
        let scan = &self.settings.reading;
        if scan.line_edit().is_some() {
            return primary(A::Read(R::SaveCell), tr!("确认修改"), cx);
        }
        if scan.lines.is_empty() {
            let all = self.settings.rect == Rect::full(self.size());
            primary(
                A::Read(R::Recognize),
                if scan.codes {
                    if all {
                        tr!("读取图中条码")
                    } else {
                        tr!("读取选区条码")
                    }
                } else if all {
                    tr!("识别整张图片")
                } else {
                    tr!("识别选区文字")
                },
                cx,
            )
        } else {
            primary(
                A::Read(R::Copy),
                if scan.table.is_some() {
                    tr!("复制表格")
                } else if scan.codes {
                    if scan.selected.is_empty() {
                        tr!("复制全部内容")
                    } else {
                        tr!("复制所选内容")
                    }
                } else if scan.selected.is_empty() {
                    tr!("复制全部文字")
                } else {
                    tr!("复制所选文字")
                },
                cx,
            )
        }
    }
    fn find_lines(&self, cx: &mut Cx) -> Div {
        use ReadCommand as R;
        let open = self.settings.reading.search;
        col()
            .gap(px(8.))
            .child(row().justify_between().child(label(tr!("批量选行"))).child(
                button(A::Read(R::Search), cx).child(if open {
                    tr!("收起")
                } else {
                    tr!("查找…")
                }),
            ))
            .when(open, |d| {
                d.child(self.caption_field(cx))
                    .child(
                        row().gap(px(5.)).children(
                            [
                                (tr!("含 @"), Find::At),
                                (tr!("网址"), Find::Link),
                                (tr!("长数字"), Find::Digits),
                            ]
                            .map(|(text, f)| {
                                border_button(A::Read(R::Add(f)), text, cx).flex_1().px_0()
                            }),
                        ),
                    )
                    .child(hint(tr!(
                        "输入关键词按回车或点上方条件追加选行。长数字匹配至少 6 位，识别可能遗漏。"
                    )))
                    .when(!self.entry.text.trim().is_empty(), |d| {
                        d.child(border_button(
                            A::Read(R::Add(Find::Keyword)),
                            tr!("选中含关键词的行"),
                            cx,
                        ))
                    })
            })
    }
    pub(super) fn read_panel(&self, cx: &mut Cx) -> Div {
        use ReadCommand as R;
        let scan = &self.settings.reading;
        if let Some(t) = &scan.table {
            return t.panel(self, cx);
        }
        if let Some(i) = scan.line_edit() {
            return self.correction_panel(i, cx);
        }
        let n = scan.lines.len();
        col()
            .gap(px(12.))
            .child(tabs(
                [
                    (tr!("文字"), A::Read(R::Codes(false)), !scan.codes),
                    (tr!("二维码与条码"), A::Read(R::Codes(true)), scan.codes),
                ],
                cx,
            ))
            .when(scan.codes, |d| {
                d.child(hint(if n == 0 {
                    tr!("可拖动框选图案，请留出白边。只在本机读取文本，不打开链接。")
                } else {
                    tr!("点击图案或列表选择。链接只显示为文字，复制前请核对内容。")
                }))
            })
            .when(!scan.codes, |d| {
                d.child(label(tr!("识别语言")))
                    .child(tabs(
                        [
                            (tr!("自动"), Language::Auto),
                            (tr!("中英文"), Language::Chinese),
                            (tr!("英文"), Language::English),
                        ]
                        .map(|(t, l)| (t, A::Read(R::Language(l)), scan.lang == l)),
                        cx,
                    ))
                    .child(check(
                        tr!("自动纠正拼写"),
                        A::Read(R::Correction),
                        scan.correction,
                        cx,
                    ))
                    .when(n == 0, |d| {
                        d.child(hint(tr!(
                            "拖动框选要识别的区域，或直接识别整张图片。系统在本机处理。"
                        )))
                        .child(hint(tr!("提取代码或序列号时，可以关闭拼写纠正。")))
                    })
            })
            .when(n > 0, |d| {
                d.child(line())
                    .when(!scan.codes, |d| {
                        d.child(
                            row()
                                .gap(px(6.))
                                .child(
                                    border_button(
                                        A::Read(R::Table(true)),
                                        if scan.selected.is_empty() {
                                            tr!("整理成表格")
                                        } else {
                                            tr!("所选转表格")
                                        },
                                        cx,
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    border_button(A::Read(R::Searchable), tr!("可搜索 PDF…"), cx)
                                        .flex_1(),
                                ),
                        )
                        .child(hint(if scan.selected.is_empty() {
                            tr!("保存整幅图片，文字层使用当前识别结果。")
                        } else {
                            tr!("保存整幅图片，只有所选行加入文字层，其余内容仍可见。")
                        }))
                        .child(self.find_lines(cx))
                        .child(line())
                    })
                    .child(
                        row()
                            .justify_between()
                            .child(if scan.selected.is_empty() {
                                trf!("共 {n} {}", if scan.codes { tr!("条") } else { tr!("行") })
                            } else {
                                trf!(
                                    "已选 {} / {n} {}",
                                    scan.selected.len(),
                                    if scan.codes { tr!("条") } else { tr!("行") }
                                )
                            })
                            .when(!scan.selected.is_empty(), |d| {
                                d.child(button(A::Read(R::Clear), cx).child(tr!("取消选择")))
                            }),
                    )
                    .when(!scan.codes && !scan.search, |d| {
                        d.child(hint(tr!("点击图中文字或下方结果可选多行。")))
                    })
                    .when(!scan.selected.is_empty(), |d| {
                        d.child(
                            row()
                                .gap(px(8.))
                                .child(
                                    border_button(
                                        A::Read(R::Cover),
                                        if scan.codes {
                                            tr!("遮盖所选")
                                        } else {
                                            tr!("遮盖所选行")
                                        },
                                        cx,
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    border_button(
                                        A::Read(R::Spotlight),
                                        if scan.codes {
                                            tr!("突出所选")
                                        } else {
                                            tr!("突出所选行")
                                        },
                                        cx,
                                    )
                                    .flex_1(),
                                ),
                        )
                    })
                    .child(
                        col()
                            .gap(px(4.))
                            .children(scan.lines.iter().enumerate().map(|(i, item)| {
                                row()
                                    .gap(px(4.))
                                    .child(
                                        button(A::Read(R::Toggle(i)), cx)
                                            .flex_1()
                                            .min_w_0()
                                            .justify_start()
                                            .h_auto()
                                            .min_h(px(34.))
                                            .py(px(7.))
                                            .when(scan.selected.contains(&i), |d| {
                                                d.bg(rgb(theme::selected()))
                                            })
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(rgb(
                                                        if scan.selected.contains(&i) {
                                                            theme::accent()
                                                        } else {
                                                            theme::muted()
                                                        },
                                                    ))
                                                    .child(format!("{:02}", i + 1)),
                                            )
                                            .child(
                                                div().flex_1().min_w_0().child(item.text.clone()),
                                            ),
                                    )
                                    .when(!scan.codes, |d| {
                                        d.child(
                                            button(A::Read(R::EditLine(i)), cx)
                                                .text_color(rgb(theme::muted()))
                                                .child(tr!("校对")),
                                        )
                                    })
                            })),
                    )
            })
    }
}
