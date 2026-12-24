use super::*;
use ReadCommand as R;
use pico::ocr::{Table, TableState};

const WIDTH: usize = 4;
const HEIGHT: usize = 12;

#[derive(Clone)]
pub(crate) struct Grid {
    pub data: Arc<Table>,
    pub horizontal: bool,
    column: usize,
    row: usize,
    pub editing: Option<(usize, usize)>,
    past: Vec<(bool, TableState)>,
    future: Vec<(bool, TableState)>,
}
impl Reading {
    pub(super) fn open_table(&mut self) -> anyhow::Result<()> {
        let data = Table::new(self.lines.iter().enumerate().filter_map(|(i, line)| {
            (self.selected.is_empty() || self.selected.contains(&i)).then_some(line)
        }))?;
        self.table = Some(Grid {
            data: Arc::new(data),
            horizontal: false,
            column: 0,
            row: 0,
            past: vec![],
            editing: None,
            future: vec![],
        });
        Ok(())
    }
}
impl Grid {
    pub fn available(&self, redo: bool) -> bool {
        if redo {
            !self.future.is_empty()
        } else {
            !self.past.is_empty()
        }
    }
    pub fn step(&mut self, redo: bool) {
        let (src, dst) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some((axis, state)) = src.pop() {
            dst.push((axis, self.data.snapshot()));
            Arc::make_mut(&mut self.data).restore(state);
            self.horizontal = axis;
            self.clamp_page();
        }
    }
    fn remember(&mut self, previous: TableState) {
        if self.past.len() >= 64 {
            self.past.remove(0);
        }
        self.past.push((self.horizontal, previous));
        self.future.clear();
    }
    pub fn correct(&mut self, value: &str) -> anyhow::Result<()> {
        if let Some((i, j)) = self.editing {
            let previous = self.data.snapshot();
            if Arc::make_mut(&mut self.data).correct(i, j, value)? {
                self.remember(previous);
            }
            self.editing = None;
        }
        Ok(())
    }
    pub fn focus_cell(&mut self, i: usize, j: usize) -> Option<&str> {
        let value = self.data.rows().get(i)?.get(j)?;
        self.row = i / HEIGHT;
        self.column = j / WIDTH;
        self.editing = Some((i, j));
        Some(value)
    }
    fn clamp_page(&mut self) {
        self.column = self.column.min((self.data.columns() - 1) / WIDTH);
        self.row = self.row.min((self.data.rows().len() - 1) / HEIGHT);
    }
    pub fn click(&mut self, x: u32, y: u32, scale: f32) -> anyhow::Result<()> {
        let pos = if self.horizontal { y } else { x };
        let previous = self.data.snapshot();
        Arc::make_mut(&mut self.data).toggle(self.horizontal, pos, (6. / scale).ceil() as u32)?;
        self.remember(previous);
        self.clamp_page();
        Ok(())
    }
    pub(super) fn page(&mut self, rows: bool, forward: bool) {
        let value = if rows {
            &mut self.row
        } else {
            &mut self.column
        };
        *value = value.saturating_add_signed(if forward { 1 } else { -1 });
        self.clamp_page();
    }
    pub(super) fn overlay(&self, window: &mut Window, origin: Point<Pixels>, s: f32) {
        let r = self.data.area;
        let pos = |x, y| origin + point(px(x as f32 * s), px(y as f32 * s));
        let dim = size(px(r.w as f32 * s), px(r.h as f32 * s));
        window.paint_quad(outline(
            Bounds::new(pos(r.x, r.y), dim),
            rgba(0x64647878),
            BorderStyle::Solid,
        ));
        if let Some((i, j)) = self.editing
            && let Some(b) = self.data.cell_rect(i, j)
        {
            window.paint_quad(fill(
                Bounds::new(pos(b.x, b.y), size(px(b.w as f32 * s), px(b.h as f32 * s))),
                rgba(0xe44a282b),
            ));
        }
        for axis in [false, true] {
            let active = self.horizontal == axis;
            let width = px(if active { 1.5 } else { 1. });
            let color = if active {
                rgba(0xe44a28ee)
            } else {
                rgba(0x4758858c)
            };
            for &p in self.data.cuts(axis) {
                let line = if axis {
                    Bounds::new(pos(r.x, p), size(dim.width, width))
                } else {
                    Bounds::new(pos(p, r.y), size(width, dim.height))
                };
                window.paint_quad(fill(line, color));
            }
        }
    }

