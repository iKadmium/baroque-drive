# Baroque FX editor plan

The editor should help someone hear a problem, find it in the last few seconds of audio and adjust the right control. Start with Vocal Compressor, then reuse the history display and controls in Drive.

## Design direction

Use a flat, modern interface. Give the most space to changes over time. Keep current settings visible and editable while the graphs move. Use checkboxes for independent options, sliders for bounded values and direct manipulation where a control has a meaningful position on a graph. Use a knob only when its geometry communicates something better. Leave out hardware decoration.

Keep the first release focused on the existing parameters. Preserve identifiers, ranges, defaults, automation and audio behavior. Defer presets, spectral analysis, alternate themes and level-matched bypass.

## Approved Vocal Compressor concept

![Unified history graph with four enabled traces and three controls](vocal-compressor-concept.png)

Use the approved overlay with one shared timeline. The AI mockup establishes hierarchy, spacing and color. Its curves and numerical relationships are illustrative. Use measurements for the working prototype.

Start with an interactive HTML canvas preview at 768 x 512 logical pixels. Test a smaller window and high DPI. Use local recordings and the Rust processor to evaluate motion, legibility and interactions. The production editor will be native Rust. No browser dependency ships in the plugin.

| Listening question | What the editor should reveal |
| --- | --- |
| Did the gate cut off the end of a word? | Compare input with the threshold, then inspect the compressed and output traces during the tail. |
| Has the compressor released before the next syllable? | Read total attenuation immediately before the next onset. Turn Gate off to isolate compression. |
| Did makeup gain bring up a breath? | Compare input and output at the breath and check how much attenuation was active. |
| Where did the signal exceed full scale? | Select a retained marker and read the peak and its time. |

Use the local vocal recording and controlled bursts. Include a quiet tail, silence, heavy compression and a deliberately over-range test render. Label simulated data. Do not commit local recordings or generated renders.

## Vocal Compressor

- **Header.** Show the effect name, history length and a clearly labelled Freeze control. Default to six seconds. Offer 2, 6, 12 and 30 seconds.
- **One graph.** Align all four series in a single rectangle. Use independent colored checkboxes in a horizontal legend. Show all four on first open, remember visibility changes and keep the plot fixed when a series or scale disappears.
- **Left scale.** Label signal level from 0 to -60 dBFS. Preserve values outside the display range in the readout. Mark over-range output sample peaks. Do not imply true-peak measurement.
- **Right scale.** Label positive gain reduction in amber from 0 dB at the top to 30 dB at the bottom. Align ticks with the level grid. Hide its labels when reduction is hidden. Reserve their space.
- **Gate.** Show the current threshold as a dashed violet line with a draggable handle. At -80 dB show Off. Keep off-screen thresholds discoverable at the edge. The line is a live control, not a record of past settings.
- **Controls.** Keep Gate, Compression and Gain in signal order below the graph. Use horizontal sliders and persistent editable dB values. Move Compression right for more compression (0 dB at the left, -36 dB at the right). Reverse only the slider mapping. Keep signed dB entry and host automation unchanged. Compression changes a continuous curve, so omit a compression threshold line.

| Legend | Appearance | Measurement |
| --- | --- | --- |
| Input | Slate fill from the bottom | Peak absolute input across both channels, aligned to the delayed output |
| Compressed | Thin lavender line | Input after gate and compression, before automatic makeup and output gain |
| Output | Prominent mint line | Actual final stereo sample peak |
| Gain reduction | Amber line and translucent fill from the top | Maximum combined gate and compression attenuation, excluding makeup, trim and fixed calibration |

The compressor combines several gain factors before smoothing. For the two intermediate traces, pass the gate times the compressor attenuation through matching 27- and 38-frame averages, independently of makeup, trim and the fixed 0.99 calibration. Apply that factor to the delayed input for Compressed and convert the factor itself to positive dB for Gain reduction. Keep the existing audio path unchanged. Peak levels and maximum attenuation can occur on different samples within a displayed interval.

