//! Render selected, composited stills straight into their final positions.
//! Even reversed or bouncing strips only require one forward decode.
use super::*;
use image::GenericImage;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// Zero chooses the shortest possible long edge, then the least padding.
    pub columns: u32,
    pub gap: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub columns: u32,
    pub rows: u32,
    pub cell: (u32, u32),
    pub size: (u32, u32),
}

impl Sheet {
    pub fn grid(self, cell: (u32, u32), count: usize) -> Result<Grid> {
        check_size(cell)?;
        ensure!(
            (1..=MAX_FRAMES).contains(&count),
            trf!("帧图需要 1 至 {MAX_FRAMES} 帧")
        );
        ensure!(self.gap <= 2048, tr!("间距不能超过 2048 像素"));
        let count = count as u32;
        let (w, h) = cell;
        let layout = |cols: u32| {
            let rows = count.div_ceil(cols);
            let size = (
                cols * (w + self.gap) - self.gap,
                rows * (h + self.gap) - self.gap,
            );
            Grid {
                columns: cols,
                rows,
                cell,
                size,
            }
        };
        let valid = |g: &Grid| check_size(g.size).is_ok();
        let result = if self.columns == 0 {
            (1..=count).map(layout).filter(valid).min_by_key(|g| {
                let (x, y) = g.size;
                (x.max(y), g.rows * g.columns, x.abs_diff(y), g.rows)
            })
        } else {
            Some(layout(self.columns.min(count))).filter(valid)
        };
        result.context(tr!("帧图过大，请减小单帧长边、间距或选取更少的帧"))
    }
}

pub struct FrameSheet {
    pub image: RgbaImage,
    pub layout: SheetLayout,
}
pub struct SheetLayout {
    pub grid: Grid,
    pub gap: u32,
    pub looping: bool,
    pub delays: Vec<f64>,
}
impl SheetLayout {
    pub fn slices(&self, dim: (u32, u32)) -> Option<crate::slices::Slices> {
        let g = self.grid;
        let count = g.columns.checked_mul(g.rows)? as usize;
        if dim != g.size || count > 400 {
            return None;
        }
        Some(crate::slices::Slices {
            rows: g.rows,
            cols: g.columns,
            gap: self.gap,
            skipped: (self.delays.len()..count).collect(),
            ..Default::default()
        })
    }
    pub fn matches(&self, dim: (u32, u32), plan: &crate::slices::Slices) -> bool {
        self.grid.size == dim
            && plan.method == crate::slices::Method::Grid
            && plan.rows == self.grid.rows
            && plan.cols == self.grid.columns
            && plan.margin == 0
            && plan.gap == self.gap
            && (self.delays.len()..(self.grid.rows * self.grid.columns) as usize)
                .all(|i| plan.skipped.contains(&i))
    }
}

impl Sequence {
    pub fn sheet(
        &self,
        range: RangeInclusive<usize>,
        stride: usize,
        adjusted: impl Into<AdjustedClip>,
        sheet: Sheet,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<RgbaImage> {
        Ok(self
            .timed_sheet(range, stride, adjusted, sheet, progress)?
            .image)
    }
    pub fn timed_sheet(
        &self,
        range: RangeInclusive<usize>,
        stride: usize,
        adjusted: impl Into<AdjustedClip>,
        sheet: Sheet,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<FrameSheet> {
        let adjusted = adjusted.into();
        let clip = adjusted.clip;
        let (first, last) = range.into_inner();
        ensure!(
            first >= 1 && first <= last && last <= self.count && stride != 0,
            tr!("请检查帧号和间隔")
        );
        ensure!(clip.speed_percent > 0, tr!("播放速度必须大于零"));
        let n = (last - first) / stride + 1;
        let total = clip.steps(n);
        ensure!(
            total <= MAX_FRAMES,
            trf!("往返后超过 {MAX_FRAMES} 帧，请缩短选段或增大间隔")
        );
        let mut slots = vec![Vec::new(); n];
        for i in 0..total {
            slots[clip.group(i, n).context(tr!("帧号超出选段"))?].push(i as u32);
        }
        let mut decoder = self.stream()?;
        let mut target: Option<(Grid, RgbaImage)> = None;
        let mut done = 0;
        let mut delays = vec![0.; total];
        for i in 1..=last {
            ensure!(progress(done), tr!("已停止生成帧图"));
            let f = decoder
                .frames
                .next()
                .context(tr!("动图缺少画面"))?
                .with_context(|| trf!("第 {i} 帧解码失败"))?;
            if i < first {
                continue;
            }
            let (num, den) = f.delay().numer_denom_ms();
            let ms = num as f64 / den.max(1) as f64 * 100. / clip.speed_percent as f64;
            for &slot in &slots[(i - first) / stride] {
                delays[slot as usize] += ms;
            }
            if !(i - first).is_multiple_of(stride) {
                continue;
            }
            let mut frame = adjusted.prepare(decoder.convert(f)?.image, i)?;
            files::clear_hidden(&mut frame);
            let (w, h) = frame.dimensions();
            if target.is_none() {
                let grid = sheet.grid((w, h), total)?;
                target = Some((grid, RgbaImage::new(grid.size.0, grid.size.1)));
            }
            let (g, img) = target.as_mut().unwrap();
            ensure!(g.cell == (w, h), trf!("第 {i} 帧尺寸不同"));
            for &slot in &slots[(i - first) / stride] {
                let x = slot % g.columns * (w + sheet.gap);
                let y = slot / g.columns * (h + sheet.gap);
                img.copy_from(&frame, x, y)?;
                done += 1;
            }
        }
        ensure!(progress(done), tr!("已停止生成帧图"));
        let (grid, image) = target.context(tr!("未选取画面"))?;
        Ok(FrameSheet {
            image,
            layout: SheetLayout {
                grid,
                gap: sheet.gap,
                looping: clip.looping,
                delays,
            },
        })
    }
}
