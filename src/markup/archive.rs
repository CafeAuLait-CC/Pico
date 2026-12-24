//! Re-open a committed annotation group while its unannotated image is
//! available. A weak reference must not pin a photo beyond the undo budget.
use super::{Ink, Mark};
use crate::{edit::Edit, files::Source};
use anyhow::{Context, Result};
use std::sync::{Arc, Weak};

#[derive(Clone, Debug)]
pub struct Annotations {
    pixels: Weak<image::RgbaImage>,
    svg: Option<Weak<Vec<u8>>>,
    marks: Vec<Arc<Mark>>,
    vector: bool,
}

impl PartialEq for Annotations {
    fn eq(&self, other: &Self) -> bool {
        self.pixels.ptr_eq(&other.pixels)
            && self.vector == other.vector
            && match (&self.svg, &other.svg) {
                (Some(a), Some(b)) => a.ptr_eq(b),
                (None, None) => true,
                _ => false,
            }
            && self.marks == other.marks
    }
}

impl Annotations {
    pub(crate) fn capture(base: &Source, op: &Edit) -> Option<Arc<Self>> {
        match op {
            Edit::Marks(marks) | Edit::VectorMarks(marks) if !marks.is_empty() => {
                Some(Arc::new(Self {
                    pixels: Arc::downgrade(&base.pixels),
                    svg: base.svg.as_ref().map(Arc::downgrade),
                    marks: marks.clone(),
                    vector: matches!(op, Edit::VectorMarks(_)),
                }))
            }
            Edit::ReviseMarks(group) if !group.marks.is_empty() => Some(group.clone()),
            _ => None,
        }
    }
    pub(crate) fn available(&self) -> bool {
        self.pixels.strong_count() > 0 && self.svg.as_ref().is_none_or(|v| v.strong_count() > 0)
    }
    pub(crate) fn bytes(&self) -> usize {
        self.marks
            .iter()
            .map(|m| {
                std::mem::size_of::<Mark>() + m.points.len() * 8 + m.label.len() + m.family.len()
            })
            .sum()
    }
    pub fn vector(&self) -> bool {
        self.vector
    }
    pub fn has_svg(&self) -> bool {
        self.svg.is_some()
    }
    pub fn reopen(&self, active: &mut Mark) -> Ink {
        Ink::resume(&self.marks, active)
    }
    pub fn changed(&self, marks: Vec<Arc<Mark>>, vector: bool) -> Option<Edit> {
        if marks == self.marks && vector == self.vector {
            return None;
        }
        Some(Edit::ReviseMarks(Arc::new(Self {
            pixels: self.pixels.clone(),
            svg: self.svg.clone(),
            marks,
            vector,
        })))
    }
    pub(crate) fn render(&self) -> Result<Source> {
        let base = Source {
            pixels: self
                .pixels
                .upgrade()
                .context(tr!("标注底图已不在撤销历史中"))?,
            svg: self
                .svg
                .as_ref()
                .map(|v| v.upgrade().context(tr!("矢量底图已不在撤销历史中")))
                .transpose()?,
        };
        if self.marks.is_empty() {
            return Ok(base);
        }
        let items = self.marks.iter().map(AsRef::as_ref);
        if self.vector {
            super::annotate(&base, items)
        } else {
            Ok(Source {
                pixels: Arc::new(super::render(&base.pixels, items)?),
                svg: None,
            })
        }
    }
}
