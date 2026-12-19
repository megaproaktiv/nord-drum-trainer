#!/usr/bin/env bash
# Build "NordDrum Trainer.app" and zip it into dist/.
#
# Usage (from the app folder):
#   scripts/package-macos.sh            # macOS 11 or later, universal (Apple Silicon + Intel)
#   scripts/package-macos.sh legacy     # macOS 10.13 - 10.15 (High Sierra, Mojave, Catalina), Intel
set -euo pipefail
cd "$(dirname "$0")/.."

VARIANT="${1:-universal}"
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
NAME="NordDrum Trainer"
BIN=norddrum_trainer

case "$VARIANT" in
  universal)
    MINOS=11.0
    TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
    TARGET_DIR=target
    SUFFIX=macos-universal
    ;;
  legacy)
    MINOS=10.13
    TARGETS=(x86_64-apple-darwin)
    # separate build folder: everything is compiled for the older system
    TARGET_DIR=target/legacy
    SUFFIX=macos-legacy-intel
    ;;
  *)
    echo "unknown variant '$VARIANT' (use: universal or legacy)" >&2
    exit 1
    ;;
esac

OUT="dist/$SUFFIX"
APP="$OUT/$NAME.app"

rustup target add "${TARGETS[@]}" >/dev/null 2>&1 || true
BINS=()
for t in "${TARGETS[@]}"; do
  MACOSX_DEPLOYMENT_TARGET="$MINOS" CARGO_TARGET_DIR="$TARGET_DIR" cargo build --release --target "$t"
  BINS+=("$TARGET_DIR/$t/release/$BIN")
done

# start from an empty bundle folder inside dist/
mkdir -p "$OUT"
if [ -d "$APP" ]; then
  mv "$APP" "$OUT/.old-$(date +%s).app" && find "$OUT" -maxdepth 1 -name '.old-*.app' -exec rm -r {} +
fi
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create "${BINS[@]}" -output "$APP/Contents/MacOS/$BIN"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@MINOS@/$MINOS/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"

# app icon: rendered by the app itself at every size macOS wants (with a binary that runs here)
WORK=$(mktemp -d)
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
HOST_BIN="${BINS[0]}"
if [ "$(uname -m)" = "arm64" ] && [ -x "$TARGET_DIR/aarch64-apple-darwin/release/$BIN" ]; then
  HOST_BIN="$TARGET_DIR/aarch64-apple-darwin/release/$BIN"
fi
for s in 16 32 128 256 512; do
  "$HOST_BIN" --write-icon "$ICONSET/icon_${s}x${s}.png" "$s" >/dev/null
  "$HOST_BIN" --write-icon "$ICONSET/icon_${s}x${s}@2x.png" "$((s * 2))" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# ad-hoc signature (not notarized by Apple)
codesign --force --deep --sign - "$APP"

ZIP="dist/NordDrum-Trainer-v$VERSION-$SUFFIX.zip"
[ -f "$ZIP" ] && rm "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "built: $APP (macOS $MINOS or later: ${TARGETS[*]})"
echo "zip:   $ZIP"
