//! Container entries use independent renders of the original source. Small
//! standard-resolution slots carry four channels of planar ARGB data.
//! Repeated physical sizes (32, 256, 512) share the same render.
use super::*;
use image::codecs::ico::{IcoEncoder, IcoFrame};

const MAC: [(&[u8; 4], u32); 10] = [
    (b"ic04", 16),
    (b"ic05", 32),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic13", 256),
    (b"ic09", 512),
    (b"ic14", 512),
    (b"ic10", 1024),
];

fn draw(img: &RgbaImage, tree: Option<&usvg::Tree>, side: u32) -> Result<RgbaImage> {
    let (w, h) = img.dimensions();
    let fit = |x: u32| ((x * side + w.max(h) / 2) / w.max(h)).max(1);
    let dim = (fit(w), fit(h));
    let scaled = if let Some(tree) = tree {
        render_tree(tree, Some(dim), None)?
    } else {
        crate::edit::resize(img, dim, false)?
    };
    if dim == (side, side) {
        return Ok(scaled);
    }
    let mut canvas = RgbaImage::new(side, side);
    image::imageops::replace(
        &mut canvas,
        &scaled,
        ((side - dim.0) / 2) as i64,
        ((side - dim.1) / 2) as i64,
    );
    Ok(canvas)
}

pub(super) fn encode(
    format: Format,
    img: &RgbaImage,
    svg: Option<&[u8]>,
    clean: bool,
) -> Result<Vec<u8>> {
    check_size(img.dimensions())?;
    let tree = svg.map(svg_tree).transpose()?;
    let icon = |side| -> Result<RgbaImage> {
        let mut pixels = draw(img, tree.as_ref(), side)?;
        if clean {
            clear_hidden(&mut pixels);
        }
        Ok(pixels)
    };
    if format == Format::Ico {
        let mut frames = Vec::new();
        let mut out = Vec::new();
        for side in [16, 24, 32, 48, 64, 128, 256] {
            let canvas = icon(side)?;
            frames.push(IcoFrame::as_png(
                &canvas,
                side,
                side,
                image::ExtendedColorType::Rgba8,
            )?);
        }
        IcoEncoder::new(&mut out).encode_images(&frames)?;
        return Ok(out);
    }
    let mut out = b"icns\0\0\0\0".to_vec();
    let mut last = RgbaImage::new(0, 0);
    let mut png = Vec::new();
    for (kind, side) in MAC {
        if last.width() != side {
            last = icon(side)?;
            png.clear();
        }
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(&[0; 4]);
        if matches!(kind, b"ic04" | b"ic05") {
            // Store straight RGB, as emitted by iconutil and read by ImageIO.
            // Literal packets are bounded to 128 samples in ICNS RLE.
            out.extend_from_slice(b"ARGB");
            for c in [3, 0, 1, 2] {
                for packet in last.as_chunks::<4>().0.chunks(128) {
                    out.push((packet.len() - 1) as u8);
                    out.extend(packet.iter().map(|p| p[c]));
                }
            }
        } else {
            if png.is_empty() {
                png = Export::default().encode(&last)?;
            }
            out.extend_from_slice(&png);
        }
        let length = (out.len() - start) as u32;
        out[start + 4..start + 8].copy_from_slice(&length.to_be_bytes());
    }
    let length = out.len() as u32;
    out[4..8].copy_from_slice(&length.to_be_bytes());
    Ok(out)
}

