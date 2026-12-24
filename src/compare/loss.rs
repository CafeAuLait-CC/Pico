//! Find patches worth checking after compression without keeping a
//! full-resolution difference map. Distances match the Compare tool.
use super::*;

#[derive(Clone, Debug, Default)]
pub struct Loss {
    pub changed: usize,
    pub centers: Vec<(u32, u32)>,
}

const TILE: usize = 24;
#[derive(Clone, Copy, Default)]
struct Block {
    changed: u32,
    energy: u32,
    peak: u8,
    pos: (u32, u32),
}

impl Loss {
    pub fn measure(a: &RgbaImage, b: &RgbaImage, threshold: u8) -> Result<Self> {
        let dim = a.dimensions();
        check_size(dim)?;
        ensure!(dim == b.dimensions(), tr!("比较的尺寸不同"));
        let (w, h) = (dim.0 as usize, dim.1 as usize);
        let (cols, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        let mut grid = vec![Block::default(); cols * rows];
        let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
        grid.par_chunks_mut(cols)
            .enumerate()
            .for_each(|(ty, blocks)| {
                for y in ty * TILE..h.min((ty + 1) * TILE) {
                    let start = y * w;
                    for (x, (p, q)) in a[start..start + w].iter().zip(&b[start..]).enumerate() {
                        if p == q {
                            continue;
                        }
                        let d = deviation(p, q);
                        let block = &mut blocks[x / TILE];
                        block.changed += u32::from(d > threshold);
                        // Limit the contribution of a single outlier. A patch of
                        // smaller changes around text can be more informative.
                        block.energy += u32::from(d.min(64)).pow(2);
                        if d > block.peak {
                            block.peak = d;
                            block.pos = (x as u32, y as u32);
                        }
                    }
                }
            });
        let mut changed = 0;
        let mut candidates = Vec::new();
        for (i, tile) in grid.iter().enumerate() {
            changed += tile.changed as usize;
            if tile.peak == 0 {
                continue;
            }
            let (x, y) = (i % cols, i / cols);
            let mut score = 3 * tile.energy;
            for j in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                for k in x.saturating_sub(1)..=(x + 1).min(cols - 1) {
                    score += grid[j * cols + k].energy;
                }
            }
            candidates.push((std::cmp::Reverse(score), tile.pos));
        }
        candidates.sort_unstable();
        let mut centers = Vec::new();
        for (_, (x, y)) in candidates {
            if centers
                .iter()
                .all(|&(a, b)| x.abs_diff(a) >= 144 || y.abs_diff(b) >= 80)
            {
                centers.push((x, y));
                if centers.len() == 8 {
                    break;
                }
            }
        }
        Ok(Self { changed, centers })
    }
}
