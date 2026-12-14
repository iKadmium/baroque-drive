"""Deterministic stereo dynamics experiments. All indices are input frames."""
import json
from pathlib import Path

import numpy as np
from scipy.io import wavfile

RATE = 44100
PILOT = 0.001


def tone(seconds, db, frequency=441):
    t = np.arange(round(seconds * RATE)) / RATE
    return 10 ** (db / 20) * np.cos(2 * np.pi * frequency * t)


def generate(folder, recording=None):
    # A sparse marker allows independent alignment of both renders.
    marker = np.zeros(RATE * 2)
    marker[1024] = PILOT
    parts = [np.column_stack((marker, marker))]
    windows = []

    def append(left, right=PILOT):
        start = sum(map(len, parts))
        parts.append(np.column_stack((left, np.broadcast_to(right, left.shape))))
        return start

    for split, cases in [
        ("fit", [(50, 0, -42), (1000, 0, -42), (300, -6, -42), (500, -12, -36)]),
        ("validation", [(125, -3, -39), (650, -9, -33), (850, -15, -45)]),
    ]:
        for ms, loud, quiet in cases:
            append(tone(3, quiet))
            onset = append(tone(ms / 1000, loud))
            release = append(tone(2, quiet))
            windows.append(dict(split=split, name=f"{ms}ms {loud}dB to {quiet}dB",
                                onset=onset, release=release, stop=release + 2 * RATE))

    def diagnostic(name, samples):
        append(np.zeros(2 * RATE))
        start = append(samples)
        windows.append(dict(split="diagnostic", name=name, onset=start, stop=start + len(samples)))

    for db in (-54, -36, -24, -12, -6, 0):
        diagnostic(f"level {db} dBFS", tone(1, db))
    for hz in (80, 250, 1000, 8000):
        diagnostic(f"{hz} Hz", tone(1, -12, hz))
    for gap in (32, 128, 1024):
        pair = np.zeros(RATE)
        pair[[100, 100 + gap]] = 0.8
        diagnostic(f"impulses {gap} frames apart", pair)
    diagnostic("two tones", tone(1, -12, 440) + tone(1, -12, 701))
    # Separate an over-range input ceiling from gain modulation on
    # low pitches and complex waveforms. Keep these out of the fit.
    for db in (3, 6, 12):
        diagnostic(f"overload {db} dBFS", tone(1, db))
    t = np.arange(RATE) / RATE
    diagnostic("modulated pitch sweep", 0.4 * (1 + 0.6 * np.sin(2 * np.pi * 3 * t))
               * np.sin(2 * np.pi * (110 * t + 135 * t**2)))
    diagnostic("three tones", 0.15 * sum(np.sin(2 * np.pi * hz * t) for hz in (131, 263, 401)))
    if recording:
        rate, audio = wavfile.read(recording)
        if rate != RATE or audio.dtype.kind != "f" or audio.ndim != 1:
            raise ValueError("Expected a mono 44100 Hz floating-point recording")
        append(np.zeros(4 * RATE), 0)
        start = append(audio, audio)
        windows.append(dict(split="recording", name=Path(recording).name,
                            onset=start, stop=start + len(audio)))
    append(np.zeros(RATE), 0)
    wavfile.write(folder / "input.wav", RATE, np.concatenate(parts).astype("float32"))
    (folder / "windows.json").write_text(json.dumps(windows, indent=2))
