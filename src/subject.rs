//! Optional, on-device subject segmentation. Convert Vision's keep mask to
//! Pico's background selection, at the resolution of the original document.
use crate::{
    collage::scaled,
    edit::{check_size, resize},
};
use anyhow::{Result, bail, ensure};
use image::{
    GrayImage, RgbaImage,
    imageops::{self, FilterType},
};

use std::{ffi::c_void, sync::Arc};
type Push = unsafe extern "C" fn(*mut c_void, *const u8, usize, usize) -> i32;
unsafe extern "C" {
    fn pico_document(rgba: *const u8, w: usize, h: usize, out: *mut f64) -> i32;
    fn pico_subject(
        rgba: *const u8,
        w: usize,
        h: usize,
        out: *mut u8,
        scratch: *mut u8,
        context: *mut c_void,
        add: Option<Push>,
    ) -> i32;
}

pub fn background(src: &RgbaImage) -> Result<GrayImage> {
    segment(src, None).map(|(mask, _)| mask)
}

#[derive(Debug)]
struct Layer {
    x: u32,
    y: u32,
    alpha: GrayImage,
}
/// The all-subject mask is the native joint result. Individual mattes are
/// stored only over their occupied bounds, at the resolution used by Vision.
pub struct Subjects {
    pub all: Arc<GrayImage>,
    low: (u32, u32),
    layers: Vec<Layer>,
}
impl Subjects {
    pub fn detect(src: &RgbaImage) -> Result<Self> {
        let mut layers = Vec::new();
        let (all, low) = segment(src, Some(&mut layers))?;
        layers.sort_by_key(|v| (v.x + v.alpha.width() / 2, v.y));
        Ok(Self {
            all: Arc::new(all),
            low,
            layers,
        })
    }
    pub fn count(&self) -> usize {
        self.layers.len()
    }
    pub fn full(&self) -> u16 {
        (1 << self.count()) - 1
    }
    pub fn background(&self, which: u16) -> Result<Arc<GrayImage>> {
        if which == self.full() {
            return Ok(self.all.clone());
        }
        ensure!(
            which != 0 && which & !self.full() == 0,
            tr!("请至少保留一个主体")
        );
        let mut keep = GrayImage::new(self.low.0, self.low.1);
        for (i, layer) in self.layers.iter().enumerate() {
            if which & (1 << i) == 0 {
                continue;
            }
            for (j, row) in layer.alpha.rows().enumerate() {
                let offset = (layer.y as usize + j) * self.low.0 as usize + layer.x as usize;
                for (v, q) in keep.as_mut()[offset..].iter_mut().zip(row) {
                    *v = (*v).max(q[0]);
                }
            }
        }
        imageops::invert(&mut keep);
        let (w, h) = self.all.dimensions();
        if keep.dimensions() != (w, h) {
            keep = imageops::resize(&keep, w, h, FilterType::Triangle);
        }
        Ok(Arc::new(keep))
    }
    /// Export individual silhouettes. Brush corrections on a group cannot
    /// be attributed to a single instance, so only edge parameters transfer.
    pub fn save(
        &self,
        src: &RgbaImage,
        selected: u16,
        edges: crate::mask::Key,
        root: &std::path::Path,
        name: &str,
    ) -> Result<(std::path::PathBuf, usize)> {
        self.save_with_progress(src, selected, edges, root, name, |_| true)
    }
    pub fn save_with_progress(
        &self,
        src: &RgbaImage,
        selected: u16,
        edges: crate::mask::Key,
        root: &std::path::Path,
        name: &str,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<(std::path::PathBuf, usize)> {
        use crate::{
            files,
            refine::{Refinement, Seed},
        };
        use anyhow::Context;
        ensure!(
            self.all.dimensions() == src.dimensions(),
            tr!("主体与画布尺寸不一致")
        );
        ensure!(
            selected != 0 && selected & !self.full() == 0,
            tr!("请先选择主体")
        );
        let key = crate::mask::Key {
            target: None,
            radius: edges.radius,
            specks: edges.specks,
            holes: edges.holes,
            decontaminate: edges.decontaminate,
            fringe: edges.fringe,
            grow: edges.grow,
            feather: edges.feather,
            align: edges.align,
            ..Default::default()
        };
        let ids = (0..self.count()).filter(|i| selected & (1 << i) != 0);
        files::save_series(root, name, tr!("主体"), ids, progress, |i| {
            let selection = Refinement {
                seed: Seed::Subject(self.background(1 << i)?),
                ..Default::default()
            };
            let pixels = key.refined(src, &selection, false)?;
            let bounds = crate::trim::Trim::scan(&pixels, false)?
                .selection()
                .context(tr!("主体完全透明"))?;
            let mut cut = bounds.crop(&pixels)?;
            for pixel in cut.pixels_mut() {
                if pixel[3] == 0 {
                    pixel.0 = [0; 4];
                }
            }
            let data = files::Export::default().encode(&cut)?;
            Ok((format!("{:02}.png", i + 1), data))
        })
    }
    pub fn hit(&self, x: u32, y: u32) -> Option<usize> {
        let (w, h) = self.all.dimensions();
        if x >= w || y >= h {
            return None;
        }
        let x = (x * 2 + 1) * self.low.0 / (2 * w);
        let y = (y * 2 + 1) * self.low.1 / (2 * h);
        self.layers
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let pixel = v
                    .alpha
                    .get_pixel_checked(x.checked_sub(v.x)?, y.checked_sub(v.y)?)?;
                (pixel[0] > 32).then_some((pixel[0], i))
            })
            .max()
            .map(|(_, i)| i)
    }
}

