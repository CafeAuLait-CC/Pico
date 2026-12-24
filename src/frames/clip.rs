//! Sample an inclusive range in a single forward pass. Retain the elapsed
//! time of skipped frames, including the last incomplete group.
use super::*;
use crate::animation::{Animation, Format as Output, Play};
use crate::mask::Color;
use crate::{
    batch::Adjustment,
    edit::{Edit, Transform},
};

/// Freeze reusable parameters once. Per-frame re-estimation of white
/// points or background colors can introduce flicker between adjacent frames.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect(Arc<[Fixed]>);
#[derive(Clone, Debug, PartialEq)]
enum Fixed {
    Step(Arc<Adjustment>),
    Grade(crate::grade::Grade, crate::grade::Profile),
}
impl Effect {
    pub fn new(adjustment: Adjustment) -> Result<Self> {
        ensure!(
            adjustment.vector_rules().is_none(),
            tr!("动图是位图，无法应用矢量换色")
        );
        ensure!(
            !matches!(adjustment.edit((1, 1)), Edit::Transform(Transform::Trim)),
            tr!("逐帧裁边会改变画布大小，请选择其他调整")
        );
        ensure!(
            !matches!(adjustment.edit((1, 1)), Edit::Grade(_)),
            tr!("参考调色需先选一帧作为基准")
        );
        Ok(Self(Arc::new([Fixed::Step(Arc::new(adjustment))])))
    }
    pub fn at_frame(adjustment: Adjustment, pixels: &RgbaImage) -> Result<Self> {
        if let Edit::Grade(g) = adjustment.edit(pixels.dimensions()) {
            return Ok(Self(Arc::new([Fixed::Grade(
                g,
                crate::grade::Profile::measure(pixels)?,
            )])));
        }
        Self::new(adjustment)
    }
    pub fn background(image: &RgbaImage) -> Result<Self> {
        let key = crate::mask::background(image)?;
        Self::new(
            Adjustment::capture(&Edit::Key(key), image.dimensions())
                .context(tr!("无法复用底色"))?,
        )
    }
    pub fn labels(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.0.iter().map(|step| match step {
            Fixed::Step(step) => step.label(),
            Fixed::Grade(..) => tr!("参考调色"),
        })
    }
    pub fn label(&self) -> &'static str {
        self.labels().next().expect("effects are never empty")
    }
    pub fn then(&self, next: &Self) -> Result<Self> {
        ensure!(
            self.0.len() + next.0.len() <= 8,
            tr!("逐帧处理最多 8 步，请先移除不需要的调整")
        );
        Ok(Self(self.0.iter().chain(next.0.iter()).cloned().collect()))
    }
    pub fn without(&self, index: usize) -> Result<Option<Self>> {
        ensure!(index < self.0.len(), tr!("找不到这一步调整"));
        if self.0.len() == 1 {
            return Ok(None);
        }
        let mut steps = self.0.to_vec();
        steps.remove(index);
        Ok(Some(Self(steps.into())))
    }
    pub fn apply(&self, image: &RgbaImage) -> Result<RgbaImage> {
        let mut result = None;
        for (i, step) in self.0.iter().enumerate() {
            let image = result.as_ref().unwrap_or(image);
            result = Some(
                match step {
                    Fixed::Step(step) => match step.edit(image.dimensions()) {
                        Edit::Outline(o) => o.render(image, true),
                        op => op.apply(image),
                    },
                    Fixed::Grade(g, profile) => g.apply_measured(image, *profile),
                }
                .with_context(|| trf!("第 {} 步处理失败", i + 1))?,
            );
        }
        result.context(tr!("缺少逐帧处理步骤"))
    }
}

pub struct AdjustedClip {
    pub clip: Clip,
    pub effect: Option<Effect>,
    /// Fixed coordinates after the effect, before final downsampling.
    pub crop: Option<crate::edit::Rect>,
}
impl From<Clip> for AdjustedClip {
    fn from(clip: Clip) -> Self {
        Self {
            clip,
            effect: None,
            crop: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Forward,
    Reverse,
    Bounce,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clip {
    pub order: Order,
    pub format: Output,
    pub speed_percent: u16,
    pub looping: bool,
    pub edge: Option<u32>,
    pub matte: Color,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            order: Order::Forward,
            format: Output::Apng,
            speed_percent: 100,
            looping: true,
            edge: None,
            matte: [255; 3],
        }
    }
}

impl Clip {
    pub fn steps(self, len: usize) -> usize {
        if self.order != Order::Bounce || len < 2 {
            return len;
        }
        len.saturating_mul(2)
            .saturating_sub(if self.looping { 2 } else { 1 })
    }
    pub fn group(self, step: usize, len: usize) -> Option<usize> {
        if step >= self.steps(len) {
            return None;
        }
        Some(match self.order {
            Order::Reverse => len - 1 - step,
            Order::Bounce if step >= len => len - 2 - (step - len),
            _ => step,
        })
    }

