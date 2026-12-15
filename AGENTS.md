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

### Design language

Use Vocal Compressor and Brickwall Limiter as layout references. Start with
`baroque_ui::editor::Panel` for history-based effects. For custom layouts,
follow Drive and Matching EQ and reuse `baroque_ui::History` and
`baroque_ui::spectrum` where applicable. Keep reusable styling in
`crates/baroque-ui` so changes reach the whole family.

- Put a strong, near-white **Baroque <effect name>** title at the top left.
  Keep view selectors and secondary information in the header. Shorten the
  title to the effect name or move secondary text when space is tight.
- Group actions and the trace legend above the plot. Give the plot the
  remaining space and separate it from the parameter row with a thin rule.
  Align related action buttons and keep status text beside them.
- Match the shared charcoal background (`#1A1C21`), inset plot (`#101114`)
  and subtle grid (`#323232`). Use 16-18 logical points of outer padding
  at normal sizes and 6 in compact layouts. Use the default UI font for
  controls and 11-point monospace for axis labels.
- Use the shared `VIOLET` and `MINT` for input and output spectra, respectively.
  Shade the input and draw the output as a line. Use `AMBER` for gain
  reduction. Preserve the shared history palette for existing dynamics
  plots. Matching EQ uses amber for mid correction and blue for side.
- Label traces in their own colors and use checkboxes for visibility.
  Distinguish level (dBFS), gain or reduction (dB), and frequency (Hz).
  Identify both scales on dual-axis plots. Keep display options such as
  spectrum level matching independent of audio processing.

### Controls and resizing

Use horizontal sliders for continuous parameters to match Vocal Compressor
and Brickwall Limiter. Pair each slider with a color-coded label and an
editable value with units. Use switches or checkboxes for on/off controls.

Place the label above its slider. Support numeric entry and double-click
reset on the slider track. Send one host automation gesture per drag.
Opening or resizing an editor must never change a parameter through rounding.

All plugin editors must support host-driven resizing. Use the shared
`baroque_ui::editor::resizable` setup, request a repaint on resize and
call `baroque_ui::editor::begin_frame` before drawing each frame.

Adapt the layout to the available width, height and display scale. Reflow
controls and resize plots so labels and controls remain visible, legible
and usable without clipping or overlap, even at the minimum supported size.

Test live resizing at small, wide and large window sizes and multiple DPI
scales. On Windows, verify that the host UI stays responsive when the
editor is idle or partially clipped.

### Visual review

Compare a screenshot with a sibling editor at the same size. Check the
default 768 x 512 layout, the 384 x 256 logical minimum, a wide shallow
window and a large window at 100%, 150% and 200% scale. Exercise each view
with empty and live plots. Check long filenames, errors, extreme values
and units where applicable. In layout tests, check individual text bounds
for overlap as well as the overall window bounds.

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
