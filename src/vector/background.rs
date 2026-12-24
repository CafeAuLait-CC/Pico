//! Locate a single solid backplate in the normalized SVG. Never change the
//! rest of the palette, even if lettering and the plate have the same color.
use super::*;
fn manual() -> &'static str {
    tr!("未找到独立的铺满底色，请在矢量换色中按 ⌘ 点击填充")
}

impl Repaint {
    /// Return a paint ID in the unmodified palette. Verify the candidate
    /// alone and the remainder alone, at a bounded cost independent of DPI.
    pub fn background(&self) -> Result<(usize, PaintId)> {
        let raw = std::str::from_utf8(&self.palette.svg)?;
        let xml = roxmltree::Document::parse(raw)?;
        let first = xml
            .descendants()
            .find(|n| {
                n.is_element()
                    && matches!(n.tag_name().name(), "path" | "image" | "text")
                    && !n.ancestors().any(|a| a.tag_name().name() == "defs")
            })
            .context(manual())?;
        ensure!(
            first.tag_name().name() == "path"
                && first.attribute("stroke").is_none_or(|v| v == "none")
                && !first
                    .ancestors()
                    .any(|n| n.has_attribute("filter") || n.has_attribute("mask")),
            manual()
        );
        let pos = first
            .attribute_node("fill")
            .context(manual())?
            .range_value()
            .start;
        let index = self
            .palette
            .slots
            .iter()
            .position(|v| v.direct && v.start == pos)
            .context(manual())?;
        let id = PaintId(index);
        let c = self.palette.slots[index].color;
        let swatch = self
            .colors()
            .iter()
            .position(|v| v.0 == c)
            .context(manual())?;
        let (color, opacity) = self.at(c, Some(id));
        ensure!(opacity > 0, tr!("底色已经隐藏，可在单处颜色中恢复"));
        let mut plate = raw[..first.range().end].to_owned();
        for parent in first.ancestors().skip(1).filter(|n| n.is_element()) {
            plate.push_str("</");
            plate.push_str(parent.tag_name().name());
            plate.push('>');
        }
        let size = (256, 256);
        let isolated = files::raster(plate.as_bytes(), Some(size))?;
        ensure!(isolated.pixels().all(|p| p[3] >= 254), manual());
        let mut hidden = self.clone();
        hidden.assign(c, Some(id), color, 0);
        let rest = hidden.preview(size)?;
        ensure!(
            rest.pixels().any(|p| p[3] > 0),
            tr!("去掉底色将清空画面，已保留原图")
        );
        let clear = rest
            .enumerate_pixels()
            .filter(|(x, y, p)| (*x == 0 || *x == 255 || *y == 0 || *y == 255) && p[3] < 16)
            .count();
        ensure!(
            clear >= 128,
            tr!("底层没有明显露出，请按 ⌘ 点击要隐藏的填充")
        );
        Ok((swatch, id))
    }
    pub fn without_background(source: &Source) -> Result<Source> {
        let mut v = Self::new(source)?;
        let (i, id) = v.background()?;
        let c = v.colors()[i].0;
        v.assign(c, Some(id), c, 0);
        v.render()
    }
}
