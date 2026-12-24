//! Local PDF rasterization via Quartz. Only immutable bytes cross task
//! boundaries. Each render owns its document and bitmap context.
use crate::{
    edit::{Rect, check_size},
    files::{self, Export, Format},
};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGPDFBox, CGPDFDocument as Doc, CGPDFPage as Page, kCGColorSpaceSRGB,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct Pdf {
    data: Arc<Vec<u8>>,
    count: usize,
    region: Option<Region>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub dpi: u32,
    pub transparent: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            dpi: 144,
            transparent: false,
        }
    }
}

/// Store both edges in the original page coordinate space. Project from
/// that page each time, never from another rounded page or a thumbnail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    reference: (u32, u32),
    rect: Rect,
}
impl Region {
    pub fn new(rect: Rect, reference: (u32, u32)) -> Option<Self> {
        (rect.w > 0
            && rect.h > 0
            && rect.x.checked_add(rect.w)? <= reference.0
            && rect.y.checked_add(rect.h)? <= reference.1)
            .then_some(Self { rect, reference })
    }
    pub fn reference(self) -> (u32, u32) {
        self.reference
    }
    pub fn project(self, (w, h): (u32, u32)) -> Rect {
        let edge = |a: u32, len: u32, original: u32, new: u32| {
            let project =
                |v: u32| ((v as u64 * new as u64 + original as u64 / 2) / original as u64) as u32;
            let start = project(a).min(new.saturating_sub(1));
            (start, project(a + len).saturating_sub(start).max(1))
        };
        let r = self.rect;
        let (x, w) = edge(r.x, r.w, self.reference.0, w);
        let (y, h) = edge(r.y, r.h, self.reference.1, h);
        Rect { x, y, w, h }
    }
}
fn area(region: Option<Region>, size: (u32, u32)) -> Rect {
    region.map_or_else(|| Rect::full(size), |r| r.project(size))
}

pub struct Preview {
    pub image: RgbaImage,
    pub size: (u32, u32),
}

fn document(bytes: &[u8]) -> Result<CFRetained<Doc>> {
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data)).context(tr!("无法读取 PDF 数据"))?;
    let doc = Doc::with_provider(Some(&provider)).context(tr!("PDF 文件损坏或格式不受支持"))?;
    ensure!(
        !Doc::is_encrypted(Some(&doc)) && Doc::allows_copying(Some(&doc)),
        tr!("此 PDF 已加密或不允许复制，未导入")
    );
    Ok(doc)
}
impl Pdf {
    pub fn open(path: &Path) -> Result<Self> {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self::from_data(crate::files::read_bytes(path, 256)?, name)
    }
    pub fn from_data(data: Vec<u8>, name: String) -> Result<Self> {
        ensure!(data.len() <= 256 << 20, tr!("PDF 超过 256 MB"));
        let doc = document(&data)?;
        let count = Doc::number_of_pages(Some(&doc));
        ensure!((1..=999999).contains(&count), tr!("PDF 页数异常"));
        Ok(Self {
            data: Arc::new(data),
            count,
            region: None,
            name,
        })
    }
    pub fn with_region(mut self, region: Option<Region>) -> Self {
        self.region = region;
        self
    }
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn page(&self, index: usize, options: Options, preview: bool) -> Result<Preview> {
        ensure!((1..=self.count).contains(&index), tr!("无效页码"));
        let doc = document(&self.data)?;
        render(&doc, index, options, preview, self.region)
    }
    pub fn export(
        &self,
        root: &Path,
        pages: std::ops::RangeInclusive<usize>,
        options: Options,
        format: Format,
        mut keep_going: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        ensure!(
            !pages.is_empty() && *pages.start() >= 1 && *pages.end() <= self.count,
            tr!("请选择有效的页码范围")
        );
        ensure!(
            matches!(format, Format::Png | Format::Jpeg | Format::WebP),
            tr!("不支持此输出格式")
        );
        let doc = document(&self.data)?;
        // Check every requested page before writing any file. A mixed-size
        // document should not fail half way due to a known dimension limit.
        for i in pages.clone() {
            if i % 32 == 0 {
                ensure!(keep_going(0), tr!("已停止检查页面"));
            }
            let (_, w, h) =
                page_info(&doc, i, options).with_context(|| trf!("第 {i} 页读取失败"))?;
            let full = dimensions(w, h, options.dpi as f64 / 72.);
            ensure!(
                full.0.max(full.1) <= 1_000_000,
                trf!("第 {i} 页过大，请降低分辨率")
            );
            let r = area(self.region, full);
            check_size((r.w, r.h)).with_context(|| trf!("第 {i} 页过大，请降低分辨率"))?;
        }
        let cfg = Export {
            format,
            dpi: Some(options.dpi as u16),
            ..Default::default()
        };
        let mut folder = None;
        let mut count = 0;
        for i in pages {
            if !keep_going(count) {
                break;
            }
            let page = render(&doc, i, options, false, self.region)
                .with_context(|| trf!("第 {i} 页无法转换，已导出 {count} 页"))?;
            let data = cfg.encode(&page.image)?;
            if folder.is_none() {
                folder = Some(files::create_folder(
                    root,
                    &format!("{}.pdf", self.name),
                    tr!("页面"),
                )?);
            }
            let file = folder
                .as_ref()
                .unwrap()
                .join(format!("{i:03}.{}", format.ext()));
            files::save(&file, &data, false)
                .with_context(|| trf!("第 {i} 页写入失败，已导出 {count} 页"))?;
            count += 1;
        }
        Ok((folder.context(tr!("未导出页面"))?, count))
    }
}

