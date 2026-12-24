//! Animated WebP (RFC 9649 §2.7). Keep one previous frame for the
//! difference rectangle and stream VP8L chunks straight to the temp file.
use super::{Delta, Play};
use anyhow::{Result, ensure};
use image::RgbaImage;
use std::io::{Seek, SeekFrom, Write};

fn le24(out: &mut impl Write, value: u32) -> Result<()> {
    ensure!(value <= 0xff_ffff, tr!("WebP 数值越界"));
    out.write_all(&value.to_le_bytes()[..3])?;
    Ok(())
}

pub(super) fn write(
    out: &mut (impl Write + Seek),
    (w, h): (u32, u32),
    play: Play,
    total: usize,
    mut read: impl FnMut(usize) -> Result<(RgbaImage, f64)>,
) -> Result<()> {
    ensure!(
        w.max(h) <= 16383,
        tr!("WebP 动图长边不能超过 16383 像素，请缩小尺寸")
    );
    out.write_all(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x12\0\0\0")?;
    le24(out, w - 1)?;
    le24(out, h - 1)?;
    out.write_all(b"ANIM\x06\0\0\0\0\0\0\0")?;
    out.write_all(&u16::from(play == Play::Once).to_le_bytes())?;
    let mut delta = Delta::<4>::default();
    let mut carry = 0.;
    for step in 0..total {
        let (mut image, ms) = read(step)?;
        let exact = ms.max(1.) + carry;
        let delay = exact.round().max(1.);
        carry = exact - delay;
        ensure!(
            delay <= 16777215.,
            tr!("帧时长超出 WebP 范围，请减小取帧间隔")
        );
        crate::files::clear_hidden(&mut image);
        // WebP encodes the origin in units of two pixels on both axes.
        let patch = delta.patch(image.into_raw(), w, h, true);
        let r = patch.area;
        let frame = ::webp::Encoder::from_rgba(&patch.data, r.w, r.h)
            .encode_simple(true, 75.)
            .map_err(|e| anyhow::anyhow!(trf!("WebP 第 {} 帧压缩失败 · {e:?}", step + 1)))?;
        ensure!(
            frame.get(12..16) == Some(b"VP8L") && frame.len() % 2 == 0,
            tr!("无效的 WebP 帧")
        );
        let payload = &frame[12..];
        out.write_all(b"ANMF")?;
        out.write_all(&u32::try_from(16 + payload.len())?.to_le_bytes())?;
        for v in [r.x / 2, r.y / 2, r.w - 1, r.h - 1, delay as u32] {
            le24(out, v)?;
        }
        // Replace the entire patch, including newly transparent pixels.
        out.write_all(&[2])?;
        out.write_all(payload)?;
        ensure!(
            out.stream_position()? <= 0xffff_fffe,
            tr!("WebP 动图超过 4 GB，请缩小尺寸或缩短选段")
        );
    }
    let size = out.stream_position()? as u32 - 8;
    out.seek(SeekFrom::Start(4))?;
    out.write_all(&size.to_le_bytes())?;
    Ok(())
}
