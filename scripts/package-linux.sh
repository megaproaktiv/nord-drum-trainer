#!/usr/bin/env bash
# Build the Linux release and pack it as dist/NordDrum-Trainer-v<version>-linux-x64.tar.gz
# (binary, icon, desktop entry, licence). Needs the ALSA and GTK development packages.
# Usage (from the app folder): scripts/package-linux.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
BIN=norddrum_trainer
NAME="NordDrum-Trainer-v$VERSION-linux-x64"
OUT=dist

cargo build --release

STAGE=$(mktemp -d)/$NAME
mkdir -p "$STAGE"
cp "target/release/$BIN" "$STAGE/norddrum-trainer"
cp LICENSE "$STAGE/"
cp packaging/linux/norddrum-trainer.desktop "$STAGE/"
"target/release/$BIN" --write-icon "$STAGE/norddrum-trainer.png" 256 >/dev/null

mkdir -p "$OUT"
tar -czf "$OUT/$NAME.tar.gz" -C "$(dirname "$STAGE")" "$NAME"
echo "package: $OUT/$NAME.tar.gz"
