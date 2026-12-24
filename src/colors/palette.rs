//! Interchange the eight swatches as plain text or as a vector reference.
//! Never execute or fetch anything described in a pasted stylesheet.
use anyhow::{Result, ensure};
use std::fmt::Write;

type Value = [u8; 4];

pub fn code([r, g, b, a]: Value) -> String {
    let mut s = format!("#{r:02X}{g:02X}{b:02X}");
    if a != 255 {
        write!(s, "{a:02X}").unwrap()
    }
    s
}

fn parse(raw: &str) -> Option<Value> {
    let v = u32::from_str_radix(raw, 16).ok()?;
    match raw.len() {
        3 => Some([
            ((v >> 8) * 17) as u8,
            (((v >> 4) & 15) * 17) as u8,
            ((v & 15) * 17) as u8,
            255,
        ]),
        4 => Some([12, 8, 4, 0].map(|shift: u8| (((v >> shift) & 15) * 17) as u8)),
        6 => Some([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]),
        8 => Some(v.to_be_bytes()),
        _ => None,
    }
}

pub fn append(current: &[Value], text: &str) -> Result<Vec<Value>> {
    ensure!(text.len() <= 64 * 1024, tr!("色板文本过长，最多 64 KB"));
    let mut colors = current.to_vec();
    let mut seen = false;
    let mut add = |v| {
        seen = true;
        if !colors.contains(&v) {
            colors.push(v)
        }
        ensure!(
            colors.len() <= 8,
            tr!("合并后超过 8 种颜色，请移除几种再粘贴")
        );
        Ok(())
    };
    if text.contains('#') {
        let mut rest = text;
        while let Some(i) = rest.find(['#', '/']) {
            rest = &rest[i..];
            if let Some(comment) = rest.strip_prefix("/*") {
                rest = comment.split_once("*/").map_or("", |(_, after)| after);
                continue;
            }
            if rest.starts_with('#') {
                let digits = &rest[1..];
                let end = digits.bytes().take_while(u8::is_ascii_hexdigit).count();
                let tail = &digits[end..];
                let valid_end = !tail
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && !tail.trim_start().starts_with('{');
                if valid_end && let Some(v) = parse(&digits[..end]) {
                    add(v)?
                }
                rest = tail;
            } else {
                rest = &rest[1..]
            }
        }
    } else {
        for token in text
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '；'))
            .filter(|s| !s.is_empty())
        {
            ensure!(
                token.bytes().all(|v| v.is_ascii_hexdigit()),
                tr!("请粘贴 HEX 色值或含 # 色值的 CSS")
            );
            add(parse(token)
                .ok_or_else(|| anyhow::anyhow!(tr!("请使用 3、4、6 或 8 位十六进制色值")))?)?;
        }
    }
    ensure!(seen, tr!("没有找到可用的 HEX 色值"));
    Ok(colors)
}

/// Each color covers the full top of its column. Preserve the original
/// alpha, and put the label on a separate opaque strip below it.
pub fn sheet(values: &[Value]) -> Result<Vec<u8>> {
    ensure!(
        (1..=8).contains(&values.len()),
        tr!("请先收集 1 至 8 种颜色")
    );
    let cols = values.len().min(4);
    let width = cols * 256;
    let height = values.len().div_ceil(cols) * 268;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    for (i, &v) in values.iter().enumerate() {
        let [r, g, b, a] = v;
        let label = code(v);
        let hex = &label[..7];
        let opacity = a as f64 / 255.;
        let x = i % cols * 256;
        let y = i / cols * 268;
        write!(
            svg,
            r##"<g transform="translate({x} {y})"><title>{label}</title>
        <rect width="256" height="184" fill="{hex}" fill-opacity="{opacity}"/>
        <rect y="184" width="256" height="84" fill="#FFFFFF"/>
        <g font-family="Menlo, DejaVu Sans Mono, monospace">
        <text x="18" y="220" font-size="24" fill="#202023">{label}</text>
        <text x="18" y="248" font-size="15" fill="#56565E">RGB  {r}  {g}  {b}</text>
        </g></g>"##
        )?;
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}
