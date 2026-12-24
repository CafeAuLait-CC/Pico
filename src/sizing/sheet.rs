//! Repeat a fitted photograph on a physical sheet. Crop marks live entirely
//! outside the photos, even where two corners share the same gutter.
use super::*;
use image::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Stock {
    SixInch,
    A4,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub photo: Sizing,
    pub paper: Stock,
    pub dpi: u16,
    pub gap_mm: u32,
    pub marks: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub size: (u32, u32),
    pub columns: u32,
    pub rows: u32,
    pub origin: (u32, u32),
    pub step: (u32, u32),
}
impl Sheet {
    pub fn layout(self) -> Result<Layout> {
        ensure!(
            (36..=2400).contains(&self.dpi) && self.gap_mm <= 20,
            tr!("排版参数超出范围")
        );
        let px = |mm10: u32| (mm10 * self.dpi as u32 + 127) / 254;
        let (w, h) = match self.paper {
            Stock::SixInch => (px(1016), px(1524)),
            Stock::A4 => (px(2100), px(2970)),
        };
        check_size((w, h))?;
        let (pw, ph) = self.photo.size;
        check_size((pw, ph))?;
        let gap = px(self.gap_mm * 10);
        let border = 2 * px(30);
        let fit = |x, y| {
            let a = (x + gap - border) / (pw + gap);
            let b = (y + gap - border) / (ph + gap);
            Layout {
                size: (x, y),
                columns: a,
                rows: b,
                origin: (
                    (x + gap - a * (pw + gap)) / 2,
                    (y + gap - b * (ph + gap)) / 2,
                ),
                step: (pw + gap, ph + gap),
            }
        };
        let count = |p: Layout| p.rows * p.columns;
        let upright = fit(w, h);
        let sideways = fit(h, w);
        let result = if count(sideways) > count(upright) {
            sideways
        } else {
            upright
        };
        ensure!(
            count(result) > 0,
            tr!("相纸放不下单张照片，请减小尺寸或更换相纸")
        );
        ensure!(
            count(result) <= 400,
            tr!("单页最多排 400 张，请增大单张尺寸或间距")
        );
        Ok(result)
    }
    pub fn render(self, src: &RgbaImage, svg: Option<&[u8]>) -> Result<RgbaImage> {
        let layout = self.layout()?;
        let photo = self.photo.render(src, svg)?;
        let (w, h) = layout.size;
        let mut dst = RgbaImage::from_pixel(w, h, Rgba([255; 4]));
        let gap = layout.step.0 - photo.width();
        let len = (u32::from(self.dpi) * 15 / 254).max(1);
        let grey = Rgba([145, 145, 145, 255]);
        for i in 0..layout.columns {
            let x = layout.origin.0 + i * layout.step.0;
            let right = x + photo.width() - 1;
            for j in 0..layout.rows {
                let y = layout.origin.1 + j * layout.step.1;
                let bottom = y + photo.height() - 1;
                crate::composite::overlay(&mut dst, &photo, x.into(), y.into());
                if !self.marks {
                    continue;
                }
                for d in 1..=len {
                    for edge in [x, right] {
                        if j == 0 || d <= gap / 2 {
                            dst[(edge, y - d)] = grey;
                        }
                        if j + 1 == layout.rows || d <= gap / 2 {
                            dst[(edge, bottom + d)] = grey;
                        }
                    }
                    for edge in [y, bottom] {
                        if i == 0 || d <= gap / 2 {
                            dst[(x - d, edge)] = grey;
                        }
                        if i + 1 == layout.columns || d <= gap / 2 {
                            dst[(right + d, edge)] = grey;
                        }
                    }
                }
            }
        }
        Ok(dst)
    }
}
