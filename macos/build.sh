#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
profile=${1:-release}
case "$profile" in
    debug) cargo build --locked --bin pico ;;
    release) cargo build --locked --release --bin pico ;;
    universal)
        export MACOSX_DEPLOYMENT_TARGET=13.0
        case "$(uname -m)" in
            arm64) other=x86_64-apple-darwin ;;
            x86_64) other=aarch64-apple-darwin ;;
            *) echo "Unknown Mac architecture" >&2; exit 1 ;;
        esac
        cargo build --locked --release --bin pico --example icon
        cargo build --locked --release --bin pico --target "$other"
        ;;
    *) echo "usage: $0 [debug|release|universal]" >&2; exit 1 ;;
esac
dir="target/$profile/Pico.app"
if [ "$profile" = debug ]; then
    dir="target/$profile/PicoDebug.app"
fi
mkdir -p "$dir/Contents/MacOS" "$dir/Contents/Resources"
cp macos/Info.plist "$dir/Contents/Info.plist"
executable="$dir/Contents/MacOS/Pico"
if [ "$profile" = universal ]; then
    lipo -create target/release/pico "target/$other/release/pico" -output "$executable"
    chmod 755 "$executable"
    lipo "$executable" -verify_arch arm64 x86_64
    if [ -n "${PICO_VERSION:-}" ]; then
        plutil -replace CFBundleShortVersionString -string "$PICO_VERSION" "$dir/Contents/Info.plist"
    fi
    if [ -n "${PICO_BUILD_NUMBER:-}" ]; then
        plutil -replace CFBundleVersion -string "$PICO_BUILD_NUMBER" "$dir/Contents/Info.plist"
    fi
else
    install -m755 "target/$profile/pico" "$executable"
fi
if [ "$profile" = debug ]; then
    plutil -replace CFBundleName -string PicoDebug "$dir/Contents/Info.plist"
    plutil -replace CFBundleDisplayName -string PicoDebug "$dir/Contents/Info.plist"
    plutil -replace CFBundleIdentifier -string io.github.cafeaulait-cc.pico.debug "$dir/Contents/Info.plist"
fi
if [ "$profile" = universal ]; then
    target/release/examples/icon
elif [ ! -f target/Pico.icns ] || [ macos/icon.svg -nt target/Pico.icns ] || [ examples/icon.rs -nt target/Pico.icns ] || [ src/files/icons.rs -nt target/Pico.icns ]; then
    cargo run --locked --example icon
fi
icon=$(plutil -extract CFBundleIconFile raw "$dir/Contents/Info.plist")
# Migrate the generated resource in existing development bundles.
old="$dir/Contents/Resources/Pico.icns"
if [ "$icon" != Pico.icns ] && [ -f "$old" ] && [ ! -e "$dir/Contents/Resources/$icon" ]; then
    mv "$old" "$dir/Contents/Resources/$icon"
fi
install -m644 target/Pico.icns "$dir/Contents/Resources/$icon"
codesign -s - --force "$dir"
codesign --verify --strict --all-architectures "$dir"
# Signal a changed bundle even when only files deep inside it changed.
touch "$dir"
echo "$PWD/$dir"
