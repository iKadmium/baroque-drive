#!/bin/sh
# Run from the workspace root, inside the Linux dev container.
set -eu
cargo build --locked --release --workspace
release=${CARGO_TARGET_DIR:-target}/release
out="$release/bundled"
case "$(uname -m)" in
    x86_64|aarch64) arch=$(uname -m) ;;
    *) echo "Unsupported native architecture" >&2; exit 1 ;;
esac
bundle() {
    name=$1
    library="$release/lib$2.so"
    vst="$out/$name.vst3/Contents/$arch-linux"
    mkdir -p "$vst"
    cp "$library" "$out/$name.clap"
    cp "$library" "$vst/$name.so"
}
bundle BaroqueDrive baroque_drive
bundle BaroqueVocalCompressor baroque_vocal_compressor
