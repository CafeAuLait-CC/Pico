//! Recompute content bounds for each input, including after background removal.
//! Only the criteria travel in a recipe, never sample pixels or their position.
use super::*;
use anyhow::Context as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Margins {
    pub solid: bool,
    pub alpha: u8,
    pub tolerance: u8,
    pub margin: u32,
    pub vector_clip: bool,
}
impl Default for Margins {
    fn default() -> Self {
        Self {
            solid: false,
            alpha: 0,
            tolerance: 8,
            margin: 0,
            vector_clip: false,
        }
    }
}
impl Margins {
    pub(super) fn validate(self) -> Result<()> {
        ensure!(
            self.alpha < 255 && self.tolerance < 255 && self.margin <= 4096,
            tr!("自动裁边参数超出范围")
        );
        Ok(())
    }
    pub(super) fn apply(self, src: files::Source, cfg: Export) -> Result<files::Source> {
        self.validate()?;
        let mut scan = crate::trim::Trim::scan(&src.pixels, self.solid)?;
        scan.threshold = if self.solid {
            self.tolerance
        } else {
            self.alpha
        };
        scan.margin = self.margin;
        let rect = scan.selection().context(if self.solid {
            tr!("裁边后没有可见内容，请降低颜色容差")
        } else {
            tr!("裁边后没有可见内容，请降低透明阈值")
        })?;
        let vector =
            self.vector_clip && cfg.retain_vectors && cfg.format.is_svg() && src.svg.is_some();
        if rect == crate::edit::Rect::full(src.pixels.dimensions()) && (vector || src.svg.is_none())
        {
            return Ok(src);
        }
        src.edited(if vector {
            Edit::VectorCrop(rect)
        } else {
            Edit::Crop(rect)
        })
    }
}
