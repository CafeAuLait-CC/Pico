//! Compose independent crops on a common transparent canvas without scaling.
//! Keep the original document alive, but never retain the sequence of crops.
use super::*;
use crate::animation::Animation;
use anyhow::Context;
use image::GenericImage;

pub struct Strip {
    rects: Vec<(usize, Rect)>,
    delays: Vec<f64>,
    spec: Animation,
    size: (u32, u32),
}
impl Slices {
    pub fn strip(&self, dim: (u32, u32), spec: Animation, reverse: bool) -> Result<Strip> {
        let mut rects: Vec<_> = self
            .tiles(dim)?
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !self.skipped.contains(i))
            .collect();
        ensure!(rects.len() >= 2, tr!("至少选择两张切片才能制作动图"));
        if reverse {
            rects.reverse()
        }
        let size = rects
            .iter()
            .fold((0, 0), |(w, h), (_, r)| (w.max(r.w), h.max(r.h)));
        check_size(size).context(tr!("切片宽高差异太大，无法合成统一画幅"))?;
        Ok(Strip {
            rects,
            spec,
            size,
            delays: vec![],
        })
    }
}
impl Strip {
    pub fn timed(mut self, times: &[f64]) -> Result<Self> {
        self.delays = self
            .rects
            .iter()
            .map(|&(i, _)| {
                times
                    .get(i)
                    .copied()
                    .filter(|t| t.is_finite() && *t >= 0.)
                    .context(tr!("帧时长与切片不符"))
            })
            .collect::<Result<_>>()?;
        Ok(self)
    }
    pub fn delay_ms(&self, step: usize) -> Option<f64> {
        let i = self.spec.index(step, self.rects.len())?;
        Some(
            self.delays
                .get(i)
                .copied()
                .unwrap_or(f64::from(self.spec.duration())),
        )
    }
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    pub fn count(&self) -> usize {
        self.spec.count(self.rects.len())
    }
    pub fn area(&self, step: usize) -> Option<Rect> {
        self.rects
            .get(self.spec.index(step, self.rects.len())?)
            .map(|&(_, r)| r)
    }
    pub fn save(
        &self,
        src: &RgbaImage,
        original: Option<&Path>,
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        self.save_to(
            src,
            original,
            crate::animation::Target {
                path: dest,
                overwrite,
                limit_kib: None,
            },
            progress,
        )
        .map(|r| r.bytes)
    }
    pub fn save_to(
        &self,
        src: &RgbaImage,
        original: Option<&Path>,
        target: crate::animation::Target<'_>,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<crate::animation::Report> {
        let inputs = original.map(Path::to_owned);
        let (w, h) = self.size;
        let fit = self.spec.fit(self.size)?;
        self.spec.write(
            inputs.as_slice(),
            self.count(),
            target,
            &mut progress,
            |i, _| {
                let r = self.area(i).context(tr!("帧号超出范围"))?;
                let cropped = r.crop(src)?;
                let frame = if cropped.dimensions() == self.size {
                    cropped
                } else {
                    let mut image = RgbaImage::new(w, h);
                    image.copy_from(&cropped, (w - r.w) / 2, (h - r.h) / 2)?;
                    image
                };
                let frame = if fit.size == self.size {
                    frame
                } else {
                    fit.render(&frame, None)?
                };
                Ok((frame, self.delay_ms(i).context(tr!("缺少帧时长"))?))
            },
        )
    }
}
