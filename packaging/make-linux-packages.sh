#!/usr/bin/env bash
# Run from the repo root after `cargo build --release`.
set -euo pipefail
shopt -s nullglob

WORKDIR=$(mktemp -d)
trap 'rm -rf "$WORKDIR"' EXIT

TARBALL_DIR="$WORKDIR/newphew-linux-x64"
APPDIR="$WORKDIR/newphew.AppDir"
mkdir -p "$TARBALL_DIR" "$APPDIR/usr/bin"

cp target/release/newphew packaging/newphew.desktop "$TARBALL_DIR/"
cp assets/icon.png "$TARBALL_DIR/newphew.png"
tar -C "$WORKDIR" -czf newphew-linux-x64.tar.gz newphew-linux-x64

cp target/release/newphew "$APPDIR/usr/bin/newphew"
cp packaging/newphew.desktop "$APPDIR/newphew.desktop"
cp assets/icon.png "$APPDIR/newphew.png"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
exec "$APPDIR/usr/bin/newphew" "$@"
EOF
chmod +x "$APPDIR/AppRun"

APPIMAGETOOL="$WORKDIR/appimagetool-x86_64.AppImage"
curl --fail --location --retry 3 \
  --output "$APPIMAGETOOL" \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$APPIMAGETOOL"
ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run \
  "$APPDIR" "$PWD/newphew-linux-x64.AppImage"
