"""Render and compare the R-Comp and Baroque Drive limiter responses."""

import argparse
import array
from dataclasses import asdict, dataclass
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile


RATE = 44_100
TONE_PERIOD = 100
BAROQUE_FITTED_CEILING = 0.37
R_COMP_STEREO = "5554535643527253636F6D7072657373"
ROOT = Path(__file__).resolve().parent.parent


@dataclass
class Window:
    name: str
    start: int
    stop: int
    tone: bool = False


def make_probe():
    left = [0.0] * 1_000
    right = left.copy()
    left[0] = right[0] = 0.001
    windows = []

    for level in (-48, -36, -30, -24, -12, -6):
        start = len(left)
        amplitude = 10 ** (level / 20)
        samples = [
            amplitude * math.sin(2 * math.pi * i / TONE_PERIOD)
            for i in range(5_000)
        ]
        left.extend(samples + [0.0] * 2_000)
        right.extend(samples + [0.0] * 2_000)
        windows.append(Window(f"Tone {level} dBFS", start + 2_000, start + 5_000, True))

    # A quiet tone makes gain changes measurable around the left-only peaks,
    # including the detector's effect on the opposite channel.
    start = len(left)
    bed = [0.003 * math.cos(2 * math.pi * i / TONE_PERIOD) for i in range(8_000)]
    left.extend(bed)
    right.extend(bed)
    for spacing, position in ((50, 1_000), (200, 3_000), (800, 5_000)):
        for peak in (position, position + spacing):
            for i in range(12):
                left[start + peak + i] += 0.5 * math.sin(math.pi * (i + 1) / 13)
        windows.extend([
            Window(f"{spacing}-sample pair: lead-in", start + position - 120, start + position),
            Window(f"{spacing}-sample pair: peaks", start + position, start + position + spacing + 12),
            Window(f"{spacing}-sample pair: recovery", start + position + spacing + 12,
                   start + position + spacing + 412),
        ])

    # Flush both plugin delays without losing the last samples of the probe.
    return left + [0.0] * 1_000, right + [0.0] * 1_000, windows


def write_wave(path, left, right):
    samples = array.array("f", (sample for frame in zip(left, right) for sample in frame))
    size = len(samples) * 4
    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + size, b"WAVE", b"fmt ",
        16, 3, 2, RATE, RATE * 8, 8, 32, b"data", size,
    )
    path.write_bytes(header + samples.tobytes())


def read_render(path, expected_frames):
    with path.open("rb") as stream:
        header = stream.read(12)
        if header[:4] != b"RIFF" or header[8:12] != b"WAVE":
            raise ValueError(f"{path}: expected a RIFF WAV")
        while header := stream.read(8):
            tag, size = struct.unpack("<4sI", header)
            data = stream.read(size)
            stream.read(size % 2)
            if tag == b"fmt ":
                fmt, channels, rate, _, _, bits = struct.unpack_from("<HHIIHH", data)
                if fmt == 0xFFFE:
                    fmt = struct.unpack_from("<H", data, 24)[0]
                if (fmt, channels, rate, bits) != (3, 2, RATE, 32):
                    raise ValueError(f"{path}: expected a stereo 44.1 kHz float32 WAV")
            elif tag == b"data":
                samples = array.array("f", data)
                if len(samples) != expected_frames * 2 or not all(map(math.isfinite, samples)):
                    raise ValueError(f"{path}: unexpected frame count or non-finite audio")
                return samples[::2], samples[1::2]
    raise ValueError(f"{path}: missing WAV data")


def latency(channels, output_calibration=1.0):
    expected_peak = 0.001 * 10 ** (30 / 20) * output_calibration
    offsets = [max(range(500), key=lambda i: abs(channel[i])) for channel in channels]
    if offsets[0] != offsets[1] or any(
        not math.isclose(abs(channel[offset]), expected_peak, rel_tol=0.05)
        for channel, offset in zip(channels, offsets)
    ):
        raise ValueError("Could not identify the +30 dB alignment pulse on both channels")
    return offsets[0]


def rms(samples):
    return math.sqrt(sum(sample * sample for sample in samples) / len(samples))


def db(value):
    return 20 * math.log10(value) if value > 0 else None


def thd_percent(samples):
    def harmonic_power(order):
        phase = 2 * math.pi * order / TONE_PERIOD
        real = sum(sample * math.cos(i * phase) for i, sample in enumerate(samples))
        imag = sum(sample * math.sin(i * phase) for i, sample in enumerate(samples))
        return real * real + imag * imag

    fundamental = harmonic_power(1)
    if fundamental > 0:
        return 100 * math.sqrt(sum(harmonic_power(i) for i in range(2, 11)) / fundamental)
    return None


def compare(windows, probe_right, reference, model, delays):
    rows = []
    for window in windows:
        clips = [
            [channel[window.start + delay:window.stop + delay] for channel in channels]
            for channels, delay in zip((reference, model), delays)
        ]
        ref, baroque = clips
        error = [x - y for a, b in zip(ref, baroque) for x, y in zip(a, b)]
        row = asdict(window)
        row.update({
            "rcomp_peak_dbfs": db(max(abs(x) for channel in ref for x in channel)),
            "baroque_peak_dbfs": db(max(abs(x) for channel in baroque for x in channel)),
            "error_dbfs": db(rms(error)),
        })
        if window.tone:
            row["rcomp_thd_percent"] = thd_percent(ref[0])
            row["baroque_thd_percent"] = thd_percent(baroque[0])
        else:
            dry_rms = rms(probe_right[window.start:window.stop])
            row["rcomp_right_gain_db"] = db(rms(ref[1]) / dry_rms)
            row["baroque_right_gain_db"] = db(rms(baroque[1]) / dry_rms)
        rows.append(row)
    return rows


