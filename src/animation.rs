//! Static image sequence to GIF, WebP or APNG. A frame is decoded,
//! fitted, and written before opening the following image.
mod budget;
pub use budget::{Report, Target};
mod delta;
mod webp;
use crate::{
    collage::scaled,
    edit::{check_size, flatten},
    files,
    mask::Color,
    sizing::{Mode, Sizing},
};
use anyhow::{Context, Result, ensure};
use delta::Delta;
use std::{
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gif,
    TransparentGif,
    Apng,
    WebP,
}
impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Gif | Self::TransparentGif => "gif",
            Self::Apng => "apng",
            Self::WebP => "webp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Loop,
    Once,
    Bounce,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    pub format: Format,
    pub play: Play,
    pub delay_ms: u16,
    pub edge: Option<u32>,
    pub cover: bool,
    pub matte: Color,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            format: Format::Gif,
            play: Play::Loop,
            delay_ms: 250,
            edge: Some(800),
            cover: false,
            matte: [255; 3],
        }
    }
}

impl Animation {
    pub fn duration(self) -> u16 {
        self.delay_for(None)
    }
    /// Effective display time, including the centisecond grid of GIF.
    pub fn delay_for(self, custom_ms: Option<u16>) -> u16 {
        let n = custom_ms.unwrap_or(self.delay_ms).clamp(20, 60000);
        match self.format {
            Format::Gif | Format::TransparentGif => (n + 5) / 10 * 10,
            Format::Apng | Format::WebP => n,
        }
    }
    pub fn count(self, len: usize) -> usize {
        if self.play == Play::Bounce {
            len + len.saturating_sub(2)
        } else {
            len
        }
    }
    pub fn index(self, step: usize, len: usize) -> Option<usize> {
        if step >= self.count(len) {
            None
        } else if step < len {
            Some(step)
        } else {
            Some(len * 2 - step - 2)
        }
    }
    pub fn fit(self, first: (u32, u32)) -> Result<Sizing> {
        check_size(first)?;
        let (w, h) = first;
        let long = w.max(h);
        let edge = self.edge.unwrap_or(long).min(long);
        ensure!(edge > 0, tr!("最长边必须大于零"));
        let mut sizing = Sizing::new((scaled(w, edge, long), scaled(h, edge, long)));
        sizing.mode = if self.cover {
            Mode::Cover
        } else {
            Mode::Contain
        };
        Ok(sizing)
    }

    pub fn save(
        self,
        inputs: &[PathBuf],
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        self.save_to(
            inputs,
            Target {
                path: dest,
                overwrite,
                limit_kib: None,
            },
            progress,
        )
        .map(|r| r.bytes)
    }

    pub fn save_to(
        self,
        inputs: &[PathBuf],
        target: Target<'_>,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<Report> {
        self.save_timed_to(inputs, &[], target, progress)
    }

    /// Delays follow the original input order, including on the return
    /// leg of a bounce. An empty slice inherits the global delay throughout.
    pub fn save_timed_to(
        self,
        inputs: &[PathBuf],
        delays: &[Option<u16>],
        target: Target<'_>,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<Report> {
        ensure!(
            (2..=128).contains(&inputs.len()),
            tr!("请选择 2 至 128 张图片")
        );
        ensure!(
            delays.is_empty() || delays.len() == inputs.len(),
            tr!("帧时长与图片数量不符")
        );
        let mut sizing = None;
        self.write(
            inputs,
            self.count(inputs.len()),
            target,
            &mut progress,
            |step, _| {
                let index = self
                    .index(step, inputs.len())
                    .context(tr!("帧号超出范围"))?;
                let src = files::open(&inputs[index])
                    .with_context(|| trf!("无法读取第 {} 张图片", index + 1))?;
                if sizing.is_none() {
                    sizing = Some(self.fit(src.pixels.dimensions())?);
                }
                let frame = sizing
                    .as_ref()
                    .unwrap()
                    .render(&src.pixels, src.svg.as_deref().map(Vec::as_slice))?;
                Ok((
                    frame,
                    f64::from(self.delay_for(delays.get(index).copied().flatten())),
                ))
            },
        )
    }

