## 设计审查 · Pico for macOS

### 摘要

本轮改动后的评价为**良好**。Pico 面向想快速处理一张或一组图片的 Mac 用户，打开图片时先保留完整画面，选定工具后再展示参数。欢迎页的雪山照片框既是 Pico 的视觉标识，也是一张可以直接打开、取色和导出的练习图片。

### 严重问题

**已修复 · 灰色按钮仍能触发操作**

- **现象**　部分撤销、重做、翻页、二维码和导出按钮只改变透明度，仍参加 Tab 导航。点按灰色撤销时，通用命令处理还会先提交正在输入的数值。
- **依据**　[Undo and redo](https://developer.apple.com/design/human-interface-guidelines/undo-and-redo) · Best practices 要求 “Help people predict the results of undo and redo as much as possible.”
- **处理**　[共享按钮](../src/ui/widgets.rs#L172) 在不可用时不注册焦点或点击回调。[回归测试](../src/ui_tests/workflow.rs#L1197) 在输入框中输入 220，依次点击灰色撤销和重做，核对输入、预览和历史都不变。

### 改进项

**高 · 色块勾选标记和按下态文字**　已修复

- **现象**　按 RGB 三通道的和判断明暗，纯绿色上的白色标记对比度仅为 1.37∶1。深色模式下，蓝字在按下背景上的对比度为 3.69∶1。
- **依据**　[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) · Vision 提出 “Strive to meet color contrast minimum standards.”
- **处理**　[色块标记](../src/ui/theme.rs#L145) 按实际 sRGB 对比度选用黑色或白色，纯绿上的黑色标记为 15.30∶1。调整后，按下态蓝字在浅色、深色界面分别为 4.70∶1、5.21∶1。[AppKit](../macos/interface.m#L11) 提供系统增强对比度设置，GPUI 在重绘时更新界面颜色，保留图片本身的色值。

**高 · 英文窗口中预设操作覆盖动图标签**　已修复

- **现象**　载入较长文件名的预设后，Close Preset 与 Make Animation 重叠。批量队列顶部同时出现排序、添加、清空和命名规则。图片信息面板的 65 点标题列还会把 Transparent Pixels 拆成三行。
- **依据**　[Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) · Best practices 建议 “Choose items deliberately to avoid overcrowding.”
- **处理**　[队列](../src/ui/batch.rs#L944) 在图片不足两张时隐藏排序入口。预设名称、退出和自定义文件名移至右侧设置区。名称中间省略，悬停显示全名。可对照[窄窗口](batchcompact-en.png)与[已载入方案](recipe-en.png)。[信息面板](../src/ui/info.rs#L14) 的英文标题列加宽至 115 点。

**中 · 抠图时不易区分选中范围与最终效果**　已修复

- **现象**　预览蒙版藏在选区选项中，打开后又会同时铺开保存、复制和跨工具复用操作。蒙版视图会遮住实际的换色和虚化效果。
- **依据**　[Layout](https://developer.apple.com/design/human-interface-guidelines/layout) · Visual hierarchy 建议 “Use progressive disclosure to make layouts cleaner and easier to interact with.”
- **处理**　[换色](../src/ui/key.rs#L80) 先显示选区和预览蒙版，再显示效果。M 在蒙版和结果之间切换，查看效果也有可点击的入口。[蒙版操作](../src/ui/alpha.rs#L200) 默认折叠，保留覆盖率、显示模式和定位。折叠和查看都不会写入编辑历史。

**中 · 缩放读数与出错反馈**　已修复

- **现象**　画面适应窗口时，原底栏显示操作名称 Actual Size，容易误认为正在按 100% 查看。较长的失败原因常被裁切，鼠标移到图片上还会被取色信息替换。
- **依据**　[Feedback](https://developer.apple.com/design/human-interface-guidelines/feedback) · Best practices 建议 “Consider integrating status feedback into your interface.”
- **处理**　[编辑和看图](../src/ui.rs#L656) 共享包含屏幕倍率的缩放读数，点击百分比回到实际大小，⌘0 适应窗口。适宽或适高阅读仍标出阅读模式。编辑器的[错误提示](../src/ui.rs#L328) 单独成行，可换行、滚动和关闭，保留预览。

**中 · 键盘、搜索和首次使用**　已修复

- **现象**　微调滑杆需要先进入数值输入。搜索结果的置顶按钮依赖悬停。未打开图片时无法查阅指南。
- **依据**　[Gestures](https://developer.apple.com/design/human-interface-guidelines/gestures) · Best practices 建议 “Give people more than one way to interact with your app.”
- **处理**　Tab 聚焦[滑杆数值](../src/ui/widgets.rs#L487)，方向键调整一格，Shift 加方向键调整十格。Option 点按带零刻度的滑杆归零。搜索列表常显置顶入口，支持 ⌘P。[欢迎页](../src/ui.rs#L694) 和帮助菜单均可打开[离线指南](welcomehelp-en.png)。欢迎页最多列出本次运行最近的三张图片，清除最近记录后同步消失。

### 设计细节

保留系统字体和中性画布。Pico 标题为 29 点，检查器标题 16 点，正文 13 点，辅助文字 12 点。右侧留白 20 点，主要按钮高 31 点。取消重复的示例入口和应用按钮旁的装饰性勾号，保留 Return 提示。画布和参数同步更新，无额外入场动画。

下表为 Pico 的界面颜色。用 apple-design 的 `scripts/contrast.mjs` 复核普通模式下文字与面板背景的对比度。[主题测试](../src/ui/theme.rs#L161) 另覆盖工具栏、选中、按下、画布和增强对比度状态。

| 用途 | 浅色 | 对比度 | 深色 | 对比度 |
| --- | --- | ---: | --- | ---: |
| 面板 | `#FFFFFF` | — | `#252527` | — |
| 标题 | `#1D1D1F` | 16.83∶1 | `#F5F5F7` | 14.05∶1 |
| 正文 | `#38383C` | 11.67∶1 | `#E1E1E6` | 11.74∶1 |
| 辅助文字 | `#626269` | 6.05∶1 | `#B5B5BC` | 7.50∶1 |
| 操作文字 | `#0062C9` | 5.85∶1 | `#6BB5FF` | 7.05∶1 |
| 错误文字 | `#AC271B` | 6.86∶1 | `#FF9282` | 7.06∶1 |

窄窗口收起左栏文字，保留相同的工具顺序、画布和右侧检查器。下图给出中文编辑布局的逻辑宽度。

```text
850 × 620                             1160 × 780
+---------------------------------+   +--------------------------------------------+
| 文件操作     文件名    完成 导出 |   | 文件操作和历史       文件名     对比 完成 导出 |
+----+---------------+------------+   +---------+---------------------+------------+
| 52 |               | 294        |   | 104     |                     | 294        |
|图标|     画布      | 选区       |   |图标 名称|        画布         | 选区       |
|    |               | 效果       |   |         |                     | 效果       |
|指南|               | 取消  应用 |   | 指南    |                     | 取消  应用 |
+----+---------------+------------+   +---------+---------------------+------------+
| 尺寸   当前操作提示     −  %  + |   | 尺寸    当前操作提示                 −  %  + |
+---------------------------------+   +--------------------------------------------+
```

### 值得保留

- [浏览](browse.png) 时单击、Shift 单击和 ⌘ 单击不会取样或改动图片。打开[编辑菜单](editmenu.png) 后仍可以按 Esc 原样退出。
- [浅色换色面板](key.png) 和[深色换色面板](key-dark.png) 保持相同的信息顺序。选中工具有左侧标记，色块有勾号，标签有下划线。
- 工具搜索、原图对比、复制和导出均保留键盘入口。焦点进入屏幕外的参数时，检查器滚动到相应控件。

### 平台说明

按 [apple-design](https://github.com/dickwu/apple-design-skill) 的 macOS 审查流程检查 GPUI 界面。标题栏保留系统窗口按钮。检查范围覆盖启动、浏览、22 个工具、导览与搜索、看图、文档和动图、批量处理及导出。可查看[复现命令](testing.md)、[界面场景](../src/fixtures.rs)和[交互测试](../src/ui_tests/workflow.rs)。

本次验证通过 634 项测试。174 个场景各渲染中英文、深浅色四个版本，共 696 张，核对了文件完整性和画面尺寸。按场景分组浏览缩略图，对欢迎页、换色、蒙版、批量和窄窗口等重点场景放大检查。另外为 10 个场景各生成英文浅色与中文深色的增强对比度版本，共 20 张。增强模式下，面板上的辅助文字与操作文字都达到 7∶1 以上。

模拟输入用于验证鼠标、键盘、焦点和预览。离屏截图不含系统窗口按钮、系统菜单和原生文件对话框。尚未逐项人工验证 VoiceOver 朗读、系统放大文字、多显示器切换及各类辅助输入设备。
