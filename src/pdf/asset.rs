//! Classify before allocating an RGB copy of a large document scan.
//! Keep a page in RGB if it contains even one visible colored pixel.
use anyhow::Result;
use flate2::{Compression, write::ZlibEncoder};
use image::{RgbaImage, codecs::jpeg::JpegEncoder};
use rayon::prelude::*;
use std::io::Write;

#[derive(PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
enum Channels {
    Binary,
    Gray,
    Rgb,
}

fn white_matte([v, _, _, a]: &[u8; 4]) -> u8 {
    255 - (((255 - u16::from(*v)) * u16::from(*a) + 127) / 255) as u8
}

fn classify(src: &RgbaImage) -> Channels {
    src.as_chunks::<4>()
        .0
        .par_chunks(16384)
        .map(|chunk| {
            let mut result = Channels::Binary;
            for &[r, g, b, a] in chunk {
                if a == 0 {
                    continue;
                }
                if r != g || g != b {
                    return Channels::Rgb;
                }
                if r != 255 && (r != 0 || a != 255) {
                    result = Channels::Gray
                }
            }
            result
        })
        .max()
        .unwrap_or(Channels::Rgb)
}

pub(super) struct Asset {
    pub space: &'static str,
    pub bits: u8,
    pub filter: &'static str,
    pub bytes: Vec<u8>,
}
pub(super) fn encode(src: &RgbaImage, quality: Option<u8>) -> Result<Asset> {
    if let Some(q) = quality {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, q.clamp(1, 100))
            .encode_image(&crate::edit::flatten(src, [255; 3]))?;
        return Ok(Asset {
            space: "DeviceRGB",
            bits: 8,
            filter: "DCTDecode",
            bytes,
        });
    }
    let format = classify(src);
    let mut zip = ZlibEncoder::new(
        Vec::new(),
        if format == Channels::Rgb {
            Compression::fast()
        } else {
            Compression::default()
        },
    );
    let pixels = src.as_chunks::<4>().0;
    let (bits, space) = match format {
        Channels::Rgb => {
            zip.write_all(crate::edit::flatten(src, [255; 3]).as_raw())?;
            (8, "DeviceRGB")
        }
        Channels::Gray => {
            let mut buf = [0; 16384];
            for chunk in pixels.chunks(buf.len()) {
                for (value, p) in buf.iter_mut().zip(chunk) {
                    *value = white_matte(p);
                }
                zip.write_all(&buf[..chunk.len()])?;
            }
            (8, "DeviceGray")
        }
        Channels::Binary => {
            // PDF samples are MSB first, with zero padding at the end
            // of each scan line, never between adjacent samples.
            let width = src.width() as usize;
            let mut packed = vec![0; width.div_ceil(8)];
            for row in pixels.chunks_exact(width) {
                for (byte, group) in packed.iter_mut().zip(row.chunks(8)) {
                    *byte = group.iter().enumerate().fold(0, |n, (i, p)| {
                        n | (u8::from(p[3] == 0 || p[0] == 255) << (7 - i))
                    });
                }
                zip.write_all(&packed)?;
            }
            (1, "DeviceGray")
        }
    };
    Ok(Asset {
        bits,
        space,
        filter: "FlateDecode",
        bytes: zip.finish()?,
    })
}
