//! Make a separate copy without common metadata. Do not re-encode pixels.
//! Preserve color profiles, pixel density chunks and required orientation.
//! This is not a general anonymizer: visible content and ICC data remain.
use crate::files::{self, Format};
use anyhow::{Context, Result, bail, ensure};
use image::{ImageFormat, metadata::Orientation};
use std::{io::Read, path::Path};

pub fn supported(name: &str) -> Option<Format> {
    match name {
        "JPEG" => Some(Format::Jpeg),
        "PNG" => Some(Format::Png),
        "WEBP" => Some(Format::WebP),
        _ => None,
    }
}

pub fn write_copy(input: &Path, output: &Path, format: Format) -> Result<(usize, usize)> {
    ensure!(
        !output.exists(),
        tr!("请指定一个新文件，保留原图和已有副本")
    );
    let result = read(input)?;
    ensure!(
        result.format == format,
        tr!("磁盘文件的格式已更改，请重新打开")
    );
    files::save(output, &result.bytes, false)?;
    Ok((result.original, result.bytes.len()))
}

pub struct Cleaned {
    pub original: usize,
    pub format: Format,
    pub bytes: Vec<u8>,
}

pub fn read(input: &Path) -> Result<Cleaned> {
    let mut bytes = vec![];
    std::fs::File::open(input)?
        .take((256 << 20) + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 256 << 20, tr!("文件过大"));
    let (actual, clean) = strip(&bytes)?;
    Ok(Cleaned {
        original: bytes.len(),
        format: actual,
        bytes: clean,
    })
}

pub fn strip(bytes: &[u8]) -> Result<(Format, Vec<u8>)> {
    let format = image::guess_format(bytes)?;
    let mut out = Vec::with_capacity(bytes.len());
    let kind = match format {
        ImageFormat::Jpeg => {
            jpeg(bytes, &mut out)?;
            Format::Jpeg
        }
        ImageFormat::Png => {
            png(bytes, &mut out)?;
            Format::Png
        }
        ImageFormat::WebP => {
            webp(bytes, &mut out)?;
            Format::WebP
        }
        _ => bail!(tr!("仅支持 JPEG、PNG 或 WebP")),
    };
    Ok((kind, out))
}

fn direction(bytes: &[u8]) -> Option<[u8; 26]> {
    let value =
        Orientation::from_exif_chunk(bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes))?.to_exif();
    if value == 1 {
        return None;
    }
    // Little-endian TIFF with a single IFD0 SHORT and no chained directories.
    let mut exif = *b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\0\0\0\0\0\0\0\0";
    exif[18] = value;
    Some(exif)
}
fn take<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (chunk, rest) = data
        .split_at_checked(n)
        .context(tr!("文件不完整或数据长度异常"))?;
    *data = rest;
    Ok(chunk)
}

fn jpeg(mut data: &[u8], out: &mut Vec<u8>) -> Result<()> {
    out.extend(take(&mut data, 2)?);
    let mut seen_scan = false;
    let mut scan = false;
    let mut orientation = false;
    loop {
        if scan {
            // 0xFF00 stuffing and restart markers belong to the entropy stream.
            // Scan until the next segment, including between progressive scans.
            let mut i = 0;
            loop {
                i += data[i..]
                    .iter()
                    .position(|x| *x == 0xff)
                    .context(tr!("JPEG 缺少结束标记"))?;
                let tag = *data.get(i + 1).context(tr!("JPEG 缺少标记"))?;
                if !matches!(tag, 0x00 | 0xd0..=0xd7) {
                    break;
                }
                i += 2;
            }
            out.extend(take(&mut data, i)?);
            scan = false;
        }
        ensure!(take(&mut data, 1)?[0] == 0xff, tr!("无效的 JPEG 标记"));
        let mut marker = take(&mut data, 1)?[0];
        while marker == 0xff {
            marker = take(&mut data, 1)?[0];
        }
        if marker == 0xd9 {
            ensure!(seen_scan, tr!("JPEG 缺少图像数据"));
            out.extend([0xff, marker]);
            return Ok(());
        }
        ensure!(
            !matches!(marker, 0x00 | 0x01 | 0xd0..=0xd8),
            tr!("不支持的 JPEG 分段")
        );
        let n = u16::from_be_bytes(take(&mut data, 2)?.try_into()?) as usize;
        ensure!(n >= 2, tr!("JPEG 分段长度错误"));
        let chunk = take(&mut data, n - 2)?;
        let mut emit = |body: &[u8]| {
            out.extend([0xff, marker]);
            out.extend(((body.len() + 2) as u16).to_be_bytes());
            out.extend_from_slice(body);
        };
        match marker {
            0xe0 if chunk.starts_with(b"JFIF\0") && chunk.len() >= 14 => {
                let mut fixed = [0; 14];
                fixed[..12].copy_from_slice(&chunk[..12]);
                emit(&fixed); // omit embedded preview
            }
            0xe1 if chunk.starts_with(b"Exif\0\0") && !orientation => {
                if let Some(exif) = direction(chunk) {
                    let mut segment = b"Exif\0\0".to_vec();
                    segment.extend(exif);
                    emit(&segment);
                    orientation = true;
                }
            }
            0xe2 if chunk.starts_with(b"ICC_PROFILE\0") => emit(chunk),
            0xe2 if chunk.starts_with(b"MPF\0") => bail!(tr!("含多张图像或增益图，请用普通导出")),
            0xee if chunk.starts_with(b"Adobe") && chunk.len() >= 12 => emit(&chunk[..12]),
            0xe0..=0xef | 0xfe => {}
            _ => {
                emit(chunk);
                if marker == 0xda {
                    seen_scan = true;
                    scan = true
                }
            }
        }
    }
}

