// SPDX-License-Identifier: GPL-3.0-only
// Standalone preview only. Compile the same processor without a plugin host.
include!("../../plugins/baroque-vocal-compressor/src/dsp.rs");

struct Preview {
    meter: VocalMeter,
    dsp: Compressor,
    frame: usize,
    peaks: [f32; 4],
}

thread_local! {
    static STATE: std::cell::RefCell<Preview> = std::cell::RefCell::new(Preview {
        dsp: Compressor::new(44100.),
        meter: VocalMeter::new(44100),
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
        let count = state.meter.history.frames_remaining();
        let mut left = [0.; 221];
        for (i, sample) in left[..count].iter_mut().enumerate() {
            let pos = (state.frame + i) * 4 % AUDIO.len();
            *sample = f32::from_le_bytes(AUDIO[pos..pos + 4].try_into().unwrap());
        }
        let mut right = left;
        let state = &mut *state;
        state.dsp.process_observed(
            &mut left[..count],
            &mut right[..count],
            db,
            |input, output, gain| {
                if let Some(p) = state.meter.push(input, output, gain) {
                    state.peaks = [p.input, p.compressed, p.output, p.reduction];
                }
                state.frame += 1;
            },
        );
        state.peaks.as_ptr()
    })
}
