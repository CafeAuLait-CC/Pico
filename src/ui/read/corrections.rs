use super::*;
use ReadCommand as R;

#[derive(Default, Clone)]
pub(super) struct Corrections {
    pub line: Option<usize>,
    past: Vec<(usize, String)>,
    future: Vec<(usize, String)>,
}

impl Reading {
    pub fn editing(&self) -> bool {
        self.line_edit().is_some() || self.table.as_ref().is_some_and(|t| t.editing.is_some())
    }
    pub fn line_edit(&self) -> Option<usize> {
        self.corrections.line
    }
    pub fn has_history(&self) -> bool {
        self.table.is_some() || (!self.codes && !self.lines.is_empty())
    }
    pub fn available(&self, redo: bool) -> bool {
        if let Some(t) = &self.table {
            t.available(redo)
        } else if redo {
            !self.corrections.future.is_empty()
        } else {
            !self.corrections.past.is_empty()
        }
    }
    pub fn step(&mut self, redo: bool) {
        if let Some(t) = &mut self.table {
            return t.step(redo);
        }
        let c = &mut self.corrections;
        let (src, dst) = if redo {
            (&mut c.future, &mut c.past)
        } else {
            (&mut c.past, &mut c.future)
        };
        if let Some((i, text)) = src.pop()
            && let Some(line) = Arc::make_mut(&mut self.lines).get_mut(i)
        {
            dst.push((i, std::mem::replace(&mut line.text, text)));
        }
    }
    pub(super) fn finish(&mut self, value: &str, cancel: bool) -> anyhow::Result<()> {
        if let Some(t) = &mut self.table {
            if !cancel {
                t.correct(value)?;
            }
            t.editing = None;
        } else if let Some(i) = self.corrections.line {
            let text = value.trim();
            if !cancel && self.lines.get(i).is_some_and(|l| l.text != text) {
                anyhow::ensure!(!text.is_empty(), tr!("这一行需要文字，按 Esc 可取消修改"));
                let c = &mut self.corrections;
                let old =
                    std::mem::replace(&mut Arc::make_mut(&mut self.lines)[i].text, text.to_owned());
                if c.past.len() >= 64 {
                    c.past.remove(0);
                }
                c.past.push((i, old));
                c.future.clear();
            }
            self.corrections.line = None;
        }
        Ok(())
    }
    pub(super) fn adjacent(&self, back: bool) -> Option<R> {
        let next = |i: usize, n: usize| (i + if back { n - 1 } else { 1 }) % n;
        if let Some(i) = self.line_edit() {
            Some(R::EditLine(next(i, self.lines.len())))
        } else {
            let t = self.table.as_ref()?;
            let (i, j) = t.editing?;
            let cols = t.data.columns();
            let k = next(i * cols + j, t.data.rows().len() * cols);
            Some(R::Cell(k / cols, k % cols))
        }
    }
}

impl Pico {
    pub(super) fn correction_panel(&self, i: usize, cx: &mut Cx) -> Div {
        let scan = &self.settings.reading;
        col()
            .gap(px(12.))
            .child(
                row()
                    .justify_between()
                    .child(label(trf!("校对第 {} / {} 行", i + 1, scan.lines.len())))
                    .child(button(A::Read(R::CancelCell), cx).child(tr!("取消"))),
            )
            .child(line())
            .child(label(tr!("当前文字")))
            .child(div().child(scan.lines[i].text.clone()))
            .child(label(tr!("修改为")))
            .child(self.caption_field(cx))
            .when(scan.lines.len() > 1, |d| {
                d.child(
                    row()
                        .gap(px(6.))
                        .child(border_button(A::Read(R::TabCell(true)), tr!("上一行"), cx).flex_1())
                        .child(
                            border_button(A::Read(R::TabCell(false)), tr!("下一行"), cx).flex_1(),
                        ),
                )
                .child(hint(tr!(
                    "切换行时保存本行修改。Tab 前进，Shift Tab 后退。"
                )))
            })
            .child(hint(tr!("只更新识别结果，图片上的文字保持原样。")))
    }
}
