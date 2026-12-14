"""Windows entry point. Only the licensed reference render runs on the host."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SHELL = "C:/Program Files/Common Files/VST3/WaveShell1-VST3 12.7_x64.vst3"
RVOX = "4D54535656587253766F782073746572"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--compression", type=float, default=-18)
    parser.add_argument("--image", default="baroque-identification-dev")
    parser.add_argument("--reference", default=SHELL)
    parser.add_argument("--id", default=RVOX)
    parser.add_argument("--candidate", default="build-dev/bvc-build/bin/BaroqueVocalCompressor.clap")
    parser.add_argument("--windows-hph", default="build-dev/hph-source/target/x86_64-pc-windows-gnu/release/hph.exe")
    parser.add_argument("--linux-hph", default="build-dev/hph/hph")
    parser.add_argument("--reference-param", action="append")
    parser.add_argument("--candidate-param", action="append")
    parser.add_argument("--recording", help="Repo-relative mono float WAV")
    args = parser.parse_args()
    if not -36 <= args.compression <= 0:
        parser.error("Compression must be between -36 and 0 dB")
    if bool(args.reference_param) != bool(args.candidate_param):
        parser.error("Override both parameter lists together")
    ref = args.reference_param or [f"0={1 + args.compression / 36}"]
    model = args.candidate_param or []
    folder = Path(tempfile.mkdtemp(prefix="identify-", dir=ROOT / "build-dev"))
    print(folder, flush=True)
    docker = ["docker", "run", "--rm", "--network", "none", "--user", "vscode",
              "--mount", f"type=bind,source={ROOT},target=/src,readonly",
              "--mount", f"type=bind,source={folder},target=/out",
              "-w", "/src", "-e", "MPLCONFIGDIR=/tmp/mpl", "-e", "OPENBLAS_NUM_THREADS=1",
              args.image]
    python = docker + ["python3", "-B", "tools/system-identification/analyze.py"]
    subprocess.run(python + ["generate", "/out"] + ([args.recording] if args.recording else []),
                   check=True)

    for name, host, plugin, params, directory in [
        ("reference", [str(ROOT / args.windows_hph)], [args.reference, "--id", args.id], ref, folder),
        ("candidate", docker + [args.linux_hph], [args.candidate], model, Path("/out")),
    ]:
        for action in ("inspect", "render"):
            cmd = host + [action] + plugin + ["--json"]
            if action == "render":
                for value in params:
                    cmd += ["-p", value]
                cmd += ["-i", (directory / "input.wav").as_posix(),
                        "-o", (directory / f"{name}.wav").as_posix()]
            result = subprocess.run(cmd, check=True, stdout=subprocess.PIPE,
                                    env={**os.environ, "HPH_DISABLE_AUX": "1"})
            (folder / f"{name}-{action}.json").write_bytes(result.stdout)
            if name == "candidate" and action == "inspect" and not model:
                controls = {p["name"]: p for p in json.loads(result.stdout)["parameters"]}
                if "Compression" not in controls:
                    parser.error("No Compression control found. Supply explicit parameter lists.")
                control = controls["Compression"]
                # DPF CLAP uses dB, nice-plug exposes normalized values.
                low, high = control["min_value"], control["max_value"]
                value = low + (1 + args.compression / 36) * (high - low)
                model.append(f"{control['id']}={value}")
    (folder / "settings.json").write_text(json.dumps(vars(args) | dict(reference_values=ref,
                                                                      candidate_values=model), indent=2))
    subprocess.run(python + ["analyze", "/out"], check=True)


if __name__ == "__main__":
    main()
