# Baroque FX

This is a GPL-3.0-only monorepo for C++17 audio effects built with the
DISTRHO Plugin Framework (DPF). Root CMake pins and patches DPF, sets the
shared version and enables CTest. Each effect lives under `plugins/<name>/`
with its own CMake targets, source, tests, tools and README.

## Development

The Rust migration is in progress. Keep the C++ reference available for
comparison. In the rebuilt dev container run `cargo test --workspace --locked`
and `sh tools/bundle-drive-linux.sh`. Keep DSP independent of nice-plug.
Use `python3 plugins/baroque-drive/tools/compare_ports.py` after building
both versions to verify the port with Linux hph.

Do development, builds and tests inside the container defined by
`.devcontainer/`. Run these commands from the repository root in the container.

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=ON
cmake --build build --parallel
ctest --test-dir build --output-on-failure --no-tests=error
```

VST3, CLAP and LV2 bundles go to `build/bin/`. Register new effects with
`add_subdirectory` in the root CMake file. Give each effect unique plugin
identifiers, target names and test names. Check both workflows in
`.github/workflows/` when changing release packaging.

## Audio verification

Headless Plugin Host (`hph`) is available for A/B testing and verification.
Use `hph inspect` to check plugin parameters and `hph render` to process the
same input through both versions. Match sample rates and settings, then
align renders for latency before comparing the audio.

For Baroque Drive, follow [the comparison setup](plugins/baroque-drive/README.md)
to configure `build-dev` at `/src/build-dev` in Docker. Launch
`python plugins/baroque-drive/tools/compare_limiters.py` from Windows
PowerShell at the repo root. The script uses Windows hph for the licensed
Waves reference and builds and renders Drive's CLAP in Linux containers.
Find the renders and JSON report under `build-dev/limiter-probes-*/`.
Keep local reference WAVs and generated outputs out of version control.
