//! Extract still frames from an immutable snapshot. The decoder handles
//! disposal and blending. Never allocate a full image for every frame.
mod apng;
mod clip;
mod sheet;
pub use sheet::{FrameSheet, Grid, Sheet, SheetLayout};
mod replay;
pub use clip::{AdjustedClip, Clip, Effect, Order};
pub use replay::Player;
pub(crate) use replay::Replay;
mod navigator;
use crate::{
    edit::check_size,
    files::{self, Export, Format, Source},
};
use anyhow::{Context, Result, ensure};
use image::{AnimationDecoder, ImageDecoder, ImageFormat, RgbaImage, metadata::Orientation};
pub use navigator::Navigator;
use std::{
    io::Cursor,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct Sequence {
    pub name: String,
    path: PathBuf,
    format: ImageFormat,
    data: Arc<Vec<u8>>,
    count: usize,
}
pub enum Input {
    Still(Source),
    Frames(Sequence),
}
pub struct Still {
    pub image: RgbaImage,
    pub milliseconds: f64,
}

const MAX_FRAMES: usize = 4096;
pub fn open(path: &Path) -> Result<Input> {
    if files::svg_path(path) {
        return files::open(path).map(Input::Still);
    }
    let data = files::read_bytes(path, 256)?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if let Some(format) = image::guess_format(&data)
        .ok()
        .filter(|f| matches!(f, ImageFormat::Gif | ImageFormat::Png | ImageFormat::WebP))
    {
        let n = frame_count(&data, format)?;
        if n > 1 {
            ensure!(n <= MAX_FRAMES, trf!("动图超过 {MAX_FRAMES} 帧"));
            return Ok(Input::Frames(Sequence {
                name,
                path: path.to_owned(),
                data: Arc::new(data),
                format,
                count: n,
            }));
        }
    }
    Ok(Input::Still(files::decode(data, false)?))
}

fn frame_count(data: &[u8], format: ImageFormat) -> Result<usize> {
    match format {
        ImageFormat::Gif => {
            let mut opts = gif::DecodeOptions::new();
            opts.skip_frame_decoding(true);
            let mut reader = opts.read_info(data)?;
            check_size((reader.width() as u32, reader.height() as u32))?;
            let mut n = 0;
            while let Some(f) = reader.read_next_frame()? {
                check_size((f.width as u32, f.height as u32))?;
                n += 1;
                if n > MAX_FRAMES {
                    break;
                }
            }
            Ok(n)
        }
        ImageFormat::WebP
            if data.get(12..16) == Some(b"VP8X") && data.get(20).is_some_and(|b| b & 2 != 0) =>
        {
            let d = image_webp::WebPDecoder::new(Cursor::new(data))?;
            check_size(d.dimensions())?;
            Ok(d.num_frames() as usize)
        }
        ImageFormat::Png => {
            // acTL must precede the first IDAT. Skip unrelated chunks without
            // allocating or searching compressed pixel data for a byte string.
            let mut offset = 8;
            while let Some(header) = data.get(offset..offset + 8) {
                let length = u32::from_be_bytes(header[..4].try_into()?) as usize;
                match &header[4..] {
                    b"IDAT" | b"IEND" => break,
                    b"acTL" => {
                        let reader = png::Decoder::new(Cursor::new(data)).read_info()?;
                        let info = reader.info();
                        check_size((info.width, info.height))?;
                        return Ok(info.animation_control.map_or(1, |v| v.num_frames as usize));
                    }
                    _ => offset += length + 12,
                }
            }
            Ok(1)
        }
        _ => Ok(1),
    }
}

struct Stream<'a> {
    frames: Box<dyn Iterator<Item = Result<image::Frame>> + 'a>,
    orientation: Orientation,
    profile: Option<Vec<u8>>,
}
impl Stream<'_> {
    fn convert(&self, f: image::Frame) -> Result<Still> {
        let (n, d) = f.delay().numer_denom_ms();
        let mut img = image::DynamicImage::ImageRgba8(f.into_buffer());
        img.apply_orientation(self.orientation);
        let mut image = img.into_rgba8();
        if let Some(icc) = &self.profile {
            files::to_srgb(&mut image, icc)?
        }
        Ok(Still {
            image,
            milliseconds: n as f64 / d.max(1) as f64,
        })
    }
}
impl Sequence {
    pub fn count(&self) -> usize {
        self.count
    }
    fn stream(&self) -> Result<Stream<'_>> {
        use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
        let input = Cursor::new(self.data.as_slice());
        let mut orientation = Orientation::NoTransforms;
        let mut profile = None;
        let frames = match self.format {
            ImageFormat::Gif => GifDecoder::new(input)?.into_frames(),
            ImageFormat::Png => return apng::decode(&self.data),
            ImageFormat::WebP => {
                let mut d = WebPDecoder::new(input)?;
                profile = d.icc_profile().ok().flatten();
                orientation = d.orientation().unwrap_or(orientation);
                d.into_frames()
            }
            _ => anyhow::bail!(tr!("不支持此动图格式")),
        };
        Ok(Stream {
            frames: Box::new(frames.map(|r| r.map_err(Into::into))),
            orientation,
            profile,
        })
    }
    pub fn get(&self, index: usize) -> Result<Still> {
        ensure!((1..=self.count).contains(&index), tr!("帧号超出范围"));
        let mut stream = self.stream()?;
        for i in 1..=index {
            let f = stream.frames.next().context(tr!("动图缺少画面"))??;
            if i == index {
                return stream.convert(f);
            }
        }
        unreachable!()
    }
    pub fn export(
        &self,
        root: &Path,
        range: RangeInclusive<usize>,
        step: usize,
        format: Format,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        ensure!(
            matches!(format, Format::Png | Format::Jpeg | Format::WebP),
            tr!("不支持的导出格式")
        );
        ensure!(
            !range.is_empty() && *range.start() > 0 && *range.end() <= self.count && step > 0,
            tr!("请检查帧号和间隔")
        );
        let export = Export {
            format,
            ..Default::default()
        };
        let mut stream = self.stream()?;
        let mut folder = None;
        let mut count = 0;
        for i in 1..=*range.end() {
            if !progress(count) {
                break;
            }
            let f = stream
                .frames
                .next()
                .context(tr!("动图缺少画面"))?
                .with_context(|| trf!("第 {i} 帧解码失败"))?;
            if i < *range.start() || !(i - *range.start()).is_multiple_of(step) {
                continue;
            }
            let frame = stream.convert(f)?;
            let bytes = export.encode(&frame.image)?;
            if folder.is_none() {
                folder = Some(files::create_folder(root, &self.name, tr!("帧"))?)
            }
            let path = folder
                .as_ref()
                .unwrap()
                .join(format!("{i:04}.{}", format.ext()));
            files::save(&path, &bytes, false).with_context(|| trf!("第 {i} 帧写入失败"))?;
            count += 1;
        }
        Ok((folder.context(tr!("已停止导出"))?, count))
    }
}
