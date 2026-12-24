//! APNG subframes with integer source-over. Truncating float alpha can
//! inadvertently change opaque pixels to 254 and create seams on export.
use super::*;
use image::{Delay, Frame, Rgba};
use png::{BlendOp, ColorType, DisposeOp, Transformations};

use crate::composite::over;

pub(super) fn decode(data: &[u8]) -> Result<Stream<'_>> {
    let mut d = png::Decoder::new(Cursor::new(data));
    d.set_transformations(Transformations::normalize_to_color8());
    let mut reader = d.read_info()?;
    let info = reader.info();
    check_size(info.size())?;
    let mut canvas = RgbaImage::new(info.width, info.height);
    let n = info
        .animation_control
        .context(tr!("缺少帧数据"))?
        .num_frames;
    let orientation = info
        .exif_metadata
        .as_deref()
        .and_then(Orientation::from_exif_chunk)
        .unwrap_or(Orientation::NoTransforms);
    let profile = info
        .icc_profile
        .as_deref()
        .filter(|x| x.len() <= 4 << 20)
        .map(Vec::from);
    let mut buf = vec![0; reader.output_buffer_size().context(tr!("解码缓冲区过大"))?];
    if info.frame_control.is_none() {
        reader.next_frame(&mut buf)?;
    }
    let iter = (0..n).map(move |_| -> Result<Frame> {
        let out = reader.next_frame(&mut buf)?;
        let f = reader.info().frame_control.context(tr!("缺少帧控制信息"))?;
        let (x, y, w, h) = (f.x_offset, f.y_offset, f.width, f.height);
        ensure!(
            x <= canvas.width()
                && y <= canvas.height()
                && w <= canvas.width() - x
                && h <= canvas.height() - y
                && w == out.width
                && h == out.height,
            tr!("帧范围超出画布")
        );
        let previous = (f.dispose_op == DisposeOp::Previous)
            .then(|| image::imageops::crop_imm(&canvas, x, y, w, h).to_image());
        let channels = out.color_type.samples();
        let mut samples = buf[..out.buffer_size()].chunks_exact(channels);
        for row in y..y + h {
            for col in x..x + w {
                let p = samples.next().context(tr!("帧像素不完整"))?;
                let src = match out.color_type {
                    ColorType::Rgba => [p[0], p[1], p[2], p[3]],
                    ColorType::Rgb => [p[0], p[1], p[2], 255],
                    ColorType::GrayscaleAlpha => [p[0], p[0], p[0], p[1]],
                    ColorType::Grayscale => [p[0], p[0], p[0], 255],
                    ColorType::Indexed => anyhow::bail!(tr!("调色板解码失败")),
                };
                let dst = &mut canvas.get_pixel_mut(col, row).0;
                if f.blend_op == BlendOp::Over {
                    over(dst, src)
                } else {
                    *dst = src
                }
            }
        }
        let den = if f.delay_den == 0 {
            100
        } else {
            f.delay_den as u32
        };
        let delay = Delay::from_numer_denom_ms(1000 * f.delay_num as u32, den);
        let frame = Frame::from_parts(canvas.clone(), 0, 0, delay);
        if let Some(previous) = previous {
            image::imageops::replace(&mut canvas, &previous, x as i64, y as i64)
        } else if f.dispose_op == DisposeOp::Background {
            for row in y..y + h {
                for col in x..x + w {
                    canvas.put_pixel(col, row, Rgba([0; 4]));
                }
            }
        }
        Ok(frame)
    });
    Ok(Stream {
        frames: Box::new(iter),
        orientation,
        profile,
    })
}
