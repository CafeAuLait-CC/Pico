//! A portable SVG color mapping must never retain XML ranges, path IDs,
//! text or a reference to the sample drawing. Match original colors once.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub from: Color,
    pub to: Color,
    pub opacity: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Rules(Vec<Rule>);

impl Repaint {
    pub fn has_individual_edits(&self) -> bool {
        !self.overrides.is_empty() || !self.offsets.is_empty()
    }
    pub fn rules(&self) -> Option<Rules> {
        if self.has_individual_edits() || !self.adjusted() {
            return None;
        }
        let items: Vec<_> = self
            .colors()
            .iter()
            .filter_map(|&(from, _)| {
                let (to, opacity) = self.at(from, None);
                (to != from || opacity != 100).then_some(Rule { from, to, opacity })
            })
            .collect();
        (!items.is_empty()).then_some(Rules(items))
    }
}

impl Rules {
    pub fn items(&self) -> &[Rule] {
        &self.0
    }
    pub(crate) fn valid(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        (1..=16384).contains(&self.0.len())
            && self.0.iter().all(|r| {
                r.opacity <= 100 && (r.opacity < 100 || r.from != r.to) && seen.insert(r.from)
            })
    }
    pub fn resolve(&self, source: &Source) -> Result<(Repaint, usize)> {
        ensure!(self.valid(), tr!("矢量换色参数无效"));
        ensure!(source.svg.is_some(), tr!("矢量换色需要 SVG，图片已是位图"));
        let mut colors = Repaint::new(source)?;
        let by_color: BTreeMap<_, _> = self.0.iter().map(|r| (r.from, r)).collect();
        let mut count = 0;
        for i in 0..colors.colors().len() {
            let from = colors.colors()[i].0;
            if let Some(r) = by_color.get(&from) {
                colors.assign(r.from, None, r.to, r.opacity);
                count += 1
            }
        }
        ensure!(count > 0, tr!("SVG 中没有匹配的原色"));
        Ok((colors, count))
    }
}
