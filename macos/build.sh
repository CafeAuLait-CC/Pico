#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
profile=${1:-release}
case "$profile" in
    debug) cargo build --locked --bin pico ;;
    release) cargo build --locked --release --bin pico ;;
    *) echo "usage: $0 [debug|release]" >&2; exit 1 ;;
esac
dir="target/$profile/Pico.app"
if [ "$profile" = debug ]; then
    dir="target/$profile/PicoDebug.app"
fi
mkdir -p "$dir/Contents/MacOS" "$dir/Contents/Resources"
cp macos/Info.plist "$dir/Contents/Info.plist"
install -m755 "target/$profile/pico" "$dir/Contents/MacOS/Pico"
if [ "$profile" = debug ]; then
    plutil -replace CFBundleName -string PicoDebug "$dir/Contents/Info.plist"
    plutil -replace CFBundleDisplayName -string PicoDebug "$dir/Contents/Info.plist"
    plutil -replace CFBundleIdentifier -string io.github.cafeaulait-cc.pico.debug "$dir/Contents/Info.plist"
fi
if [ ! -f target/Pico.icns ] || [ macos/icon.svg -nt target/Pico.icns ] || [ examples/icon.rs -nt target/Pico.icns ] || [ src/files/icons.rs -nt target/Pico.icns ]; then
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
# Signal a changed bundle even when only files deep inside it changed.
touch "$dir"
echo "$PWD/$dir"
