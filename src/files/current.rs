//! Emit inherited paint only in normalized paths or generated silhouettes.
//! Never rewrite the input XML, URLs, mask luminosity or image data.
use super::*;

impl Export {
    fn follows_text(self, retained: bool) -> bool {
        self.current_color && (retained || self.trace.mode == TraceMode::Mono)
    }

    pub(super) fn pack_svg(self, svg: Vec<u8>, retained: bool) -> Result<Vec<u8>> {
        if self.follows_text(retained) {
            return self.format.pack(inherit(&svg)?);
        }
        self.format.pack(svg)
    }
}

fn inherit(bytes: &[u8]) -> Result<Vec<u8>> {
    let xml = roxmltree::Document::parse(std::str::from_utf8(bytes)?)?;
    let mut out = Vec::with_capacity(bytes.len());
    let mut end = 0;
    for node in xml.descendants().filter(|n| n.is_element()) {
        let name = node.tag_name().name();
        ensure!(
            !matches!(name, "filter" | "image" | "pattern"),
            tr!("图案、滤镜或内嵌图片无法统一跟随文字颜色，请关闭此选项或改用单色描摹")
        );
        if !matches!(name, "path" | "stop") {
            continue;
        }
        if node
            .ancestors()
            .any(|n| matches!(n.tag_name().name(), "mask" | "clipPath"))
        {
            ensure!(!node.attributes().any(|a| matches!(a.name(),"fill"|"stroke") && a.value().starts_with("url(")), tr!("蒙版使用渐变，请改用单色描摹"));
            continue;
        }
        for paint in node.attributes().filter(|a| {
            matches!(a.name(), "fill" | "stroke" | "stop-color") && a.value().starts_with('#')
        }) {
            let range = paint.range_value();
            out.extend_from_slice(&bytes[end..range.start]);
            out.extend_from_slice(b"currentColor");
            end = range.end;
            ensure!(out.len() <= 32 << 20, tr!("转换后的 SVG 超过 32 MB"));
        }
    }
    ensure!(
        end > 0,
        tr!("没有可跟随文字颜色的路径，请检查图形或描摹阈值")
    );
    out.extend_from_slice(&bytes[end..]);
    Ok(out)
}
