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

Follow the [root build instructions](../../README.md#build). For just the CLAP,
build the `BaroqueVocalCompressor-clap` target. Configure formats with
`BAROQUE_VOCAL_COMPRESSOR_FORMATS`.

## Reference measurements

Compare the stereo CLAP and RVox Stereo with hph at 44.1 kHz. Feed both
channels identical 441 Hz cosines lasting one second per level. Start at
−66 dBFS, then step from −54 to 0 dBFS in 6 dB increments and drop to −42 dBFS.
For −18 dB compression use RVox VST3 parameter `0=0.5` and Baroque CLAP
parameter `1=-18` for DPF. The [identification suite](../../tools/system-identification/) detects the Rust parameter ID and maps dB to normalized values automatically. Leave Gate and Gain at defaults.

Both renders started at sample 64. Peaks measured between 2000 and 200
samples before each rising step ended agreed to two decimal places in dB.

## Recovery

At −18 dB compression, a 50 ms full-scale tone followed by a −42 dBFS tone
gave 16.12 dB of gain after 100 ms, compared with 16.21 dB for RVox.
After a one-second full-scale tone the same readings were 4.25 and 3.72 dB.
The first part of recovery still differs, especially at −36 dB compression.

On the ten-second `reference/vocals-1/dry.wav` recording duplicated to stereo,
the RMS sample difference against RVox fell from 0.01937 to 0.00785 at
−18 dB compression with Gate off and Gain at 0 dB. These comparisons used
44.1 kHz. The automated tests also check recovery timing at 48 and 96 kHz.
