//! Apply orientation after cropping and before text detection and sizing.
//! Classify once, so mirroring after a quarter turn uses the same scope.
use crate::{
    edit::{Edit, Transform},
    files::Source,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Direction {
    pub turn: Turn,
    pub mirror: Mirror,
    pub scope: Aspect,
}
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Turn {
    #[default]
    None,
    Left,
    Right,
    Half,
}
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Mirror {
    #[default]
    None,
    Horizontal,
    Vertical,
}
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Aspect {
    #[default]
    All,
    Landscape,
    Portrait,
}
impl Direction {
    fn matches(self, (w, h): (u32, u32)) -> bool {
        match self.scope {
            Aspect::All => true,
            Aspect::Landscape => w > h,
            Aspect::Portrait => w < h,
        }
    }
    pub fn dimensions(self, dim: (u32, u32)) -> (u32, u32) {
        if self.matches(dim) && matches!(self.turn, Turn::Left | Turn::Right) {
            (dim.1, dim.0)
        } else {
            dim
        }
    }
    pub fn apply(self, mut src: Source) -> anyhow::Result<Source> {
        if !self.matches(src.pixels.dimensions()) {
            return Ok(src);
        }
        let turn = match self.turn {
            Turn::None => None,
            Turn::Left => Some(Transform::Left),
            Turn::Right => Some(Transform::Right),
            Turn::Half => Some(Transform::Half),
        };
        let mirror = match self.mirror {
            Mirror::None => None,
            Mirror::Horizontal => Some(Transform::FlipH),
            Mirror::Vertical => Some(Transform::FlipV),
        };
        for op in [turn, mirror].into_iter().flatten() {
            src = src.edited(Edit::Transform(op))?;
        }
        Ok(src)
    }
}
