#!/usr/bin/env bash
# Build "NordDrum Trainer.app" (universal: Apple Silicon + Intel) and zip it into dist/.
# Usage (from the app folder): scripts/package-macos.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
NAME="NordDrum Trainer"
BIN=norddrum_trainer
OUT=dist
APP="$OUT/$NAME.app"

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null 2>&1 || true
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

# start from an empty bundle folder inside dist/
mkdir -p "$OUT"
if [ -d "$APP" ]; then
  mv "$APP" "$OUT/.old-$(date +%s).app" && find "$OUT" -maxdepth 1 -name '.old-*.app' -exec rm -r {} +
fi
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
  "target/aarch64-apple-darwin/release/$BIN" \
  "target/x86_64-apple-darwin/release/$BIN" \
  -output "$APP/Contents/MacOS/$BIN"
sed "s/@VERSION@/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"

# app icon: rendered by the app itself at every size macOS wants
WORK=$(mktemp -d)
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
case "$(uname -m)" in
  arm64) HOST_BIN="target/aarch64-apple-darwin/release/$BIN" ;;
  *) HOST_BIN="target/x86_64-apple-darwin/release/$BIN" ;;
esac
for s in 16 32 128 256 512; do
  "$HOST_BIN" --write-icon "$ICONSET/icon_${s}x${s}.png" "$s" >/dev/null
  "$HOST_BIN" --write-icon "$ICONSET/icon_${s}x${s}@2x.png" "$((s * 2))" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# ad-hoc signature so it starts on Apple Silicon (not notarized by Apple)
codesign --force --deep --sign - "$APP"

ZIP="$OUT/NordDrum-Trainer-v$VERSION-macos-universal.zip"
[ -f "$ZIP" ] && rm "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "built: $APP"
echo "zip:   $ZIP"
