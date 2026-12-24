//! Stream pages to a temporary file. Optional searchable text is derived
//! only from the final page pixels. Never embed source metadata or links.
mod asset;
mod sections;
mod text;
use crate::{edit::check_size, files};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
pub use sections::{Section, Sections};
use std::{
    io::{BufWriter, Seek, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Paper {
    #[default]
    Image,
    Auto,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searchable: Option<crate::ocr::Language>,
    pub paper: Paper,
    pub margin_mm: u8,
    pub quality: Option<u8>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            searchable: None,
            paper: Paper::Image,
            margin_mm: 0,
            quality: Some(90),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub paper: (f64, f64),
    pub size: (f64, f64),
    pub origin: (f64, f64),
}
impl Book {
    pub fn layout(self, size: (u32, u32)) -> Result<Layout> {
        check_size(size)?;
        let (w, h) = (size.0 as f64, size.1 as f64);
        let mm = 72. / 25.4;
        let m = self.margin_mm.min(40) as f64 * mm;
        let (a, b) = match self.paper {
            Paper::Image => {
                let scale = ((14400. - 2. * m) / w.max(h)).min(0.75);
                ((w * scale + 2. * m).max(3.), (h * scale + 2. * m).max(3.))
            }
            Paper::Auto if w > h => (297. * mm, 210. * mm),
            Paper::Landscape => (297. * mm, 210. * mm),
            _ => (210. * mm, 297. * mm),
        };
        let s = ((a - 2. * m) / w).min((b - 2. * m) / h);
        let size = (s * w, s * h);
        Ok(Layout {
            paper: (a, b),
            size,
            origin: (((a - size.0) * 0.5).max(0.), ((b - size.1) * 0.5).max(0.)),
        })
    }

    pub fn save(
        self,
        inputs: &[PathBuf],
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        self.save_corrected(inputs, dest, overwrite, Default::default(), progress)
    }
    pub fn save_corrected(
        self,
        inputs: &[PathBuf],
        dest: &Path,
        overwrite: bool,
        correction: crate::scan::Correction,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        ensure!(
            !inputs.is_empty() && inputs.len() <= 128,
            tr!("请选择 1 至 128 张图片")
        );
        publish(
            inputs,
            dest,
            overwrite,
            inputs.len(),
            progress,
            |i, writer| {
                let path = &inputs[i];
                let page = || {
                    trf!(
                        "第 {} 页「{}」处理失败",
                        i + 1,
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                };
                let src = correction
                    .apply(files::open(path).with_context(page)?)
                    .with_context(page)?;
                writer.page(&src.pixels, self).with_context(page)?;
                Ok(())
            },
        )
    }

    /// Export a reviewed set of OCR lines at their original page positions.
    pub fn with_text(self, src: &RgbaImage, lines: &[crate::ocr::Line]) -> Result<Vec<u8>> {
        let mut output = std::io::Cursor::new(Vec::new());
        let mut writer = Writer::start(&mut output, 1)?;
        writer.with_lines(src, self.layout(src.dimensions())?, self.quality, lines)?;
        writer.finish()?;
        Ok(output.into_inner())
    }

    pub fn single(self, src: &RgbaImage) -> Result<Vec<u8>> {
        Ok(self.encode_page(src)?.0)
    }
    // Lay out a bounded proof using the very JPEG embedded in the document.
    pub fn preview(self, src: &RgbaImage) -> Result<(Vec<u8>, RgbaImage)> {
        use image::Rgba;
        let (data, asset) = self.encode_page(src)?;
        let page = self.layout(src.dimensions())?;
        let (w, h) = page.paper;
        let scale = (2048. / w.max(h)).min(2.);
        let pixels = |v: f64| (v * scale).round().max(1.) as u32;
        let mut proof = RgbaImage::from_pixel(pixels(w), pixels(h), Rgba([255; 4]));
        let decoded;
        let source = if self.quality.is_some() {
            decoded =
                image::load_from_memory_with_format(&asset, image::ImageFormat::Jpeg)?.into_rgba8();
            &decoded
        } else {
            src
        };
        let layer = crate::edit::resize(source, (pixels(page.size.0), pixels(page.size.1)), false)?;
        let x = (proof.width() - layer.width()) / 2;
        let y = (proof.height() - layer.height()) / 2;
        crate::composite::overlay(&mut proof, &layer, x.into(), y.into());
        Ok((data, proof))
    }
    fn encode_page(self, src: &RgbaImage) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut output = std::io::Cursor::new(Vec::new());
        let mut writer = Writer::start(&mut output, 1)?;
        let asset = writer.page(src, self)?;
        writer.finish()?;
        Ok((output.into_inner(), asset))
    }
}

// Object 1 is the catalog, object 2 the page tree, then each page consists
// of a page dictionary, a short placement stream, and an image XObject.
struct Writer<W> {
    out: W,
    offsets: Vec<u64>,
    fonts: text::Fonts,
}
impl<W: Write + Seek> Writer<W> {
    fn start(mut out: W, count: usize) -> Result<Self> {
        out.write_all(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")?;
        let mut pdf = Self {
            out,
            offsets: vec![],
            fonts: text::Fonts::new(count),
        };
        pdf.object()?;
        writeln!(pdf.out, "<< /Type /Catalog /Pages 2 0 R >>\nendobj")?;
        pdf.object()?;
        write!(pdf.out, "<< /Type /Pages /Count {count} /Kids [")?;
        for n in 0..count {
            write!(pdf.out, "{} 0 R ", 3 + n * 3)?;
        }
        writeln!(pdf.out, "] >>\nendobj")?;
        Ok(pdf)
    }
    fn object(&mut self) -> Result<()> {
        let pos = self.out.stream_position()?;
        ensure!(
            pos <= 9_999_999_999,
            tr!("PDF 过大，请降低图像质量或减少页数")
        );
        self.offsets.push(pos);
        writeln!(self.out, "{} 0 obj", self.offsets.len())?;
        Ok(())
    }
    fn page(&mut self, src: &RgbaImage, book: Book) -> Result<Vec<u8>> {
        let (w, h) = src.dimensions();
        self.placed(src, book.layout((w, h))?, book)
    }
    fn placed(&mut self, src: &RgbaImage, layout: Layout, book: Book) -> Result<Vec<u8>> {
        let lines = book
            .searchable
            .map(|lang| crate::ocr::page(src, lang))
            .transpose()?
            .unwrap_or_default();
        self.with_lines(src, layout, book.quality, &lines)
    }
    fn with_lines(
        &mut self,
        src: &RgbaImage,
        layout: Layout,
        quality: Option<u8>,
        lines: &[crate::ocr::Line],
    ) -> Result<Vec<u8>> {
        let (w, h) = src.dimensions();
        let Layout {
            paper: (pw, ph),
            size: (dw, dh),
            origin: (x, y),
        } = layout;
        self.object()?;
        let (resources, text) = self.fonts.position(lines, layout, (w, h))?;
        let page = self.offsets.len();
        writeln!(
            self.out,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.5} {ph:.5}] /Resources << /XObject << /Im {} 0 R >> {resources} >> /Contents {} 0 R >>\nendobj",
            page + 2,
            page + 1
        )?;
        self.object()?;
        let draw = format!("q\n{dw:.5} 0 0 {dh:.5} {x:.5} {y:.5} cm\n/Im Do\nQ\n{text}");
        writeln!(
            self.out,
            "<< /Length {} >>\nstream\n{draw}endstream\nendobj",
            draw.len()
        )?;
        self.object()?;
        let asset::Asset {
            space,
            bits,
            filter,
            bytes,
        } = asset::encode(src, quality)?;
        writeln!(
            self.out,
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /{space} /BitsPerComponent {bits} /Filter /{filter} /Length {} >>\nstream",
            bytes.len()
        )?;
        self.out.write_all(&bytes)?;
        writeln!(self.out, "\nendstream\nendobj")?;
        Ok(bytes)
    }
    fn finish(mut self) -> Result<()> {
        self.write_fonts()?;
        let offset = self.out.stream_position()?;
        let size = self.offsets.len() + 1;
        writeln!(self.out, "xref\n0 {size}\n0000000000 65535 f ")?;
        for pos in self.offsets {
            writeln!(self.out, "{pos:010} 00000 n ")?;
        }
        writeln!(
            self.out,
            "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF"
        )?;
        self.out.flush()?;
        Ok(())
    }
}

fn publish(
    inputs: &[PathBuf],
    dest: &Path,
    overwrite: bool,
    count: usize,
    mut progress: impl FnMut(usize) -> bool,
    mut page: impl FnMut(usize, &mut Writer<BufWriter<&mut std::fs::File>>) -> Result<()>,
) -> Result<u64> {
    ensure!(
        dest.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")),
        tr!("请使用 .pdf 扩展名")
    );
    if let Ok(actual) = dest.canonicalize() {
        ensure!(
            !inputs
                .iter()
                .any(|p| p.canonicalize().ok().as_ref() == Some(&actual)),
            tr!("不能覆盖输入图片")
        );
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dest.parent().unwrap_or(Path::new(".")))?;
    {
        let mut writer = Writer::start(BufWriter::new(tmp.as_file_mut()), count)?;
        for i in 0..count {
            ensure!(progress(i), tr!("已停止导出"));

            page(i, &mut writer)?;
        }
        writer.finish()?;
    }
    tmp.as_file().sync_all()?;
    let size = tmp.as_file().metadata()?.len();
    ensure!(progress(count), tr!("已停止导出"));
    if overwrite {
        tmp.persist(dest)?;
    } else {
        tmp.persist_noclobber(dest)?;
    }
    Ok(size)
}
