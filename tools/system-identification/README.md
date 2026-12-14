# Stereo dynamics identification

Run from Windows PowerShell at the repository root with Docker, Python 3.10+
and the patched Windows and Linux hph binaries described in the
[Drive setup](../../plugins/baroque-drive/README.md). The host orchestrates
the runs and loads the licensed VST3. The dev image generates the signal,
renders the Linux CLAP, fits the models and plots the results.

```powershell
docker build -t baroque-fx-dev .devcontainer
docker run --rm --user vscode --mount "type=bind,source=$($PWD.Path),target=/src" -w /src baroque-fx-dev python3 tools/bundle.py
python tools/system-identification/run.py --compression -18
```

The default candidate is `target/release/bundled/BaroqueVocalCompressor.clap`.
Use `--candidate target/release/bundled/BaroqueVocalCompressor.vst3` for VST3.
The runner reads the Compression ID and range from hph for either implementation.

Add `--recording reference/vocals-1/dry.wav` for independent audio verification
(mono float WAV at 44.1 kHz). Repeat with `--compression -36` for heavy limiting.
Rebuild after DSP changes. Use `--help` for binary paths and VST3 ID overrides.
For another stereo-linked processor supply both `--reference-param ID=value`
and `--candidate-param ID=value`, repeated as needed. Otherwise the mapping
assumes RVox Stereo and Baroque Vocal Compressor with gate off and unity trim.

## Reading a run

Each ignored `build-dev/identify-*/` contains settings, hph inspection and
render metadata, float audio, input frame windows, `envelopes.png` and
`report.json`. The impulse marker aligns each output independently. The
left channel carries the stimulus. The right carries a constant −60 dBFS
pilot, which can influence detection at low levels. Its output divided by
0.001 estimates gain. The suite rejects burst windows if that gain fails
to reconstruct the left output within 1% relative RMS or becomes nonpositive.
Effects with DC blocking or independent channels need a different probe.

Four bursts fit timing parameters. Three different bursts score validation.
The recording, level steps, frequency tests, impulse pairs and two-tone input
never enter the optimizer. Diagnostic windows report waveform RMS difference,
stereo residual and median gain over the last 100 ms. The WAVs preserve
individual samples for further analysis.

- Candidate errors are mean absolute differences in dB over each loud burst,
  the first 100 ms of recovery and the complete two-second recovery. Each
  burst has equal weight. Recording error is linear RMS over both channels.
- Reference model scores are RMS errors in dB sampled every 44 frames.
  Each curve uses its measured initial gain and preceding quiet gain as
  endpoints. These are conditional fits of the release shape.
- Ramp duration and exponential time constants are in seconds. The ramp
  and exponential operate on linear gain except for `exponential_db`.
  The double exponential parameters are two time constants and the weight
  of the first. The adaptive version replaces that weight with
  `exp(-burst_duration / third_parameter)`. Sub-millisecond fits need
  finer sampling before interpreting their timing.

Inside the dev container run `python3 -B tools/system-identification/test_analysis.py`
to check alignment, parameter recovery and validation isolation, or
`python3 -B tools/system-identification/analyze.py analyze build-dev/identify-EXAMPLE`
to reanalyze saved audio.

## Heavy compression diagnostics

At -36 dB compression, inspect the modulated pitch sweep, three-tone
signal and +3, +6 and +12 dBFS overload windows. These are floating-point
test inputs above full scale. Avoid monitoring them directly.
Each diagnostic reports the left sample peak in dBFS and the RMS residual
after reconstructing the left channel from the right pilot gain. A tiny
residual means common time-varying gain explains the waveform, even if
the output contains harmonics. It does not rule out a linked limiter.
