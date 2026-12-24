//! A single user-space paint definition for vector and raster backgrounds.
use crate::{files, mask::Color};
use anyhow::{Result, ensure};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub start: Color,
    pub end: Color,
    /// Clockwise degrees from the horizontal.
    pub angle: u16,
    pub radial: bool,
    pub center: (f32, f32),
}
impl Default for Gradient {
    fn default() -> Self {
        Self {
            start: [177, 201, 232],
            end: [255, 241, 215],
            angle: 90,
            radial: false,
            center: (0.5, 0.5),
        }
    }
}
impl Gradient {
    pub(crate) fn valid(self) -> bool {
        self.angle < 360
            && (0.0..=1.).contains(&self.center.0)
            && (0.0..=1.).contains(&self.center.1)
    }
    pub(crate) fn paint(self, (w, h): (u32, u32), base: &str) -> Result<String> {
        ensure!(self.valid(), tr!("渐变方向或中心超出范围"));
        // Normalized SVG may itself be the result of previous framing.
        let id = files::local_id(base, "pico-bg");
        let (w, h) = (w as f64, h as f64);
        let (tag, axes) = if self.radial {
            let x = w * self.center.0 as f64;
            let y = h * self.center.1 as f64;
            let r = x.max(w - x).hypot(y.max(h - y));
            ("radialGradient", format!(r#"cx="{x}" cy="{y}" r="{r}""#))
        } else {
            let (dy, dx) = (self.angle as f64).to_radians().sin_cos();
            // Project all four corners onto the gradient axis. This includes
            // the whole canvas even with very asymmetric padding.
            let length = w * dx.abs() + h * dy.abs();
            let (x, y) = ((w - length * dx) / 2., (h - length * dy) / 2.);
            (
                "linearGradient",
                format!(r#"x1="{x}" y1="{y}" x2="{}" y2="{}""#, w - x, h - y),
            )
        };
        let hex = |[r, g, b]: Color| format!("#{r:02x}{g:02x}{b:02x}");
        Ok(format!(
            r#"<defs><{tag} id="{id}" gradientUnits="userSpaceOnUse" {axes}><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></{tag}></defs><rect width="{w}" height="{h}" fill="url(#{id})"/>"#,
            hex(self.start),
            hex(self.end)
        ))
    }
    pub(super) fn raster(self, size: (u32, u32)) -> Result<RgbaImage> {
        let (w, h) = size;
        let rect = self.paint(size, "")?;
        files::raster(
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">{rect}</svg>"#
            )
            .as_bytes(),
            None,
        )
    }
}
