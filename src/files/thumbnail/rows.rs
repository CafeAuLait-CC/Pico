//! Static non-interlaced PNG. Expand palettes and transparency before
//! filtering and preserve the normal decoder's 16-bit rounding.
use super::*;
use image::metadata::Orientation;
use png::{BitDepth, ColorType, Decoder, Transformations};
use std::{fs::File, io::BufReader};

pub(super) fn png_copy(path: &Path, edge: u32, reduced: bool) -> Result<Option<Thumbnail>> {
    let input = File::open(path)?;
    ensure!(input.metadata()?.len() <= 256 << 20, tr!("PNG 超过 256 MB"));
    let Some(reader) = Scanlines::new(BufReader::new(input), reduced)? else {
        return Ok(None);
    };
    Ok(Some(reader.small(edge)?.0))
}

use std::io::{BufRead, Seek};

pub(crate) struct Scanlines<R: BufRead + Seek> {
    reader: png::Reader<R>,
    dims: (u32, u32),
    bytes: Vec<u8>,
    scratch: Vec<u8>,
    profile: Option<Arc<moxcms::Transform8BitExecutor>>,
    kind: ColorType,
    y: u32,
}
impl<R: BufRead + Seek> Scanlines<R> {
    fn new(input: R, reduced: bool) -> Result<Option<Self>> {
        let mut decoder = Decoder::new(input);
        decoder.set_ignore_text_chunk(true);
        decoder.set_transformations(Transformations::EXPAND);
        let info = decoder.read_header_info()?;
        let dims = (info.width, info.height);
        check_preview_size(dims, reduced)?;
        let reader = decoder.read_info()?;
        let info = reader.info();
        if info.interlaced || info.animation_control.is_some() || info.frame_control.is_some() {
            check_size(dims).context(tr!("隔行 PNG 和动图仍须符合普通打开的尺寸限制"))?;
            return Ok(None);
        }
        let profile = info.icc_profile.as_deref().and_then(color_transform);

        let (kind, bits) = reader.output_color_type();
        let channels = kind.samples();
        let sixteen = bits == BitDepth::Sixteen;
        let count = dims.0 as usize * channels;
        let bytes = if sixteen { vec![0; count] } else { vec![] };

        Ok(Some(Self {
            reader,
            dims,
            bytes,
            scratch: Vec::new(),
            profile,
            kind,
            y: 0,
        }))
    }
    fn next(&mut self, out: &mut [u8]) -> Result<()> {
        let Self {
            reader,
            dims,
            bytes,
            scratch,
            profile,
            kind,
            y,
        } = self;
        let kind = *kind;
        let channels = kind.samples();
        let count = dims.0 as usize * channels;
        let sixteen = !bytes.is_empty();
        *y += 1;
        let row = reader.next_row()?.context(tr!("PNG 像素数据不完整"))?;
        let data = row.data();
        ensure!(
            data.len() == count * (1 + usize::from(sixteen)),
            tr!("PNG 行长度异常")
        );
        let data = if sixteen {
            for (b, &v) in bytes.iter_mut().zip(data.as_chunks::<2>().0) {
                *b = ((u32::from(u16::from_be_bytes(v)) + 128) / 257) as u8;
            }
            &bytes[..]
        } else {
            data
        };
        if kind == ColorType::Rgba {
            out.copy_from_slice(data)
        } else {
            for (p, v) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(data.chunks_exact(channels))
            {
                *p = match *v {
                    [g] => [g, g, g, 255],
                    [g, a] => [g, g, g, a],
                    [r, g, b] => [r, g, b, 255],
                    _ => anyhow::bail!(tr!("PNG 颜色格式异常")),
                };
            }
        }
        if let Some(transform) = profile {
            scratch.clear();
            scratch.extend_from_slice(out);
            transform
                .transform(scratch, out)
                .context(tr!("无法将照片颜色转换到 sRGB"))?;
        }
        Ok(())
    }
    fn small(mut self, edge: u32) -> Result<(Thumbnail, Orientation)> {
        let dims = self.dims;
        let pixels = crate::sample::downsample_rows(dims, fit(dims, edge), |row| self.next(row))?;
        let mut reader = self.reader;
        ensure!(reader.next_row()?.is_none(), tr!("PNG 行数异常"));
        reader.finish()?;
        let orientation = reader
            .info()
            .exif_metadata
            .as_deref()
            .and_then(Orientation::from_exif_chunk)
            .unwrap_or(Orientation::NoTransforms);
        let original = if orientation.to_exif() >= 5 {
            (dims.1, dims.0)
        } else {
            dims
        };
        let mut image = DynamicImage::ImageRgba8(pixels);
        image.apply_orientation(orientation);
        Ok((
            Thumbnail {
                original,
                pixels: image.into_rgba8(),
            },
            orientation,
        ))
    }

    pub(crate) fn strip(&mut self, start: u32, height: u32) -> Result<RgbaImage> {
        let (w, h) = self.dims;
        check_size((w, height)).context(tr!("单页过大，请增加分割线"))?;
        ensure!(
            self.y <= start && start.saturating_add(height) <= h,
            tr!("分页范围或顺序异常")
        );
        let mut out = RgbaImage::new(w, height);
        let stride = w as usize * 4;
        while self.y < start {
            self.next(&mut out.as_mut()[..stride])?;
        }
        for row in out.chunks_exact_mut(stride) {
            self.next(row)?;
        }
        Ok(out)
    }
}

/// A compressed snapshot is kept instead of reopening a mutable path.
/// Only the preview and one output page need uncompressed pixel buffers.
pub struct LongPng {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
    original: (u32, u32),
    preview: Arc<RgbaImage>,
}
impl LongPng {
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = read_bytes(path, 256)?;
        ensure!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            tr!("请选取 PNG 长截图")
        );
        let rows = Scanlines::new(Cursor::new(bytes.as_slice()), true)?
            .context(tr!("请选择非隔行的静态 PNG"))?;
        let (w, h) = rows.dims;
        ensure!(w < h, tr!("请选择竖向长图"));
        let edge = (8_000_000f64 * f64::from(h) / f64::from(w))
            .sqrt()
            .min(16384.) as u32;
        let (thumb, orientation) = rows.small(edge)?;
        ensure!(
            orientation == Orientation::NoTransforms,
            tr!("请先校正 PNG 原图方向")
        );
        Ok(Self {
            path: path.to_owned(),
            bytes,
            original: thumb.original,
            preview: Arc::new(thumb.pixels),
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn strip(&self, start: u32, height: u32) -> Result<RgbaImage> {
        self.rows()?.strip(start, height)
    }
    pub fn original(&self) -> (u32, u32) {
        self.original
    }
    pub fn preview(&self) -> &Arc<RgbaImage> {
        &self.preview
    }
    pub(crate) fn rows(&self) -> Result<Scanlines<Cursor<&[u8]>>> {
        Scanlines::new(Cursor::new(self.bytes.as_slice()), true)?.context(tr!("无法读取 PNG"))
    }
}