    fn navigation(&self, rows: bool, cx: &mut Cx) -> Div {
        let (offset, limit, all, unit) = if rows {
            (self.row, HEIGHT, self.data.rows().len(), tr!("行"))
        } else {
            (self.column, WIDTH, self.data.columns(), tr!("列"))
        };
        let arrow = |forward, name, cx: &mut Cx| {
            button(A::Read(R::Page(rows, forward)), cx)
                .h(px(25.))
                .child(icon(name, 14.))
                .when(
                    if forward {
                        (offset + 1) * limit >= all
                    } else {
                        offset == 0
                    },
                    |v| v.opacity(0.35),
                )
        };
        row()
            .justify_between()
            .child(arrow(false, "prev", cx))
            .child(hint(trf!(
                "第 {}–{} {unit}",
                offset * limit + 1,
                ((offset + 1) * limit).min(all)
            )))
            .child(arrow(true, "next", cx))
    }
    pub(super) fn panel(&self, app: &Pico, cx: &mut Cx) -> Div {
        let t = &self.data;
        let cells = t.rows().iter().skip(self.row * HEIGHT).take(HEIGHT);
        col()
            .gap(px(11.))
            .child(
                row()
                    .justify_between()
                    .child(label(trf!("{} 行   {} 列", t.rows().len(), t.columns())))
                    .child(button(A::Read(R::Table(false)), cx).child(tr!("返回文字"))),
            )
            .when_some(self.editing, |d, (i, j)| {
                d.child(
                    row()
                        .justify_between()
                        .child(label(trf!("第 {} 行  第 {} 列", i + 1, j + 1)))
                        .child(button(A::Read(R::CancelCell), cx).child(tr!("取消"))),
                )
                .child(app.caption_field(cx))
                .child(
                    row()
                        .justify_between()
                        .child(hint(tr!("Tab 下一格")))
                        .child(border_button(A::Read(R::SaveCell), tr!("确认修改"), cx)),
                )
            })
            .when(self.editing.is_none(), |d| {
                d.child(tabs(
                    [
                        (tr!("分列"), A::Read(R::Divide(false)), !self.horizontal),
                        (tr!("分行"), A::Read(R::Divide(true)), self.horizontal),
                    ],
                    cx,
                ))
                .child(hint(tr!(
                    "点击图片添加分隔线，点击已有线移除。文字块按中心位置归入单元格。"
                )))
                .child(
                    row()
                        .justify_between()
                        .child(button(A::Read(R::Table(true)), cx).child(tr!("重新排列")))
                        .child(hint(tr!("⌘Z 撤销"))),
                )
            })
            .child(
                col()
                    .border_1()
                    .border_color(rgb(theme::line()))
                    .rounded(px(5.))
                    .overflow_hidden()
                    .children(cells.enumerate().map(|(i, cells)| {
                        row()
                            .h(px(30.))
                            .when(i > 0, |d| d.border_t_1().border_color(rgb(theme::line())))
                            .when(i % 2 == 0, |d| d.bg(rgb(theme::panel())))
                            .children(
                                cells
                                    .iter()
                                    .skip(self.column * WIDTH)
                                    .take(WIDTH)
                                    .enumerate()
                                    .map(|(j, cell)| {
                                        let text = cell.clone();
                                        let addr = (self.row * HEIGHT + i, self.column * WIDTH + j);
                                        div()
                                            .id(("grid-cell", i * WIDTH + j))
                                            .cursor_pointer()
                                            .when(self.editing == Some(addr), |d| {
                                                d.bg(rgb(theme::selection()))
                                            })
                                            .hover(|s| s.bg(rgb(theme::selected())))
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.dispatch(
                                                    A::Read(R::Cell(addr.0, addr.1)),
                                                    window,
                                                    cx,
                                                )
                                            }))
                                            .flex_1()
                                            .min_w_0()
                                            .h_full()
                                            .flex()
                                            .items_center()
                                            .px(px(4.))
                                            .text_size(px(11.5))
                                            .when(j > 0, |d| {
                                                d.border_l_1().border_color(rgb(theme::line()))
                                            })
                                            .child(div().truncate().child(text.clone()))
                                            .when(!text.is_empty(), |d| {
                                                d.tooltip(move |_, cx| {
                                                    cx.new(|_| Tip(text.clone().into())).into()
                                                })
                                            })
                                    }),
                            )
                    })),
            )
            .when(t.columns() > WIDTH, |d| d.child(self.navigation(false, cx)))
            .when(t.rows().len() > HEIGHT, |d| {
                d.child(self.navigation(true, cx))
            })
            .child(hint(tr!(
                "点击单元格可修改或补字。复制时以制表符分列，请核对空白格。"
            )))
    }
}
