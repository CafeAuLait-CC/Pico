# 构建与验证

[项目首页](../README.md)

从仓库根目录运行。需要支持 Rust 2024 的工具链、Xcode 命令行工具和支持 Metal 的 Mac。

## 验证

```sh
cargo fmt --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features  # 包括 GPUI 模拟窗口、键盘、拖动和预览队列测试
cargo run --features ui-tests -- --render-fixtures  # 本机 Metal 输出界面测试图到 target/fixtures
target/debug/pico --render-fixtures --en
target/debug/pico --render-fixtures --dark
target/debug/pico --render-fixtures --en --dark
target/debug/pico --render-fixtures welcome welcomehelp key mask tone batchcompact recipe info compact export --en --increase-contrast
target/debug/pico --render-fixtures welcome welcomehelp key mask tone batchcompact recipe info compact export --dark --increase-contrast
cargo run --release --example bench
cargo run --release --example thumbnails # 生成 1200 万像素 JPEG 测试图
target/release/examples/thumbnails panorama  # 超大 JPEG 缩小读取
target/release/examples/thumbnails screenshot  # 生成 1600 × 60000 PNG
target/release/examples/thumbnails pages  # 逐页导出原图 PDF
command time -l target/release/examples/thumbnails full
command time -l target/release/examples/thumbnails small
cargo run --release --example curves  # 大图调色与可见区域预览
cargo run --release --example skew    # 文稿自动拉直
cargo run --release --example rotate  # 1200 万像素旋转与透视校正
cargo run --release --example selection  # 大图画笔预览与完整重算
cargo run --release --example trace  # SVG 描摹速度、大小和回读误差
cargo run --release --example subject  # macOS 14+
cargo run --release --example group    # 多主体抠图与独立导出
cargo run --release --example read # macOS
cargo run --release --example searchable # 本机识别后保存带文字层的 PDF
swift tests/check_text.swift # 用 macOS PDFKit 检验上述文件
cargo run --release --example privacy # macOS
cargo run --release --example document # macOS
```
