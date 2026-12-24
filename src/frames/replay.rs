//! Reverse playback cannot seek into a stream of composited delta frames.
//! Store independent, lossless blocks with their original and grouped timing.
//! The small memory buffer spills to an anonymous temporary file on demand.
use super::*;
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use std::io::{Read, Seek, SeekFrom, Write};
use tempfile::SpooledTempFile;

struct Slot {
    pos: u64,
    size: (u32, u32),
    ms: f64,
    group: f64,
}
pub(crate) struct Replay {
    data: SpooledTempFile,
    slots: Vec<Slot>,
}
impl Replay {
    pub fn new() -> Self {
        Self {
            data: SpooledTempFile::new(16 << 20),
            slots: Vec::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn push(&mut self, pixels: &RgbaImage, ms: f64, group: f64) -> Result<()> {
        let size = pixels.dimensions();
        check_size(size)?;
        let pos = self.data.seek(SeekFrom::End(0))?;
        let mut encoder = DeflateEncoder::new(&mut self.data, Compression::fast());
        encoder.write_all(pixels.as_raw())?;
        ensure!(
            encoder.finish()?.stream_position()? <= 1 << 30,
            tr!("动图缓存超过 1 GiB，请缩短选段或增大取帧间隔")
        );
        self.slots.push(Slot {
            pos,
            size,
            ms,
            group,
        });
        Ok(())
    }
    pub fn get(&mut self, i: usize) -> Result<(Still, f64)> {
        let slot = self.slots.get(i).context(tr!("未找到缓存帧"))?;
        self.data.seek(SeekFrom::Start(slot.pos))?;
        let (w, h) = slot.size;
        let mut image = RgbaImage::new(w, h);
        DeflateDecoder::new(&mut self.data).read_exact(image.as_mut())?;
        Ok((
            Still {
                image,
                milliseconds: slot.ms,
            },
            slot.group,
        ))
    }
}

/// A player owns one temporary cache for its lifetime. Forward playback
/// keeps using the normal navigation window without writing any cache.
pub struct Player {
    reader: Navigator,
    range: RangeInclusive<usize>,
    stride: usize,
    cache: Option<Replay>,
}

impl Player {
    pub fn new(
        reader: Navigator,
        range: RangeInclusive<usize>,
        stride: usize,
        order: Order,
    ) -> Self {
        Self {
            reader,
            range,
            stride,
            cache: (order != Order::Forward).then(Replay::new),
        }
    }
    pub fn get(
        &mut self,
        group: usize,
        cancel: Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<(Arc<Still>, f64)> {
        use std::sync::atomic::Ordering;
        let (a, b) = (*self.range.start(), *self.range.end());
        ensure!(
            a > 0
                && a <= b
                && b <= self.reader.file().count()
                && self.stride > 0
                && group <= (b - a) / self.stride,
            tr!("帧号超出选段")
        );
        let load = |idx| {
            ensure!(!cancel.load(Ordering::Acquire), tr!("已停止播放"));
            let start: usize = a + idx * self.stride;
            self.reader.group(
                start,
                start.saturating_add(self.stride - 1).min(b),
                cancel.clone(),
            )
        };
        let Some(cache) = &mut self.cache else {
            return load(group);
        };
        if group < cache.len() {
            let (still, ms) = cache.get(group)?;
            return Ok((Arc::new(still), ms));
        }
        loop {
            let i = cache.len();
            let (still, ms) = load(i)?;
            cache.push(&still.image, still.milliseconds, ms)?;
            if i == group {
                return Ok((still, ms));
            }
        }
    }
}
