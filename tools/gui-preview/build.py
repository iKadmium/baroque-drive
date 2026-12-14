"""Build an offline preview containing a local recording. Do not distribute it."""
import base64
import os
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from scipy.io import wavfile

here = Path(__file__).resolve().parent
root = here.parents[1]
rate, audio = wavfile.read(root / 'reference/vocals-1/dry.wav')
if rate != 44100 or audio.ndim != 1 or audio.dtype.kind != 'f' or not audio.size or not np.isfinite(audio).all():
    raise ValueError('Expected finite 44.1 kHz mono float vocal')
out = root / 'build-dev/vocal-compressor-preview.html'
out.parent.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory() as temp:
    raw = Path(temp) / 'audio.raw'
    audio.astype('<f4').tofile(raw)
    rust = ['rustc', '--edition=2024', '--target=wasm32-unknown-unknown', '-O']
    lib = Path(temp) / 'libbaroque_dsp.rlib'
    wasm = Path(temp) / 'preview.wasm'
    subprocess.run(rust + ['--crate-type=rlib', '--crate-name=baroque_dsp',
                           root / 'crates/baroque-dsp/src/lib.rs', '-o', lib], check=True)
    subprocess.run(rust + ['--crate-type=cdylib', '--extern', f'baroque_dsp={lib}',
                           here / 'preview.rs', '-o', wasm],
                   env=dict(os.environ, PREVIEW_AUDIO=str(raw)), check=True)
    out.write_text((here / 'index.html').read_text().replace(
        '__WASM__', base64.b64encode(wasm.read_bytes()).decode('ascii')))
    print(out)
