//! A geometric selection stores two opposite pixel centers. Include both
//! coordinates, and fade inward only. The antialiasing band never extends
//! beyond the user's rectangle.
use super::*;
use rayon::prelude::*;

pub(super) fn paint(
    stroke: &Stroke,
    mask: &mut GrayImage,
    (ox, oy): (u32, u32),
    oval: bool,
    weight: impl Fn(u32, u32) -> u8 + Sync,
) {
    let &[(x0, y0), (x1, y1)] = stroke.points.as_slice() else {
        return;
    };
    let (left, top) = (x0.min(x1), y0.min(y1));
    let (right, bottom) = (x0.max(x1), y0.max(y1));
    let (width, height) = mask.dimensions();
    if width == 0 || height == 0 || right < ox || bottom < oy {
        return;
    }
    let a = left.saturating_sub(ox);
    let b = (right - ox).min(width - 1);
    let c = top.saturating_sub(oy);
    let d = (bottom - oy).min(height - 1);
    if a > b || c > d {
        return;
    }
    let rx = (right - left) as f32 * 0.5 + 0.5;
    let ry = (bottom - top) as f32 * 0.5 + 0.5;
    let inv_x = 1. / rx;
    let inv_y = 1. / ry;
    let fade = stroke.softness.min(100) as f32 / 100.;
    let edge = fade * rx.min(ry);
    mask.par_chunks_exact_mut(width as usize)
        .enumerate()
        .skip(c as usize)
        .take((d - c + 1) as usize)
        .for_each(|(j, line)| {
            let y = oy + j as u32;
            let dy = ((y - top) as f32 + 0.5 - ry).abs();
            let v = dy * inv_y;
            for (i, p) in line[a as usize..=b as usize].iter_mut().enumerate() {
                let x = ox + a + i as u32;
                let dx = ((x - left) as f32 + 0.5 - rx).abs();
                let coverage = if oval {
                    let u = dx * inv_x;
                    if (u + 0.5 * inv_x).powi(2) + (v + 0.5 * inv_y).powi(2) <= (1. - fade).powi(2)
                    {
                        255
                    } else if (u - 0.5 * inv_x).max(0.).powi(2) + (v - 0.5 * inv_y).max(0.).powi(2)
                        >= 1.
                    {
                        continue;
                    } else if edge >= 2. {
                        smooth((1. - (u * u + v * v).sqrt()) / fade)
                    } else {
                        // Subpixel coverage is needed only on boundary pixels.
                        let mut count = 0;
                        for sy in [-0.375, -0.125, 0.125, 0.375] {
                            let yy = ((dy + sy) * inv_y).powi(2);
                            for sx in [-0.375, -0.125, 0.125, 0.375] {
                                let squared = ((dx + sx) * inv_x).powi(2) + yy;
                                if squared <= 1. {
                                    count += if fade > 0. {
                                        u32::from(smooth((1. - squared.sqrt()) / fade))
                                    } else {
                                        255
                                    };
                                }
                            }
                        }
                        ((count + 8) / 16) as u8
                    }
                } else if edge > 0. {
                    smooth((rx - dx).min(ry - dy) / edge)
                } else {
                    255
                };
                if coverage > 0 {
                    stroke.blend(p, coverage, weight(x, y));
                }
            }
        })
}
fn smooth(t: f32) -> u8 {
    let x = t.clamp(0., 1.);
    (255. * x * x * (3. - 2. * x)).round() as u8
}
