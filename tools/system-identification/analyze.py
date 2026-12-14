"""Align hph renders, measure stereo gain and fit reference recovery curves."""
import json
from pathlib import Path
import sys

import numpy as np
from scipy.io import wavfile
from scipy.optimize import least_squares

from probes import RATE, PILOT, generate


def db(x):
    return 20 * np.log10(np.maximum(np.abs(x), 1e-10))


def rms(x):
    return float(np.sqrt(np.mean(np.square(x, dtype=float))))


def aligned(audio):
    offsets = np.argmax(abs(audio[:RATE]), axis=0) - 1024
    if min(offsets) < 0 or offsets[0] != offsets[1]:
        raise ValueError(f"Missing marker or inconsistent delays {offsets}")
    delay = int(offsets[0])
    return audio[delay:], delay


def fit_models(curves):
    # Every curve supplies its own measured initial and resting gain in dB.
    # Only timing parameters are shared. Fit every 44th sample for speed.
    t = np.arange(0, len(curves[0][1]), 44) / RATE
    y = np.stack([gain[::44] for _, gain, _, _ in curves])
    end = np.array([rest for _, _, rest, _ in curves])[:, None]
    duration = np.array([seconds for _, _, _, seconds in curves])[:, None]
    train = np.array([split == "fit" for split, _, _, _ in curves])
    start = y[:, :1]

    def predict(model, p):
        weight = np.exp(-t / p[0])
        if model == "linear_ramp":
            weight = np.maximum(0, 1 - t / p[0])
        if model == "double_exponential":
            weight = p[2] * weight + (1 - p[2]) * np.exp(-t / p[1])
        if model == "duration_adaptive":
            fast = np.exp(-duration / p[2])
            weight = fast * weight + (1 - fast) * np.exp(-t / p[1])
        if model == "exponential_db":
            return end + (start - end) * weight
        return db(10 ** (end / 20) * (1 - weight) + 10 ** (start / 20) * weight)

    result = {}
    for model in ("linear_ramp", "exponential", "exponential_db", "double_exponential",
                  "duration_adaptive"):
        double = model in ("double_exponential", "duration_adaptive")
        fit = least_squares(lambda p: (predict(model, p) - y)[train].ravel(),
                            [0.02, 0.6, 0.3] if double else [0.4],
                            bounds=(0.00001, [5, 5, 5 if model == "duration_adaptive" else 1]
                                    if double else 5))
        if not fit.success:
            raise RuntimeError(fit.message)
        error = predict(model, fit.x) - y
        result[model] = dict(parameters=fit.x.tolist(), fit_rmse_db=rms(error[train]),
                             validation_rmse_db=rms(error[~train]))
    return result


def analyze(folder):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    def read(name):
        rate, data = wavfile.read(folder / f"{name}.wav")
        if rate != RATE or data.dtype.kind != "f" or data.shape[1:] != (2,) or not np.isfinite(data).all():
            raise ValueError(f"Invalid stereo float render {name}")
        return data

    dry = read("input")
    report = {"latency_frames": {}, "windows": []}
    renders = []
    for name in ("reference", "candidate"):
        audio, delay = aligned(read(name))
        if len(audio) < len(dry) - RATE:
            raise ValueError("Truncated render")
        renders.append(audio)
        report["latency_frames"][name] = delay
    ref, model = renders
    curves = []
    fig, axes = plt.subplots(4, 2, figsize=(12, 12), constrained_layout=True)
    for w in json.loads((folder / "windows.json").read_text()):
        start = w["onset"]
        span = slice(start, w["stop"])
        row = dict(w, waveform_rms=rms(ref[span] - model[span]))
        report["windows"].append(row)
        if w["split"] == "recording":
            continue
        for name, audio in zip(("reference", "candidate"), renders):
            gain = audio[span, 1] / PILOT
            left = audio[span, 0]
            residual_rms = rms(left - dry[span, 0] * gain)
            residual = residual_rms / max(rms(left), 1e-12)
            row[name] = dict(link_residual_ratio=residual, link_residual_rms=residual_rms,
                             peak_dbfs=float(db(np.max(np.abs(left)))),
                             final_gain_db=float(np.median(db(gain[-4410:]))))
            if "release" in w and (residual > 0.01 or np.min(gain) <= 0):
                raise ValueError(f"{name} pilot fails linked gain check in {w['name']}: {residual}")
        if "release" not in w:
            continue
        release = w["release"]
        region = slice(release, w["stop"])
        a, b = [db(audio[region, 1] / PILOT) for audio in renders]
        rest = np.median(db(ref[start-4410:start, 1] / PILOT))
        row["release_mae_db"] = float(np.mean(abs(a - b)))
        row["early_mae_db"] = float(np.mean(abs(a[:4410] - b[:4410])))
        row["attack_mae_db"] = float(np.mean(abs(db(ref[start:release, 1]) - db(model[start:release, 1]))))
        ax = axes.flat[len(curves)]
        curves.append((w["split"], a, rest, (release - start) / RATE))
        for audio, label in zip(renders, ("Reference", "Candidate")):
            ix = np.arange(start - 441, w["stop"], 11)
            ax.plot((ix-release)/RATE, db(audio[ix, 1]/PILOT), label=label, lw=1.3)
        ax.set(title=w["split"] + " / " + w["name"], xlabel="Seconds from release", ylabel="Gain (dB)")
        ax.grid(alpha=0.2)
    axes.flat[0].legend()
    axes.flat[-1].axis("off")
    report["models"] = fit_models(curves)
    for split in ("fit", "validation"):
        rows = [r for r in report["windows"] if r["split"] == split]
        report[split] = {k: float(np.mean([r[k] for r in rows]))
                         for k in ("release_mae_db", "early_mae_db", "attack_mae_db")}
    fig.savefig(folder / "envelopes.png")
    (folder / "report.json").write_text(json.dumps(report, indent=2, allow_nan=False))
    print(json.dumps({k:v for k,v in report.items() if k != "windows"}, indent=2))


if __name__ == "__main__":
    mode, folder, *extra = sys.argv[1:]
    if mode == "generate":
        generate(Path(folder), *extra)
    elif mode == "analyze":
        analyze(Path(folder))
    else:
        raise SystemExit("Use generate or analyze")
