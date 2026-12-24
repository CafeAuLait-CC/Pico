# Pico

Pico is a local image editor for macOS, built with Rust and GPUI. Paste a screenshot, replace a background, trace a bitmap to SVG, or resize an entire folder. Images stay on your Mac.

Pico 是一款在 Mac 本地运行的图片编辑器。可以粘贴截图做标注、换色抠图、在位图和 SVG 之间转换，也可以批量调整图片尺寸和格式。

[English guide](docs/guide.en.md) · [中文快速上手](docs/quickstart.md) · [中文指南](docs/guide.md) · [MIT License](LICENSE)

![Pico editing the built-in mountain illustration](docs/key-en.png)

## Try it

Open the mountain illustration on the welcome screen or drop in an image. A single image opens in Browse. Click **Edit** to choose a tool, then press **Return** to apply a preview or **Esc** to cancel it. Press **⌘S** to choose an export format.

| Task | Where to start |
| --- | --- |
| Replace a color or remove a background | Choose **Recolor & Cutout**, sample the image and adjust the selection. |
| Convert between SVG and bitmap | Open an SVG and export PNG, or open a bitmap and choose SVG tracing. |
| Annotate or redact a screenshot | Paste with **⌘V**, then use **Annotate** for callouts or **Retouch** for solid covers. |
| Fit a file size limit | Press **⌘K**, enter `WebP 300KB` and inspect the preview. |
| Process a folder | Drop multiple files into **Batch** to resize, convert, watermark or join images. |

Press **⌘K** to find tools in English or Chinese and **⌘/** to open the offline guide. Choose **View → Language** to override the system language. Pico defaults to Simplified Chinese when Chinese is first in your preferred languages and English otherwise.

单张图片默认以浏览模式打开。点右上角「编辑」选择工具，按 **⌘K** 搜索工具，按 **⌘/** 打开离线指南。在「显示 → 语言」切换简体中文、英文或跟随系统。系统首选语言为中文时默认使用简体中文，其余默认使用英文。

[Welcome](docs/welcome-en.png) · [Browse](docs/browse-en.png) · [Dark appearance](docs/key-en-dark.png) · [搜索与帮助](docs/guide.png)

## Install on macOS

Download the universal DMG from [GitHub Releases](https://github.com/CafeAuLait-CC/Pico/releases). Open it and drag **Pico** to **Applications**. The same disk image supports Apple Silicon and Intel Macs running macOS 13 or later. Builds are ad hoc signed and have not been notarized by Apple.

从 [发布页](https://github.com/CafeAuLait-CC/Pico/releases) 下载 DMG，打开后将 **Pico** 拖到「应用程序」。同一安装包支持 macOS 13 及以上的 Apple Silicon 和 Intel Mac。目前使用本地签名，尚未经过 Apple 公证。

## Build on macOS

Use a Metal-capable Mac with Xcode Command Line Tools and a current Rust toolchain supporting the 2024 edition. The build has been tested on Apple Silicon. The first build downloads dependencies.

```sh
git clone https://github.com/CafeAuLait-CC/Pico.git
cd Pico
cargo run --locked --release -- assets/summit.svg
```

To build a locally signed app bundle, run the packaging script from the repository root.

```sh
./macos/build.sh
```

The result is `target/release/Pico.app`. 运行上述脚本即可生成本地签名的 macOS 应用。也可以用 `cargo run --locked --release` 直接进入欢迎页。

## Releases

Pushing a **new tag** starts [Release macOS](https://github.com/CafeAuLait-CC/Pico/actions/workflows/release-macos.yml). For example, to release the current commit as `v0.1.0`, run the following commands once.

```sh
git tag -a v0.1.0 -m "Pico v0.1.0"
git push origin v0.1.0
```

Use `vX.Y.Z` or `X.Y.Z` to set the app version. A suffix such as `-rc.1` creates a prerelease. Other tag names also publish, using the version in `macos/Info.plist`. GitHub Releases receives the DMG, its SHA-256 checksum and generated release notes.

首次推送新标签时自动发布。只想测试打包时，可在 **Actions → Release macOS → Run workflow** 手动构建，再从该次运行的 **Artifacts** 下载 `pico-macos`。手动运行不会创建标签或发布版本。

To build the same universal DMG locally, install both Rust targets and run the packaging script. The DMG and checksum are written to `target/dist`.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
./macos/dmg.sh v0.1.0
```

## Development

```sh
cargo fmt --all --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
```

See [testing and benchmarks](docs/testing.md) for examples and [macOS interface notes](docs/interface.md) for interaction details. Some tests use macOS image codecs, Vision or Metal.

## License

Pico is distributed under the [MIT License](LICENSE).
