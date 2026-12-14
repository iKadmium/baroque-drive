# Baroque FX

This repository contains GPL-3.0-only audio effects. The Rust migration
starts with Baroque Drive. CMake and the release workflows still package
the C++ DPF versions of both effects.

## Rust preview

Rebuild the dev container after switching branches. From its repository root run

```sh
cargo test --workspace --locked
sh tools/bundle-drive-linux.sh
```

The native Linux CLAP and VST3 bundles appear in `target/release/bundled/`.
The Rust plugins have new identifiers. Existing sessions still need the DPF
plugins. Install only one version per bundle path.

To compare both Rust formats with the C++ CLAP, complete the CMake build
below, put Linux hph at `build-dev/hph/hph` and run
`python3 plugins/baroque-drive/tools/compare_ports.py` in the container.
This checks reported latency, actual delay and stereo waveform differences
at three sample rates and three gain/trim settings.

## Effects

- [Baroque Drive](plugins/baroque-drive/) is a vocal distortion effect with gain and output trim.
- [Baroque Vocal Compressor](plugins/baroque-vocal-compressor/) combines a gate, compression with automatic makeup gain and output gain.

## Adding an effect

Create a directory under `plugins/` with its own `CMakeLists.txt`, source, tests and documentation. Register it with `add_subdirectory` in the root build. Use unique DPF plugin identifiers, target names and test names. The root project provides C++17, DPF, CTest and the shared release version.

CI builds and tests all registered effects. Each effect has its own release archive. Update both workflows when adding another effect to releases.

## Build

Open the repo in its dev container to build Linux plugins without installing a compiler on the host. Native Windows and macOS builds use their respective toolchains.

Requires Git, CMake 3.20 or newer and a C++17 toolchain. The initial configure fetches a pinned DPF revision. Use a native toolchain since LV2 metadata generation runs a program built during the build. On Windows, select a Visual Studio generator targeting x64 or ARM64 as appropriate.

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Artifacts are under `build/bin`. To build a subset, pass a semicolon-separated list at configure time, for example `"-DBAROQUE_DRIVE_FORMATS=vst3;clap"`.

The [GitHub Actions workflow](.github/workflows/build.yml) runs on pushes, pull requests and manual dispatch. It builds and runs both plugin tests on Windows, macOS and Linux for x64 and ARM64. Successful jobs upload a VST3, CLAP and LV2 archive per effect under the workflow run's Artifacts section. The CI tests run without Waves or any reference audio.

## Audio measurements

Use the [system identification suite](tools/system-identification/) to compare stereo dynamics processors with hph, fit release curves and check held-out signals.

## Releases

Set the version in `CMakeLists.txt`, merge it to `main`, then push a matching tag such as `v0.1.0`. The [release workflow](.github/workflows/release.yml) runs the same six native builds and tests as CI and publishes a GitHub Release when they all pass. A suffix such as `-rc.1` marks the release as a prerelease. Each platform archive includes VST3, CLAP, LV2 and the GPLv3 license. The release also includes SHA-256 checksums. The archives contain plugin bundles for manual installation.

If the tag already has a GitHub Release, the workflow adds missing assets to it. It keeps the release title and notes and skips identical assets. An existing asset with different contents fails the upload so the published file is preserved.

See [COPYING](COPYING) for the GNU General Public License version 3.
