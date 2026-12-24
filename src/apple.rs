//! Read HEIF-family files through the system ImageIO decoders.
use crate::edit::check_size;
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbaImage, metadata::Orientation};
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_image_io::{
    CGImageSource, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight,
    kCGImagePropertyPixelWidth,
};

pub(super) fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: No options dictionary. ImageIO retains data for the source lifetime.
    let source =
        unsafe { CGImageSource::with_data(&data, None) }.context(tr!("系统不支持此图片"))?;
    let (index, size, orientation) = primary(&source)?;
    crate::files::import_size(size)?;
    // Ask ImageIO to finish decoding here so failures can be surfaced before drawing.
    let options = CFDictionary::from_slices(
        &[unsafe { objc2_image_io::kCGImageSourceShouldCacheImmediately }],
        &[CFBoolean::new(true)],
    );
    let image = unsafe { source.image_at_index(index, Some(options.as_opaque())) }
        .context(tr!("系统无法解码此照片"))?;
    let pixels = draw(&image)?;
    let mut result = DynamicImage::ImageRgba8(pixels);
    if let Some(op) = Orientation::from_exif(orientation as u8) {
        result.apply_orientation(op)
    }
    Ok(result.into_rgba8())
}

fn primary(source: &CGImageSource) -> Result<(usize, (u32, u32), u32)> {
    ensure!(unsafe { source.count() } > 0, tr!("找不到主图"));
    let index = unsafe { source.primary_image_index() };
    ensure!(index < unsafe { source.count() }, tr!("主图索引异常"));
    let properties =
        unsafe { source.properties_at_index(index, None) }.context(tr!("无法读取照片信息"))?;
    // SAFETY: ImageIO properties have CFString keys and CoreFoundation values.
    // Type-check numeric fields before using them.
    let props = unsafe { properties.cast_unchecked::<CFString, CFType>() };
    let number = |key: &CFString| {
        let value = props.get(key)?;
        u32::try_from(value.downcast_ref::<CFNumber>()?.as_i64()?).ok()
    };
    let (width, height, orientation) = unsafe {
        (
            number(kCGImagePropertyPixelWidth).context(tr!("缺少宽度"))?,
            number(kCGImagePropertyPixelHeight).context(tr!("缺少高度"))?,
            number(kCGImagePropertyOrientation).unwrap_or(1),
        )
    };
    Ok((index, (width, height), orientation))
}
fn draw(image: &CGImage) -> Result<RgbaImage> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    check_size((u32::try_from(w)?, u32::try_from(h)?))?;
    let color = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
        .context(tr!("sRGB 色彩空间不可用"))?;
    let mut pixels = RgbaImage::new(w as u32, h as u32);
    {
        // SAFETY: The buffer has exactly h rows of w*4 bytes. The CGContext
        // is local to this block and is released before pixels is read again.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                w,
                h,
                8,
                w * 4,
                Some(&color),
                CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .context(tr!("无法创建照片缓存"))?;
        let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(w as f64, h as f64));
        CGContext::draw_image(Some(&context), area, Some(image));
    }
    ensure!(
        pixels.pixels().any(|p| p[3] != 0),
        tr!("图像完全透明或系统解码器不可用")
    );
    crate::files::unpremultiply(&mut pixels);
    Ok(pixels)
}

/// Request a downsampled decode from the primary photo, ignoring
/// embedded thumbnails which may depict a different crop or orientation.
pub(super) fn thumbnail(
    path: &std::path::Path,
    edge: u32,
    reduced: bool,
) -> Result<crate::files::Thumbnail> {
    use objc2_core_foundation::CFURL;
    use objc2_image_io::{
        kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
        kCGImageSourceThumbnailMaxPixelSize,
    };
    let url = CFURL::from_file_path(path).context(tr!("路径无效"))?;
    // SAFETY: URL is a local file URL. No untyped source options.
    let source = unsafe { CGImageSource::with_url(&url, None) }.context(tr!("无法读取照片"))?;
    let (index, (w, h), orientation) = primary(&source)?;
    crate::files::check_preview_size((w, h), reduced)?;
    let original = if (5..=8).contains(&orientation) {
        (h, w)
    } else {
        (w, h)
    };
    let maximum = CFNumber::new_i32(edge.min(w.max(h)) as i32);
    let yes = CFBoolean::new(true);
    // SAFETY: ImageIO's two creation flags take CFBoolean values and
    // the pixel limit takes a CFNumber. Transform applies EXIF once.
    let props = CFDictionary::<CFString, CFType>::from_slices(
        &unsafe {
            [
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceCreateThumbnailWithTransform,
                kCGImageSourceThumbnailMaxPixelSize,
            ]
        },
        &[yes, yes, &maximum],
    );
    let image = unsafe { source.thumbnail_at_index(index, Some(props.as_opaque())) }
        .context(tr!("无法读取缩略图"))?;
    let (tw, th) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
    ensure!(
        tw > 0 && th > 0 && tw.max(th) <= edge as usize,
        tr!("缩略图尺寸无效")
    );
    Ok(crate::files::Thumbnail {
        original,
        pixels: draw(&image)?,
    })
}

