//! Use standard Courier in invisible rendering mode, with explicit Unicode
//! maps. Limiting codes to printable ASCII keeps search and selection
//! interoperable with PDFKit and Poppler. No OCR input is interpolated
//! directly into PDF syntax.
use super::*;
use crate::ocr::Line;
use std::{
    collections::{BTreeSet, HashMap},
    fmt::Write as _,
};

const GROUP: usize = 94;
pub(super) struct Fonts {
    first: usize,
    codes: HashMap<char, usize>,
    glyphs: Vec<char>,
}
impl Fonts {
    pub(super) fn new(pages: usize) -> Self {
        Self {
            first: 3 + pages * 3,
            codes: Default::default(),
            glyphs: vec![],
        }
    }

    fn code(&mut self, ch: char) -> (usize, u8) {
        if ch == ' ' {
            return (0, 32);
        }
        let i = *self.codes.entry(ch).or_insert_with(|| {
            let i = self.glyphs.len();
            self.glyphs.push(ch);
            i
        });
        (i / GROUP, 33 + (i % GROUP) as u8)
    }

    pub(super) fn position(
        &mut self,
        lines: &[Line],
        layout: Layout,
        (w, h): (u32, u32),
    ) -> Result<(String, String)> {
        let mut used = BTreeSet::new();
        let mut text = String::new();
        let (sx, sy) = (layout.size.0 / f64::from(w), layout.size.1 / f64::from(h));
        let mut count = 0usize;
        for line in lines {
            let r = line.area;
            ensure!(
                r.w > 0 && r.h > 0 && r.x.saturating_add(r.w) <= w && r.y.saturating_add(r.h) <= h,
                tr!("文字位置超出图片")
            );
            let chars = line.text.trim().chars().filter(|c| !c.is_control());
            let n = chars.clone().count();
            if n == 0 {
                continue;
            }
            count += n;
            ensure!(count <= 200_000, tr!("单页识别文字过多，请先切分图片"));
            let x = layout.origin.0 + f64::from(r.x) * sx;
            let height = f64::from(r.h) * sy;
            let y = layout.origin.1 + f64::from(h - r.y - r.h) * sy + height * 0.2;
            let advance = sx * f64::from(r.w) / (0.6 * n as f64);
            // Courier advances by 0.6 em per glyph. Scale the line into
            // the rectangle supplied by the recognizer.
            writeln!(
                text,
                "BT 3 Tr {advance:.8} 0 0 {height:.8} {x:.8} {y:.8} Tm"
            )?;
            let mut active = None;
            for (i, ch) in chars.enumerate() {
                let (mut group, code) = self.code(ch);
                if code == 32 {
                    group = active.unwrap_or(0)
                }
                if active != Some(group) || i % 1024 == 0 {
                    if active.is_some() {
                        text.push_str("> Tj\n");
                    }
                    write!(text, "/P{group} 1 Tf <")?;
                    used.insert(group);
                    active = Some(group);
                }
                write!(text, "{code:02X}")?;
            }
            text.push_str("> Tj ET\n");
        }
        let mut resources = String::new();
        if !used.is_empty() {
            resources.push_str("/Font <<");
            for group in used {
                write!(resources, " /P{group} {} 0 R", self.first + group * 2)?;
            }
            resources.push_str(" >>");
        }
        Ok((resources, text))
    }
}

fn mapping(group: usize, letters: &[char]) -> String {
    let mut out = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /PicoUCS{group} def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n"
    );
    for (i, chars) in letters.chunks(100).enumerate() {
        writeln!(out, "{} beginbfchar", chars.len()).unwrap();
        for (j, ch) in chars.iter().enumerate() {
            write!(out, "<{:02X}> <", i * 100 + j + 32).unwrap();
            for unit in ch.encode_utf16(&mut [0u16; 2]) {
                write!(out, "{unit:04X}").unwrap();
            }
            out.push_str(">\n");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}
impl<W: Write + Seek> Writer<W> {
    fn stream_obj(&mut self, content: &str) -> Result<()> {
        self.object()?;
        writeln!(
            self.out,
            "<< /Length {} >>\nstream\n{content}endstream\nendobj",
            content.len()
        )?;
        Ok(())
    }
    pub(super) fn write_fonts(&mut self) -> Result<()> {
        let chars = std::mem::take(&mut self.fonts.glyphs);
        if chars.is_empty() {
            return Ok(());
        }
        ensure!(
            self.offsets.len() + 1 == self.fonts.first,
            tr!("PDF 页数与预期不一致")
        );
        for (group, chunk) in chars.chunks(GROUP).enumerate() {
            let mut letters = vec![' '];
            letters.extend_from_slice(chunk);
            let end = 31 + letters.len();
            let widths = "600 ".repeat(letters.len());
            self.object()?;
            let unicode = self.offsets.len() + 1;
            writeln!(
                self.out,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar {end} /Widths [{widths}] /ToUnicode {unicode} 0 R >>\nendobj"
            )?;
            self.stream_obj(&mapping(group, &letters))?;
        }
        Ok(())
    }
}
