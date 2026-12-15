# Baroque Drive

Baroque Drive is a free, GPL-3.0-only vocal distortion plugin inspired by running Waves Renaissance Compressor at its factory defaults with Gain turned up to +30 dB. It is an independent project.

| Control | Range | Initial value |
| --- | --- | --- |
| Gain | −30 to +30 dB | +30 dB |
| Output Trim | −18 to +18 dB | 0 dB |
| Low Cut | Off / On | Off |
| Low Cut Frequency | 20–1000 Hz | 400 Hz |

Enable Low Cut to reduce rumble before it drives the limiter. The 12 dB/octave high-pass filter is 3 dB down at the selected frequency. Switching it on or off takes 5 ms and adds no latency.

Gain drives the distortion. The limiter's output is calibrated so heavily limited samples peak at 0 dBFS with Output Trim at 0 dB. Adjust Output Trim to add or subtract level after the limiter.

## Editor

Drag a slider horizontally or click its value to enter a number. Double-click the slider track to restore the default. Click Low Cut to switch the filter on or off.

**Dynamics** shows the dry input in violet, the final output in mint and limiter gain reduction in amber (0–48 dB on the right). The input is delayed for display so peaks line up. Choose 2, 6, 12 or 30 seconds of history, freeze the view, or hover for measurements.

**Spectrum** overlays the input and output spectra. The amber line marks the active low-cut frequency. Match levels offsets the output trace by the difference in stereo RMS over the current 4096-sample window. This changes only the display.

## Sound and roadmap

Waves documents a 1:1 default ratio, a fully wet mix, a limiter with a 0 dBFS ceiling, and post-limiter trim. In the first vocal reference, quiet sections measured the full +30 dB gain. Gain fell ahead of louder peaks and recovered afterward. [Waves Renaissance Compressor user guide](https://assets.wavescdn.com/pdf/plugins/renaissance-compressor.pdf)

The current DSP applies gain, a stereo-linked peak limiter with 2 ms of reported lookahead, then output calibration and trim. A short peak hold and finite recovery ramp reduced sample RMS error on the first vocal from 0.0159 to 0.0153 after latency compensation. The hard-clipping baseline measured 0.414. On the 44.1 kHz stereo probes, right-channel gain during recovery moved from +26.57 dB to +29.39 dB, compared with +29.63 dB from R-Comp. These measurements were made before the output calibration was added.

1. Capture dry vocals and matching R-Comp renders using **Full Reset**, then change only Gain to +30 dB. Log the plugin version, sample rate, channel layout and input level. Keep the reference trim at 0 dB and use floating-point renders.
2. Render level-stepped sines, impulses, bursts and stereo signals with a peak on one side. Measure the onset of distortion, harmonic balance, latency, recovery and stereo linking. Use these results to decide whether the model needs a curved transfer function, gain memory, filtering or oversampling.
3. Compare versions on level-matched vocals, including quiet phrases, sibilants and loud peaks. Verify mono-track behavior and check for automation clicks, aliasing and session recall before release.
4. Finish host validation and packaging for Windows, macOS and Linux on x64 and ARM64.

See the [repository build instructions](../../README.md#build). Run the commands below from the repository root.

## Headless R-Comp reference renders

To use the vocal examples below, place your local dry and wet recordings in `reference/vocals-1/dry.wav` and `reference/vocals-1/wet.wav`. These recordings are kept out of version control.

On Windows, Headless Plugin Host can render the installed Waves VST3 shell. Its v0.1.0 release activates optional audio buses, which prevented limiting in the RComp Mono test. Apply [the auxiliary-bus switch](tools/hph-disable-vst3-aux.patch) to the v0.1.0 source, build `hph-cli`, and set `HPH_DISABLE_AUX=1` when rendering R-Comp. Windows builds can be cross-compiled in a Linux container using Rust's `x86_64-pc-windows-gnu` target and MinGW. The render itself runs on Windows with the licensed Waves installation. [Headless Plugin Host](https://github.com/cyrillsemenov/headless-plugin-host/tree/v0.1.0)

```powershell
$env:HPH_DISABLE_AUX = '1'
$shell = 'C:/Program Files/Common Files/VST3/WaveShell1-VST3 12.7_x64.vst3'
hph render $shell --id 555453564352724D636F6D7072657373 -p 0=1 -i reference/vocals-1/dry.wav -o build-dev/vocals-1-rcomp-no-aux.wav
```

The class ID selects RCompressor Mono in WaveShell 12.7, and parameter `0=1` sets Gain to +30 dB. At 44.1 kHz, pad the input with 64 samples of silence and drop the first 64 samples of the output when making sample-aligned comparisons. The patched host shows limiting to about 0 dBFS sample peak. The original DAW render peaks lower, so preserve it for comparison until the difference in gain staging or settings is understood.

A headless sweep on `reference/vocals-1` held R-Comp Gain at +30 dB and varied the input from −12 to +16 dB. The best single adjustment was +8.50 dB before R-Comp and −8.48 dB after it, with 0.01152 sample RMS error against the DAW render. Fitting two regions found a transition near 3.000 seconds. The first region fitted +9.75 dB before R-Comp and −9.65 dB after it, and the second fitted +8.00 dB and −8.14 dB. RMS error fell to 0.00231. These are empirical fits to the supplied WAVs. The original session settings are unknown. Use fixed-gain headless renders for controlled DSP comparisons and the original DAW render for listening comparisons.

### Compare both limiters

From PowerShell on the Windows machine with Waves installed, run `python plugins/baroque-drive/tools/compare_limiters.py`. The script rebuilds the Linux CLAP in Docker, generates a stereo probe, renders it through both plugins, and measures each plugin's latency with a quiet alignment pulse. Each run writes the probe, both renders and a JSON report under `build-dev/limiter-probes-*`. The report covers peak levels, aligned RMS error, THD through the tenth harmonic on steady tones, and right-channel gain around left-channel peak pairs.

The defaults use patched Windows `hph.exe` under `build-dev/hph-source/target/x86_64-pc-windows-gnu/release`, Linux `hph` under `build-dev/hph`, and the Docker image `baroque-fx-dev`. Run `python plugins/baroque-drive/tools/compare_limiters.py --help` to override those paths or supply a prebuilt Linux CLAP.

Build the image with `docker build -t baroque-fx-dev .devcontainer`.
