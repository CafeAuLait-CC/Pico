//! Captions live below grid cells, outside both the image and the gap.
//! Preview and output share the same Unicode truncation and geometry.
use crate::{edit::Rect, mask::Color};
use anyhow::Result;
use image::RgbaImage;
use std::path::Path;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Legend {
    #[default]
    Off,
    Number,
    Name,
    Both,
}

#[derive(Clone, Copy, Debug)]
pub struct Strip {
    pub area: Rect,
    pub style: Legend,
    pub em: u32,
    pub color: Color,
}

impl Strip {
    pub fn text(self, path: &Path, index: usize, count: usize) -> String {
        let digits = if count > 99 { 3 } else { 2 };
        let num = format!("{:0digits$}", index + 1);
        let prefix = match self.style {
            Legend::Off => return String::new(),
            Legend::Number => return num,
            Legend::Name => String::new(),
            Legend::Both => format!("{num}   "),
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let name: String = name
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
            .collect();
        let width = self.area.w as f32 / self.em as f32 - 1.;
        format!("{prefix}{}", shorten(name.trim(), width - weight(&prefix)))
    }
    pub(super) fn raster(self, text: &str) -> Result<RgbaImage> {
        let Rect { w, h, .. } = self.area;
        let text = crate::markup::escape(text);
        let fonts = crate::markup::FONTS;
        let [r, g, b] = self.color;
        let draw = |size: f32| {
            let y = h as f32 / 2. + size * 0.34;
            crate::files::svg_tree(format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><text x="{}" y="{y}" text-anchor="middle" font-size="{size}" font-family="{fonts}" xml:space="preserve" fill="#{r:02x}{g:02x}{b:02x}">{text}</text></svg>"##, w as f32/2.).as_bytes())
        };
        let mut tree = draw(self.em as f32)?;
        if let Some(b) = tree.root().abs_stroke_bounding_box() {
            let available = (w - self.em) as f32;
            if b.width() > available {
                tree = draw(self.em as f32 * available / b.width())?;
            }
        }
        crate::files::render_tree(&tree, None, None)
    }
}

fn weight(s: &str) -> f32 {
    s.graphemes(true)
        .map(|c| match c {
            "i" | "l" | "." | " " => 0.30,
            "w" | "m" | "W" | "M" => 0.92,
            _ if c.is_ascii() => 0.60,
            _ => 1.,
        })
        .sum()
}
fn shorten(s: &str, budget: f32) -> String {
    if weight(s) <= budget {
        return s.into();
    }
    // Keep both the asset name and the version or sequence at the end.
    let mut parts = s.graphemes(true);
    let mut left = String::new();
    let mut tail = Vec::new();
    let mut free = budget - 1.;
    let mut front = true;
    while let Some(c) = if front {
        parts.next()
    } else {
        parts.next_back()
    } {
        free -= weight(c);
        if free < 0. {
            break;
        }
        if front {
            left.push_str(c)
        } else {
            tail.push(c)
        }
        front = !front;
    }
    left.push('…');
    left.extend(tail.into_iter().rev());
    left
}
