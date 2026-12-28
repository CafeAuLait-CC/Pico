//! Read the same offline guide as the repository. H2 is the section,
//! H3 the searchable article title. Pictures are for the full-page version.
use super::*;
use std::sync::LazyLock;
struct Topic {
    section: &'static str,
    name: &'static str,
    body: String,
}
static TOPICS: LazyLock<Vec<Topic>> =
    LazyLock::new(|| parse(include_str!("../../../docs/guide.md")));
static ENGLISH: LazyLock<Vec<Topic>> =
    LazyLock::new(|| parse(include_str!("../../../docs/guide.en.md")));

fn topics() -> &'static [Topic] {
    if pico::i18n::english() {
        &ENGLISH
    } else {
        &TOPICS
    }
}

fn parse(markdown: &'static str) -> Vec<Topic> {
    let mut section = "";
    let mut topics = Vec::<Topic>::new();
    for line in markdown.lines() {
        if let Some(group) = line.strip_prefix("## ") {
            section = group
        } else if let Some(name) = line.strip_prefix("### ") {
            topics.push(Topic {
                section,
                name,
                body: String::new(),
            });
        } else if !line.is_empty()
            && !line.starts_with("![")
            && let Some(t) = topics.last_mut()
        {
            if !t.body.is_empty() {
                t.body.push('\n')
            }
            t.body.push_str(&line.replace('`', ""));
        }
    }
    topics
}

fn focus(tool: Tool) -> &'static str {
    match tool {
        T::Browse => tr!("浏览与编辑"),
        T::Key => tr!("去掉纯色背景"),
        T::Remap => tr!("多色分别替换"),
        T::Alpha => tr!("修透明边与蒙版"),
        T::Extract => tr!("提取线稿"),
        T::Crop => tr!("裁剪与打码"),
        T::Size => tr!("改尺寸与制作头像"),
        T::Tone => tr!("调色"),
        T::Region => tr!("局部调色"),
        T::Local => tr!("局部画笔"),
        T::Mark => tr!("标注截图"),
        T::Correct => tr!("拉直与透视"),
        T::Read => tr!("提取文字"),
        T::Frame => tr!("替换背景"),
        T::Outline => tr!("轮廓描边"),
        T::Filter => tr!("滤镜"),
        T::Slices => tr!("切分图片"),
        T::Stamp => tr!("添加水印"),
        T::Overlay => tr!("粘贴为贴图"),
        T::History => tr!("撤销与导出"),
        T::Compare => tr!("比较图片差异"),
        T::Export => tr!("压缩图片"),
        T::Variants => tr!("多尺寸导出"),
    }
}
pub(super) fn matches(tool: Tool, text: &str) -> Vec<usize> {
    let preferred = focus(tool);
    let group = topics()
        .iter()
        .find(|t| t.name == preferred)
        .map(|t| t.section);
    let query = text.trim().to_lowercase();
    let mut scores = vec![];
    for (i, t) in topics().iter().enumerate() {
        let priority = if query.is_empty() {
            0
        } else {
            let full = format!("{} {} {}", t.name, t.section, t.body).to_lowercase();
            if !query.split_whitespace().all(|part| full.contains(part)) {
                continue;
            }
            let title = t.name.to_lowercase();
            if title == query {
                0
            } else if title.contains(&query) {
                1
            } else {
                2
            }
        };
        scores.push((priority, t.name != preferred, Some(t.section) != group, i));
    }
    scores.sort_unstable();
    scores.into_iter().map(|v| v.3).collect()
}

pub(super) fn rows(tool: Tool, text: &str, selected: usize, cx: &mut Cx) -> Vec<Stateful<Div>> {
    matches(tool, text)
        .into_iter()
        .enumerate()
        .map(|(i, index)| {
            let topic = &topics()[index];
            let open = i == selected;
            col()
                .id(("guide", index))
                .role(Role::DisclosureTriangle)
                .aria_label(topic.name)
                .aria_expanded(open)
                .when(open, |d| d.aria_description(topic.body.clone()))
                .flex_none()
                .px(px(9.))
                .py(px(11.))
                .gap(px(8.))
                .border_b_1()
                .border_color(rgb(theme::line()))
                .cursor_pointer()
                .when(!open, |d| d.hover(|s| s.bg(rgb(theme::panel()))))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(if open { "down" } else { "next" }, 13.))
                        .child(label(topic.name)),
                )
                .when(open, |d| {
                    d.child(
                        div()
                            .text_color(rgb(theme::text()))
                            .line_height(px(21.))
                            .child(topic.body.clone()),
                    )
                })
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Some(s) = &mut app.finder {
                        s.selected = i;
                        s.scroll.scroll_to_top_of_item(i);
                        cx.notify()
                    }
                }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ENGLISH, T, TOPICS, matches};
    #[test]
    fn english_guide_covers_all_topics() {
        assert_eq!(TOPICS.len(), ENGLISH.len());
        let mut names = std::collections::HashSet::new();
        for t in ENGLISH.iter() {
            assert!(names.insert(t.name));
            assert!(!t.section.is_empty() && !t.body.is_empty());
        }
    }
    #[test]
    fn bundled_topics_have_unique_names_and_no_missing_text() {
        let names: std::collections::HashSet<_> = TOPICS.iter().map(|t| t.name).collect();
        assert!(TOPICS.len() >= 66);
        assert_eq!(TOPICS.len(), names.len());
        assert!(
            TOPICS
                .iter()
                .all(|t| !t.section.is_empty() && !t.body.is_empty() && !t.body.contains(".png)"))
        );
        assert_eq!(TOPICS[matches(T::Mark, "")[0]].name, "标注截图");
        assert_eq!(
            TOPICS[matches(T::Key, "透明度 SVG 单色")[0]].name,
            "转换 SVG"
        );
        assert!(matches(T::Key, "xyz-not-a-topic").is_empty());
    }
}