    pub fn animation(self) -> Animation {
        Animation {
            format: self.format,
            play: if self.looping { Play::Loop } else { Play::Once },
            edge: self.edge,
            matte: self.matte,
            ..Default::default()
        }
    }
}

impl AdjustedClip {
    pub(super) fn prepare(&self, image: RgbaImage, start: usize) -> Result<RgbaImage> {
        let image = if let Some(effect) = &self.effect {
            effect
                .apply(&image)
                .with_context(|| trf!("第 {start} 帧处理失败"))?
        } else {
            image
        };
        let image = if let Some(r) = self.crop {
            r.crop(&image)
                .with_context(|| trf!("第 {start} 帧裁剪框超出画面"))?
        } else {
            image
        };
        let fit = self.clip.animation().fit(image.dimensions())?;
        let image = if fit.size == image.dimensions() {
            image
        } else {
            fit.render(&image, None)?
        };

        Ok(image)
    }
}

impl Sequence {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn save_clip(
        &self,
        range: RangeInclusive<usize>,
        stride: usize,
        clip: impl Into<AdjustedClip>,
        dest: &Path,
        overwrite: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<u64> {
        self.save_clip_to(
            range,
            stride,
            clip,
            crate::animation::Target {
                path: dest,
                overwrite,
                limit_kib: None,
            },
            progress,
        )
        .map(|r| r.bytes)
    }
    pub fn save_clip_to(
        &self,
        range: RangeInclusive<usize>,
        stride: usize,
        clip: impl Into<AdjustedClip>,
        target: crate::animation::Target<'_>,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<crate::animation::Report> {
        let adjusted = clip.into();
        let clip = adjusted.clip;
        let (first, last) = range.into_inner();
        ensure!(
            first >= 1 && first <= last && last <= self.count && stride != 0,
            tr!("请检查帧号和间隔")
        );
        ensure!(clip.speed_percent > 0, tr!("播放速度必须大于零"));
        let total = (last - first) / stride + 1;
        ensure!(total >= 2, tr!("动图至少需要两帧，请调整范围或取帧间隔"));
        let spec = clip.animation();
        let mut decoder = self.stream()?;
        let mut at = 0;
        let output_count = clip.steps(total);
        ensure!(
            output_count <= MAX_FRAMES,
            trf!("往返后超过 {MAX_FRAMES} 帧，请缩短选段或增大间隔")
        );
        let mut replay = super::replay::Replay::new();
        let mut read = |i: usize,
                        progress: &mut dyn FnMut(usize) -> bool,
                        done: usize|
         -> Result<(RgbaImage, f64)> {
            let start = first + i * stride;
            let end = start.saturating_add(stride - 1).min(last);
            let mut ms = 0.;
            let mut selected = None;
            while at < end {
                at += 1;
                ensure!(progress(done), tr!("已停止导出"));
                let frame = decoder
                    .frames
                    .next()
                    .context(tr!("动图缺少画面"))?
                    .with_context(|| trf!("第 {at} 帧解码失败"))?;
                if at < start {
                    continue;
                }
                let (n, d) = frame.delay().numer_denom_ms();
                ms += n as f64 / d.max(1) as f64;
                if at == start {
                    selected = Some(decoder.convert(frame)?.image);
                }
            }
            let image = selected.context(tr!("无法取得帧画面"))?;
            let image = adjusted.prepare(image, start)?;
            Ok((image, ms * 100. / f64::from(clip.speed_percent)))
        };
        spec.write(
            std::slice::from_ref(&self.path),
            output_count,
            target,
            &mut progress,
            |step, progress| {
                let i = clip.group(step, total).context(tr!("帧号超出选段"))?;
                if clip.order == Order::Forward {
                    return read(i, progress, step);
                }
                if i < replay.len() {
                    let (still, ms) = replay.get(i)?;
                    return Ok((still.image, ms));
                }
                // Decode the source in order even when the first output is the last group.
                while replay.len() < i {
                    let (image, ms) = read(replay.len(), progress, step)?;
                    replay.push(&image, ms, ms)?;
                }
                let (image, ms) = read(i, progress, step)?;
                if i + 1 < total {
                    replay.push(&image, ms, ms)?
                }
                Ok((image, ms))
            },
        )
    }
}
