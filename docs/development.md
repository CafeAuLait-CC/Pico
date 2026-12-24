# Building Pico

[Back to Pico](../README.md)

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

The result is `target/release/Pico.app`. Run `cargo run --locked --release` to start at the welcome screen.

## Releases

Pushing a **new tag** starts [Release macOS](https://github.com/CafeAuLait-CC/Pico/actions/workflows/release-macos.yml). For example, to release the current commit as `v0.1.1`, run the following commands once.

```sh
git tag -a v0.1.1 -m "Pico v0.1.1"
git push origin v0.1.1
```

Use `vX.Y.Z` or `X.Y.Z` to set the app version. A suffix such as `-rc.1` creates a prerelease. Other tag names also publish, using the version in `macos/Info.plist`. GitHub Releases receives the DMG, its SHA-256 checksum and generated release notes.

To test packaging without publishing, choose **Actions → Release macOS → Run workflow**. Download `pico-macos` from the run’s **Artifacts** section.

To build the same universal DMG locally, install both Rust targets and run the packaging script. The DMG and checksum are written to `target/dist`.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
./macos/dmg.sh v0.1.1
```

## Development

```sh
cargo fmt --all --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
```

See [testing and benchmarks](testing.md) for examples and [macOS interface notes](interface.md) for interaction details. Some tests use macOS image codecs, Vision or Metal.
