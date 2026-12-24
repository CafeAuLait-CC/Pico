//! Use an exact replacement rectangle, never an alpha overlay. A transparent
//! pixel in APNG or WebP must also be able to erase an opaque one from the last frame.
use crate::edit::Rect;
use std::borrow::Cow;

#[derive(Default)]
pub(super) struct Delta<const N: usize> {
    previous: Vec<u8>,
}

pub(super) struct Patch<'a> {
    pub area: Rect,
    pub data: Cow<'a, [u8]>,
    pub identical: bool,
}

impl<const N: usize> Delta<N> {
    pub fn update(&mut self, pixels: Vec<u8>, w: u32, h: u32) -> Patch<'_> {
        self.patch(pixels, w, h, false)
    }
    pub fn patch(&mut self, pixels: Vec<u8>, w: u32, h: u32, even_origin: bool) -> Patch<'_> {
        let full = Rect { x: 0, y: 0, w, h };
        if pixels.len() > 32 << 20 {
            return Patch {
                area: full,
                data: Cow::Owned(pixels),
                identical: false,
            };
        }
        let stride = w as usize * N;
        let old = std::mem::replace(&mut self.previous, pixels);
        let current = self.previous.as_slice();
        let mut area = full;
        let mut identical = false;
        if !old.is_empty() {
            let (mut x, mut y, mut end_x, mut end_y) = (w as usize, h as usize, 0, 0);
            for (i, (before, after)) in old
                .chunks_exact(stride)
                .zip(current.chunks_exact(stride))
                .enumerate()
            {
                if before == after {
                    continue;
                }
                y = y.min(i);
                end_y = i + 1;
                let mut pairs = before
                    .as_chunks::<N>()
                    .0
                    .iter()
                    .zip(after.as_chunks::<N>().0);
                if x > 0
                    && let Some(first) = pairs.clone().position(|(a, b)| a != b)
                {
                    x = x.min(first)
                }
                if end_x < w as usize
                    && let Some(last) = pairs.rposition(|(a, b)| a != b)
                {
                    end_x = end_x.max(last + 1)
                }
            }
            if even_origin {
                x &= !1;
                y &= !1;
            }
            identical = end_y == 0;
            area = if identical {
                // Keep a real frame for timing and frame-number round trips.
                Rect {
                    x: 0,
                    y: 0,
                    w: 1,
                    h: 1,
                }
            } else {
                Rect {
                    x: x as u32,
                    y: y as u32,
                    w: (end_x - x) as u32,
                    h: (end_y - y) as u32,
                }
            };
        }
        let begin = area.y as usize * stride;
        let rows = &current[begin..begin + area.h as usize * stride];
        let data = if area.w == w {
            Cow::Borrowed(rows)
        } else {
            let start = area.x as usize * N;
            let len = area.w as usize * N;
            let mut v = Vec::with_capacity(len * area.h as usize);
            for row in rows.chunks_exact(stride) {
                v.extend_from_slice(&row[start..start + len]);
            }
            Cow::Owned(v)
        };
        Patch {
            area,
            data,
            identical,
        }
    }
}
