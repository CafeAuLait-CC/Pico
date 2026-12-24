mod current;
mod icons;
pub(crate) mod svgz;
mod thumbnail;
use crate::edit::{check_size, flatten};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::{
    io::{Cursor, Write},
    path::Path,
    sync::Arc,
};
#[cfg(target_os = "macos")]
pub(crate) use thumbnail::check_preview_size;
pub use thumbnail::{LongPng, Thumbnail, reduced, thumbnail};

#[derive(Clone)]
pub struct Source {
    pub pixels: Arc<RgbaImage>,
    pub svg: Option<Arc<Vec<u8>>>,
}

/// Allocate an ID outside the source namespace in one scan, even for
/// nested clip paths and paint definitions from an earlier edit.
pub(crate) fn local_id(base: &str, prefix: &str) -> String {
    let suffix = base
        .split(prefix)
        .skip(1)
        .map(|s| s.bytes().take_while(|&c| c == b'x').count() + 1)
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", "x".repeat(suffix))
}

pub fn svg_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg") || s.eq_ignore_ascii_case("svgz"))
}
pub(crate) fn read_bytes(path: &Path, limit_mb: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let limit = limit_mb << 20;
    let meta = path.metadata()?;
    ensure!(meta.is_file(), tr!("请选择普通文件"));
    ensure!(meta.len() <= limit, trf!("文件超过 {limit_mb} MB"));
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    ensure!(size <= limit, trf!("文件超过 {limit_mb} MB"));
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size as usize)?;
    file.take(size).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == size,
        tr!("读取期间文件发生变化，请重试")
    );
    Ok(bytes)
}
pub fn open(path: &Path) -> Result<Source> {
    let svg = svg_path(path);
    decode(read_bytes(path, if svg { 32 } else { 256 })?, svg)
}

#[cfg(target_os = "macos")]
fn heif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
        && matches!(
            bytes.get(8..12),
            Some(b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"avif" | b"avis")
        )
}

/// Typed context lets the editor offer a smaller copy without re-reading
/// the file or mistaking a malformed header for an oversized picture.
#[derive(Clone, Copy, Debug)]
pub struct LargeImage(pub u32, pub u32);
impl std::fmt::Display for LargeImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            trf!(
                "图片尺寸 {} × {} 超过编辑上限，可尝试「文件 → 缩小打开副本」",
                self.0,
                self.1
            )
        )
    }
}
pub(crate) fn import_size(dims: (u32, u32)) -> Result<()> {
    if check_size(dims).is_err() {
        thumbnail::check_preview_size(dims, true)?;
        anyhow::bail!(LargeImage(dims.0, dims.1))
    }
    Ok(())
}
pub fn decode(bytes: Vec<u8>, svg: bool) -> Result<Source> {
    if svg {
        let bytes = svgz::expand(bytes)?;
        return Ok(Source {
            pixels: Arc::new(raster(&bytes, None)?),
            svg: Some(Arc::new(bytes)),
        });
    }
    ensure!(bytes.len() <= 256 << 20, tr!("文件超过 256 MB"));
    if bytes.starts_with(b"icns") {
        return icons::decode(&bytes, None);
    }
    #[cfg(target_os = "macos")]
    if heif(&bytes) {
        return Ok(Source {
            pixels: Arc::new(crate::apple::decode(&bytes)?),
            svg: None,
        });
    }
    // The last byte of IHDR is the PNG interlace method.
    let sequential = bytes.get(28) == Some(&0);
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let scalable = reader.format() == Some(image::ImageFormat::Png) && sequential;
    #[cfg(target_os = "macos")]
    let jpeg = reader.format() == Some(image::ImageFormat::Jpeg);
    let mut decoder = reader.into_decoder().context(tr!("无法识别图片格式"))?;
    let dims = decoder.dimensions();
    #[cfg(target_os = "macos")]
    let scalable = scalable || jpeg;
    if scalable {
        import_size(dims)?;
    } else {
        check_size(dims)?;
    }
    let profile = decoder.icc_profile().ok().flatten();
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    let mut pixels = img.into_rgba8();
    if let Some(icc) = profile {
        to_srgb(&mut pixels, &icc)?;
    }
    Ok(Source {
        pixels: Arc::new(pixels),
        svg: None,
    })
}

