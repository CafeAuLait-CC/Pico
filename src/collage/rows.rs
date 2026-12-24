//! Left-to-right reading order, equal heights within each row, no cropping.
//! Evaluate the whole sequence to avoid a lone, oversized last photo.
use super::*;

#[derive(Clone, Copy)]
struct Break {
    cost: f64,
    start: usize,
    height: u32,
}

impl Collage {
    pub(super) fn justified(&self, sizes: &[Size]) -> Result<Sheet> {
        let width = self.edge.unwrap_or(1920);
        let gap = self.gap;
        let margin = if self.margin { gap } else { 0 };
        ensure!(
            width > margin * 2 && width <= 32768,
            tr!("请检查拼图总宽与外边距")
        );
        let inner = width - 2 * margin;
        let n = sizes.len();
        let preferred = self.columns.min(n as u32);
        let target = inner.saturating_sub((preferred - 1) * gap) as f64 / preferred as f64;
        ensure!(target >= 1., tr!("请减少间距或增加拼图总宽"));
        let ratios: Vec<_> = sizes.iter().map(|&(w, h)| w as f64 / h as f64).collect();
        // A single panoramic shot shouldn't make all the other rows tiny.
        let typical = ratios.iter().map(|r| r.clamp(0.5, 2.)).sum::<f64>() / n as f64;
        let wanted = target / typical;
        let labelled = self.legend != Legend::Off;
        let min_width = if labelled { 64. } else { 1. };
        let mut plan = vec![
            Break {
                cost: f64::INFINITY,
                start: 0,
                height: 0
            };
            n + 1
        ];
        plan[0].cost = 0.;
        for end in 1..=n {
            let mut sum = 0.;
            let mut narrowest = f64::INFINITY;
            for start in (end.saturating_sub(12)..end).rev() {
                let count = (end - start) as u32;
                let available = inner.saturating_sub((count - 1) * gap);
                if available < count {
                    break;
                }
                sum += ratios[start];
                narrowest = narrowest.min(ratios[start]);
                let height = available as f64 / sum;
                if height * narrowest + 1e-8 < min_width {
                    break;
                }
                if !(1.0..=32768.).contains(&height.round()) {
                    continue;
                }
                let mismatch = (height / wanted).ln();
                let density = (count as f64 / preferred as f64).ln();
                let cost = plan[start].cost
                    + count as f64 * (mismatch * mismatch + 0.12 * density * density);
                if cost < plan[end].cost {
                    plan[end] = Break {
                        cost,
                        start,
                        height: height.round() as u32,
                    };
                }
            }
        }
        ensure!(
            plan[n].cost.is_finite(),
            tr!("图片比例或题注与总宽不匹配，请调整宽度、间距或关闭题注")
        );
        let mut end = n;
        let mut lines = Vec::new();
        while end > 0 {
            let line = plan[end];
            lines.push((line.start, end, line.height));
            end = line.start;
        }

        let mut y = margin;
        let mut tiles = Vec::with_capacity(n);
        let mut smallest = inner;
        for (start, end, h) in lines.into_iter().rev() {
            let available = inner - gap * ((end - start) as u32 - 1);
            let sum = ratios[start..end].iter().sum::<f64>();
            let mut position = 0.;
            let mut prev = 0;
            for i in start..end {
                // Round boundaries instead of widths, so a run of fractional
                // pixels cannot leave a gap at the right edge.
                position += ratios[i];
                let boundary = if i + 1 == end {
                    available
                } else {
                    (position / sum * available as f64).round() as u32
                };
                let w = boundary.saturating_sub(prev);
                ensure!(w > 0, tr!("图片过窄，请增加拼图总宽"));
                smallest = smallest.min(w);
                let dest = Rect {
                    x: margin + prev + (i - start) as u32 * gap,
                    y,
                    w,
                    h,
                };
                tiles.push(Tile {
                    input: sizes[i],
                    crop: None,
                    dest,
                    strip: None,
                });
                prev = boundary;
            }
            y += h + gap;
        }
        let mut height = y - gap + margin;
        if labelled {
            let em = (target / 16.)
                .round()
                .clamp(10., (smallest / 6).max(10) as f64) as u32;
            let mut offset = 0;
            let mut next = margin;
            for t in &mut tiles {
                if t.dest.y != next {
                    offset += 2 * em;
                    next = t.dest.y;
                }
                t.dest.y += offset;
                let Rect { x, y, w, h } = t.dest;
                t.strip = Some(Strip {
                    area: Rect {
                        x,
                        y: y + h,
                        w,
                        h: 2 * em,
                    },
                    style: self.legend,
                    em,
                    color: self.caption_color(),
                });
            }
            height += offset + 2 * em;
        }
        let size = (width, height);
        check_size(size).context(tr!("拼图过大，请减少图片数量或缩小总宽"))?;
        Ok(Sheet {
            size,
            tiles,
            rounding: self.rounding,
            background: self.background,
        })
    }
}
