//! Render two independent identifying colors at subpixel scale. Verify the
//! second sample so blended edges and bitmaps cannot masquerade as paths.
//! For gradient definitions one additional ramp locates the nearest stop.
use super::*;
use resvg::tiny_skia::{Pixmap, Transform};

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaintId(pub(super) usize);

pub(super) fn hex(c: Color) -> [u8; 7] {
    let digits = b"0123456789abcdef";
    let mut bytes = [b'#'; 7];
    for (v, dst) in c.iter().zip(bytes[1..].as_chunks_mut::<2>().0) {
        dst[0] = digits[(v >> 4) as usize];
        dst[1] = digits[(v & 15) as usize];
    }
    bytes
}

fn code(i: usize) -> Color {
    [
        ((i & 31) * 8 + 4) as u8,
        (((i >> 5) & 31) * 8 + 4) as u8,
        (((i >> 10) & 31) * 8 + 4) as u8,
    ]
}

impl Repaint {
    pub fn pick(&self, at: (f32, f32)) -> Result<(usize, PaintId)> {
        self.locate(at, false)
    }
    pub fn pick_paint(&self, at: (f32, f32)) -> Result<(usize, PaintId)> {
        self.locate(at, true)
    }
    fn locate(&self, (u, v): (f32, f32), gradients: bool) -> Result<(usize, PaintId)> {
        #[derive(Clone, Copy)]
        enum Hit {
            Solid(usize),
            Gradient(usize),
        }

        ensure!(
            (0.0..=1.).contains(&u) && (0.0..=1.).contains(&v),
            tr!("点击位置超出画布")
        );
        let mut raw = self.palette.svg.clone();
        let mut ids: Vec<_> = self
            .palette
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.direct)
            .map(|(i, _)| Hit::Solid(i))
            .collect();
        if gradients {
            ids.extend((0..self.gradients().len()).map(Hit::Gradient));
        }
        ensure!(
            ids.len() <= 32768,
            tr!("SVG 的填充和描边过多，请从色板选择")
        );
        let patch = |raw: &mut [u8], hit: Hit, color: Option<Color>| {
            let mut fill = |i: usize, c: Color| {
                let slot = &self.palette.slots[i];
                raw[slot.start..slot.start + 7].copy_from_slice(&hex(c));
            };
            match hit {
                Hit::Solid(i) => fill(i, color.unwrap()),
                Hit::Gradient(g) => {
                    let gradient = &self.gradients()[g];
                    for i in 0..gradient.count() {
                        let id = gradient.id(i).unwrap();
                        let c = color.unwrap_or_else(|| {
                            let x = (self.stop(id).unwrap().original_offset * 255.).round() as u8;
                            [x, 0, 255 - x]
                        });
                        fill(id.0, c);
                    }
                }
            }
        };
        for (i, &hit) in ids.iter().enumerate() {
            patch(&mut raw, hit, Some(code(i)))
        }
        let sample = |bytes: &[u8]| -> Result<Color> {
            let tree = files::svg_tree(bytes)?;
            let size = tree.size();
            let scale = 8.;
            let transform = Transform::from_row(
                scale,
                0.,
                0.,
                scale,
                0.5 - scale * u * size.width(),
                0.5 - scale * v * size.height(),
            );
            let mut pixel = Pixmap::new(1, 1).unwrap();
            resvg::render(&tree, transform, &mut pixel.as_mut());
            let p = pixel.pixel(0, 0).unwrap().demultiply();
            ensure!(p.alpha() > 80, tr!("请点击较实的图形内部"));
            Ok([p.red(), p.green(), p.blue()])
        };
        let first = sample(&raw)?;
        let [a, b, c] = first.map(|n| usize::from(n >> 3));
        let key = a + (b << 5) + (c << 10);
        let &hit = ids.get(key).context(tr!("请点击填充、描边或渐变内部"))?;
        let close = |a: Color, b: Color| a.into_iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2);
        ensure!(
            close(first, code(key)),
            tr!("无法确定图形，请避开边缘或叠色区域")
        );
        let check = first.map(|n| 255 - n);
        patch(&mut raw, hit, Some(check));
        ensure!(
            close(sample(&raw)?, check),
            tr!("无法确定图形，请避开边缘或叠色区域")
        );
        let index = match hit {
            Hit::Solid(i) => i,
            Hit::Gradient(g) => {
                patch(&mut raw, hit, None);
                let [red, green, blue] = sample(&raw)?;
                ensure!(
                    green <= 3 && red.abs_diff(255 - blue) <= 4,
                    tr!("请从渐变条选择色标")
                );
                let t = (f32::from(red) + f32::from(255 - blue)) / 510.;
                let ramp = &self.gradients()[g];
                (0..ramp.count())
                    .filter_map(|i| self.stop(ramp.id(i)?))
                    .min_by(|a, b| (a.offset - t).abs().total_cmp(&(b.offset - t).abs()))
                    .context(tr!("没有渐变色标"))?
                    .id
                    .0
            }
        };
        let slot = &self.palette.slots[index];
        let index_in_palette = self
            .colors()
            .iter()
            .position(|(c, _)| *c == slot.color)
            .context(tr!("原色不存在"))?;
        Ok((index_in_palette, PaintId(index)))
    }
}
