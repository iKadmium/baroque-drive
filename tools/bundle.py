"""Build and archive native nice-plug CLAP and VST3 bundles."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

TARGETS = {
    "x86_64-unknown-linux-gnu": ("linux-x64", "x86_64-linux"),
    "aarch64-unknown-linux-gnu": ("linux-arm64", "aarch64-linux"),
    "x86_64-pc-windows-msvc": ("windows-x64", "x86_64-win"),
    "aarch64-pc-windows-msvc": ("windows-arm64", "arm64-win"),
    "x86_64-apple-darwin": ("macos-x64", "MacOS"),
    "aarch64-apple-darwin": ("macos-arm64", "MacOS"),
}
PLUGINS = {
    "baroque-arpeggiator": "BaroqueArpeggiator",
    "baroque-delay": "BaroqueDelay",
    "baroque-brickwall-limiter": "BaroqueBrickwallLimiter",
    "baroque-matching-eq": "BaroqueMatchingEq",
    "baroque-drive": "BaroqueDrive",
    "baroque-vocal-compressor": "BaroqueVocalCompressor",
}


def bundle(source, folder, slug, name, version, platform, arch, fmt):
    path = folder / f"{name}.{fmt}"
    if platform == "macos":
        executable = path / "Contents" / arch / name
        executable.parent.mkdir(parents=True)
        shutil.copy2(source, executable)
        info = dict(CFBundleExecutable=name, CFBundleName=name, CFBundlePackageType="BNDL",
                    CFBundleIdentifier=f"io.github.ikadmium.{slug}.{fmt}",
                    CFBundleVersion=version, CFBundleShortVersionString=version,
                    CFBundleInfoDictionaryVersion="6.0")
        (path / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        subprocess.run(["codesign", "--force", "--sign", "-", str(path)], check=True)
        subprocess.run(["codesign", "--verify", "--strict", str(path)], check=True)
    elif fmt == "clap":
        shutil.copy2(source, path)
    else:
        suffix = "so" if platform == "linux" else "vst3"
        executable = path / "Contents" / arch / f"{name}.{suffix}"
        executable.parent.mkdir(parents=True)
        shutil.copy2(source, executable)
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected", choices=[target for target, _ in TARGETS.values()])
    args = parser.parse_args()
    host = next(line.split()[1] for line in subprocess.check_output(
        ["rustc", "-vV"], text=True).splitlines() if line.startswith("host:"))
    target, arch = TARGETS[host]
    if args.expected and target != args.expected:
        parser.error(f"Rust toolchain is {host}, expected {args.expected}")
    platform = target.split("-")[0]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"]))
    versions = {p["name"]: p["version"] for p in metadata["packages"]}
    root = Path(metadata["target_directory"])
    out = root / "release/bundled"
    out.mkdir(parents=True, exist_ok=True)
    # Explicit target prevents a local Cargo cross-compile default from mislabelling binaries.
    subprocess.run(["cargo", "build", "--locked", "--release", "--workspace",
                    "--target", host], check=True)
    archive = out / f"baroque-fx-{target}.zip"
    with tempfile.TemporaryDirectory(dir=out) as temp:
        staging = Path(temp)
        paths = []
        with ZipFile(staging / archive.name, "w", compression=ZIP_DEFLATED) as package:
            package.write("COPYING")
            for slug, name in PLUGINS.items():
                stem = slug.replace("-", "_")
                library = {"linux": f"lib{stem}.so", "macos": f"lib{stem}.dylib",
                           "windows": f"{stem}.dll"}[platform]
                source = root / host / "release" / library
                for fmt in ("clap", "vst3"):
                    path = bundle(source, staging, slug, name, versions[slug], platform, arch, fmt)
                    paths.append(path)
                    entries = sorted(path.rglob("*")) if path.is_dir() else [path]
                    for entry in entries:
                        if entry.is_file():
                            package.write(entry, entry.relative_to(staging))
                notice = Path("plugins") / slug / "NOTICE"
                if notice.is_file():
                    package.write(notice, f"notices/{slug}/NOTICE")
        for path in paths:
            dest = out / path.name
            if dest.is_dir():
                shutil.rmtree(dest)
            os.replace(path, dest)
        os.replace(staging / archive.name, archive)
    print(archive)


if __name__ == "__main__":
    main()
