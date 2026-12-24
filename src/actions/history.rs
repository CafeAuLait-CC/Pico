use super::*;

impl Pico {
    pub(super) fn reopen_marks(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.settings.revising.is_some() {
            return self.message(tr!("请先应用或重置当前调整"), false, cx);
        }
        let Some(group) = self
            .doc
            .as_ref()
            .and_then(|d| d.current.annotations())
            .cloned()
        else {
            return self.message(tr!("请先在历史中选中一组可修改的标注"), false, cx);
        };
        self.discard(cx);
        self.enter_tool(Tool::Mark);
        let s = &mut self.settings;
        s.ink = group.reopen(&mut s.mark);
        s.vector_marks = group.vector();
        s.revising = Some(group);
        self.sync_annotation_selection();
        cx.notify();
    }
    pub(crate) fn sync_annotation_selection(&mut self) {
        self.settings.moving_mark = true;
        self.settings.picker = None;
        self.pick_target = false;
        self.inspector_scroll.set_offset(Point::default());
        if self.settings.mark.shape == Shape::Text {
            self.entry.load(&self.settings.mark.label);
            self.entry.multiline = true;
        }
    }

    pub(super) fn history_step(&mut self, redo: bool, cx: &mut Context<Self>) {
        if self.paint_step(redo, cx) {
            return;
        }
        if self.free_slicing() {
            self.cut_undo(redo, cx);
            return;
        }
        let s = &mut self.settings;

        if self.tool == Tool::Overlay
            && s.overlay_history
                .step(redo, &mut s.stamp, &mut s.vector_marks)
        {
            self.drag = None;
            self.changed(cx);
            return;
        }
        if self.tool == Tool::Region && s.region_step(redo) {
            self.changed(cx);
            return;
        }
        if matches!(self.tool, Tool::Key | Tool::Local) {
            let (from, to) = if !redo {
                (&mut s.refine.strokes, &mut s.redo)
            } else {
                (&mut s.redo, &mut s.refine.strokes)
            };
            if let Some(stroke) = from.pop() {
                to.push(stroke);
                s.sync_stroke(self.tool);
                self.changed(cx);
                return;
            }
        }
        if self.tool == Tool::Mark && s.ink.step(&mut s.mark, redo, s.moving_mark) {
            if s.moving_mark && s.mark.ready() {
                self.sync_annotation_selection();
            }
            self.changed(cx);
            return;
        }
        if self.mask_origin.is_some() && !redo {
            self.return_mask(cx);
            return;
        }
        if self.pending.is_some() {
            if redo {
                return;
            }
            self.discard(cx);
            return;
        }
        let current = self.doc.as_ref().unwrap().past.len();
        self.jump(
            if redo {
                current + 1
            } else {
                current.saturating_sub(1)
            },
            cx,
        )
    }
    pub(super) fn restore_original(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if Arc::ptr_eq(&doc.current.image.pixels, &doc.original.pixels) {
            self.discard(cx);
            return;
        }
        let Some(tex) = self.original.clone() else {
            return;
        };
        let d = self.doc.as_mut().unwrap();
        d.apply(d.original.clone(), tr!("还原"));
        self.set_base(tex, cx);
    }
}
