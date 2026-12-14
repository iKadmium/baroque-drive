# Baroque Vocal Compressor

A stereo vocal compressor modeled on measurements of Waves Renaissance Vox.
This first version uses the host's parameter editor and reports 64 samples of latency.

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
| -9 dB | 0.014 dB | 0.001 dB | 0.00023 |
| -18 dB | 0.058 dB | 0.006 dB | 0.00198 |
| -27 dB | 0.139 dB | 0.021 dB | 0.00754 |
| -36 dB | 0.152 dB | 0.086 dB | 0.01246 |

The strongest setting still has the largest vocal error. The unit tests
check timing at 48 and 96 kHz too, but the RVox comparisons used 44.1 kHz.
