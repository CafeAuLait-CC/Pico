//! Coalesce nearby changed pixels into a short reading-order tour.
//! The grid is used only for proximity. Counts and bounds stay exact.
use super::*;
impl Comparison {
    pub fn changes(&self, threshold: u8) -> Vec<Stats> {
        let all = self.above(threshold);
        if all.bounds.is_none() {
            return Vec::new();
        }
        let src = &self.differences;
        let (w, h) = src.dimensions();
        let cell = 8.max(w.max(h).div_ceil(768));
        let (mut cols, mut rows) = (w.div_ceil(cell) as usize, h.div_ceil(cell) as usize);
        let mut grid = vec![Stats::default(); cols * rows];
        grid.par_chunks_mut(cols).enumerate().for_each(|(j, row)| {
            let y0 = j as u32 * cell;
            for y in y0..h.min(y0 + cell) {
                let start = (y * w) as usize;
                for (i, group) in src.as_raw()[start..start + w as usize]
                    .chunks(cell as usize)
                    .enumerate()
                {
                    let Some(a) = group.iter().position(|&v| v > threshold) else {
                        continue;
                    };
                    let b = group.iter().rposition(|&v| v > threshold).unwrap();
                    let count = group[a..=b].iter().filter(|&&v| v > threshold).count();
                    row[i].add(
                        Rect {
                            x: i as u32 * cell + a as u32,
                            y,
                            w: (b - a + 1) as u32,
                            h: 1,
                        },
                        count as u32,
                    )
                }
            }
        });
        loop {
            if let Some(groups) = group(&grid, cols, rows) {
                return groups;
            }
            let new_cols = cols.div_ceil(2);
            let mut smaller = vec![Stats::default(); new_cols * rows.div_ceil(2)];
            for (i, s) in grid.into_iter().enumerate() {
                if let Some(r) = s.bounds {
                    smaller[i / cols / 2 * new_cols + (i % cols) / 2].add(r, s.count)
                }
            }
            grid = smaller;
            cols = new_cols;
            rows = rows.div_ceil(2);
        }
    }
}
fn group(grid: &[Stats], cols: usize, rows: usize) -> Option<Vec<Stats>> {
    let mut seen = vec![false; grid.len()];
    let mut stack = Vec::new();
    let mut areas = Vec::new();
    for i in 0..grid.len() {
        if seen[i] || grid[i].count == 0 {
            continue;
        }
        if areas.len() == 128 {
            return None;
        }
        let mut stats = Stats::default();
        seen[i] = true;
        stack.push(i);
        while let Some(index) = stack.pop() {
            let s = grid[index];
            stats.add(s.bounds.unwrap(), s.count);
            let (x, y) = (index % cols, index / cols);
            for j in y.saturating_sub(1)..(y + 2).min(rows) {
                for k in x.saturating_sub(1)..(x + 2).min(cols) {
                    let next = j * cols + k;
                    if !seen[next] && grid[next].count != 0 {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
            }
        }
        areas.push(stats)
    }
    areas.sort_unstable_by_key(|s| {
        let r = s.bounds.unwrap();
        (r.y, r.x)
    });
    Some(areas)
}