    fn encode(
        self,
        out: &mut std::fs::File,
        total: usize,
        progress: &mut dyn FnMut(usize) -> bool,
        mut next: impl FnMut(usize, &mut dyn FnMut(usize) -> bool) -> Result<(image::RgbaImage, f64)>,
    ) -> Result<(u32, u32)> {
        let mut output = BufWriter::new(out);
        let first = next(0, progress)?;
        let (w, h) = first.0.dimensions();
        check_size((w, h))?;
        let mut first = Some(first);
        let mut read = |step: usize| -> Result<_> {
            if let Some(start) = first.take() {
                return Ok(start);
            }
            ensure!(progress(step), tr!("已停止导出"));
            let item = next(step, progress)?;
            ensure!(item.0.dimensions() == (w, h), tr!("画面尺寸不一致"));
            Ok(item)
        };
        match self.format {
            Format::Gif | Format::TransparentGif => {
                let mut encoder = gif::Encoder::new(&mut output, w as u16, h as u16, &[])?;
                if self.play != Play::Once {
                    encoder.set_repeat(gif::Repeat::Infinite)?
                }
                // Carry fractional centiseconds so a long clip stays in sync.
                let mut remainder = 0.0;
                let mut delta = Delta::<3>::default();
                for step in 0..total {
                    let (image, ms) = read(step)?;
                    let ticks = (ms / 10.).max(1.) + remainder;
                    let delay = ticks.round().max(1.);
                    ensure!(delay <= 65535., tr!("帧时长超出 GIF 范围，请减小取帧间隔"));
                    remainder = ticks - delay;
                    if self.format == Format::TransparentGif {
                        let mut frame = crate::indexed::transparent_gif(image, step == 0)?;
                        frame.delay = delay as u16;
                        // Transparent pixels skip writes in GIF. Clear the prior
                        // footprint before displaying the next independent frame.
                        frame.dispose = gif::DisposalMethod::Background;
                        encoder.write_frame(&frame)?;
                        continue;
                    }
                    let rgb = flatten(&image, self.matte);
                    drop(image);
                    let patch = delta.update(rgb.into_raw(), w, h);
                    let area = patch.area;
                    let mut frame = if patch.identical {
                        gif::Frame::from_palette_pixels(1, 1, vec![0], vec![0; 6], Some(0))
                    } else {
                        gif::Frame::from_rgb_speed(area.w as u16, area.h as u16, &patch.data, 10)
                    };
                    frame.left = area.x as u16;
                    frame.top = area.y as u16;
                    frame.delay = delay as u16;
                    frame.dispose = gif::DisposalMethod::Keep;
                    encoder.write_frame(&frame)?;
                }
                encoder.into_inner()?;
            }
            Format::WebP => webp::write(&mut output, (w, h), self.play, total, read)?,
            Format::Apng => {
                let mut encoder = png::Encoder::new(&mut output, w, h);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_animated(total as u32, u32::from(self.play == Play::Once))?;
                encoder.set_blend_op(png::BlendOp::Source)?;
                let mut writer = encoder.write_header()?;
                let mut delta = Delta::<4>::default();
                for step in 0..total {
                    let (mut frame, ms) = read(step)?;
                    let (num, den) = apng_delay(ms)?;
                    writer.set_frame_delay(num, den)?;
                    files::clear_hidden(&mut frame);
                    let patch = delta.update(frame.into_raw(), w, h);
                    let area = patch.area;
                    writer.reset_frame_position()?;
                    writer.set_frame_dimension(area.w, area.h)?;
                    writer.set_frame_position(area.x, area.y)?;
                    writer.write_image_data(&patch.data)?;
                }
                writer.finish()?;
            }
        }
        output.flush()?;
        Ok((w, h))
    }
}

// Prefer a denominator divisible by 1000 for integer millisecond durations,
// increasing the precision for high frame rates (e.g. 1/60 s).
fn apng_delay(ms: f64) -> Result<(u16, u16)> {
    ensure!(
        ms <= 65_535_000.,
        tr!("帧时长超出 APNG 范围，请减小取帧间隔")
    );
    let den = [60000, 30000, 12000, 6000, 3000, 1000, 100, 10, 1]
        .into_iter()
        .find(|&d| ms * f64::from(d) <= 65_535_000.)
        .unwrap_or(1);
    Ok(((ms * f64::from(den) / 1000.).round().max(1.) as u16, den))
}