## Drive

Stack input waveform, limiter attenuation and output waveform on one time axis. Preserve signed minima and maxima for the waveform silhouettes. Use matching input and output scales and show over-range samples after Output Trim. Keep Gain and Output Trim visible below. Reuse the compressor's time controls, inspection behavior and units.

## Shared behavior and appearance

- A crosshair inspects all visible traces at the same audio time. Show units and time relative to the right edge. Identify peaks as measurements over a time interval.
- Freeze holds a snapshot for inspection. Audio, metering and host automation continue. Resume jumps to live history. Editing a setting never redraws past audio as if it had used the new value.
- Click a value to type, Enter to commit, Escape to cancel. Support fine dragging with Shift, arrow-key adjustment, and double-click reset on the control. Route each edit through one host automation gesture. Avoid intercepting DAW shortcuts outside focused controls.
- Use text labels, line styles and fill patterns alongside color. Keep values stable with tabular numerals. Test text contrast, focus indicators, small sizes and high-DPI displays. Prefer a stable layout over animation unrelated to audio.
- Start with a dark canvas (#101114), light text (#EBEDF0), slate input (#788394), mint output (#64DCC5), amber compression (#F3B66B), violet gate (#A99AF5) and red overloads (#FF626D). Treat these as candidates pending contrast and trace-overlap checks.

## Measurement and rendering

Keep DSP independent of the editor. Put shared measurement types and aggregation in a GUI-independent module. Put graphs, widgets, styling, inspection and editor state in a shared `baroque-ui` crate. Each plugin owns its layout and parameter bindings. Use `nice-plug-egui` for the first embedded editor experiment.

1. Capture input and output extrema and actual gain factors inside the processing path. Track parameter changes where needed for historical context. Derive attenuation from gain factors, never from division by a potentially silent input. Define the measurement points relative to smoothing and lookahead.
2. Align each input frame with the output it produced. Vocal Compressor delays 64 frames. Drive uses its sample-rate-dependent reported latency. Verify alignment with impulses. Discard partial history on reset or sample-rate change.
3. Aggregate by processed sample count at a target of 200 records per second. Carry fractional boundaries across blocks and keep frame indices. At 44.1 kHz, alternating 220- and 221-frame intervals avoid drift. Preserve short peaks and maximum reduction within each interval.
4. Send complete records through a bounded, preallocated single-producer/single-consumer queue. The audio thread must never allocate, wait for the editor or perform I/O. Drain into a GUI-owned history of up to 6,000 records. Flag gaps if records are dropped. Start fresh on editor open and stop publishing on close.
5. Draw at up to 60 FPS while active. Combine extrema when several records occupy one pixel. Stop scrolling when processing stops. Keep display preferences separate from automatable audio parameters.

## Delivery and checks

| Stage | Completion check |
| --- | --- |
| 1. Visual concept | Approved unified overlay. Validate the listening tasks in the interactive preview. |
| 2. Measurement path | Test alignment, gain semantics, single-sample peaks, fractional timing, queue saturation and resets at 44.1, 48 and 96 kHz. |
| 3. Rust editor prototype | Replay recorded measurements in a standalone egui window. Embed a minimal editor in CLAP and VST3 early to check resizing, focus and DPI behavior. |
| 4. Vocal Compressor | Verify parameter editing, automation playback, undo, freeze, inspection and session recall in a DAW. |
| 5. Drive | Reuse shared components. Check limiter history and overload markers with isolated peaks and positive trim. |
| 6. Release verification | Run workspace and analysis tests, native builds and host smoke tests. Compare audio with metering enabled and disabled using hph. Exercise open, closed, frozen and multiple editor instances in a DAW. Record CPU, memory and dropped records. |

Review overlap during heavy compression, readability with individual series hidden, direct gate editing and the minimum usable size. Keep the prototype disposable until those decisions are made.
