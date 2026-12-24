//! Represent coverage as nested, increasingly opaque, white shapes in a
//! luminance mask. Apply it once to the complete opaque color group, so
//! overlapping color paths don't independently accumulate opacity.
use super::*;
use std::fmt::Write;

pub(super) struct Cache {
    size: (u32, u32),
    alpha: Vec<u8>,
    contour: Contour,
    speckle: u8,
    wrapper: String,
}

impl Cache {
    fn matches(&self, img: &RgbaImage, trace: Trace) -> bool {
        self.size == img.dimensions()
            && self.contour == trace.contour
            && self.speckle == trace.speckle
            && self.alpha.iter().copied().eq(img.pixels().map(|p| p[3]))
    }
}

// Allocate eight translucent levels, or nine if the extra path more than
// halves a significant error (e.g. a large translucent logo over a shadow).
// DP over the nonempty histogram entries, with a bound of 16/255 on
// quantization error even for rare samples. Preserve 0 and 255 separately.
fn levels(img: &RgbaImage) -> Vec<(u8, u8)> {
    let mut hist = [0u64; 256];
    for p in img.pixels() {
        hist[p[3] as usize] += 1;
    }
    let alpha: Vec<_> = (1..=254u8).filter(|&a| hist[a as usize] != 0).collect();
    let mut result = if alpha.len() <= 8 {
        alpha.iter().map(|&a| (a, a)).collect()
    } else {
        optimize(&alpha, &hist)
    };
    if hist[255] > 0 {
        result.push((255, 255))
    }
    result
}

fn optimize(alpha: &[u8], hist: &[u64; 256]) -> Vec<(u8, u8)> {
    let n = alpha.len();
    let mut cost = vec![u64::MAX; n + 1];
    cost[0] = 0;
    let mut steps = vec![vec![(0, 0); n + 1]; 9];
    let mass = hist[1..255].iter().sum::<u64>();
    let mut count = 8;
    for (i, step) in steps.iter_mut().enumerate() {
        let mut next = vec![u64::MAX; n + 1];
        for end in i + 1..=n {
            let last = u64::from(alpha[end - 1]);
            let (mut mass, mut sum, mut sq) = (0, 0, 0);
            for start in (i..end).rev() {
                let first = u64::from(alpha[start]);
                if last - first > 32 {
                    break;
                }
                let count = hist[first as usize];
                mass += count;
                sum += first * count;
                sq += first * first * count;
                if cost[start] == u64::MAX {
                    continue;
                }
                let mean = ((sum + mass / 2) / mass).clamp(last.saturating_sub(16), first + 16);
                let loss = cost[start] + sq + mean * mean * mass - 2 * mean * sum;
                if loss < next[end] {
                    next[end] = loss;
                    step[end] = (start, mean as u8);
                }
            }
        }
        if i == 8 && cost[n] > 16 * mass && 2 * next[n] < cost[n] {
            count = 9;
        }
        cost = next;
    }
    // Eight intervals of width 32 suffice for every possible histogram.
    debug_assert!(cost[n] < u64::MAX);
    let mut end = n;
    let mut output = Vec::with_capacity(count);
    for step in steps[..count].iter().rev() {
        let (start, a) = step[end];
        output.push((alpha[start], a));
        end = start;
    }
    output.reverse();
    output
}

fn contents(svg: &str) -> Result<(usize, usize)> {
    let start = svg.find("<svg ").context(tr!("缺少 SVG 根元素"))?;
    let start = start + svg[start..].find('>').context(tr!("SVG 画布不完整"))? + 1;
    let end = svg.rfind("</svg>").context(tr!("SVG 缺少结束标记"))?;
    ensure!(start <= end, tr!("SVG 内容不完整"));
    Ok((start, end))
}

fn wrapper(img: &RgbaImage, trace: Trace) -> Result<String> {
    let (w, h) = img.dimensions();
    let levels = levels(img);
    let &(_, base) = levels.first().context(tr!("没有可见像素"))?;
    let initial = f64::from(base) / 255.;
    if levels.len() == 1 {
        return Ok(if base == 255 {
            String::new()
        } else {
            format!(r#"<g opacity="{initial:.7}">"#)
        });
    }
    let mut out = format!(
        r##"<defs><mask id="coverage" maskUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#fff" opacity="{initial:.7}"/>"##
    );
    let mut prev = base;
    for &(threshold, value) in &levels[1..] {
        let mono = Trace {
            mode: TraceMode::Mono,
            source: MonoSource::Alpha,
            ink: [255; 3],
            threshold,
            layered: false,
            ..trace
        };
        let shape = mono.render(img, img.dimensions(), &mut None)?;
        if !shape.contains("<path") {
            continue;
        }
        let (i, j) = contents(&shape)?;
        // prev + (1-prev)*opacity == value, in normalized units.
        let opacity = f64::from(value - prev) / f64::from(255 - prev);
        write!(out, r#"<g opacity="{opacity:.7}">{}</g>"#, &shape[i..j])?;
        ensure!(
            out.len() <= 32 << 20,
            tr!("透明度蒙版过大，请减少杂点或缩小图片")
        );
        prev = value;
    }
    out.push_str(r#"</mask></defs><g mask="url(#coverage)">"#);
    Ok(out)
}

pub(super) fn wrap(
    mut svg: String,
    img: &RgbaImage,
    trace: Trace,
    cache: &mut Option<Cache>,
) -> Result<String> {
    let fresh;
    let open = if let Some(hit) = cache.as_ref().filter(|c| c.matches(img, trace)) {
        &hit.wrapper
    } else {
        fresh = wrapper(img, trace)?;
        *cache = (img.len() / 4 <= 1_048_576 && fresh.len() <= 4 << 20).then(|| Cache {
            size: img.dimensions(),
            alpha: img.pixels().map(|p| p[3]).collect(),
            contour: trace.contour,
            speckle: trace.speckle,
            wrapper: fresh.clone(),
        });
        &fresh
    };
    if !open.is_empty() {
        ensure!(
            svg.len() + open.len() + 4 <= 32 << 20,
            tr!("SVG 超过 32 MB，请减少杂点或缩小图片")
        );
        let (i, j) = contents(&svg)?;
        svg.insert_str(j, "</g>");
        svg.insert_str(i, open);
    }
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opacity_clusters_respect_rare_shadows_and_preserve_solid() {
        let img = RgbaImage::from_fn(4096, 1, |x, _| {
            image::Rgba([36, 63, 123, if x < 256 { x as u8 } else { 129 }])
        });
        let table = levels(&img);
        assert_eq!(table.len(), 10);
        assert_eq!(table.last(), Some(&(255, 255)));
        let value = |a| table.iter().rev().find(|&&(min, _)| min <= a).unwrap().1;
        assert!((1..=255).all(|x| value(x).abs_diff(x) <= 16));
        assert!(value(129).abs_diff(129) <= 1);
    }
}
