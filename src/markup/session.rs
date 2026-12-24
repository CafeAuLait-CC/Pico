use super::{Mark, Shape};
use std::sync::Arc;

/// Only explicit layer moves change the insertion index. A single change
/// records both positions so undo restores the stack in one step.
struct Change {
    from: usize,
    to: usize,
    old: Option<Arc<Mark>>,
    new: Option<Arc<Mark>>,
}

#[derive(Default)]
pub struct Ink {
    drawn: Vec<Arc<Mark>>,
    past: Vec<Change>,
    future: Vec<Change>,
    index: Option<usize>,
}

impl Ink {
    pub(super) fn resume(marks: &[Arc<Mark>], active: &mut Mark) -> Self {
        let mut ink = Self {
            drawn: marks.to_vec(),
            ..Self::default()
        };
        if !marks.is_empty() {
            ink.activate(active, marks.len() - 1);
        }
        ink
    }
    pub fn has_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn has_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn snapshot(&self, active: &Mark) -> Vec<Arc<Mark>> {
        let mut list = self.drawn.clone();
        if let Some(index) = self.index {
            if active.ready() {
                list[index] = Arc::new(active.clone())
            } else {
                list.remove(index);
            }
        } else if active.ready() {
            list.push(Arc::new(active.clone()));
        }
        list
    }
    fn update(&mut self, index: usize, new: Option<Arc<Mark>>) {
        let old = self.drawn.get(index).cloned();
        if old == new {
            return;
        }
        self.future.clear();
        let change = Change {
            from: index,
            to: index,
            old,
            new,
        };
        self.perform(&change, false);
        self.past.push(change);
    }
    fn perform(&mut self, c: &Change, reverse: bool) {
        let (from, to, i, j) = if reverse {
            (&c.new, &c.old, c.to, c.from)
        } else {
            (&c.old, &c.new, c.from, c.to)
        };
        if from.is_some() {
            self.drawn.remove(i);
        }
        if let Some(mark) = to {
            self.drawn.insert(j, mark.clone())
        }
    }
    pub fn next_number(&self) -> u32 {
        self.drawn
            .iter()
            .filter(|m| m.shape == Shape::Number)
            .map(|m| m.number)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .min(999)
    }
    pub fn start(&mut self, active: &mut Mark) {
        self.future.clear();
        let first = active.shape == Shape::Number && !active.ready() && self.index.is_none();
        let number = active.number;
        self.finish(active);
        if first {
            active.number = number;
        }
    }
    pub fn finish(&mut self, active: &mut Mark) {
        if let Some(index) = self.index.take() {
            self.update(index, active.ready().then(|| Arc::new(active.clone())));
        } else if active.ready() {
            self.update(self.drawn.len(), Some(Arc::new(active.clone())));
        }
        active.points.clear();
        active.number = self.next_number();
    }
    /// Cycle through the stack even if a later filled mark covers an earlier one.
    pub fn cycle(&mut self, active: &mut Mark, backward: bool) -> bool {
        let old = self
            .index
            .or_else(|| active.ready().then_some(self.drawn.len()));
        let removed = self.index.is_some() && !active.ready();
        self.finish(active);
        let n = self.drawn.len();
        if n == 0 {
            return false;
        }
        let i = match (old, backward) {
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + usize::from(!removed)) % n,
            (None, true) => n - 1,
            (None, false) => 0,
        };
        self.activate(active, i);
        true
    }

    pub fn select(&mut self, active: &mut Mark, at: (u32, u32), slop: f32) -> bool {
        self.finish(active);
        if let Some(i) = self.drawn.iter().rposition(|m| m.hit(at, slop)) {
            self.index = Some(i);
            active.clone_from(&self.drawn[i]);
            return true;
        }
        false
    }
    fn activate(&mut self, active: &mut Mark, i: usize) {
        self.index = Some(i);
        active.clone_from(&self.drawn[i]);
    }
    pub fn commit_selection(&mut self, active: &mut Mark) {
        if !active.ready() {
            return;
        }
        let i = self.index.unwrap_or(self.drawn.len());
        self.finish(active);
        self.activate(active, i);
    }
    pub fn reorder(&mut self, active: &mut Mark, front: bool) -> bool {
        if !active.ready() {
            return false;
        }
        let from = self.index.unwrap_or(self.drawn.len());
        self.finish(active);
        let to = if front { self.drawn.len() - 1 } else { 0 };
        if from == to {
            self.activate(active, from);
            return false;
        }
        let layer = self.drawn[from].clone();
        let change = Change {
            from,
            to,
            old: Some(layer.clone()),
            new: Some(layer),
        };
        self.future.clear();
        self.perform(&change, false);
        self.past.push(change);
        self.activate(active, to);
        true
    }
    pub fn duplicate(&mut self, active: &mut Mark, size: (u32, u32)) -> bool {
        if !active.ready() {
            return false;
        }
        let mut cloned = active.clone();
        self.finish(active);
        if cloned.shape == Shape::Number {
            cloned.number = self.next_number();
        }
        if let Some([x, y, u, v]) = cloned.bounds() {
            let distance = (size.0.min(size.1) / 24).clamp(6, 80) as f32;
            let offset = |l: f32, r: f32, end: u32| {
                let right = end as f32 - r;
                if right >= distance || right > l {
                    right.clamp(0., distance) as i32
                } else {
                    -l.clamp(0., distance) as i32
                }
            };
            cloned.nudge(offset(x, u, size.0), offset(y, v, size.1), size);
        }
        let i = self.drawn.len();
        self.update(i, Some(Arc::new(cloned)));
        self.activate(active, i);
        true
    }
    pub fn delete(&mut self, active: &mut Mark) -> bool {
        if !active.ready() && self.index.is_none() {
            return false;
        }
        let i = self.index.unwrap_or(self.drawn.len());
        let was_ready = active.ready();
        self.finish(active);
        if was_ready && i < self.drawn.len() {
            self.update(i, None);
        }
        active.number = self.next_number();
        true
    }
    pub fn undo(&mut self, active: &mut Mark) -> bool {
        self.step(active, false, false)
    }
    pub fn redo(&mut self, active: &mut Mark) -> bool {
        self.step(active, true, false)
    }
    /// While arranging marks, keep the restored layer selected. In
    /// drawing mode leave the next stroke independent of the history.
    pub fn step(&mut self, active: &mut Mark, redo: bool, select: bool) -> bool {
        if redo && !self.has_redo() {
            return false;
        }
        self.finish(active);
        let Some(c) = (if redo {
            self.future.pop()
        } else {
            self.past.pop()
        }) else {
            return false;
        };
        self.perform(&c, !redo);
        let selected = if redo {
            c.new.is_some().then_some(c.to)
        } else {
            c.old.is_some().then_some(c.from)
        };
        if redo {
            self.past.push(c);
        } else {
            self.future.push(c);
        }
        if select && let Some(index) = selected {
            self.activate(active, index);
        } else {
            active.number = self.next_number();
        }
        true
    }
}
