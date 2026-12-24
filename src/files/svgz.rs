//! Expand a single gzip member with an explicit ceiling before parsing XML.
//! Stored Source.svg is always plain UTF-8, including for clipboard input.
use super::*;
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use std::io::Read;

const LIMIT: usize = 32 << 20;
pub(super) fn expand(data: Vec<u8>) -> Result<Vec<u8>> {
    ensure!(data.len() <= LIMIT, tr!("SVG 超过 32 MB"));
    if data.starts_with(&[0x1f, 0x8b]) {
        unpack(&data)
    } else {
        Ok(data)
    }
}
pub(crate) fn unpack(bytes: &[u8]) -> Result<Vec<u8>> {
    ensure!(bytes.len() <= LIMIT, tr!("SVGZ 超过 32 MB"));
    let mut decoder = GzDecoder::new(bytes);
    let mut xml = Vec::new();
    (&mut decoder)
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut xml)
        .context(tr!("SVGZ 压缩数据无效"))?;
    ensure!(xml.len() <= LIMIT, tr!("SVGZ 展开后超过 32 MB"));
    ensure!(
        decoder.into_inner().is_empty(),
        tr!("SVGZ 含额外压缩段或尾部数据")
    );
    ensure!(
        !xml.starts_with(&[0x1f, 0x8b]),
        tr!("不支持嵌套压缩的 SVGZ")
    );
    Ok(xml)
}

impl Format {
    pub fn is_svg(self) -> bool {
        matches!(self, Self::Svg | Self::Svgz)
    }
    pub(super) fn pack(self, xml: Vec<u8>) -> Result<Vec<u8>> {
        ensure!(xml.len() <= LIMIT, tr!("SVG 超过 32 MB"));
        if self == Self::Svgz {
            let mut zip = GzEncoder::new(Vec::new(), Compression::default());
            zip.write_all(&xml)?;
            let data = zip.finish()?;
            ensure!(data.len() <= LIMIT, tr!("SVGZ 超过 32 MB"));
            Ok(data)
        } else {
            Ok(xml)
        }
    }
}