fn render(
    doc: &Doc,
    index: usize,
    options: Options,
    preview: bool,
    region: Option<Region>,
) -> Result<Preview> {
    let (page, w, h) = page_info(doc, index, options)?;
    let crop = CGPDFBox::CropBox;
    let scale = options.dpi as f64 / 72.;
    let full = dimensions(w, h, scale);
    ensure!(
        full.0.max(full.1) <= 1_000_000,
        tr!("页面过大，请降低分辨率")
    );
    let selected = area(region, full);
    let size = (selected.w, selected.h);
    let ratio = if preview {
        (1600. / size.0.max(size.1) as f64).min(1.)
    } else {
        1.
    };
    let (a, b) = dimensions(size.0 as f64, size.1 as f64, ratio);
    check_size((a, b)).context(tr!("页面过大，请降低分辨率"))?;
    let mut pixels = RgbaImage::new(a, b);
    if !options.transparent {
        pixels.fill(255)
    }
    let space =
        CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).context(tr!("sRGB 不可用"))?;
    {
        // SAFETY: the RGBA buffer has b rows of exactly a*4 bytes. The context
        // is released before pixels is moved or read by Rust again.
        let ctx = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                a as usize,
                b as usize,
                8,
                a as usize * 4,
                Some(&space),
                CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .context(tr!("无法创建页面画布"))?;
        let dest = CGRect::new(CGPoint::new(0., 0.), CGSize::new(a as f64, b as f64));
        // Quartz's PDF drawing transform can shrink a page but never
        // enlarges it. Set DPI separately so 96/144/300 dpi fill the bitmap.
        let points = CGRect::new(CGPoint::new(0., 0.), CGSize::new(w, h));
        let transform = Page::drawing_transform(Some(&page), crop, points, 0, false);
        CGContext::clip_to_rect(Some(&ctx), dest);
        // The editor measures from the top left, Quartz from the bottom left.
        // Translate the page so only the selection needs a pixel buffer.
        let sx = a as f64 / size.0 as f64;
        let sy = b as f64 / size.1 as f64;
        CGContext::translate_ctm(
            Some(&ctx),
            -(selected.x as f64) * sx,
            -((full.1 - selected.y - selected.h) as f64) * sy,
        );
        CGContext::scale_ctm(Some(&ctx), full.0 as f64 * sx / w, full.1 as f64 * sy / h);
        CGContext::concat_ctm(Some(&ctx), transform);
        CGContext::draw_pdf_page(Some(&ctx), Some(&page));
    }
    if options.transparent {
        files::unpremultiply(&mut pixels)
    }
    Ok(Preview {
        image: pixels,
        size,
    })
}

fn dimensions(w: f64, h: f64, s: f64) -> (u32, u32) {
    (
        ((w * s).round() as u32).max(1),
        ((h * s).round() as u32).max(1),
    )
}

fn page_info(doc: &Doc, index: usize, options: Options) -> Result<(CFRetained<Page>, f64, f64)> {
    ensure!(
        (36..=600).contains(&options.dpi),
        tr!("分辨率范围为 36 到 600 DPI")
    );
    let page = Doc::page(Some(doc), index).context(tr!("无法读取页面"))?;
    let crop = CGPDFBox::CropBox;
    let area = Page::box_rect(Some(&page), crop);
    let media = Page::box_rect(Some(&page), CGPDFBox::MediaBox);
    let mut w = (area.origin.x + area.size.width).min(media.origin.x + media.size.width)
        - area.origin.x.max(media.origin.x);
    let mut h = (area.origin.y + area.size.height).min(media.origin.y + media.size.height)
        - area.origin.y.max(media.origin.y);
    ensure!(
        area.origin.x.is_finite()
            && area.origin.y.is_finite()
            && w.is_finite()
            && h.is_finite()
            && w > 0.
            && h > 0.,
        tr!("PDF 页面尺寸异常")
    );
    if Page::rotation_angle(Some(&page)).rem_euclid(180) == 90 {
        std::mem::swap(&mut w, &mut h)
    }

    Ok((page, w, h))
}
