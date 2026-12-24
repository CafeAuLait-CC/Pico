//! Remove tiny selected islands and fill enclosed holes without changing
//! edges on larger shapes. Reuse one queue, flag plane and run buffer,
//! even for noisy masks with thousands of tiny connected components.
use super::*;

pub(crate) fn clean(mask: &mut GrayImage, specks: u16, holes: u16) {
    let dim = mask.dimensions();
    let (w, h) = (dim.0 as usize, dim.1 as usize);
    let pixels = mask.as_mut();
    let mut active = vec![false; pixels.len()];
    let mut spans = Vec::new();
    let mut queue = VecDeque::new();
    for (limit, fill) in [(specks as usize, 0u8), (holes as usize, 255u8)] {
        if limit == 0 {
            continue;
        }
        for (bit, &a) in active.iter_mut().zip(pixels.iter()) {
            *bit = a != fill;
        }
        for i in 0..pixels.len() {
            if !active[i] {
                continue;
            }
            let mut area = 0;
            spans.clear();
            visit_reusing(
                dim,
                Scope::Point((i % w) as u32, (i / w) as u32),
                &[],
                &mut queue,
                |i| std::mem::take(&mut active[i]),
                |y, left, end| {
                    if area > limit {
                        return;
                    }
                    if fill == 255 && (y == 0 || y == h - 1 || left == 0 || end == w) {
                        area = limit + 1;
                        return;
                    }
                    area += end - left;
                    spans.push(y * w + left..y * w + end)
                },
            );
            if area <= limit {
                for span in &spans {
                    pixels[span.clone()].fill(fill);
                }
            }
        }
    }
}
