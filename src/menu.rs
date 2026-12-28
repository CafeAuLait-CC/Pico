use super::*;
pub(crate) mod recent;

#[derive(Clone, PartialEq, gpui::Action)]
#[action(no_json)]
pub struct Invoke(pub(super) Command);

pub fn install(cx: &mut App) {
    use Command as A;
    cx.bind_keys(
        [
            ("cmd-o", A::Open),
            ("cmd-k", A::Find),
            ("alt-left", A::Neighbor(false)),
            ("alt-right", A::Neighbor(true)),
            ("cmd-/", A::Guide),
            ("cmd-i", A::Info),
            ("cmd-s", A::Tool(Tool::Export)),
            ("cmd-shift-s", A::Save),
            ("cmd-alt-s", A::QuickSave),
            ("cmd-c", A::Copy),
            ("cmd-alt-c", A::CopyAdjustment(None)),
            ("cmd-alt-v", A::PasteAdjustment),
            ("cmd-v", A::Paste),
            ("cmd-shift-v", A::PasteOver),
            ("cmd-z", A::Undo),
            ("cmd-shift-z", A::Redo),
            ("cmd-0", A::Zoom(0)),
            ("cmd-1", A::Zoom(100)),
            ("cmd-2", A::ReadAt(canvas::ViewFit::Width)),
            ("cmd-3", A::ReadAt(canvas::ViewFit::Height)),
            ("cmd-=", A::Zoom(10)),
            ("cmd--", A::Zoom(-10)),
            ("cmd-q", A::Quit),
            ("cmd-n", A::NewWindow),
            ("cmd-shift-n", A::Blank),
            ("cmd-d", A::Duplicate),
            ("cmd-w", A::Close),
            ("escape", A::Reset),
        ]
        .map(|(key, a)| KeyBinding::new(key, Invoke(a), Some("Editor"))),
    );
    rebuild(cx);
}

pub(crate) fn rebuild(cx: &App) {
    use Command as A;
    use ui::theme::Theme;
    let item = |s: &'static str, c| MenuItem::action(s, Invoke(c));
    cx.set_menus([
        Menu::new("Pico").items([item(tr!("退出 Pico"), A::Quit)]),
        Menu::new(tr!("文件")).items([
            item(tr!("新建窗口"), A::NewWindow),
            item(tr!("新建画布…"), A::Blank),
            item(tr!("生成二维码…"), A::MakeQr),
            item(tr!("制作副本"), A::Duplicate),
            item(tr!("打开图片…"), A::Open),
            item(tr!("缩小打开副本…"), A::OpenReduced),
            item(tr!("PNG 长图分页…"), A::OpenLongPng),
            recent::submenu(cx),
            item(tr!("上一张图片"), A::Neighbor(false)),
            item(tr!("下一张图片"), A::Neighbor(true)),
            item(tr!("刷新同目录图片列表"), A::RefreshFolder),
            item(tr!("打开示例"), A::Example),
            item(tr!("批量处理"), A::Batch(ui::batch::BatchCommand::Open)),
            item(
                tr!("拼接图片"),
                A::Batch(ui::batch::BatchCommand::Mode(ui::batch::Mode::Join)),
            ),
            item(
                tr!("图片合成 PDF"),
                A::Batch(ui::batch::BatchCommand::Mode(ui::batch::Mode::Book)),
            ),
            MenuItem::separator(),
            item(
                tr!("制作动图"),
                A::Batch(ui::batch::BatchCommand::Mode(ui::batch::Mode::Motion)),
            ),
            item(tr!("导出设置"), A::Tool(Tool::Export)),
            item(tr!("多尺寸导出"), A::Tool(Tool::Variants)),
            item(tr!("另存为…"), A::Save),
            item(tr!("在原目录快速导出副本"), A::QuickSave),
            item(tr!("显示上次导出的文件"), A::Reveal),
            item(tr!("图片信息"), A::Info),
            MenuItem::separator(),
            item(tr!("关闭窗口"), A::Close),
        ]),
        Menu::new(tr!("编辑")).items([
            MenuItem::os_action(tr!("撤销"), Invoke(A::Undo), OsAction::Undo),
            MenuItem::os_action(tr!("重做"), Invoke(A::Redo), OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(tr!("复制图片"), Invoke(A::Copy), OsAction::Copy),
            MenuItem::os_action(tr!("从剪贴板打开"), Invoke(A::Paste), OsAction::Paste),
            item(tr!("粘贴为贴图"), A::PasteOver),
            item(tr!("复制调整"), A::CopyAdjustment(None)),
            item(tr!("粘贴调整"), A::PasteAdjustment),
            MenuItem::separator(),
            item(tr!("应用调整"), A::Apply),
            item(tr!("完成编辑并返回浏览"), A::Tool(Tool::Browse)),
            item(tr!("重置当前工具"), A::Reset),
            item(tr!("编辑历史"), A::Tool(Tool::History)),
            item(tr!("还原原图"), A::Restore),
        ]),
        Menu::new(tr!("图像")).items(
            [
                Tool::Key,
                Tool::Extract,
                Tool::Remap,
                Tool::Alpha,
                Tool::Crop,
                Tool::Slices,
                Tool::Size,
                Tool::Tone,
                Tool::Region,
                Tool::Local,
                Tool::Frame,
                Tool::Outline,
                Tool::Filter,
                Tool::Mark,
                Tool::Correct,
                #[cfg(target_os = "macos")]
                Tool::Read,
                Tool::Stamp,
                Tool::Overlay,
            ]
            .map(|t| item(t.label(), A::Tool(t))),
        ),
        Menu::new(tr!("显示")).items([
            MenuItem::submenu(
                Menu::new(tr!("语言")).items(
                    [
                        (tr!("跟随系统"), Language::System),
                        ("简体中文", Language::Chinese),
                        ("English", Language::English),
                    ]
                    .map(|(name, lang)| {
                        item(name, A::Language(lang)).checked(Language::current(cx) == lang)
                    }),
                ),
            ),
            MenuItem::submenu(
                Menu::new(tr!("外观")).items(
                    [
                        (tr!("跟随系统"), Theme::System),
                        (tr!("浅色"), Theme::Light),
                        (tr!("深色"), Theme::Dark),
                    ]
                    .map(|(title, theme)| {
                        item(title, A::Theme(theme)).checked(theme == Theme::current(cx))
                    }),
                ),
            ),
            MenuItem::separator(),
            item(tr!("查找工具…"), A::Find),
            item(tr!("进入或退出看图模式    F"), A::Viewer),
            item(tr!("放大"), A::Zoom(10)),
            item(tr!("缩小"), A::Zoom(-10)),
            item(tr!("实际大小"), A::Zoom(100)),
            item(tr!("适应窗口"), A::Zoom(0)),
            item(tr!("适应宽度"), A::ReadAt(canvas::ViewFit::Width)),
            item(tr!("适应高度"), A::ReadAt(canvas::ViewFit::Height)),
            MenuItem::separator(),
            item(tr!("查看调整前"), A::Before),
            item(tr!("分屏对比"), A::Split),
            item(tr!("比较图片差异…"), A::Tool(Tool::Compare)),
            item(tr!("切换透明区域底色"), A::Backdrop),
            item(tr!("放大取色并复制"), A::Inspect),
            item(tr!("切换 SVG 矢量与像素预览"), A::VectorView),
            item(tr!("显示或隐藏像素网格"), A::PixelGrid),
        ]),
        Menu::new(tr!("帮助")).items([item(tr!("使用指南"), A::Guide)]),
    ]);
}
