# Baroque Drive

Baroque Drive is a free, GPL-3.0-only vocal distortion plugin inspired by running Waves Renaissance Compressor at its factory defaults with Gain turned up to +30 dB. It is an independent project.

| Control | Range | Initial value |
| --- | --- | --- |
| Gain | −30 to +30 dB | +30 dB |
| Output Trim | −18 to +18 dB | 0 dB |

Gain drives the distortion. The limiter's output is calibrated so heavily limited samples peak at 0 dBFS with Output Trim at 0 dB. Adjust Output Trim to add or subtract level after the limiter. The prototype uses the DAW's generic parameter editor.

## Sound and roadmap

Waves documents a 1:1 default ratio, a fully wet mix, a limiter with a 0 dBFS ceiling, and post-limiter trim. In the first vocal reference, quiet sections measured the full +30 dB gain. Gain fell ahead of louder peaks and recovered afterward. [Waves Renaissance Compressor user guide](https://assets.wavescdn.com/pdf/plugins/renaissance-compressor.pdf)

The current DSP applies gain, a stereo-linked peak limiter with 2 ms of reported lookahead, then output calibration and trim. A short peak hold and finite recovery ramp reduced sample RMS error on the first vocal from 0.0159 to 0.0153 after latency compensation. The hard-clipping baseline measured 0.414. On the 44.1 kHz stereo probes, right-channel gain during recovery moved from +26.57 dB to +29.39 dB, compared with +29.63 dB from R-Comp. These measurements were made before the output calibration was added.

1. Capture dry vocals and matching R-Comp renders using **Full Reset**, then change only Gain to +30 dB. Log the plugin version, sample rate, channel layout and input level. Keep the reference trim at 0 dB and use floating-point renders.
2. Render level-stepped sines, impulses, bursts and stereo signals with a peak on one side. Measure the onset of distortion, harmonic balance, latency, recovery and stereo linking. Use these results to decide whether the model needs a curved transfer function, gain memory, filtering or oversampling.
3. Compare versions on level-matched vocals, including quiet phrases, sibilants and loud peaks. Verify mono-track behavior and check for automation clicks, aliasing and session recall before release.
4. Design a flat, two-knob editor once the sound is dialed in. Finish host validation and packaging for Windows, macOS and Linux on x64 and ARM64. Keep VST3 and CLAP as the primary formats and include LV2 for hosts that use it. DPF provides all three from one implementation. [DISTRHO Plugin Framework](https://distrho.github.io/DPF/)

## Build

Open the repo in its dev container to build Linux plugins without installing a compiler on the host. Native Windows and macOS builds use their respective toolchains.

Requires Git, CMake 3.20 or newer and a C++17 toolchain. The initial configure fetches a pinned DPF revision. Use a native toolchain since LV2 metadata generation runs a program built during the build. On Windows, select a Visual Studio generator targeting x64 or ARM64 as appropriate.

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
```

Artifacts are under `build/bin`. To build a subset, pass a semicolon-separated list at configure time, for example `"-DBAROQUE_DRIVE_FORMATS=vst3;clap"`.

The [GitHub Actions workflow](.github/workflows/build.yml) runs on pushes, pull requests and manual dispatch. It builds and runs the limiter smoke test on Windows, macOS and Linux for x64 and ARM64. Successful jobs upload a VST3, CLAP and LV2 archive under the workflow run's Artifacts section. The CI tests run without Waves or any reference audio.

## Releases

Set the version in `CMakeLists.txt`, merge it to `main`, then push a matching tag such as `v0.1.0`. The [release workflow](.github/workflows/release.yml) runs the same six native builds and tests as CI and publishes a GitHub Release when they all pass. A suffix such as `-rc.1` marks the release as a prerelease. Each platform archive includes VST3, CLAP, LV2 and the GPLv3 license. The release also includes SHA-256 checksums. The archives contain plugin bundles for manual installation.

If the tag already has a GitHub Release, the workflow adds missing assets to it. It keeps the release title and notes and skips identical assets. An existing asset with different contents fails the upload so the published file is preserved.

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

From PowerShell on the Windows machine with Waves installed, run `python tools/compare_limiters.py`. The script rebuilds the Linux CLAP in Docker, generates a stereo probe, renders it through both plugins, and measures each plugin's latency with a quiet alignment pulse. Each run writes the probe, both renders and a JSON report under `build-dev/limiter-probes-*`. The report covers peak levels, aligned RMS error, THD through the tenth harmonic on steady tones, and right-channel gain around left-channel peak pairs.

The defaults use patched Windows `hph.exe` under `build-dev/hph-source/target/x86_64-pc-windows-gnu/release`, Linux `hph` under `build-dev/hph`, and the Docker image `baroque-drive-dev`. Run `python tools/compare_limiters.py --help` to override those paths or supply a prebuilt Linux CLAP.

If the image and CMake build directory need to be set up first, run these commands from the repo root.

```powershell
docker build -t baroque-drive-dev -f .devcontainer/Dockerfile .devcontainer
docker run --rm --user vscode --mount "type=bind,source=$($PWD.Path),target=/src" baroque-drive-dev cmake -S /src -B /src/build-dev -G Ninja -DCMAKE_BUILD_TYPE=Release
```

See [COPYING](COPYING) for the GNU General Public License version 3.
