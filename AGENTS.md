# Baroque FX

This GPL-3.0-only Rust workspace uses nice-plug. Each effect lives under
`plugins/<name>/`. Keep DSP independent of nice-plug. Shared DSP belongs
in `crates/baroque-dsp`.

## Development

Do development, builds and tests inside the container defined by
`.devcontainer/`. Run from the repository root.

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked --release
python3 tools/bundle.py
python3 -B tools/system-identification/test_analysis.py
```

CLAP and VST3 bundles go to `target/release/bundled/`. Register new
effects in the Cargo workspace and packaging script. Give effects unique
IDs and check both workflows when changing release packaging.

## Plugin GUIs

All plugin editors must support host-driven resizing. Use the shared
`baroque_ui::editor::resizable` setup, request a repaint on resize and
call `baroque_ui::editor::begin_frame` before drawing each frame.

Adapt the layout to the available width, height and display scale. Reflow
controls and resize plots so labels and controls remain visible, legible
and usable without clipping or overlap, even at the minimum supported size.

Test live resizing at small, wide and large window sizes and multiple DPI
scales. On Windows, verify that the host UI stays responsive when the
editor is idle or partially clipped.

## Windows release builds

At the end of each unit of work or milestone, build the affected plugins
for Windows in release mode. After a successful build, offer to copy the
Windows VST3 bundles to `%LOCALAPPDATA%\Programs\Common\VST3`. Wait for
the user's approval before copying or replacing any installed bundles.

## Audio verification

Headless Plugin Host (`hph`) is available for A/B testing and verification.
Use `hph inspect` to check plugin parameters and `hph render` to process the
same input through both versions. Match sample rates and settings, then
align renders for latency before comparing the audio.

For Baroque Drive, follow [the comparison setup](plugins/baroque-drive/README.md)
to build the Docker image. Launch
`python plugins/baroque-drive/tools/compare_limiters.py` from Windows
PowerShell at the repo root. The script uses Windows hph for the licensed
Waves reference and builds and renders Drive's CLAP in Linux containers.
Find the renders and JSON report under `build-dev/limiter-probes-*/`.
Keep local reference WAVs and generated outputs out of version control.
