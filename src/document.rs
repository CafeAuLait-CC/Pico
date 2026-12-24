use crate::{
    edit::Edit,
    files::{self, Source},
};
use anyhow::Result;
use std::{collections::VecDeque, path::PathBuf, sync::Arc};

impl Source {
    pub fn edited(&self, op: Edit) -> Result<Self> {
        if let (Some(bytes), Edit::Resize(size, false)) = (&self.svg, &op) {
            return Ok(Self {
                pixels: Arc::new(files::raster(bytes, Some(*size))?),
                svg: self.svg.clone(),
            });
        }
        if let Some(transformed) = crate::vector::geometry(self, &op)? {
            return Ok(transformed);
        }
        let image = match op {
            Edit::VectorRules(rules) => return rules.resolve(self)?.0.render(),
            Edit::Repaint(colors) => return colors.render(),
            Edit::VectorStamp(stamp) => return stamp.vector_overlay(self),
            Edit::ReviseMarks(group) => return group.render(),
            Edit::VectorMarks(marks) => {
                return crate::markup::annotate(self, marks.iter().map(AsRef::as_ref));
            }
            // Sample SVG content directly at the requested output resolution.
            // This path retains only the visible raster when vector crop is off.
            Edit::CropTo { rect, size, .. } if self.svg.is_some() => files::raster_part(
                self.svg.as_deref().unwrap(),
                Some(size),
                Some((self.pixels.dimensions(), rect)),
            )?,
            Edit::Sheet(cfg) => cfg.render(&self.pixels, self.svg.as_deref().map(Vec::as_slice))?,
            Edit::Fit(cfg) => cfg.render(&self.pixels, self.svg.as_deref().map(Vec::as_slice))?,
            _ => op.apply(&self.pixels)?,
        };
        Ok(Self {
            pixels: Arc::new(image),
            svg: None,
        })
    }
}

#[derive(Clone)]
pub struct Step {
    pub image: Source,
    pub adjustment: Option<crate::batch::Adjustment>,
    labels: [&'static str; 2],
    id: u64,
    marks: Option<Arc<crate::markup::Annotations>>,
}

impl Step {
    pub fn label(&self) -> &'static str {
        self.labels[crate::i18n::english() as usize]
    }
    pub fn annotations(&self) -> Option<&Arc<crate::markup::Annotations>> {
        self.marks.as_ref().filter(|a| a.available())
    }
}
pub struct Document {
    pub path: Option<PathBuf>,
    pub name: String,
    pub current: Step,
    pub original: Source,
    pub past: VecDeque<Step>,
    pub future: Vec<Step>,
    sequence: u64,
    saved: Option<u64>,
}

impl Document {
    pub fn new(path: Option<PathBuf>, name: String, image: Source) -> Self {
        Self {
            path,
            name,
            original: image.clone(),
            current: Step {
                image,
                adjustment: None,
                labels: ["原图", en!("原图")],
                id: 0,
                marks: None,
            },
            past: VecDeque::new(),
            future: vec![],
            sequence: 0,
            saved: None,
        }
    }
    pub fn generated(name: String, source: Source) -> Self {
        let mut doc = Self::new(None, name, source);
        doc.saved = Some(u64::MAX);
        doc
    }
    pub fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        self.past
            .iter()
            .chain(std::iter::once(&self.current))
            .chain(self.future.iter().rev())
    }
    pub fn is_exported(&self, step: &Step) -> bool {
        Some(step.id) == self.saved
    }
    pub fn jump(&mut self, index: usize) -> bool {
        if index == self.past.len() || index > self.past.len() + self.future.len() {
            return false;
        }
        while self.past.len() > index {
            self.undo();
        }
        while self.past.len() < index {
            self.redo();
        }
        true
    }
    pub fn apply_edit(&mut self, image: Source, op: &Edit) {
        let step = crate::batch::Adjustment::capture(op, self.current.image.pixels.dimensions());
        let marks = crate::markup::Annotations::capture(&self.current.image, op);
        self.push(image, op.labels());
        self.current.marks = marks;
        self.current.adjustment = step;
    }
    pub fn modified(&self) -> bool {
        self.current.id != self.saved.unwrap_or(0)
    }
    pub fn saved(&mut self) {
        self.saved = Some(self.current.id)
    }
    pub fn apply(&mut self, image: Source, label: &'static str) {
        self.push(image, [label; 2]);
    }
    fn push(&mut self, image: Source, labels: [&'static str; 2]) {
        self.sequence += 1;
        let next = Step {
            image,
            adjustment: None,
            labels,
            id: self.sequence,
            marks: None,
        };
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
        self.future.clear();
        let mut bytes = 0;
        let keep = self
            .past
            .iter()
            .rev()
            .take(30)
            .take_while(|step| {
                bytes += step.marks.as_ref().map_or(0, |g| g.bytes())
                    + step.image.pixels.len()
                    + step.image.svg.as_ref().map_or(0, |s| s.len());
                bytes <= 384 * 1024 * 1024
            })
            .count()
            .max(1);
        self.past.drain(..self.past.len().saturating_sub(keep));
    }
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.past.pop_back() {
            self.future.push(std::mem::replace(&mut self.current, prev));
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.future.pop() {
            self.past
                .push_back(std::mem::replace(&mut self.current, next));
            true
        } else {
            false
        }
    }
}
