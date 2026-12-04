#!/usr/bin/env bash
# Build a macOS .dmg for ForskScope.
# Prerequisites: cargo build --release --target aarch64-apple-darwin
#                brew install create-dmg
# Usage: bash packaging/macos/build-dmg.sh

set -euo pipefail

VER="$(awk '/^\[workspace\.package\]/{f=1} f&&/^version[[:space:]]*=/{gsub(/[^0-9.]/,""); print; exit}' Cargo.toml)"
BINARY="target/aarch64-apple-darwin/release/forskscope"
DMG_DIR="target/dmg"
APP_DIR="$DMG_DIR/ForskScope.app/Contents/MacOS"
RESOURCES_DIR="$DMG_DIR/ForskScope.app/Contents/Resources"
OUT="target/forskscope-v$VER-macos-aarch64.dmg"

if [[ ! -f "$BINARY" ]]; then
    echo "Build first: cargo build --release --target aarch64-apple-darwin -p forskscope"
    exit 1
fi

rm -rf "$DMG_DIR"
mkdir -p "$APP_DIR" "$RESOURCES_DIR"
cp "$BINARY" "$APP_DIR/forskscope"
# RFC-096 §4: "On macOS, ForskScope.app/Contents/MacOS/forskscope compare
# …" - the same executable the bundle already carries, not a second one.
# The guide (scripts-and-agents.md) says how to put it on PATH.

# F250: the bundle had shipped no LICENSE/NOTICE at all until this.
cp LICENSE NOTICE THIRD-PARTY-LICENSES.txt "$RESOURCES_DIR/"

# Minimal Info.plist
cat > "$DMG_DIR/ForskScope.app/Contents/Info.plist" << 'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>ForskScope</string>
  <key>CFBundleIdentifier</key><string>io.github.nabbisen.forskscope</string>
  <key>CFBundleVersion</key><string>VERSION</string>
  <key>CFBundleExecutable</key><string>forskscope</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
</dict></plist>
PLIST
sed -i '' "s/VERSION/$VER/" "$DMG_DIR/ForskScope.app/Contents/Info.plist"

rm -f "$OUT"
create-dmg \
    --volname "ForskScope $VER" \
    --window-size 500 300 \
    --icon-size 100 \
    --app-drop-link 370 150 \
    "$OUT" "$DMG_DIR/"

echo "Created: $OUT"
