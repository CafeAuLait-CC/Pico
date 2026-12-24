//! QR modules with a four-module quiet zone. No external resources, URL
//! resolution, or verbatim payload text in the rendered SVG.
use crate::files::Source;
use anyhow::{Result, ensure};
use image::{Rgba, RgbaImage};
use qrcode::{Color, EcLevel, QrCode, Version, bits::Bits};
use std::{fmt::Write, sync::Arc};

pub struct Matrix {
    width: usize,
    cells: Vec<Color>,
}
impl Matrix {
    pub fn encode(text: &str, high: bool) -> Result<Self> {
        ensure!(!text.trim().is_empty(), tr!("请输入文字或网址"));
        ensure!(text.len() <= 2400, tr!("文字过长，请缩短内容"));
        let level = if high { EcLevel::H } else { EcLevel::M };
        let code = if text.is_ascii() {
            QrCode::with_error_correction_level(text.as_bytes(), level).ok()
        } else {
            // Explicit UTF-8 ECI instead of guessing Kanji or Latin-1.
            (1..=40).find_map(|version| {
                let mut bits = Bits::new(Version::Normal(version));
                bits.push_eci_designator(26).ok()?;
                bits.push_byte_data(text.as_bytes()).ok()?;
                bits.push_terminator(level).ok()?;
                QrCode::with_bits(bits, level).ok()
            })
        }
        .ok_or_else(|| anyhow::anyhow!(tr!("内容超出二维码容量，请缩短文本或调低纠错等级")))?;
        Ok(Self {
            width: code.width(),
            cells: code.into_colors(),
        })
    }
    pub fn side(&self) -> u32 {
        (self.width + 8) as u32
    }
    /// Dark runs (left, top, length), measured in modules including the quiet zone.
    pub fn runs(&self) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
        self.cells
            .chunks_exact(self.width)
            .enumerate()
            .flat_map(|(j, row)| {
                let mut i = 0;
                std::iter::from_fn(move || {
                    while row.get(i) == Some(&Color::Light) {
                        i += 1;
                    }
                    if i == row.len() {
                        return None;
                    }
                    let start = i;
                    while row.get(i) == Some(&Color::Dark) {
                        i += 1;
                    }
                    Some((start as u32 + 4, j as u32 + 4, (i - start) as u32))
                })
            })
    }
    pub fn render(&self, scale: u32, ink: [u8; 3]) -> Result<Source> {
        ensure!((1..=16).contains(&scale), tr!("每格应为 1 至 16 像素"));
        let dim = self.side() * scale;
        let [r, g, b] = ink;
        let mut img = RgbaImage::from_pixel(dim, dim, Rgba([255; 4]));
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{dim}" height="{dim}" viewBox="0 0 {dim} {dim}" shape-rendering="crispEdges"><rect width="{dim}" height="{dim}" fill="#fff"/><path fill="#{r:02x}{g:02x}{b:02x}" d=""##
        );
        for (x, y, n) in self.runs() {
            let (x, y, n) = (x * scale, y * scale, n * scale);
            write!(svg, "M{x} {y}h{n}v{scale}h-{n}Z")?;
            for j in y..y + scale {
                let k = (j * dim + x) as usize;
                img.as_chunks_mut::<4>().0[k..k + n as usize].fill([r, g, b, 255]);
            }
        }
        svg.push_str(r#""/></svg>"#);
        Ok(Source {
            pixels: Arc::new(img),
            svg: Some(Arc::new(svg.into_bytes())),
        })
    }
}
