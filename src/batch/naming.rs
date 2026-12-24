//! Output templates only produce a single file name, never a path. Tokens
//! are expanded in one pass so input names cannot inject template fields.
use crate::stamp::Stamp;
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Naming {
    pub pattern: String,
    pub first: u32,
    pub digits: u8,
}
impl Default for Naming {
    fn default() -> Self {
        Self {
            pattern: tr!("{原名}-Pico").into(),
            first: 1,
            digits: 3,
        }
    }
}
impl Naming {
    /// Index in the original ordered queue. Retrying a partial export must
    /// not renumber the remaining files.
    pub fn stem(&self, input: &Path, index: usize) -> Result<String> {
        ensure!((1..=8).contains(&self.digits), tr!("序号位数应为 1 到 8"));
        let name = self.expand(&self.pattern, input, index)?;
        ensure!(
            !name.is_empty() && name != "." && name != "..",
            tr!("文件名不能为空或只含路径标记")
        );
        ensure!(
            !name.contains(['/', '\\', ':']) && !name.chars().any(char::is_control),
            tr!("文件名不能包含斜线、冒号或控制字符")
        );
        ensure!(name.len() <= 245, tr!("文件名过长，请缩短后再试"));
        Ok(name)
    }

    /// Disabled by default. A literal label containing braces must stay literal.
    pub fn watermark(&self, stamp: &Stamp, input: &Path, index: usize) -> Result<Stamp> {
        let mut resolved = stamp.clone();
        if stamp.fields && stamp.logo.is_none() {
            ensure!((1..=8).contains(&self.digits), tr!("序号位数应为 1 到 8"));
            resolved.text = self.expand(&stamp.text, input, index)?;
            ensure!(
                resolved.ready() && resolved.text.chars().count() <= 256,
                tr!("展开后的水印须为 1 到 256 个字符")
            );
            ensure!(
                !resolved.text.chars().any(char::is_control),
                tr!("水印不能包含换行或控制字符")
            );
            resolved.fields = false;
        }
        Ok(resolved)
    }
    fn expand(&self, pattern: &str, input: &Path, index: usize) -> Result<String> {
        let mut tail = pattern.trim();
        let mut name = String::new();
        while let Some(i) = tail.find(['{', '}']) {
            let (prefix, token) = tail.split_at(i);
            name.push_str(prefix);
            if let Some(next) = token
                .strip_prefix("{原名}")
                .or_else(|| token.strip_prefix("{name}"))
            {
                name.push_str(
                    &input
                        .file_stem()
                        .context(tr!("无法确定原文件名"))?
                        .to_string_lossy(),
                );
                tail = next;
            } else if let Some(next) = token
                .strip_prefix("{序号}")
                .or_else(|| token.strip_prefix("{index}"))
            {
                let n = index
                    .checked_add(self.first as usize)
                    .context(tr!("序号超出范围"))?;
                name.push_str(&format!("{n:0width$}", width = self.digits as usize));
                tail = next;
            } else if let Some(next) = token
                .strip_prefix("{目录}")
                .or_else(|| token.strip_prefix("{folder}"))
            {
                name.push_str(
                    &input
                        .parent()
                        .and_then(Path::file_name)
                        .context(tr!("无法确定上级目录"))?
                        .to_string_lossy(),
                );
                tail = next;
            } else {
                bail!(tr!("请使用完整的原名、序号或目录占位符"))
            }
        }
        name.push_str(tail);
        Ok(name)
    }
}
