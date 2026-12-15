# Baroque Vocal Compressor

A stereo vocal compressor modeled on measurements of Waves Renaissance Vox.
The native editor shows input, compressed signal, output and gain reduction on
one timeline. Drag the dashed gate line or use the slider for the full range.
Move Compression right for more compression. Click a numeric value to enter dB.
Freeze holds the display while processing continues. The plugin reports 64
samples of latency.

| Control | Range | Default |
| --- | --- | --- |
| Gate | −80 to 0 dB | −80 (off) |
| Compression | −36 to 0 dB | 0 |
| Gain | −36 to 0 dB | 0 |

Start with Compression at −18 dB. Lower it to bring up quiet syllables.
Use Gain to level-match the result, then raise Gate to attenuate room noise.
Both stages link the stereo channels. The compressor catches peaks quickly
and releases more slowly after sustained notes than after short bursts.

Follow the [root build instructions](../../README.md#build).

## Reference measurements

Compare the stereo CLAP and RVox Stereo with hph at 44.1 kHz. Feed both
channels identical 441 Hz cosines lasting one second per level. Start at
−66 dBFS, then step from −54 to 0 dBFS in 6 dB increments and drop to −42 dBFS.
For −18 dB compression use RVox VST3 parameter `0=0.5` and set Baroque Compression to -18 dB. The [identification suite](../../tools/system-identification/) detects the Rust parameter ID and maps dB to normalized values automatically. Leave Gate and Gain at defaults.

Both renders started at sample 64. Peaks measured between 2000 and 200
samples before each rising step ended agreed to two decimal places in dB.

## Recovery

A sliding maximum covers the delayed frame and its 64 upcoming frames.
The release rate depends on sustained reduction and the gap between
requested and applied gain. The coefficients are an empirical fit to
RVox Stereo at 44.1 kHz with Gate off and Gain at 0 dB.

Run the [identification suite](../../tools/system-identification/) with
`--recording reference/vocals-1/dry.wav` and each compression setting below.
These are mean absolute gain errors over the three validation bursts and
linear waveform RMS errors for the ten-second vocal. The fit used the
-18 and -36 dB settings. The -9 and -27 dB runs tested interpolation.

| Compression | First 100 ms | Full 2 s | Vocal RMS |
| --- | ---: | ---: | ---: |
| -9 dB | 0.013 dB | 0.001 dB | 0.00006 |
| -18 dB | 0.058 dB | 0.006 dB | 0.00096 |
| -27 dB | 0.140 dB | 0.021 dB | 0.00404 |
| -36 dB | 0.153 dB | 0.086 dB | 0.00437 |

## Peak response

The isolated impulse response at 44.1 kHz matches two moving averages
of 27 and 38 frames in series. Their combined 64 weights smooth gain
over the existing lookahead. After a large drop the slow envelope drives
recovery, subject to the instantaneous peak limit. Small gaps use a blend
to reduce gain modulation between adjacent peaks.

At -36 dB compression, the pilot reconstructed the RVox left output to
within 0.00000004 RMS on the pitch sweep, three-tone and overload probes.
This is consistent with linked gain modulation, but cannot tell us how
many linked stages RVox uses. Overload behavior still differs. With a
+12 dBFS tone RVox peaked at about 1.002 while Baroque stayed at 0.99.
Keep the existing ceiling pending further investigation.

The unit tests check timing at 48 and 96 kHz too. The RVox comparisons
used 44.1 kHz, and the vocal recording was used in model selection.
