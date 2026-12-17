# Baroque FX

GPL-3.0-only audio and MIDI effects built in Rust with nice-plug.

- [Baroque Arpeggiator](plugins/baroque-arpeggiator/) is a MIDI-only effect with a polyphonic piano roll, chord-relative key lanes and six starter patterns.
- [Baroque Brickwall Limiter](plugins/baroque-brickwall-limiter/) ports the stereo Hyrax sample-peak limiter from [Matchering](https://github.com/sergree/matchering) by Sergree.
- [Baroque Delay](plugins/baroque-delay/) is a tempo-synced stereo delay with filtered repeats, ping pong and input-driven ducking.
- [Baroque Drive](plugins/baroque-drive/) is a vocal distortion effect with an optional low cut, gain and output trim. Its editor shows dynamics and stereo spectra.
- [Baroque Matching EQ](plugins/baroque-matching-eq/) adapts the mid/side matching EQ from [Matchering](https://github.com/sergree/matchering) by Sergree.
- [Baroque Vocal Compressor](plugins/baroque-vocal-compressor/) combines a gate, compression with automatic makeup gain and output gain.

## Build

Open the repository in the dev container. Run from the repository root.

```sh
cargo test --workspace --locked --release
python3 tools/bundle.py
```

The script uses the native Rust toolchain and Python 3.10+ to create CLAP
and VST3 bundles and one archive per effect under `target/release/bundled/`.
A custom `CARGO_TARGET_DIR` replaces `target`. The dev container builds
Linux plugins. [CI](.github/workflows/build.yml) builds and tests natively
on Windows, macOS and Linux for x64 and ARM64. macOS bundles are ad hoc
signed and are not notarized.

The Rust plugins have new identifiers. Existing DAW sessions still need the
old DPF plugins. Keep those binaries separate from the Rust installation.
To compare Drive with DPF and check CLAP/VST3 agreement for Drive and Vocal Compressor, run `python3 tools/compare_ports.py --cpp PATH`
with a directory containing the archived Drive DPF CLAP and Linux hph under
`build-dev/hph/hph`.

## Adding an effect

Add a crate in `plugins/` to the root Cargo workspace with unique plugin IDs.
Register the crate and bundle names in `tools/bundle.py`.

## Audio measurements

Use the [system identification suite](tools/system-identification/) to compare stereo dynamics processors with hph, fit release curves and check held-out signals.

## Releases

In GitHub Actions, select **Plugin release → Run workflow** from the default
branch and enter a version such as `0.4.0`. The workflow updates `Cargo.toml`
and `Cargo.lock` for all six native builds and tests. Once they pass, it pushes
the version commit and tag together, then publishes the GitHub Release.
A suffix such as `-rc.1` marks the tag and GitHub Release as a prerelease.
Cargo and the plugin bundles use the numeric version.

The default branch rules must allow the workflow's GitHub token to push the
version commit. If the branch advances during a run, start a new run from the
updated branch. If publishing fails after the tag was pushed, rerun the failed
jobs from that workflow run. Pushing a matching tag manually still works when
branch rules require the version update to go through a pull request.

Each release contains one ZIP per operating system and architecture. Each ZIP
contains all VST3 and CLAP bundles for manual installation, the GPLv3 license,
and any plugin notices. The release also includes `SHA256SUMS.txt`.

If the tag already has a GitHub Release, the workflow adds missing assets to it. It keeps the release title and notes and skips identical assets. An existing asset with different contents fails the upload so the published file is preserved.

See [COPYING](COPYING) for the GNU General Public License version 3.