// Apply an embedded RGB profile once, before the image enters the editor.
// Grayscale and CMYK decoders already supply RGB samples, so their original
// profiles cannot be used on this buffer. Keep the normal decode fallback.
fn color_transform(icc: &[u8]) -> Option<Arc<moxcms::Transform8BitExecutor>> {
    use moxcms::{ColorProfile, DataColorSpace, Layout};
    if icc.len() > 4 << 20 {
        return None;
    }
    let profile = ColorProfile::new_from_slice(icc).ok()?;
    if profile.color_space != DataColorSpace::Rgb {
        return None;
    }
    profile
        .create_transform_8bit(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Layout::Rgba,
            Default::default(),
        )
        .ok()
}

pub(crate) fn to_srgb(img: &mut RgbaImage, icc: &[u8]) -> Result<()> {
    use rayon::prelude::*;
    let Some(transform) = color_transform(icc) else {
        return Ok(());
    };
    img.par_chunks_mut(65536)
        .try_for_each_init(Vec::new, |scratch, pixels| {
            scratch.resize(pixels.len(), 0u8);
            scratch.copy_from_slice(pixels);
            transform.transform(scratch, pixels)
        })
        .context(tr!("无法将照片颜色转换到 sRGB"))
}
pub fn raster(bytes: &[u8], size: Option<(u32, u32)>) -> Result<RgbaImage> {
    raster_part(bytes, size, None)
}
/// Render a document pixel rectangle into a new viewport without allocating
/// an intermediate image at the full zoom level.
pub fn raster_part(
    bytes: &[u8],
    size: Option<(u32, u32)>,
    part: Option<((u32, u32), crate::edit::Rect)>,
) -> Result<RgbaImage> {
    if let Some((dim, r)) = part {
        check_size(dim)?;
        ensure!(
            r.w > 0
                && r.h > 0
                && r.w <= dim.0
                && r.h <= dim.1
                && r.x <= dim.0 - r.w
                && r.y <= dim.1 - r.h,
            tr!("SVG 预览区域超出画布")
        );
    }
    let tree = svg_tree(bytes)?;
    render_tree(&tree, size, part)
}
pub(crate) fn system_fonts() -> Arc<fontdb::Database> {
    static DB: std::sync::LazyLock<Arc<fontdb::Database>> = std::sync::LazyLock::new(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    DB.clone()
}
pub(crate) fn svg_tree(bytes: &[u8]) -> Result<usvg::Tree> {
    ensure!(bytes.len() <= 32 << 20, tr!("SVG 超过 32 MB"));
    let expanded;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        expanded = svgz::unpack(bytes)?;
        &expanded[..]
    } else {
        bytes
    };
    let fonts;
    let mut resolver = usvg::Resolvers::default();
    resolver.image_href.resolve_string = Box::new(|_, _, _| None);
    let inline = resolver.image_href.resolve_data;
    resolver.image_href.resolve_data = Box::new(move |mime, data, options, resolvers| {
        let expanded = if data.starts_with(&[0x1f, 0x8b]) {
            Arc::new(svgz::unpack(&data).ok()?)
        } else {
            data
        };
        inline(mime, expanded, options, resolvers)
    });
    if bytes.windows(5).any(|s| s == b"<text") {
        fonts = usvg::FontdbResolver::new(system_fonts);
        resolver.font = &fonts;
    }
    Ok(usvg::Tree::from_data(
        bytes,
        &usvg::Options::default(),
        &resolver,
    )?)
}
// Serialize only the same parsed tree that was rendered. A new viewBox
// retains the vector coordinates even after a non-proportional resize.
pub(crate) fn vector_copy(bytes: &[u8], size: (u32, u32)) -> Result<Vec<u8>> {
    vector_fragment(bytes, size, None)
}
pub(crate) fn vector_fragment(
    bytes: &[u8],
    (w, h): (u32, u32),
    id_prefix: Option<String>,
) -> Result<Vec<u8>> {
    check_size((w, h))?;
    let tree = svg_tree(bytes)?;
    let native = tree.size();
    let mut svg = tree.to_string(&usvg::WriteOptions {
        id_prefix,
        indent: usvg::Indent::None,
        ..Default::default()
    });
    let namespaces = svg.find(" xmlns=").context(tr!("无法生成 SVG 画布"))?;
    ensure!(
        svg.starts_with("<svg ") && !svg[..namespaces].contains('>'),
        tr!("SVG 根元素不完整")
    );
    svg.replace_range(
        ..namespaces,
        &format!(
            r#"<svg width="{w}" height="{h}" viewBox="0 0 {} {}" preserveAspectRatio="none""#,
            native.width(),
            native.height()
        ),
    );
    ensure!(
        svg.len() <= 32 << 20,
        tr!("转换后的 SVG 超过 32 MB，请选择其他格式")
    );
    Ok(svg.into_bytes())
}
pub(crate) fn render_tree(
    tree: &usvg::Tree,
    size: Option<(u32, u32)>,
    part: Option<((u32, u32), crate::edit::Rect)>,
) -> Result<RgbaImage> {
    let native = tree.size();
    let (w, h) = size.unwrap_or_else(|| {
        (
            native.width().round().max(1.) as u32,
            native.height().round().max(1.) as u32,
        )
    });
    if size.is_none() {
        import_size((w, h))?;
    } else {
        check_size((w, h))?;
    }
    let mut pixmap = tiny_skia::Pixmap::new(w, h).context(tr!("无法建立 SVG 画布"))?;
    let transform = if let Some(((sw, sh), r)) = part {
        let sx = w as f32 / r.w as f32;
        let sy = h as f32 / r.h as f32;
        tiny_skia::Transform::from_row(
            sx * sw as f32 / native.width(),
            0.,
            0.,
            sy * sh as f32 / native.height(),
            -(r.x as f32) * sx,
            -(r.y as f32) * sy,
        )
    } else {
        tiny_skia::Transform::from_scale(w as f32 / native.width(), h as f32 / native.height())
    };
    resvg::render(tree, transform, &mut pixmap.as_mut());
    let mut pixels = pixmap.take();
    unpremultiply(&mut pixels);
    RgbaImage::from_raw(w, h, pixels).context(tr!("SVG 渲染失败"))
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Format {
    Png,
    Jpeg,
    WebP,
    Svg,
    Svgz,
    Bmp,
    Tiff,
    #[cfg(target_os = "macos")]
    Heic,
    Ico,
    Icns,
    Pdf,
}
impl Format {
    pub fn supports_density(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Tiff)
    }
    pub fn uses_matte(self) -> bool {
        match self {
            Self::Jpeg | Self::Bmp => true,
            #[cfg(target_os = "macos")]
            Self::Heic => true,
            _ => false,
        }
    }
    pub fn quality_control(self) -> bool {
        match self {
            Self::Jpeg => true,
            #[cfg(target_os = "macos")]
            Self::Heic => true,
            _ => false,
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
            Self::Svg => "svg",
            Self::Svgz => "svgz",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            #[cfg(target_os = "macos")]
            Self::Heic => "heic",
            Self::Ico => "ico",
            Self::Icns => "icns",
            Self::Pdf => "pdf",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub format: Format,
    pub dpi: Option<u16>,
    pub png: crate::indexed::PngMode,
    pub palette_size: usize,
    pub quality: u8,
    pub lossy_webp: bool,
    pub retain_vectors: bool,
    #[serde(default)]
    pub current_color: bool,
    #[serde(default)]
    pub clear_hidden: bool,
    pub limit_kib: Option<u32>,
    pub allow_shrink: bool,
    // Keep indexed caps separate so changing formats (or loading a previous
    // recipe with stale JPEG options) cannot silently downsize a PNG.
    #[serde(default)]
    pub png_limit_kib: Option<u32>,
    #[serde(default)]
    pub png_allow_shrink: bool,
    pub icon_set: bool,
    pub matte: [u8; 3],
    pub trace: Trace,
    pub pdf: crate::pdf::Book,
}

impl Default for Export {
    fn default() -> Self {
        Self {
            format: Format::Png,
            dpi: None,
            png: Default::default(),
            palette_size: 256,
            quality: 90,
            lossy_webp: false,
            retain_vectors: true,
            current_color: false,
            clear_hidden: false,
            limit_kib: None,
            allow_shrink: false,
            png_limit_kib: None,
            png_allow_shrink: false,
            icon_set: true,
            matte: [255; 3],
            trace: Trace::default(),
            pdf: Default::default(),
        }
    }
}

mod trace;
pub use trace::{Contour, MonoSource, Trace, TraceCache, TraceMode};

pub struct Encoded {
    pub data: Vec<u8>,
    pub compression: Option<crate::compress::CompressionInfo>,
}
impl Encoded {
    /// Extract one actual entry from a generated icon bundle. Saving still
    /// uses the original byte buffer regardless of which entry is visible.
    pub fn icon(&self, side: u32) -> Result<Source> {
        if self.data.starts_with(b"icns") {
            icons::decode(&self.data, Some(side))
        } else {
            icons::ico_size(&self.data, side)
        }
    }
    pub fn summary(&self) -> String {
        let size = format!("{:.1} KB", self.data.len() as f64 / 1024.);
        match self.compression {
            Some(info) => format!(
                "{} × {}  ·  {}  ·  {size}",
                info.size.0, info.size.1, info.setting
            ),
            None => size,
        }
    }
}
impl Export {
    pub fn preview(self, src: &Source) -> Result<(Encoded, Source)> {
        self.preview_cached(src, &mut TraceCache::default())
    }
    pub fn preview_cached(self, src: &Source, cache: &mut TraceCache) -> Result<(Encoded, Source)> {
        Ok(if self.format == Format::Pdf {
            let (data, pixels) = self.pdf.preview(&src.pixels)?;
            (
                Encoded {
                    data,
                    compression: None,
                },
                Source {
                    pixels: Arc::new(pixels),
                    svg: None,
                },
            )
        } else {
            let bytes = if self.format.is_svg() && !(self.retain_vectors && src.svg.is_some()) {
                Encoded {
                    data: self.pack_svg(self.trace.run_cached(&src.pixels, cache)?, false)?,
                    compression: None,
                }
            } else {
                *cache = TraceCache::default();
                self.encode_source(src)?
            };
            let image = decode(bytes.data.clone(), self.format.is_svg())?;
            (bytes, image)
        })
    }
    pub(crate) fn density(&self) -> Result<Option<u16>> {
        if !self.format.supports_density() {
            return Ok(None);
        }
        ensure!(
            self.dpi.is_none_or(|x| (1..=2400).contains(&x)),
            tr!("请将打印分辨率设为 1 到 2400 DPI")
        );
        Ok(self.dpi)
    }
    pub fn supports_cleanup(&self) -> bool {
        matches!(
            self.format,
            Format::Png | Format::Tiff | Format::Icns | Format::Ico
        ) || self.format == Format::WebP && !self.lossy_webp
    }
    pub fn supports_limit(&self) -> bool {
        self.format == Format::Jpeg
            || self.format == Format::WebP && self.lossy_webp
            || self.format == Format::Png && self.png == crate::indexed::PngMode::Indexed
    }
    pub fn limit(&self) -> Option<u32> {
        if !self.supports_limit() {
            None
        } else if self.format == Format::Png {
            self.png_limit_kib
        } else {
            self.limit_kib
        }
    }
    pub fn set_limit(&mut self, value: Option<u32>) {
        if self.format == Format::Png {
            self.png_limit_kib = value;
        } else {
            self.limit_kib = value;
        }
    }
    pub fn may_shrink(&self) -> bool {
        self.limit().is_some()
            && if self.format == Format::Png {
                self.png_allow_shrink
            } else {
                self.allow_shrink
            }
    }
    pub fn toggle_shrink(&mut self) {
        let flag = if self.format == Format::Png {
            &mut self.png_allow_shrink
        } else {
            &mut self.allow_shrink
        };
        *flag = !*flag;
    }
    pub fn quality_control(&self) -> bool {
        self.format == Format::WebP && self.lossy_webp || self.format.quality_control()
    }

    pub fn encode_source(self, source: &Source) -> Result<Encoded> {
        if self.format == Format::Icns || self.format == Format::Ico && self.icon_set {
            return Ok(Encoded {
                data: icons::encode(
                    self.format,
                    &source.pixels,
                    source.svg.as_ref().map(|v| v.as_slice()),
                    self.clear_hidden,
                )?,
                compression: None,
            });
        }
        if self.format.is_svg()
            && self.retain_vectors
            && let Some(bytes) = &source.svg
        {
            return Ok(Encoded {
                data: self.pack_svg(vector_copy(bytes, source.pixels.dimensions())?, true)?,
                compression: None,
            });
        }
        self.encode_detailed(&source.pixels)
    }
    pub fn encode_detailed(self, img: &RgbaImage) -> Result<Encoded> {
        if self.supports_limit() {
            check_size(img.dimensions())?;
            crate::compress::capped(self.clean(img, &mut RgbaImage::default()), self)
        } else {
            Ok(Encoded {
                data: self.encode(img)?,
                compression: None,
            })
        }
    }
    fn clean<'a>(&self, img: &'a RgbaImage, cleaned: &'a mut RgbaImage) -> &'a RgbaImage {
        if self.clear_hidden
            && self.supports_cleanup()
            && img
                .as_chunks::<4>()
                .0
                .iter()
                .any(|&[r, g, b, a]| a == 0 && r | g | b != 0)
        {
            *cleaned = img.clone();
            clear_hidden(cleaned);
            cleaned
        } else {
            img
        }
    }
    pub fn encode(self, img: &RgbaImage) -> Result<Vec<u8>> {
        use image::ImageFormat as F;
        check_size(img.dimensions())?;
        let mut out = Cursor::new(Vec::new());
        if self.format == Format::Icns || self.format == Format::Ico && self.icon_set {
            return icons::encode(self.format, img, None, self.clear_hidden);
        }
        let mut cleaned = RgbaImage::default();
        let img = self.clean(img, &mut cleaned);
        match self.format {
            Format::Png if self.supports_limit() => {
                return Ok(crate::compress::capped(img, self)?.data);
            }

            #[cfg(target_os = "macos")]
            Format::Heic => return crate::apple::heic(img, self.matte, self.quality),
            Format::Pdf => return self.pdf.single(img),
            Format::Svg | Format::Svgz => return self.pack_svg(self.trace.run(img)?, false),
            Format::WebP if !self.lossy_webp => img.write_to(&mut out, F::WebP)?,
            Format::Jpeg | Format::WebP => {
                return Ok(crate::compress::capped(img, self)?.data);
            }

            Format::Png => {
                return crate::indexed::with_density(
                    img,
                    self.png,
                    self.palette_size,
                    self.density()?,
                );
            }

            Format::Bmp => flatten(img, self.matte).write_to(&mut out, F::Bmp)?,
            Format::Tiff => {
                use tiff::{
                    encoder::{Rational, TiffEncoder, colortype::RGBA8},
                    tags::{ResolutionUnit, Tag},
                };
                let mut encoder = TiffEncoder::new(&mut out)?;
                let mut frame = encoder.new_image::<RGBA8>(img.width(), img.height())?;
                frame.encoder().write_tag(Tag::ExtraSamples, &[2u16][..])?;
                if let Some(dpi) = self.density()? {
                    frame.resolution(
                        ResolutionUnit::Inch,
                        Rational {
                            n: dpi as u32,
                            d: 1,
                        },
                    );
                }
                frame.write_data(img.as_raw())?;
            }
            Format::Icns => unreachable!("handled by the icon encoder above"),
            Format::Ico => {
                ensure!(
                    img.width() <= 256 && img.height() <= 256,
                    tr!("ICO 最大尺寸为 256 × 256")
                );
                img.write_to(&mut out, F::Ico)?;
            }
        }
        Ok(out.into_inner())
    }
}

pub(crate) fn clear_hidden(img: &mut RgbaImage) {
    for pixel in img.as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            *pixel = [0; 4]
        }
    }
}

