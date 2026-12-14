// SPDX-License-Identifier: GPL-3.0-only
// Standalone preview only. Compile the same processor without a plugin host.
include!("../../plugins/baroque-vocal-compressor/src/dsp.rs");

struct Preview {
    dsp: Compressor,
    first: Average<27>,
    second: Average<38>,
    frame: usize,
    peaks: [f32; 4],
}

thread_local! {
    static STATE: std::cell::RefCell<Preview> = std::cell::RefCell::new(Preview {
        dsp: Compressor::new(44100.),
        first: Average::new(),
        second: Average::new(),
        frame: 0,
        peaks: [0.; 4],
    });
}

const AUDIO: &[u8] = include_bytes!(env!("PREVIEW_AUDIO"));

#[unsafe(no_mangle)]
pub extern "C" fn advance(gate: f32, compression: f32, gain: f32) -> *const f32 {
    STATE.with_borrow_mut(|state| {
        let db = [gate, compression, gain];
        if state.frame == 0 {
            state.dsp.reset(db);
        }
        let dsp = &mut state.dsp;
        let targets = levels(db);
        let count = if state.frame % 441 == 0 { 220 } else { 221 };
        let mut peaks = [0_f32; 4];
        for _ in 0..count {
            let pos = state.frame * 4 % AUDIO.len();
            let sample = f32::from_le_bytes(AUDIO[pos..pos + 4].try_into().unwrap());
            let input = dsp.delay[dsp.slot][0].abs();
            for (value, target) in dsp.current.iter_mut().zip(targets) {
                *value += dsp.smoothing * (target - *value);
            }
            let output = dsp.frame([sample; 2])[0].abs();
            // Mirror the two gain filters without makeup, calibration or output trim.
            let threshold = dsp.current[0];
            let gate_gain = if dsp.gate_peak.level < threshold {
                dsp.gate_peak.level / threshold
            } else {
                1.
            };
            let factor = state
                .second
                .push(state.first.push(f64::from(gate_gain) * dsp.applied))
                as f32;
            if state.frame >= LATENCY {
                peaks[0] = peaks[0].max(input);
                peaks[1] = peaks[1].max(input * factor);
                peaks[2] = peaks[2].max(output);
                peaks[3] = peaks[3].max(1. - factor);
            }
            state.frame += 1;
        }
        state.peaks = peaks;
        state.peaks.as_ptr()
    })
}
