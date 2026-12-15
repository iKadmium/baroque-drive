// SPDX-License-Identifier: GPL-3.0-only
pub use baroque_ui::spectrum::*;

#[cfg(test)]
use std::f32::consts::TAU;
#[test]
fn snapshots_follow_the_mixed_signal() {
    use crate::dsp::{Engine, LATENCY, Profile};
    let mut engine = Engine::new(48000.);
    engine.set_filter(Some(&Profile {
        rate: 48000.,
        bands: [vec![0.5; N / 2 + 1], vec![1.; N / 2 + 1]],
    }));
    let mut tap = Tap::default();
    let display = Display::default();

    for i in 0..N {
        tap.push(&display, 48000., [i as f32; 2], [0.; 2]);
    }

    tap.reset();
    for i in 0..LATENCY + N * 2 {
        let x = (TAU * 85. * i as f32 / N as f32).sin();
        let dry = engine.delayed_input();
        let mixed = engine.tick(x, x, 0.5);
        tap.push(&display, 48000., dry, mixed);
    }
    let mut s = Spectrum::default();
    s.update(&display);
    assert!(s.levels[0][85].abs() < 0.01);
    assert!((s.levels[1][85] - 20. * 0.75_f32.log10()).abs() < 0.01);
    for frame in s.frames() {
        assert!((frame[0][0] * 0.75 - frame[1][0]).abs() < 1e-5);
    }
}
