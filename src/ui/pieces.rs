use super::*;
use pico::alpha::Pieces;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Scan,
    Close,
    Next(bool),
    Merge,
    History(bool),
    Save,
    Reveal,
}

#[derive(Clone)]
pub(crate) struct Selection {
    pub items: Arc<Pieces>,
    indices: Vec<usize>,
}
impl Selection {
    fn current(&self) -> usize {
        *self.indices.last().unwrap()
    }
    fn single(items: Arc<Pieces>, i: usize) -> Self {
        Self {
            items,
            indices: vec![i],
        }
    }
}
pub(crate) struct Sheet {
    pub selection: Selection,
    past: Vec<Selection>,
    future: Vec<Selection>,
    folder: Option<PathBuf>,
}
impl Sheet {
    pub fn new(items: Pieces) -> Self {
        Self {
            selection: Selection::single(Arc::new(items), 0),
            past: vec![],
            future: vec![],
            folder: None,
        }
    }
    pub fn pick(&mut self, index: usize, shift: bool) {
        if index >= self.selection.items.bounds().len() {
            return;
        }
        let ids = &mut self.selection.indices;
        if !shift {
            ids.clear();
            ids.push(index);
        } else if ids.contains(&index) {
            if ids.len() > 1 {
                ids.retain(|i| *i != index);
            }
        } else {
            ids.push(index)
        }
    }
    pub fn selected(&self) -> (Arc<Pieces>, usize) {
        let s = &self.selection;
        if s.indices.len() > 1
            && let Ok((merged, i)) = s.items.grouped(&s.indices)
        {
            return (Arc::new(merged), i);
        }
        (s.items.clone(), s.current())
    }
    pub fn merge(&mut self) {
        if self.selection.indices.len() < 2 {
            return;
        }
        let (items, i) = self.selected();
        self.future.clear();
        self.past.push(std::mem::replace(
            &mut self.selection,
            Selection::single(items, i),
        ));
    }
    pub(super) fn available(&self, redo: bool) -> bool {
        if redo {
            !self.future.is_empty()
        } else {
            !self.past.is_empty()
        }
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(step) = from.pop() {
            to.push(std::mem::replace(&mut self.selection, step));
        }
    }
    pub(super) fn panel(&self, cx: &mut Cx) -> Div {
        let (items, i) = self.selected();
        let r = items.bounds()[i];
        let current = self.selection.current();
        let count = self.selection.items.bounds().len();
        let n = self.selection.indices.len();
        let cmd = A::Pieces;
        col()
            .gap(px(14.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("分离图形")))
                    .child(button(cmd(Action::Close), cx).child(tr!("返回调整"))),
            )
            .child(hint(tr!(
                "点击图形或用方向键切换。按 Shift 点击多个部分，可合并成一张。"
            )))
            .child(
                row()
                    .justify_between()
                    .child(button(cmd(Action::Next(false)), cx).child(icon("prev", 15.)))
                    .child(format!("{} / {count}", current + 1))
                    .child(button(cmd(Action::Next(true)), cx).child(icon("next", 15.))),
            )
            .child(
                row()
                    .justify_between()
                    .child(label(if n > 1 {
                        trf!("已选 {n} 块")
                    } else {
                        trf!("图形 {:03}", current + 1)
                    }))
                    .child(hint(format!("{} × {} px", r.w, r.h))),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        border_button(
                            A::Copy,
                            if n > 1 {
                                tr!("复制所选")
                            } else {
                                tr!("复制这一张")
                            },
                            cx,
                        )
                        .id("piece-copy")
                        .flex_1(),
                    )
                    .child(border_button(A::Duplicate, tr!("单独编辑"), cx).flex_1()),
            )
            .when(n > 1, |d| {
                d.child(border_button(cmd(Action::Merge), tr!("合并为一张"), cx))
            })
            .when(!self.past.is_empty() || !self.future.is_empty(), |d| {
                d.child(
                    row()
                        .gap(px(6.))
                        .child(
                            button(
                                cmd(Action::History(false)).enabled(!self.past.is_empty()),
                                cx,
                            )
                            .child(tr!("撤销合并")),
                        )
                        .child(
                            button(
                                cmd(Action::History(true)).enabled(!self.future.is_empty()),
                                cx,
                            )
                            .child(tr!("重做")),
                        ),
                )
            })
            .child(line())
            .when(self.folder.is_some(), |d| {
                d.child(border_button(
                    cmd(Action::Reveal),
                    tr!("打开输出文件夹"),
                    cx,
                ))
            })
            .child(hint(tr!(
                "按从上到下、从左到右的首次出现顺序编号。若同一图形被拆开，可返回降低透明阈值。"
            )))
    }
}
impl Selection {
    pub fn overlay(&self, window: &mut Window, origin: Point<Pixels>, scale: f32) {
        let box_for = |r: &Rect| {
            Bounds::new(
                origin + point(px(r.x as f32 * scale - 2.), px(r.y as f32 * scale - 2.)),
                size(px(r.w as f32 * scale + 4.), px(r.h as f32 * scale + 4.)),
            )
        };
        for (i, r) in self.items.bounds().iter().enumerate() {
            if !self.indices.contains(&i) {
                window.paint_quad(outline(box_for(r), rgba(0x20202866), BorderStyle::Solid));
            }
        }
        for &i in &self.indices {
            let b = box_for(&self.items.bounds()[i]);
            window.paint_quad(outline(
                b.dilate(px(1.)),
                rgb(theme::paper()),
                BorderStyle::Solid,
            ));
            window.paint_quad(outline(b, rgb(theme::accent()), BorderStyle::Solid));
        }
    }
}
impl Pico {
    pub(crate) fn piece_action(&mut self, action: Action, cx: &mut Cx) {
        if self.tool != Tool::Alpha {
            return;
        }
        if action == Action::Scan {
            self.scan_pieces(cx);
            return;
        }
        let Some(sheet) = self.settings.pieces.as_mut() else {
            return;
        };
        match action {
            Action::Scan => (),
            Action::Close => {
                self.settings.pieces = None;
                self.note.clear();
                self.error = false;
            }
            Action::Merge => {
                sheet.merge();
                self.note.clear();
                self.error = false;
            }
            Action::History(redo) => {
                sheet.history(redo);
                self.note.clear();
                self.error = false;
            }
            Action::Next(forward) => {
                let n = sheet.selection.items.bounds().len();
                sheet.pick(
                    (sheet.selection.current() + if forward { 1 } else { n - 1 }) % n,
                    false,
                );
                self.note.clear()
            }
            Action::Save if sheet.selection.indices.len() > 1 => {
                self.message(tr!("请先合并所选图形，或点击单个图形保留拆分"), false, cx)
            }
            Action::Save => self.choose_folder(tr!("选择图形存放位置"), Self::save_pieces, cx),
            Action::Reveal => {
                if let Some(dir) = &sheet.folder {
                    cx.open_with_system(dir)
                }
            }
        }
        cx.notify()
    }
    fn save_pieces(&mut self, root: PathBuf, cx: &mut Cx) {
        let Some(sheet) = self.settings.pieces.as_ref() else {
            return;
        };
        let items = sheet.selection.items.clone();
        let name = self.doc.as_ref().unwrap().name.clone();
        let n = items.bounds().len();
        self.export_series(
            n,
            move |progress| items.save_with_progress(&root, &name, progress),
            |app, folder| {
                if let Some(sheet) = &mut app.settings.pieces {
                    sheet.folder = Some(folder)
                }
            },
            cx,
        )
    }
}
