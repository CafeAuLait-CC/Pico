//! Keep gradient stops tied to definitions, not their displayed RGB values.
//! A stop may have several users and two stops may have identical colors.
use super::*;

#[derive(Debug, PartialEq)]
pub struct Gradient {
    pub radial: bool,
    parent: usize,
    first: usize,
    pub(super) stops: Vec<Stop>,
}
#[derive(Debug, PartialEq)]
pub(super) struct Stop {
    pub(super) range: std::ops::Range<usize>,
    offset: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct StopPaint {
    pub id: PaintId,
    pub group: usize,
    pub index: usize,
    pub offset: f32,
    pub original_offset: f32,
    pub original: Color,
    pub rgb: Color,
    pub alpha: f32,
}
impl Gradient {
    pub fn count(&self) -> usize {
        self.stops.len()
    }
    pub fn id(&self, index: usize) -> Option<PaintId> {
        self.stops.get(index).map(|_| PaintId(self.first + index))
    }
}
pub(super) fn record(
    groups: &mut Vec<Gradient>,
    node: roxmltree::Node<'_, '_>,
    slot: usize,
) -> Result<()> {
    let parent = node.parent_element().context(tr!("缺少渐变定义"))?;
    let offset = node.attribute_node("offset").context(tr!("缺少色标位置"))?;
    let key = parent.range().start;
    if groups.last().is_none_or(|g| g.parent != key) {
        groups.push(Gradient {
            radial: parent.tag_name().name() == "radialGradient",
            parent: key,
            first: slot,
            stops: vec![],
        });
    }
    let group = groups.last_mut().unwrap();
    ensure!(slot == group.first + group.count(), tr!("无法读取渐变色标"));
    group.stops.push(Stop {
        range: offset.range_value(),
        offset: offset.value().parse()?,
    });
    Ok(())
}
impl Repaint {
    pub fn gradients(&self) -> &[Gradient] {
        &self.palette.gradients
    }
    pub fn stop(&self, id: PaintId) -> Option<StopPaint> {
        let group = self
            .gradients()
            .partition_point(|g| g.first <= id.0)
            .checked_sub(1)?;
        let ramp = &self.gradients()[group];
        let index = id.0 - ramp.first;
        let origin = ramp.stops.get(index)?.offset;
        let slot = &self.palette.slots[id.0];
        let (rgb, p) = self.at(slot.color, Some(id));
        let alpha = match slot.opacity {
            Opacity::Insert(..) => 1.,
            Opacity::Existing(_, level) => level as f32,
        } * f32::from(p)
            / 100.;
        Some(StopPaint {
            id,
            group,
            index,
            offset: self.offsets.get(&id).copied().unwrap_or(origin),
            original_offset: origin,
            original: slot.color,
            rgb,
            alpha,
        })
    }
    pub fn set_offset(&mut self, id: PaintId, position: f32) -> bool {
        let Some(stop) = self.stop(id) else {
            return false;
        };
        if !position.is_finite() {
            return false;
        }
        let gradient = &self.gradients()[stop.group];
        let at = |i| {
            gradient
                .id(i)
                .and_then(|id| self.stop(id))
                .map(|s| s.offset)
        };
        let low = stop.index.checked_sub(1).and_then(at).unwrap_or(0.);
        let high = at(stop.index + 1).unwrap_or(1.);
        let new = position.clamp(low, high);
        if new == stop.offset {
            return false;
        }
        if new == stop.original_offset {
            self.offsets.remove(&id);
        } else {
            self.offsets.insert(id, new);
        }
        true
    }
    pub fn reset_offsets(&mut self, group: usize) -> bool {
        let Some(ramp) = self.gradients().get(group) else {
            return false;
        };
        let range = ramp.first..ramp.first + ramp.count();
        let n = self.offsets.len();
        self.offsets.retain(|id, _| !range.contains(&id.0));
        self.offsets.len() != n
    }
}
