//! Arrange OCR boxes as tab-separated cells. The source observations are
//! immutable. Separators only move whole observations between cells.
use super::Line;
use crate::edit::Rect;
use anyhow::{Result, ensure};
use std::sync::Arc;

const MAX_COLS: usize = 64;
const MAX_ROWS: usize = 2048;

#[derive(Clone)]
pub struct Table {
    lines: Arc<[Arc<Line>]>,
    original_rows: Arc<[u32]>,
    pub area: Rect,
    x: Vec<u32>,
    y: Vec<u32>,
    cells: Vec<Vec<String>>,
}

/// Lightweight undo snapshot. Dense cell strings are regenerated on restore.
#[derive(Clone)]
pub struct TableState {
    lines: Arc<[Arc<Line>]>,
    original_rows: Arc<[u32]>,
    area: Rect,
    x: Vec<u32>,
    y: Vec<u32>,
}

fn center(r: Rect) -> (u32, u32) {
    (r.x + r.w / 2, r.y + r.h / 2)
}

fn separators(lines: &[Line]) -> (Vec<u32>, Vec<u32>) {
    let mut heights: Vec<_> = lines.iter().map(|l| l.area.h).collect();
    heights.sort_unstable();
    let typical = heights[heights.len() / 2].max(1);
    let mut rows = Vec::<Vec<Rect>>::new();
    let mut first = 0;
    let mut last = 0;
    let mut cuts = vec![];
    for line in lines {
        let r = line.area;
        let (_, cy) = center(r);
        // Group small baseline deviations without chaining two close rows.
        if rows.is_empty() || cy - first > typical * 3 / 5 {
            if !rows.is_empty() {
                cuts.push((last + cy).div_ceil(2));
            }
            first = cy;
            rows.push(vec![]);
        }
        rows.last_mut().unwrap().push(r);
        last = cy;
    }

    // Narrow, well-constrained gutters are processed first. A wide gap
    // from a missing middle cell should support an existing separator,
    // not introduce an extra column in the middle of its neighbours.
    let mut gaps = vec![];
    for row in &mut rows {
        row.sort_by_key(|r| r.x);
        for pair in row.windows(2) {
            let left = pair[0].x + pair[0].w;
            let right = pair[1].x;
            if right.saturating_sub(left) > typical * 2 / 5 {
                gaps.push((left, right));
            }
        }
    }
    gaps.sort_unstable_by_key(|&(l, r)| (r - l, l));
    let mut gutters: Vec<(u32, u32, usize)> = vec![];
    for (lo, hi) in gaps {
        let mut found = false;
        for (a, b, count) in &mut gutters {
            if *a >= hi || *b <= lo {
                continue;
            }
            let overlap = hi.min(*b) - lo.max(*a);
            if overlap * 3 < (*b - *a).min(hi - lo) {
                continue;
            }
            *a = lo.max(*a);
            *b = hi.min(*b);
            *count += 1;
            found = true;
        }
        if !found {
            gutters.push((lo, hi, 1));
        }
    }
    let mut columns: Vec<_> = gutters
        .into_iter()
        .filter(|&(_, _, n)| n >= 2 || rows.len() <= 2)
        .map(|(a, b, _)| (a + b) / 2)
        .collect();
    columns.sort_unstable();
    columns.dedup();
    (columns, cuts)
}

