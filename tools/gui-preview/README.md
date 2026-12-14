# Vocal Compressor interaction preview

This local design study runs the Rust compressor in WebAssembly and draws a
single timeline on a canvas. It does not play sound or modify installed plugins.

Place a mono 44.1 kHz floating-point recording in `reference/vocals-1/dry.wav`.
Inside the dev container, run these commands from the repository root.

```sh
rustup target add wasm32-unknown-unknown
python3 tools/gui-preview/build.py
```

Open `build-dev/vocal-compressor-preview.html` locally in a browser.
**The generated HTML contains the recording.** Keep it private and out of Git.
The browser needs no server or internet connection.

The graph starts with populated history from the looped recording. The starting
settings match the concept, while double-clicking a slider restores the plugin
default. Drag the dashed line to move the gate, type a dB value, or use the
slider for the full range. Hover the graph for 5 ms bucket measurements.
Freeze holds a snapshot while new measurements continue in the background.
Visibility preferences use local storage when the browser permits it.

This experiment includes the plugin DSP source directly so it can inspect
internal gain factors. The native editor will need a dedicated metering path
and host parameter gestures. The browser clock only approximates live playback
and skips elapsed time on long stalls. There is no browser code in the plugins.
