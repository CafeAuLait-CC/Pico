//! A single source image can represent many pages. Carry the selected
//! rectangles and final placement only. Crop immediately before encoding.
use super::*;
use crate::{
    edit::Rect,
    slices::{Method, Slices},
};

pub struct Sections {
    source_size: (u32, u32),
    pages: Vec<Section>,
    book: Book,
}
#[derive(Clone, Copy)]
pub struct Section {
    pub index: usize,
    pub rect: Rect,
    pub layout: Layout,
}

impl Book {
    /// Fit portrait or landscape pages to a long screenshot. Balance the
    /// heights before looking for nearby blank lines, avoiding a tiny tail.
    pub fn paginate(self, src: &RgbaImage) -> Result<Slices> {
        let (w, h) = src.dimensions();
        check_size((w, h))?;
        let m = u32::from(self.margin_mm.min(40)) * 2;
        let (a, b) = if self.paper == Paper::Landscape {
            (297, 210)
        } else {
            (210, 297)
        };
        let height = (w * (b - m) / (a - m)).max(1).min(h);
        let count = h.div_ceil(height);
        ensure!(count <= 400, tr!("需要超过 400 页，请先缩短图片"));
        let mut slices = Slices {
            method: Method::Height,
            length: height,
            breaks: (1..count).map(|i| i * h / count).collect(),
            ..Default::default()
        };
        slices.breaks = slices.snap(src)?;
        Ok(slices)
    }
    pub fn sections(self, slices: &Slices, dim: (u32, u32)) -> Result<Sections> {
        self.arrange(slices, dim, slices.tiles(dim)?)
    }
    pub fn png_sections(self, slices: &Slices, source: &files::LongPng) -> Result<Sections> {
        self.arrange(slices, source.original(), slices.png_tiles(source)?)
    }
    fn arrange(self, slices: &Slices, dim: (u32, u32), tiles: Vec<Rect>) -> Result<Sections> {
        let mut pages = Vec::new();
        for (index, rect) in tiles.into_iter().enumerate() {
            if slices.skipped.contains(&index) {
                continue;
            }
            pages.push(Section {
                index,
                rect,
                layout: self.layout((rect.w, rect.h))?,
            });
        }
        ensure!(!pages.is_empty(), tr!("请选择至少一个切片"));
        // Use one physical pixel scale throughout a long vertical document.
        // Do not enlarge the very last section. PDF coordinates start at the
        // bottom-left, so shorter sections need a larger origin.y.
        if matches!(self.paper, Paper::Portrait | Paper::Landscape)
            && slices.method == Method::Height
        {
            let tallest = pages.iter().max_by_key(|p| p.rect.h).unwrap();
            let mut shared = tallest.layout;
            let top = shared.paper.1 - f64::from(self.margin_mm.min(40)) * 72. / 25.4;
            let scale = shared.size.0 / f64::from(dim.0);
            for page in &mut pages {
                shared.size.1 = scale * f64::from(page.rect.h);
                shared.origin.1 = (top - shared.size.1).max(0.);
                page.layout = shared;
            }
        }
        Ok(Sections {
            source_size: dim,
            pages,
            book: self,
        })
    }
}
impl Sections {
    pub fn pages(&self) -> &[Section] {
        &self.pages
    }
    pub fn save_png(
        &self,
        source: &files::LongPng,
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        ensure!(
            source.original() == self.source_size
                && self
                    .pages
                    .iter()
                    .all(|p| p.rect.x == 0 && p.rect.w == self.source_size.0),
            tr!("PNG 尺寸或分割方式已改变")
        );
        let mut rows = source.rows()?;
        publish(
            &[source.path().to_path_buf()],
            dest,
            overwrite,
            self.pages.len(),
            progress,
            |i, writer| {
                let page = self.pages[i];
                let strip = rows.strip(page.rect.y, page.rect.h)?;
                writer
                    .placed(&strip, page.layout, self.book)
                    .with_context(|| trf!("第 {} 页处理失败", i + 1))?;
                Ok(())
            },
        )
    }
    pub fn save(
        &self,
        src: &RgbaImage,
        original: Option<&Path>,
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        ensure!(
            src.dimensions() == self.source_size,
            tr!("图片尺寸已改变，请重新分页")
        );
        let input = original.map(Path::to_path_buf);
        publish(
            input.as_slice(),
            dest,
            overwrite,
            self.pages.len(),
            progress,
            |i, writer| {
                let Section {
                    rect: r, layout, ..
                } = self.pages[i];
                let pixels = image::imageops::crop_imm(src, r.x, r.y, r.w, r.h).to_image();
                writer
                    .placed(&pixels, layout, self.book)
                    .with_context(|| trf!("第 {} 页处理失败", i + 1))?;
                Ok(())
            },
        )
    }
}