impl Table {
    pub fn new<'a>(input: impl IntoIterator<Item = &'a Line>) -> Result<Self> {
        let mut lines: Vec<_> = input.into_iter().cloned().collect();
        ensure!(!lines.is_empty(), tr!("请先识别文字"));
        ensure!(
            lines.len() <= 8192 && lines.iter().all(|l| l.area.fits((32768, 32768))),
            tr!("文字过多或位置无效，请缩小识别范围")
        );
        lines.sort_by_key(|l| {
            let (x, y) = center(l.area);
            (y, x)
        });
        let x0 = lines.iter().map(|l| l.area.x).min().unwrap();
        let y0 = lines.iter().map(|l| l.area.y).min().unwrap();
        let x1 = lines.iter().map(|l| l.area.x + l.area.w).max().unwrap();
        let y1 = lines.iter().map(|l| l.area.y + l.area.h).max().unwrap();
        let (x, y) = separators(&lines);
        ensure!(
            x.len() < MAX_COLS && y.len() < MAX_ROWS,
            tr!("表格超过 64 列或 2048 行，请缩小识别范围")
        );
        // Preserve reading order when manual row and column merges
        // put several original lines in the same cell.
        lines.sort_by_key(|l| {
            (
                y.partition_point(|&v| v <= center(l.area).1),
                center(l.area).0,
            )
        });
        let mut t = Self {
            lines: lines.into_iter().map(Arc::new).collect(),
            original_rows: y.clone().into(),
            area: Rect {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            },
            x,
            y,
            cells: vec![],
        };
        t.fill();
        Ok(t)
    }
    pub fn snapshot(&self) -> TableState {
        TableState {
            lines: self.lines.clone(),
            original_rows: self.original_rows.clone(),
            area: self.area,
            x: self.x.clone(),
            y: self.y.clone(),
        }
    }
    pub fn restore(&mut self, state: TableState) {
        self.lines = state.lines;
        self.original_rows = state.original_rows;
        self.area = state.area;
        self.x = state.x;
        self.y = state.y;
        self.fill();
    }
    pub fn cell_rect(&self, row: usize, col: usize) -> Option<Rect> {
        let span = |i: usize, cuts: &[u32], start: u32, len: u32| {
            if i > cuts.len() {
                return None;
            }
            let a = if i == 0 { start } else { cuts[i - 1] };
            let b = cuts.get(i).copied().unwrap_or(start + len);
            Some((a, b - a))
        };
        let r = self.area;
        let (x, w) = span(col, &self.x, r.x, r.w)?;
        let (y, h) = span(row, &self.y, r.y, r.h)?;
        Some(Rect { x, y, w, h })
    }
    /// Replace the observations in a cell with one block at its centre.
    /// Later changes to the grid treat it like any other OCR result.
    pub fn correct(&mut self, row: usize, col: usize, value: &str) -> Result<bool> {
        let Some(area) = self.cell_rect(row, col) else {
            anyhow::bail!(tr!("此单元格已不存在"))
        };
        let text = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.cells[row][col] == text {
            return Ok(false);
        }
        ensure!(text.chars().count() <= 512, tr!("单格最多支持 512 个字符"));
        let mut lines: Vec<_> = self
            .lines
            .iter()
            .filter(|line| {
                let (x, y) = center(line.area);
                !area.contains(x, y)
            })
            .cloned()
            .collect();
        if !text.is_empty() {
            ensure!(lines.len() < 16384, tr!("请缩小表格范围"));
            let key = |r: Rect| {
                let (x, y) = center(r);
                (self.original_rows.partition_point(|&v| v <= y), x)
            };
            let at = lines.partition_point(|l| key(l.area) < key(area));
            lines.insert(at, Arc::new(Line { area, text }));
        }
        self.lines = lines.into();
        self.fill();
        Ok(true)
    }
    pub fn columns(&self) -> usize {
        self.x.len() + 1
    }
    pub fn rows(&self) -> &[Vec<String>] {
        &self.cells
    }
    pub fn cuts(&self, horizontal: bool) -> &[u32] {
        if horizontal { &self.y } else { &self.x }
    }
    fn fill(&mut self) {
        let mut cells = vec![vec![String::new(); self.columns()]; self.y.len() + 1];
        for line in self.lines.iter() {
            let (x, y) = center(line.area);
            let i = self.y.partition_point(|&v| v <= y);
            let j = self.x.partition_point(|&v| v <= x);
            let cell = &mut cells[i][j];
            for part in line.text.split_whitespace() {
                if !cell.is_empty() {
                    cell.push(' ');
                }
                cell.push_str(part);
            }
        }
        self.cells = cells;
    }
    pub fn toggle(&mut self, horizontal: bool, at: u32, tolerance: u32) -> Result<u32> {
        let r = self.area;
        let (values, lo, hi, max) = if horizontal {
            (&mut self.y, r.y, r.y + r.h, MAX_ROWS)
        } else {
            (&mut self.x, r.x, r.x + r.w, MAX_COLS)
        };
        let changed = if let Some((i, _)) = values
            .iter()
            .enumerate()
            .min_by_key(|&(_, &v)| v.abs_diff(at))
            .filter(|&(_, &v)| v.abs_diff(at) <= tolerance)
        {
            values.remove(i)
        } else {
            ensure!(at > lo && at < hi, tr!("请在表格范围内添加分隔线"));
            ensure!(values.len() + 1 < max, tr!("已达到分隔线上限"));
            values.insert(values.partition_point(|&v| v < at), at);
            at
        };
        self.fill();
        Ok(changed)
    }
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, row) in self.cells.iter().enumerate() {
            if i != 0 {
                out.push('\n');
            }
            for (j, cell) in row.iter().enumerate() {
                if j != 0 {
                    out.push('\t');
                }
                let value = cell.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '\u{feff}' | '\u{200b}')
                });
                if value.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
                    && !value.parse::<f64>().is_ok_and(f64::is_finite)
                {
                    out.push('\'');
                }
                out.push_str(cell);
            }
        }
        out
    }
}
