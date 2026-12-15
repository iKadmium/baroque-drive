# Baroque Matching EQ

A stereo adaptation of the [matching EQ from Matchering](https://github.com/sergree/matchering/blob/49ee375df81bfa26d58486580413b7142d8df181/matchering/stage_helpers/match_frequencies.py)
by Sergree. Copyright (C) 2016-2022 Sergree. The original is GPL-3.0-or-later.
This Rust adaptation is GPL-3.0-only. See [NOTICE](NOTICE) and [COPYING](../../COPYING).

1. Choose a mono or stereo reference file (WAV, FLAC, MP3, Ogg Vorbis or AIFF).
2. Click **Capture input** and play a representative part of your track.
   Capture reads the signal before EQ, so you can repeat it while listening to a match.
3. Click **Stop & match**. The EQ applies automatically once both analyses are ready.
   Mint shows the mid correction and violet shows the side correction.
4. Adjust **Wetness** from 0% (dry) to 100% (full correction, the default).
   Leave headroom for boosts. This plugin does not limit the output.

Save the project to retain the spectra and curve. The original audio is not
embedded and the reference file is no longer needed. Replacing either analysis
recalculates the match. The previous match stays active during capture.

## Adaptation

Like Matchering, the plugin averages magnitudes of non-overlapping 4096-sample
rectangular FFTs separately for mid and side. It divides reference by input,
smooths on a logarithmic grid using local linear regression with tricube weights
and a 3.75% span, then uses an inverse FFT, circular shift and Hann window to
produce linear-phase FIR filters.

The plugin analyzes all complete frames, with a minimum of one frame. It
normalizes each spectrum to remove level differences, interpolates linearly
in Hz across sample rates and limits corrections to ±12 dB. Frequencies above
the shared Nyquist frequency and components missing from either signal pass
unchanged. As upstream, the DC bin of each matched component is set to zero.
The plot shows the requested response before windowing.

The filters run at the host rate using overlap-save convolution. The plugin
reports 6144 samples of latency (128 ms at 48 kHz), including 4096 samples of
buffering and 2048 samples of filter delay. Dry audio has the same delay.
Matchering's loudest-section selection, loudness matching, normalization of
the final audio and mastering limiter are outside this effect.
