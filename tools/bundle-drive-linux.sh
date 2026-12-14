#!/bin/sh
# Run from the workspace root, inside the Linux dev container.
set -eu
cargo build --locked --release -p baroque-drive
release=${CARGO_TARGET_DIR:-target}/release
out="$release/bundled"
case "$(uname -m)" in
    x86_64|aarch64) arch=$(uname -m) ;;
    *) echo "Unsupported native architecture" >&2; exit 1 ;;
esac
vst="$out/BaroqueDrive.vst3/Contents/$arch-linux"
mkdir -p "$vst"
cp "$release/libbaroque_drive.so" "$out/BaroqueDrive.clap"
cp "$release/libbaroque_drive.so" "$vst/BaroqueDrive.so"