// Composite against an explicit matte, then tell ImageIO that the fourth
// component is padding. Many HEIC consumers ignore auxiliary alpha planes.
pub(super) fn heic(src: &RgbaImage, matte: [u8; 3], quality: u8) -> Result<Vec<u8>> {
    use objc2_core_foundation::CFMutableData;
    use objc2_core_graphics::CGBitmapContextCreateImage;
    use objc2_image_io::{CGImageDestination, kCGImageDestinationLossyCompressionQuality};
    check_size(src.dimensions())?;
    let (width, height) = src.dimensions();
    let (w, h) = (width as usize, height as usize);
    let mut pixels = src.clone();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if pixel[3] == 255 {
            continue;
        }
        let alpha = pixel[3] as u32;
        for c in 0..3 {
            pixel[c] =
                ((pixel[c] as u32 * alpha + matte[c] as u32 * (255 - alpha) + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let color = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
        .context(tr!("无法创建 sRGB 色彩空间"))?;
    let output = CFMutableData::new(None, 0).context(tr!("无法分配 HEIC 输出"))?;
    {
        // SAFETY: The pixel allocation remains alive and untouched until
        // the context and its image snapshot have both been released.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                w,
                h,
                8,
                w * 4,
                Some(&color),
                CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::NoneSkipLast.0,
            )
        }
        .context(tr!("无法准备 HEIC 图片"))?;
        let image =
            CGBitmapContextCreateImage(Some(&context)).context(tr!("无法生成 HEIC 图像"))?;
        let quality = CFNumber::new_f64(quality.clamp(1, 100) as f64 / 100.);
        let props = CFDictionary::from_slices(
            &[unsafe { kCGImageDestinationLossyCompressionQuality }],
            &[&*quality],
        );
        // SAFETY: This destination owns an exclusive reference to the output
        // until finalization. The dictionary uses ImageIO's CFNumber key.
        let target = unsafe {
            CGImageDestination::with_data(&output, &CFString::from_str("public.heic"), 1, None)
        }
        .context(tr!("本机缺少 HEIC 编码器"))?;
        unsafe { target.add_image(&image, Some(props.as_opaque())) };
        ensure!(
            unsafe { target.finalize() },
            tr!("系统无法编码此 HEIC 图片，请尝试其他尺寸或格式")
        );
    }
    let data = output.to_vec();
    ensure!(data.get(4..8) == Some(b"ftyp"), tr!("HEIC 编码未完成"));
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heic_round_trip_odd_size_orientation_and_matte() {
        let src = RgbaImage::from_fn(271, 181, |x, y| {
            image::Rgba(if x < 80 {
                [3, 6, 123, 0]
            } else if y < 90 {
                [212, 39, 22, 255]
            } else {
                [24, 40, 218, 255]
            })
        });
        let bytes = heic(&src, [240, 231, 183], 95).unwrap();
        let img = decode(&bytes).unwrap();
        assert_eq!(img.dimensions(), src.dimensions());
        for (x, y, color) in [
            (24, 38, [240, 231, 183]),
            (200, 50, [212, 39, 22]),
            (200, 130, [24, 40, 218]),
        ] {
            let p = img[(x, y)];
            assert_eq!(p[3], 255);
            assert!(
                p.0.iter().zip(color).all(|(&a, b)| a.abs_diff(b) < 12),
                "{p:?}"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn native_heic_thumbnail_matches_main_photo() {
    let thumb = thumbnail(std::path::Path::new("tests/data/pico.heic"), 64, false).unwrap();
    assert_eq!(thumb.original, (128, 128));
    assert_eq!(thumb.pixels.dimensions(), (64, 64));
    let sun = thumb.pixels[(27, 25)];
    assert!(sun[0] > 180 && sun[1] < 150 && sun[2] < 120, "{sun:?}");
    assert!(thumb.pixels[(27, 45)][0] < 150);
}