fn prepared_file(dir: &Path, data: &[u8]) -> Result<tempfile::NamedTempFile> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    Ok(file)
}
/// Publish a single prepared file without replacing an existing entry, including
/// broken symlinks. A racing writer can win a name but cannot replace our data.
pub fn save_numbered(
    dir: &Path,
    stem: &str,
    format: Format,
    data: &[u8],
) -> Result<std::path::PathBuf> {
    ensure!(
        !stem.is_empty() && Path::new(stem).file_name() == Some(stem.as_ref()),
        tr!("无效的输出文件名")
    );
    let mut file = prepared_file(dir, data)?;
    for n in 1..=9999 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let path = dir.join(format!("{stem}{suffix}.{}", format.ext()));
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!(tr!("同名文件过多"))
}

pub fn save(path: &Path, data: &[u8], overwrite: bool) -> Result<()> {
    let file = prepared_file(path.parent().unwrap_or(Path::new(".")), data)?;
    if overwrite {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

pub(crate) fn unpremultiply(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for v in &mut p[..3] {
                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

pub(crate) fn create_folder(root: &Path, name: &str, kind: &str) -> Result<std::path::PathBuf> {
    ensure!(root.is_dir(), tr!("请选择有效的输出文件夹"));
    let base = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Pico");
    let base = base.chars().take(48).collect::<String>();
    for n in 1..=9999 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let folder = root.join(format!("{base}-{kind}{suffix}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).context(tr!("无法创建输出文件夹")),
        }
    }
    anyhow::bail!(tr!("同名文件夹过多，请更换导出位置"))
}

/// Report only completed files. Cancellation before the first completed
/// encode creates nothing. A later stop keeps the completed, numbered prefix.
pub(crate) fn save_series<T>(
    root: &Path,
    name: &str,
    kind: &str,
    items: impl IntoIterator<Item = T>,
    mut progress: impl FnMut(usize) -> bool,
    mut encode: impl FnMut(T) -> Result<(String, Vec<u8>)>,
) -> Result<(std::path::PathBuf, usize)> {
    let mut folder = None;
    let mut count = 0;
    for item in items {
        if !progress(count) {
            break;
        }
        let (leaf, bytes) =
            encode(item).with_context(|| trf!("{kind}处理失败，已导出 {count} 张"))?;
        ensure!(
            Path::new(&leaf).file_name() == Some(leaf.as_ref()),
            tr!("无效的文件名")
        );
        if !progress(count) {
            break;
        }
        let dir = match &folder {
            Some(dir) => dir,
            None => folder.insert(create_folder(root, name, kind)?),
        };
        save(&dir.join(&leaf), &bytes, false)
            .with_context(|| trf!("写入 {leaf} 失败，已导出 {count} 张至 {}", dir.display()))?;
        count += 1;
    }
    Ok((folder.context(tr!("已停止导出"))?, count))
}
