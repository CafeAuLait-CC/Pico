//! Exact pixel geometry with no linked or embedded bitmap. Merge identical
//! horizontal runs across rows, then join their boundaries per RGBA paint.
mod contour;
use anyhow::{Result, ensure};
use contour::Block;
use image::RgbaImage;
use std::{collections::BTreeMap, fmt::Write};

#[derive(Clone, Copy)]
struct Band {
    x: usize,
    end: usize,
    top: usize,
    color: [u8; 4],
}

pub fn encode(src: &RgbaImage) -> Result<Vec<u8>> {
    let (w, h) = src.dimensions();
    crate::edit::check_size((w, h))?;
    let mut paints = BTreeMap::<[u8; 4], Vec<Block>>::new();
    let mut count = 0;
    let mut close = |band: Band, bottom: usize| -> Result<()> {
        count += 1;
        ensure!(
            count <= 300_000,
            tr!("色块过于零散，请缩小图片或改用彩色描摹")
        );
        paints.entry(band.color).or_default().push(Block {
            left: band.x as u16,
            right: band.end as u16,
            top: band.top as u16,
            bottom: bottom as u16,
        });
        ensure!(
            paints.len() <= 8192,
            tr!("原色超过 8192 种，请改用彩色描摹")
        );
        Ok(())
    };
    let mut active: Vec<Band> = vec![];
    let mut next = vec![];
    for (y, row) in src.as_chunks::<4>().0.chunks_exact(w as usize).enumerate() {
        let mut previous = active.drain(..).peekable();
        let mut x = 0;
        while x < row.len() {
            let color = row[x];
            let mut end = x + 1;
            while end < row.len() && row[end] == color {
                end += 1;
            }
            if color[3] != 0 {
                while let Some(old) = previous.next_if(|b| b.x < x) {
                    close(old, y)?;
                }
                let band = previous
                    .next_if(|b| b.x == x && b.end == end && b.color == color)
                    .unwrap_or(Band {
                        x,
                        end,
                        top: y,
                        color,
                    });
                next.push(band);
            }
            x = end;
        }
        for old in previous {
            close(old, y)?;
        }
        std::mem::swap(&mut active, &mut next);
    }
    for old in active {
        close(old, h as usize)?;
    }
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges">"#
    );
    for ([r, g, b, a], blocks) in paints {
        write!(svg, r##"<path fill="#{r:02x}{g:02x}{b:02x}""##)?;
        if a != 255 {
            write!(svg, r#" fill-opacity="{:.7}""#, a as f64 / 255.)?;
        }
        svg.push_str(" d=\"");
        contour::write(&mut svg, blocks)?;
        svg.push_str("\"/>\n");
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}
