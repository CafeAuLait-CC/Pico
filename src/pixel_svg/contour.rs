//! A filled rectangle contributes +1 at its top left and bottom right,
//! -1 at the other corners (the mixed finite difference of coverage).
//! In the sum, internal edges and straight joins vanish. The non-zero
//! corners can be paired in row order for horizontal edges, then in
//! column order for vertical edges. No full-size masks per ink.
use std::fmt::{self, Write};

pub(super) struct Block {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

#[derive(Clone, Copy)]
struct Point {
    x: u16,
    y: u16,
    weight: i8,
}
impl Point {
    fn row(self) -> u32 {
        (u32::from(self.y) << 16) | u32::from(self.x)
    }
    fn column(self) -> u32 {
        (u32::from(self.x) << 16) | u32::from(self.y)
    }
}

fn corners(blocks: Vec<Block>) -> Vec<Point> {
    let mut points = Vec::with_capacity(blocks.len() * 4);
    for Block {
        left,
        top,
        right,
        bottom,
    } in blocks
    {
        points.extend([
            Point {
                x: left,
                y: top,
                weight: 1,
            },
            Point {
                x: right,
                y: top,
                weight: -1,
            },
            Point {
                x: left,
                y: bottom,
                weight: -1,
            },
            Point {
                x: right,
                y: bottom,
                weight: 1,
            },
        ]);
    }
    points.sort_unstable_by_key(|p| p.row());
    let mut n = 0;
    let mut i = 0;
    while i < points.len() {
        let mut point = points[i];
        i += 1;
        while i < points.len() && points[i].row() == point.row() {
            point.weight += points[i].weight;
            i += 1;
        }
        // Diagonally touching pixels meet at a shared vertex with two
        // independent turns. Keep one copy for each of the two loops.
        for _ in 0..point.weight.unsigned_abs() {
            points[n] = point;
            n += 1;
        }
    }
    points.truncate(n);
    points
}

fn vertical(points: &[Point]) -> Vec<u32> {
    let mut ids: Vec<u32> = (0..points.len() as u32).collect();
    ids.sort_unstable_by_key(|&i| {
        let p = points[i as usize];
        // At +2, west connects to north and east to south. At -2
        // west connects to south, so flip the order of the two copies.
        (p.column(), (i & 1 == 0) ^ (p.weight < 0))
    });
    let mut edges = vec![0; points.len()];
    for &[i, j] in ids.as_chunks::<2>().0 {
        edges[i as usize] = j;
        edges[j as usize] = i;
    }
    edges
}

pub(super) fn write(out: &mut String, blocks: Vec<Block>) -> fmt::Result {
    let points = corners(blocks);
    let mut edges = vertical(&points);
    let mut previous = None;
    for (i, &p) in points.iter().enumerate() {
        if edges[i] == u32::MAX {
            continue;
        }
        let (x, y) = (i32::from(p.x), i32::from(p.y));
        if let Some((a, b)) = previous
            && x >= a
            && y >= b
        {
            write!(out, "m{} {}", x - a, y - b)?;
        } else {
            write!(out, "M{x} {y}")?;
        }
        previous = Some((x, y));
        // The first point of each loop is its topmost, leftmost turn.
        // Wind clockwise around filled regions and anticlockwise around
        // holes so nonzero fill works in downstream editors as well.
        let mut horizontal = p.weight > 0;
        let mut at = i;
        loop {
            let next = if horizontal {
                at ^ 1
            } else {
                edges[at] as usize
            };
            edges[at] = u32::MAX;
            if next == i {
                break;
            }
            let a = points[at];
            let b = points[next];
            if horizontal {
                write!(out, "h{}", i32::from(b.x) - i32::from(a.x))?;
            } else {
                write!(out, "v{}", i32::from(b.y) - i32::from(a.y))?;
            }
            at = next;
            horizontal = !horizontal;
        }
        out.push('Z');
    }
    Ok(())
}