unsafe extern "C" fn push(context: *mut c_void, data: *const u8, w: usize, h: usize) -> i32 {
    // SAFETY: the bridge invokes us serially, borrows only scratch for
    // this call, and forwards the original validated dimensions.
    let layers = unsafe { &mut *context.cast::<Vec<Layer>>() };
    let bytes = unsafe { std::slice::from_raw_parts(data, w * h) };
    let (mut x, mut y, mut right, mut bottom) = (w, h, 0, 0);
    for (i, row) in bytes.chunks_exact(w).enumerate() {
        if let Some(left) = row.iter().position(|v| *v != 0) {
            x = x.min(left);
            y = y.min(i);
            right = right.max(row.iter().rposition(|v| *v != 0).unwrap() + 1);
            bottom = i + 1;
        }
    }
    if right == 0 || layers.len() >= 12 {
        return 0;
    }
    let size = (right - x) * (bottom - y);
    if size + layers.iter().map(|v| v.alpha.len()).sum::<usize>() > 64 << 20 {
        return 0;
    }
    let mut alpha = GrayImage::new((right - x) as u32, (bottom - y) as u32);
    for (dst, row) in alpha
        .as_mut()
        .chunks_exact_mut(right - x)
        .zip(bytes[y * w..].chunks_exact(w))
    {
        dst.copy_from_slice(&row[x..right]);
    }
    layers.push(Layer {
        x: x as u32,
        y: y as u32,
        alpha,
    });
    1
}

fn segment(
    src: &RgbaImage,
    mut layers: Option<&mut Vec<Layer>>,
) -> Result<(GrayImage, (u32, u32))> {
    check_size(src.dimensions())?;
    let (w, h) = src.dimensions();
    let edge = w.max(h);
    let small;
    let img = if edge > 4096 {
        small = resize(src, (scaled(w, 4096, edge), scaled(h, 4096, edge)), false)?;
        &small
    } else {
        src
    };
    let (a, b) = img.dimensions();
    ensure!(a.min(b) >= 16, tr!("图片太小，请使用取色抠图"));
    let mut mask = GrayImage::new(a, b);
    let mut scratch = layers.as_ref().map(|_| GrayImage::new(a, b));
    let context = layers
        .as_deref_mut()
        .map_or(std::ptr::null_mut(), |v| std::ptr::from_mut(v).cast());
    // SAFETY: validated contiguous RGBA8 and Luma8 buffers with identical
    // dimensions. Pointers remain valid until the synchronous bridge returns.
    match unsafe {
        pico_subject(
            img.as_ptr(),
            a as usize,
            b as usize,
            mask.as_mut_ptr(),
            scratch
                .as_mut()
                .map_or(std::ptr::null_mut(), |v| v.as_mut_ptr()),
            context,
            Some(push),
        )
    } {
        8 => {
            if let Some(layers) = layers {
                layers.clear()
            }
        }
        0 => {}
        1 => bail!(tr!("主体抠图需要 macOS 14 或更新版本")),
        4 => bail!(tr!("未识别出主体，请尝试取色或手动涂选")),
        n => bail!(trf!("系统主体抠图暂不可用（{n}），请尝试取色或手动涂选")),
    }
    ensure!(
        mask.iter().any(|v| *v > 32) && mask.iter().any(|v| *v < 224),
        tr!("未识别出清晰的主体")
    );
    imageops::invert(&mut mask);
    if (a, b) != (w, h) {
        mask = imageops::resize(&mask, w, h, FilterType::Triangle);
    }
    Ok((mask, (a, b)))
}

pub fn page(src: &RgbaImage) -> Result<crate::geometry::Corners> {
    use crate::geometry::{Aspect, Warp};
    let (w, h) = src.dimensions();
    check_size((w, h))?;
    ensure!(w.min(h) >= 16, tr!("图片太小，请手动拖动四角"));
    let edge = w.max(h);
    let small;
    let image = if edge > 2048 {
        small = resize(src, (scaled(w, 2048, edge), scaled(h, 2048, edge)), false)?;
        &small
    } else {
        src
    };
    let mut corners = [[0.; 2]; 4];
    // SAFETY: The bridge reads a packed RGBA8 buffer and writes eight doubles
    // to the contiguous nested array. Neither pointer escapes the call.
    let status = unsafe {
        pico_document(
            image.as_ptr(),
            image.width() as usize,
            image.height() as usize,
            corners.as_mut_ptr().cast(),
        )
    };
    ensure!(status == 0, tr!("没有找到完整的纸张，请手动拖动四角"));
    let q = corners.map(|[x, y]| {
        (
            ((x * w as f64).round() as u32).min(w),
            ((y * h as f64).round() as u32).min(h),
        )
    });
    Warp::Deskew(q, Aspect::Auto, 0).size((w, h))?;
    Ok(q)
}
