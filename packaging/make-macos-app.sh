#!/usr/bin/env bash
# Builds a universal (arm64 + x86_64) Newphew.app. Run on macOS from the repo root.
set -euo pipefail
shopt -s nullglob
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

APP=dist/Newphew.app
rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/newphew" \
  target/aarch64-apple-darwin/release/newphew target/x86_64-apple-darwin/release/newphew
cp packaging/Info.plist "$APP/Contents/Info.plist"


# icon: assets/icon.png (736x736) -> newphew.icns
ICONSET=$(mktemp -d)/newphew.iconset && mkdir -p "$ICONSET"
for s in 16 32 64 128 256; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/newphew.icns"

# ad-hoc sign so Apple Silicon will run it (not notarized; see README)
codesign --force --deep --sign - "$APP"
ditto -c -k --keepParent "$APP" dist/newphew-macos-universal.zip
echo "Built $APP and dist/newphew-macos-universal.zip"
