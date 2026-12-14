"""Compare native Linux Drive bundles inside the dev container."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from scipy.io import wavfile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cpp", type=Path, default=Path("build/bin/BaroqueDrive.clap"))
    parser.add_argument("--rust", type=Path, default=Path("target/release/bundled"))
    parser.add_argument("--hph", default="build-dev/hph/hph")
    args = parser.parse_args()
    plugins = [args.cpp, args.rust / "BaroqueDrive.clap", args.rust / "BaroqueDrive.vst3"]

    def host(action, plugin, *options):
        output = subprocess.check_output([args.hph, action, plugin, *options, "--json"])
        return json.loads(output)

    controls = []
    for plugin in plugins:
        info = host("inspect", plugin)
        print(plugin, "reported latency", info["latency_samples"])
        if info["latency_samples"] != 96:  # hph inspects at 48 kHz
            raise ValueError("Unexpected reported latency")
        controls.append({p["name"]: p for p in info["parameters"]})

    with tempfile.TemporaryDirectory() as temp:
        src = Path(temp) / "probe.wav"
        dst = Path(temp) / "render.wav"
        for rate in (44100, 48000, 96000):
            t = np.arange(rate) / rate
            x = np.column_stack((np.sin(2*np.pi*441*t), np.cos(2*np.pi*220*t)))
            x *= np.geomspace(0.0001, 1, rate)[:, None]
            x[rate // 2, 0] = 0.9
            wavfile.write(src, rate, x.astype("float32"))
            for gain, trim in [(30, 0), (15, -9), (-15, 9)]:
                renders = []
                for plugin, params in zip(plugins, controls):
                    flags = []
                    for name, normalized in [("Gain", (gain+30)/60), ("Output Trim", (trim+18)/36)]:
                        p = params[name]
                        value = p["min_value"] + normalized * (p["max_value"]-p["min_value"])
                        flags.extend(["-p", f"{p['id']}={value}"])
                    host("render", plugin, "-i", src, "-o", dst, "--sample-rate", str(rate), *flags)
                    sr, audio = wavfile.read(dst)
                    if sr != rate or audio.shape != x.shape or not np.isfinite(audio).all():
                        raise ValueError("Invalid render")
                    if np.flatnonzero(audio[:, 1])[0] != round(rate * 0.002):
                        raise ValueError("Unexpected lookahead")
                    renders.append(audio)
                errors = [np.max(np.abs(audio - renders[0])) for audio in renders[1:]]
                print(rate, gain, trim, "max differences", *errors)
                if max(errors) > 1e-5:
                    raise ValueError("Drive port differs from reference")


if __name__ == "__main__":
    main()
