//! Changes before Apply only copy the replacement tables. The parsed paint
//! slots and normalized SVG remain shared across the entire undo stack.
use super::*;
use pico::vector::{PaintId, Repaint};

struct Step {
    index: usize,
    slot: Option<PaintId>,
    paints: Repaint,
}

#[derive(Default)]
pub(crate) struct PaintHistory {
    past: Vec<Step>,
    future: Vec<Step>,
    grouping: bool,
}
impl PaintHistory {
    fn record(&mut self, index: usize, slot: Option<PaintId>, v: &Repaint, dragging: bool) {
        if !dragging || !self.grouping {
            if self.past.len() == 64 {
                self.past.remove(0);
            }
            self.past.push(Step {
                index,
                slot,
                paints: v.clone(),
            });
        }
        self.grouping = dragging;
        self.future.clear();
    }
    pub(crate) fn end_drag(&mut self) {
        self.grouping = false;
    }
    pub(crate) fn available(&self, redo: bool) -> bool {
        if redo {
            !self.future.is_empty()
        } else {
            !self.past.is_empty()
        }
    }
}

impl Pico {
    pub(crate) fn offset_paint(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        let s = &mut self.settings;
        let (Some(v), Some(id)) = (&mut s.vector, s.paint_slot) else {
            return;
        };
        let Some(stop) = v.stop(id) else { return };
        let mut next = v.clone();
        let changed = match value {
            Some(p) => next.set_offset(id, p),
            None => next.reset_offsets(stop.group),
        };
        if changed {
            s.paint_history.record(
                s.swatch,
                s.paint_slot,
                v,
                matches!(self.drag, Some(Drag::Slider(..))),
            );
            *v = next;
            self.changed(cx)
        }
    }

    pub(crate) fn edit_paint(&mut self, color: Color, opacity: u8, cx: &mut Context<Self>) {
        let s = &mut self.settings;
        let Some(v) = &mut s.vector else {
            return;
        };
        let index = s.swatch;
        let slot = s.paint_slot;
        let source = v.colors()[index].0;
        if v.at(source, slot) == (color, opacity) && (slot.is_some() || v.individual(source) == 0) {
            return;
        }
        s.paint_history.record(
            index,
            slot,
            v,
            matches!(self.drag, Some(Drag::ColorMap(..) | Drag::Slider(..))),
        );
        v.assign(source, slot, color, opacity);
        s.target = color;
        s.picker = s.picker.map(|old| Hsv::from_rgb(color, old.h));
        self.pick_target = false;
        self.changed(cx);
    }

    pub(super) fn paint_step(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let s = &mut self.settings;
        let Some(v) = &mut s.vector else {
            return false;
        };
        let history = &mut s.paint_history;
        let (from, to) = if redo {
            (&mut history.future, &mut history.past)
        } else {
            (&mut history.past, &mut history.future)
        };
        let Some(mut step) = from.pop() else {
            return false;
        };
        let (index, slot) = (step.index, step.slot);
        std::mem::swap(v, &mut step.paints);
        to.push(step);
        history.end_drag();
        self.drag = None;
        self.select_slot(index, slot);
        self.changed(cx);
        true
    }
}
