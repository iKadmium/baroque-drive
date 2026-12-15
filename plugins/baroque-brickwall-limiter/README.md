# Baroque Brickwall Limiter

A stereo sample-peak limiter ported from [Matchering Hyrax](https://github.com/sergree/matchering/blob/49ee375df81bfa26d58486580413b7142d8df181/matchering/limiter/hyrax.py)
by Sergree. Copyright (C) 2016-2022 Sergree. Matchering is licensed under
GPL-3.0-or-later. This Rust adaptation is distributed under GPL-3.0-only.
See [NOTICE](NOTICE) and [COPYING](../../COPYING).

The resizable editor plots input after gain, output and gain reduction on
a shared timeline. Drag the violet line to change Ceiling. Double-click the
line to restore Hyrax's default. Click a numeric value to enter dB directly.
Freeze holds the graph while audio and live history continue. Hover over the
plot to inspect peak values in each 5 ms interval.

Raise Input Gain to push audio into limiting.
Ceiling sets the maximum sample amplitude. Intersample peaks can exceed it.

| Control | Range | Default |
| --- | --- | --- |
| Input Gain | -24 to +24 dB | 0 dB |
| Ceiling | -24 to 0 dBFS | 32707 / 32768 (about -0.0162 dBFS) |

The louder channel drives a common gain for both channels. Timing follows
Hyrax's defaults of 1 ms attack, 1 ms hold and 3000 ms release. The
processor runs at the host sample rate and preallocates its buffers.

## Streaming adaptation

Matchering processes a whole recording. The plugin computes the reverse
attack filter in 1 ms groups with 10 ms of future context, plus the
centered peak detector's lookahead. It reports 527 frames at 44.1 kHz,
575 at 48 kHz and 1151 at 96 kHz. The audio and parameter changes travel
together through the delay.

The stream has no known end, so the final samples can differ from SciPy's
mirrored end padding. The plugin always enforces the ceiling, including
tiny overshoots that Matchering's whole-file early exit may skip.
The DSP tests include reference samples from Hyrax at three rates.
