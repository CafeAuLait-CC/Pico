use super::*;

struct DragRow {
    owner: EntityId,
    index: usize,
    path: PathBuf,
}

struct DragLabel(Point<Pixels>, String);
impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.0.x + px(8.)).pt(self.0.y + px(6.)).child(
            row()
                .max_w(px(230.))
                .rounded(px(6.))
                .h(px(32.))
                .shadow_md()
                .bg(rgb(theme::ink()))
                .text_color(rgb(theme::paper()))
                .text_size(px(12.))
                .px(px(10.))
                .child(div().truncate().child(self.1.clone())),
        )
    }
}
impl Row {
    pub(super) fn orderable(
        &self,
        d: Div,
        index: usize,
        running: bool,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let d = d.id(("queue-row", index));
        if running {
            return d;
        }
        let owner = cx.entity_id();
        d.cursor(CursorStyle::OpenHand)
            .on_drag(
                DragRow {
                    owner,
                    index,
                    path: self.input.clone(),
                },
                |item, p, _, cx| {
                    let name = item
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    cx.new(|_| DragLabel(p, name))
                },
            )
            .drag_over::<DragRow>(move |style, drag, _, _| {
                if drag.owner != owner || drag.index == index {
                    return style;
                }
                if drag.index < index {
                    style.border_b_2().border_color(rgb(theme::accent()))
                } else {
                    style.border_t_2().border_color(rgb(theme::accent()))
                }
            })
            .on_drop(cx.listener(move |app, src: &DragRow, window, cx| {
                if src.owner == owner
                    && src.index != index
                    && app
                        .batch
                        .as_ref()
                        .and_then(|s| s.rows.get(src.index))
                        .is_some_and(|r| r.input == src.path)
                {
                    app.dispatch(A::Batch(BatchCommand::Move(src.index, index)), window, cx);
                }
            }))
    }
}
impl BatchView {
    pub(super) fn reorder(&mut self, from: usize, to: usize) {
        if from == to || from >= self.rows.len() || to >= self.rows.len() {
            return;
        }
        let moved = self.rows.remove(from);
        self.rows.insert(to, moved);
        if self.page == from {
            self.page = to
        } else if from < self.page && self.page <= to {
            self.page -= 1;
        } else if to <= self.page && self.page < from {
            self.page += 1;
        }
        self.scroll.reset();
        self.message.clear();
    }
}
