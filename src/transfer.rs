//! Text clipboard formats. Accept only inline image data and SVG markup.
//! A plain URL or path copied as text never triggers a network or disk read.
use crate::files::{Format, Source, decode};
use anyhow::{Context, Result, ensure};
use base64::prelude::*;

const MAX_TEXT: usize = 32 << 20;
impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Pdf => "application/pdf",
            Self::Jpeg => "image/jpeg",
            Self::WebP => "image/webp",
            Self::Bmp => "image/bmp",
            Self::Ico => "image/x-icon",
            Self::Icns => "image/icns",
            Self::Tiff => "image/tiff",
            #[cfg(target_os = "macos")]
            Self::Heic => "image/heic",
            Self::Svg | Self::Svgz => "image/svg+xml",
        }
    }
    pub fn text(self, bytes: &[u8], as_url: bool) -> Result<String> {
        if self == Self::Svgz {
            return Self::Svg.text(&crate::files::svgz::unpack(bytes)?, as_url);
        }
        if !as_url {
            ensure!(self == Self::Svg, tr!("只有 SVG 可以复制源码"));
            ensure!(bytes.len() <= MAX_TEXT, tr!("SVG 过大，请改用另存为"));
            return Ok(std::str::from_utf8(bytes)?.to_owned());
        }
        let mut result = format!("data:{};base64,", self.mime());
        ensure!(
            bytes.len().div_ceil(3) * 4 + result.len() <= MAX_TEXT,
            tr!("图片过大，请缩小尺寸或改用另存为")
        );
        BASE64_STANDARD.encode_string(bytes, &mut result);
        Ok(result)
    }
}

pub fn parse(raw: &str) -> Result<Source> {
    ensure!(raw.len() <= MAX_TEXT, tr!("剪贴板文本超过 32 MB"));
    let s = raw.trim().trim_start_matches('\u{feff}').trim_start();
    if s.starts_with('<') && s.contains("<svg") {
        return decode(s.as_bytes().to_vec(), true);
    }
    let (header, data) = s
        .split_once(',')
        .context(tr!("请复制图片、SVG 源码或图片数据链接"))?;
    ensure!(header.len() <= 256, tr!("无法识别图片数据链接"));
    let header = header.to_ascii_lowercase();
    let mut fields = header.split(';');
    let mime = fields
        .next()
        .and_then(|p| p.strip_prefix("data:image/"))
        .context(tr!("剪贴板中没有可用的图片"))?;
    let svg = mime == "svg+xml";
    let raw = percent_encoding::percent_decode_str(data).collect::<Vec<_>>();
    let bytes = if fields.any(|p| p == "base64") {
        let mut payload = raw;
        payload.retain(|c| !c.is_ascii_whitespace());
        BASE64_STANDARD
            .decode(&payload)
            .or_else(|_| BASE64_STANDARD_NO_PAD.decode(&payload))
            .context(tr!("图片的 Base64 数据无效"))?
    } else {
        raw
    };
    decode(bytes, svg)
}

#[cfg(test)]
mod tests {
    use super::{Format, parse};
    #[test]
    fn clipboard_images_round_trip() {
        let xml=br#"<svg width="9" height="2" xmlns="http://www.w3.org/2000/svg"><rect width="4" height="2" fill="blue"/></svg>"#;
        for url in [true, false] {
            let encoded = Format::Svg.text(xml, url).unwrap();
            let src = parse(&encoded).unwrap();
            assert_eq!(src.pixels.dimensions(), (9, 2));
            assert_eq!(src.pixels[(1, 0)].0, [0, 0, 255, 255]);
        }
        let encoded = "data:image/svg+xml;charset=utf-8,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='7'%20height='3'/%3E";
        let src = parse(encoded).unwrap();
        assert_eq!(src.pixels.dimensions(), (7, 3));
        let png = crate::files::Export::default().encode(&src.pixels).unwrap();
        let url = Format::Png.text(&png, true).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(parse(&url).unwrap().pixels, src.pixels);
    }
    #[test]
    fn plain_text_is_not_a_path() {
        for text in [
            "file:photo.png",
            "https://example.com/photo.jpg",
            "data:text/plain,ok",
            "data:image/png;base64,abc?",
        ] {
            assert!(parse(text).is_err())
        }
    }
}
