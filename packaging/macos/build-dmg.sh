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

# F262 (handoff 148, owner-approved 2026-12-08, from 0.206.0): an unsigned
# bundle makes macOS call it "damaged" and tell the user to throw it away
# (run `48021966070`, state B) - ad hoc signing (no certificate, no
# account, no secret; NOT Developer ID signing, which stays the owner's
# own separate, unmade decision) replaces that with Apple's ordinary
# unverified-developer warning instead, which doesn't. The bundle holds
# exactly one piece of code (the `forskscope` binary; `Resources/` is
# plain text/license files, nothing executable) - signed without `--deep`
# per Apple's own guidance (state C used `--deep` only as this RFC's probe,
# not as something to ship); a bundle with nested code would need its own
# code signed first, inside out, which this bundle has none of.
echo "Signing $DMG_DIR/ForskScope.app (ad hoc)..."
codesign --force --sign - "$DMG_DIR/ForskScope.app"

# Fail the release here, before the DMG exists, rather than ship a bundle
# whose signature doesn't hold - an invalid signature is killed at exec on
# Apple silicon, so a user would see nothing but the OS refusing to launch
# it at all, with no error of ours to explain why.
echo "Verifying the signature..."
codesign --verify --deep --strict --verbose=2 "$DMG_DIR/ForskScope.app"

echo "Confirming the signed binary actually runs..."
VERSION_OUTPUT="$("$APP_DIR/forskscope" --version)"
if [[ "$VERSION_OUTPUT" != *"$VER"* ]]; then
    echo "::error::signed binary's --version output ($VERSION_OUTPUT) does not contain $VER"
    exit 1
fi

# Shows the verify step above is a real check, not vacuously green: a
# tampered copy (one byte appended to a resource file, after signing, the
# same point a corrupted download or a disk error could touch) must fail
# it. Built and discarded in scratch space; never touches the real
# $DMG_DIR bundle or $OUT.
echo "Confirming the verify step actually catches tampering (not a vacuous check)..."
TAMPER_SCRATCH="$(mktemp -d)"
trap 'rm -rf "$TAMPER_SCRATCH"' EXIT
cp -R "$DMG_DIR/ForskScope.app" "$TAMPER_SCRATCH/ForskScope.app"
printf '\0' >> "$TAMPER_SCRATCH/ForskScope.app/Contents/Resources/LICENSE"
if TAMPER_OUTPUT="$(codesign --verify --deep --strict --verbose=2 "$TAMPER_SCRATCH/ForskScope.app" 2>&1)"; then
    echo "::error::codesign --verify accepted a tampered bundle - the verify step above is not a real check"
    echo "$TAMPER_OUTPUT"
    exit 1
fi
echo "Tampered copy correctly rejected: $TAMPER_OUTPUT"
rm -rf "$TAMPER_SCRATCH"
trap - EXIT

rm -f "$OUT"
create-dmg \
    --volname "ForskScope $VER" \
    --window-size 500 300 \
    --icon-size 100 \
    --app-drop-link 370 150 \
    "$OUT" "$DMG_DIR/"

echo "Created: $OUT"
