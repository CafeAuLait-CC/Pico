# Pico 的 macOS 界面检查

这轮检查以 [Apple 工具栏指南](https://developer.apple.com/design/human-interface-guidelines/toolbars)、[Apple 辅助功能指南](https://developer.apple.com/design/human-interface-guidelines/accessibility) 和 [design-systems 中的 Apple HIG 摘要](https://github.com/Sachintyagi89/design-systems/blob/main/systems/apple/DESIGN.md) 为参考。应用使用 GPUI 绘制内容，窗口管理交给 macOS。

## 操作流程

| 场景 | 检查结果 |
| --- | --- |
| [浏览](browse.png) | 打开单张图片时隐藏工具栏以外的编辑面板。单击、Shift 单击、⌘ 单击都不会取样、改像素或生成历史。双击切换实际大小。 |
| [选择编辑工具](editmenu.png) | 展开菜单后仍处于浏览状态。按 Esc 或点菜单外取消，按方向键和回车可选工具。⌘K 可搜索其余工具。 |
| [换色与抠图](key.png) | 低频参数按选区、填充、边缘和更多工具分组。合上分组保留预览与参数。应用并完成后可用 ⌘Z 撤销。 |
| [导出](formats.png) | 导出图标使用向外的箭头。主面板展示格式和相关设置，打印分辨率、透明像素清理和源码复制按格式放入更多导出选项。 |
| 键盘 | Tab 与 Shift-Tab 移动焦点，面板随焦点滚动。Esc 优先关闭弹出菜单或退出控件焦点，避免丢失预览。 |
| 窗口 | macOS 窗口保留原生关闭、最小化和全屏控件。文件名仅出现一次。编辑、批量及文档窗口共用顶部间距。 |

## 验证范围

- 用 GPUI 渲染 170 个不同界面场景的浅色和深色版本。用缩略图对照检查布局，另查阅首屏、窄窗口、换色等重点场景的原尺寸截图。离屏渲染不含系统绘制的窗口按钮。
- 检查浏览及 22 个工具的初始界面，以及选项展开、取色、搜索、批量和导出等状态中的可操作控件名称。检查常用文字与背景的对比度至少为 4.5 比 1，滑杆轨道与背景至少为 3 比 1。
- 在独立的 macOS 测试窗口通过系统辅助功能操作编辑菜单、进入换色、展开选区选项并返回浏览。自动化用例见 [工作流测试](../src/ui_tests/workflow.rs) 和 [主题测试](../src/ui/theme.rs)。
- 尚未逐项完成 VoiceOver 语音导航、系统放大文字、增强对比度和各类外接输入设备的人工验证。截图检查不能覆盖每种交互组合。
