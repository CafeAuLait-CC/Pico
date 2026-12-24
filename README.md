<p align="center">
  <img src="docs/pico.png" width="128" height="128" alt="Pico app icon">
</p>
<h1 align="center">Pico</h1>
<p align="center">
  Everyday image editing on your Mac. Your pictures stay on your device.
</p>
<p align="center">
  <a href="https://github.com/CafeAuLait-CC/Pico/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="#install-pico">Installation</a> ·
  <a href="docs/guide.en.md">User guide</a> ·
  <a href="docs/quickstart.md">中文快速上手</a> ·
  <a href="docs/guide.md">中文指南</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/key-en-dark.png">
  <img alt="Pico’s Recolor &amp; Cutout tool with the built-in mountain illustration" src="docs/key-en.png">
</picture>

## Install Pico

One download works on **Apple Silicon and Intel Macs running macOS 13 or later**.

1. Open the [latest release](https://github.com/CafeAuLait-CC/Pico/releases/latest) and download the file ending in **.dmg** under **Assets**.
2. Open the disk image and drag **Pico** to **Applications**.
3. Open **Applications** in Finder and double-click **Pico**.

### If macOS blocks the first launch

Pico is ad hoc signed and has not been notarized by Apple. If macOS says it cannot verify the developer, follow these steps only if you trust the download and have confirmed it came from this repository.

1. Dismiss the alert, then open **System Settings → Privacy & Security**.
2. Scroll down to **Security**. Find the message about Pico and click **Open Anyway**.
3. Authenticate if asked, then click **Open**. You can open Pico normally next time.

If macOS reports malware or says the app is damaged, stop and follow [Apple’s safety guidance](https://support.apple.com/en-us/102445).

## Try your first edit

Click the mountain picture on the welcome screen to try Pico without opening a personal photo. You can also drop in a file or paste a screenshot with **⌘V**.

A single image opens in Browse. Click **Edit** and choose a tool to start a preview. Press **Return** to apply it or **Esc** to cancel. Use **⌘C** to copy the result or **⇧⌘S** to save a new file.

| I want to… | Try this |
| --- | --- |
| Remove a white background | Choose [Recolor & Cutout](docs/guide.en.md#remove-a-solid-background), sample the background, then choose **Cutout**. Save as PNG to keep transparency. |
| Send a smaller photo | Press **⌘K**, type `WebP 300KB` and preview the [compressed image](docs/guide.en.md#compress-images). |
| Mark up a screenshot | Press **8** to [add arrows and captions](docs/guide.en.md#annotate-screenshots). Use a solid cover in **Retouch** to hide sensitive details. |
| Convert a logo | Open an SVG and export a PNG, or open a bitmap and choose [SVG tracing](docs/guide.en.md#convert-svg). |
| Resize a folder of photos | Drop the folder into [Batch](docs/guide.en.md#batch-conversion), set a common width and preview a few images before exporting. |

## Find your way around

- **⌘K** finds tools and accepts sizes, colors and file size limits. Try `800 × 600` or `#fff → #333`.
- **⌘/** opens the [user guide](docs/guide.en.md) offline, starting with the tool you’re using.
- **View → Language** switches between English and Simplified Chinese. **View → Appearance** lets you choose light or dark mode.

[Report an issue](https://github.com/CafeAuLait-CC/Pico/issues) · [Build from source](docs/development.md) · [MIT License](LICENSE)
