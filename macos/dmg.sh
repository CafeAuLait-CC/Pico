#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

# A tag is untrusted input. Only numeric versions belong in Info.plist.
tag=${1:-$(plutil -extract CFBundleShortVersionString raw macos/Info.plist)}
if [[ $tag =~ ^v?([0-9]+\.[0-9]+\.[0-9]+)([+-].*)?$ ]]; then
    export PICO_VERSION="${BASH_REMATCH[1]}"
fi
label=$(printf '%s' "$tag" | LC_ALL=C tr -cs 'a-zA-Z0-9._-' '-' | cut -c1-100)
name="Pico-$label-macOS-universal.dmg"
./macos/build.sh universal

mkdir -p target/dist
stage=$(mktemp -d "$PWD/target/dmg.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
ditto --norsrc --noextattr target/universal/Pico.app "$stage/Pico.app"
ln -s /Applications "$stage/Applications"
codesign --verify --strict --all-architectures "$stage/Pico.app"

hdiutil create -quiet -ov -volname Pico -format UDZO -fs HFS+ \
    -srcfolder "$stage" "target/dist/$name"
cd target/dist
hdiutil verify -quiet "$name"
shasum -a 256 "$name" > "$name.sha256"
shasum -a 256 -c "$name.sha256"