def render(command, *, env=None):
    result = subprocess.run(command, env=env, cwd=ROOT, capture_output=True, encoding="utf-8")
    if result.returncode:
        raise RuntimeError(f"{command[0]} exited with {result.returncode}\n"
                           f"{result.stdout}{result.stderr}")
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows-hph", type=Path, default=Path(
        "build-dev/hph-source/target/x86_64-pc-windows-gnu/release/hph.exe"))
    parser.add_argument("--linux-hph", type=Path, default=Path("build-dev/hph/hph"))
    parser.add_argument("--baroque", type=Path, help="Use a prebuilt CLAP instead of rebuilding")
    parser.add_argument("--waves-shell", type=Path, default=Path(
        "C:/Program Files/Common Files/VST3/WaveShell1-VST3 12.7_x64.vst3"))
    parser.add_argument("--image", default="baroque-drive-dev")
    args = parser.parse_args()

    windows_hph, linux_hph, shell = [
        (ROOT / path).resolve()
        for path in (args.windows_hph, args.linux_hph, args.waves_shell)
    ]
    for path in (windows_hph, linux_hph, shell):
        if not path.is_file():
            parser.error(f"missing file: {path}")

    build = ROOT / "build-dev"
    if args.baroque is None:
        if not (build / "CMakeCache.txt").is_file():
            parser.error("configure build-dev in the dev container first (see README)")
        subprocess.run([
            "docker", "run", "--rm", "--network", "none", "--user", "vscode",
            "--mount", f"type=bind,source={ROOT},target=/src,readonly",
            "--mount", f"type=bind,source={build},target=/src/build-dev",
            args.image, "cmake", "--build", "/src/build-dev", "--target",
            "BaroqueDrive-clap", "--parallel",
        ], cwd=ROOT, check=True)
        baroque = build / "bin" / "BaroqueDrive.clap"
    else:
        baroque = (ROOT / args.baroque).resolve()
    if not baroque.is_file():
        parser.error(f"missing file: {baroque}")

    build.mkdir(exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix="limiter-probes-", dir=build))
    left, right, windows = make_probe()
    write_wave(output / "probe.wav", left, right)
    print(f"Rendering probes in {output}", flush=True)
    rcomp = render([
        str(windows_hph), "render", str(shell), "--id", R_COMP_STEREO, "-p", "0=1",
        "-i", str(output / "probe.wav"), "-o", str(output / "rcomp.wav"), "--json",
    ], env={**os.environ, "HPH_DISABLE_AUX": "1"})
    model = render([
        "docker", "run", "--rm", "--network", "none", "--read-only", "--user", "vscode",
        "--mount", f"type=bind,source={linux_hph},target=/hph,readonly",
        "--mount", f"type=bind,source={baroque},target=/BaroqueDrive.clap,readonly",
        "--mount", f"type=bind,source={output},target=/probe",
        args.image, "/hph", "render", "/BaroqueDrive.clap",
        "-i", "/probe/probe.wav", "-o", "/probe/baroque.wav", "--json",
    ])
    reference = read_render(output / "rcomp.wav", len(left))
    modeled = read_render(output / "baroque.wav", len(left))
    delays = latency(reference), latency(modeled, 1 / BAROQUE_FITTED_CEILING)
    if max(map(abs, reference[0])) > 1.01:
        raise ValueError("R-Comp exceeded its expected ceiling. Check the auxiliary-bus patch.")
    rows = compare(windows, right, reference, modeled, delays)
    report = {
        "sample_rate": RATE,
        "rcomp_settings": {"class_id": R_COMP_STEREO, "gain_db": 30, "aux_disabled": True},
        "baroque_settings": {"gain_db": 30, "output_trim_db": 0},
        "latency_samples": dict(zip(("rcomp", "baroque"), delays)),
        "renders": {"rcomp": rcomp, "baroque": model},
        "windows": rows,
    }
    (output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    print(f"Measured latency: R-Comp {delays[0]} samples, Baroque Drive {delays[1]} samples")
    print(f"{'Probe':32} {'R-Comp peak':>11} {'Baroque peak':>12} {'Error RMS':>10}  Detail")
    for row in rows:
        def fmt(key):
            return f"{row[key]:.2f}" if row[key] is not None else "-inf"

        detail = (
            f"THD {fmt('rcomp_thd_percent')} / {fmt('baroque_thd_percent')} %"
            if row["tone"] else
            f"right gain {fmt('rcomp_right_gain_db')} / {fmt('baroque_right_gain_db')} dB"
        )
        print(f"{row['name']:32} {fmt('rcomp_peak_dbfs'):>11} {fmt('baroque_peak_dbfs'):>12} "
              f"{fmt('error_dbfs'):>10}  {detail}")
    print(f"Peak and error columns are in dBFS. Full report: {output / 'report.json'}")


if __name__ == "__main__":
    main()