fn read_argb(mut encoded: &[u8], side: u32) -> Result<RgbaImage> {
    let mut img = RgbaImage::new(side, side);
    let pixels = img.as_chunks_mut::<4>().0;
    for c in [3, 0, 1, 2] {
        let mut at = 0;
        while at < pixels.len() {
            let (&tag, tail) = encoded.split_first().context(tr!("ICNS 颜色通道不完整"))?;
            if tag < 128 {
                let count = tag as usize + 1;
                ensure!(
                    at + count <= pixels.len() && tail.len() >= count,
                    tr!("ICNS 通道长度错误")
                );
                for (pixel, &value) in pixels[at..at + count].iter_mut().zip(tail) {
                    pixel[c] = value;
                }
                at += count;
                encoded = &tail[count..];
            } else {
                let count = tag as usize - 125;
                ensure!(
                    at + count <= pixels.len() && !tail.is_empty(),
                    tr!("ICNS 重复段长度错误")
                );
                for pixel in &mut pixels[at..at + count] {
                    pixel[c] = tail[0];
                }
                at += count;
                encoded = &tail[1..];
            }
        }
    }
    Ok(img)
}

fn length(b: &[u8]) -> Result<usize> {
    let field = b.get(4..8).context(tr!("ICNS 头部不完整"))?;
    Ok(u32::from_be_bytes(field.try_into()?) as usize)
}
pub(super) fn ico_size(bytes: &[u8], side: u32) -> Result<Source> {
    ensure!(
        bytes.len() >= 6 && bytes.starts_with(&[0, 0, 1, 0]),
        tr!("无效 ICO 文件")
    );
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let directory = bytes
        .get(6..6 + 16 * count)
        .context(tr!("ICO 目录不完整"))?;
    for record in directory.as_chunks::<16>().0 {
        let edge = |n: u8| if n == 0 { 256 } else { n as u32 };
        if edge(record[0]) != side || edge(record[1]) != side {
            continue;
        }
        let len = u32::from_le_bytes(record[8..12].try_into()?) as usize;
        let pos = u32::from_le_bytes(record[12..16].try_into()?) as usize;
        let data = bytes
            .get(pos..pos.saturating_add(len))
            .context(tr!("ICO 内容不完整"))?;
        return decode_png(data, side);
    }
    anyhow::bail!(tr!("未找到对应尺寸的图标"))
}

pub(super) fn decode(bytes: &[u8], wanted: Option<u32>) -> Result<Source> {
    ensure!(bytes.starts_with(b"icns"), tr!("无效 ICNS 文件"));
    ensure!(length(bytes)? == bytes.len(), tr!("ICNS 文件长度不匹配"));
    let mut tail = &bytes[8..];
    let mut best = None;
    let mut count = 0;
    while !tail.is_empty() {
        count += 1;
        ensure!(count <= 512, tr!("ICNS 条目过多"));
        let n = length(tail)?;
        ensure!(n >= 8 && n <= tail.len(), tr!("ICNS 条目长度无效"));
        let data = &tail[8..n];
        let side = match &tail[..4] {
            b"icp4" => 16,
            b"icp5" => 32,
            b"icp6" => 64,
            tag => MAC.iter().find(|(t, _)| tag == *t).map_or(0, |(_, n)| *n),
        };
        if side > 0
            && wanted.is_none_or(|edge| edge == side)
            && best.is_none_or(|(size, _)| side > size)
            && (data.starts_with(b"\x89PNG\r\n\x1a\n") || data.starts_with(b"ARGB"))
        {
            best = Some((side, data));
        }
        tail = &tail[n..];
    }
    let (side, data) = best.context(tr!("此 ICNS 没有支持的 PNG 或 ARGB 图标"))?;
    if let Some(raw) = data.strip_prefix(b"ARGB") {
        return Ok(Source {
            pixels: Arc::new(read_argb(raw, side)?),
            svg: None,
        });
    }
    decode_png(data, side)
}

fn decode_png(data: &[u8], side: u32) -> Result<Source> {
    ensure!(
        data.starts_with(b"\x89PNG\r\n\x1a\n"),
        tr!("图标未使用 PNG 编码")
    );
    let dim =
        ImageReader::with_format(Cursor::new(data), image::ImageFormat::Png).into_dimensions()?;
    ensure!(dim == (side, side), tr!("图标尺寸与条目不一致"));
    super::decode(data.to_vec(), false)
}