fn png(mut data: &[u8], out: &mut Vec<u8>) -> Result<()> {
    out.extend(take(&mut data, 8)?);
    let mut seen = false;
    let mut header = false;
    let mut orientation = false;
    loop {
        let remaining = data;
        let n = u32::from_be_bytes(take(&mut data, 4)?.try_into()?) as usize;
        let kind = take(&mut data, 4)?;
        let chunk = take(&mut data, n)?;
        let crc = u32::from_be_bytes(take(&mut data, 4)?.try_into()?);
        ensure!(
            crc == crc32fast::hash(&remaining[4..n + 8]),
            tr!("PNG 数据校验失败")
        );
        ensure!(header || kind == b"IHDR", tr!("PNG 缺少文件头"));
        match kind {
            b"IHDR" => {
                ensure!(!header && n == 13, tr!("PNG 文件头错误"));
                header = true;
            }
            b"IDAT" => seen = true,
            b"IEND" => {
                ensure!(seen && n == 0, tr!("PNG 没有完整像素数据"));
                out.extend_from_slice(&remaining[..12]);
                return Ok(());
            }
            b"PLTE" | b"tRNS" | b"gAMA" | b"sRGB" | b"cHRM" | b"iCCP" | b"sBIT" | b"bKGD"
            | b"pHYs" | b"cICP" | b"mDCV" | b"cLLI" => {}
            b"acTL" | b"fcTL" | b"fdAT" => bail!(tr!("动图请先取帧")),
            b"eXIf" => {
                if !orientation && let Some(exif) = direction(chunk) {
                    out.extend((exif.len() as u32).to_be_bytes());
                    let pos = out.len();
                    out.extend_from_slice(kind);
                    out.extend(exif);
                    out.extend(crc32fast::hash(&out[pos..]).to_be_bytes());
                    orientation = true;
                }
                continue;
            }
            _ if kind[0].is_ascii_lowercase() => continue,
            _ => bail!(tr!("PNG 包含不支持的数据块")),
        }
        out.extend_from_slice(&remaining[..n + 12]);
    }
}

fn webp(mut data: &[u8], out: &mut Vec<u8>) -> Result<()> {
    let head = take(&mut data, 12)?;
    let len = u32::from_le_bytes(head[4..8].try_into()?) as usize;
    ensure!(len >= 4, tr!("WebP 文件头错误"));
    data = take(&mut data, len - 4)?;
    out.extend_from_slice(head);
    let mut flags = None;
    let mut orientation = None;
    let mut seen = false;
    while !data.is_empty() {
        let kind = take(&mut data, 4)?;
        let n = u32::from_le_bytes(take(&mut data, 4)?.try_into()?) as usize;
        let chunk = take(&mut data, n)?;
        if n % 2 == 1 {
            take(&mut data, 1)?;
        }
        match kind {
            b"VP8X" => {
                ensure!(
                    flags.is_none() && out.len() == 12 && n == 10,
                    tr!("WebP 扩展头错误")
                );
                flags = Some(out.len() + 8);
            }
            b"VP8 " | b"VP8L" => {
                ensure!(!seen && n > 0, tr!("WebP 图像数据异常"));
                seen = true;
            }
            b"ICCP" | b"ALPH" => {}
            b"ANIM" | b"ANMF" => bail!(tr!("动图请先取帧")),
            b"EXIF" => {
                orientation = orientation.or_else(|| direction(chunk));
                continue;
            }
            _ => continue,
        }
        out.extend_from_slice(kind);
        out.extend((n as u32).to_le_bytes());
        out.extend_from_slice(chunk);
        if n % 2 == 1 {
            out.push(0);
        }
    }
    ensure!(seen, tr!("WebP 缺少图片"));
    if let Some(pos) = flags {
        out[pos] &= !(0x08 | 0x04); // EXIF, XMP
        if let Some(exif) = orientation {
            out[pos] |= 0x08;
            out.extend(b"EXIF");
            out.extend((exif.len() as u32).to_le_bytes());
            out.extend(exif);
        }
    }
    let length = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&length.to_le_bytes());
    Ok(())
}
