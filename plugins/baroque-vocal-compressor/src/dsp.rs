// SPDX-License-Identifier: GPL-3.0-only
use baroque_dsp::peak::PeakWindow;

pub const LATENCY: usize = 64;

struct Peak {
    level: f32,
    remaining: usize,
    hold: usize,
    decay: f32,
}

impl Peak {
    fn new(rate: f64, hold: f64, release: f64) -> Self {
        Self {
            level: 0.,
            remaining: 0,
            hold: LATENCY.max((hold * rate) as usize),
            decay: (-1. / (release * rate)).exp() as f32,
        }
    }

    fn follow(&mut self, input: f32) -> f32 {
        if input >= self.level {
            self.level = input;
            self.remaining = self.hold;
        } else if self.remaining > 0 {
            self.remaining -= 1;
        } else {
            self.level = input.max(self.level * self.decay);
            if self.level < 1e-20 {
                self.level = 0.;
            }
        }
        self.level
    }
}

// The measured impulse attack has a trapezoidal slope. Two boxcar
// averages produce the 64 weights (27 + 38 - 1) in constant time.
struct Average<const N: usize> {
    history: [f64; N],
    sum: f64,
    slot: usize,
}

impl<const N: usize> Average<N> {
    fn new() -> Self {
        Self {
            history: [0.; N],
            sum: 0.,
            slot: 0,
        }
    }

    fn push(&mut self, value: f64) -> f64 {
        self.sum += value - self.history[self.slot];
        self.history[self.slot] = value;
        self.slot = (self.slot + 1) % N;
        self.sum / N as f64
    }
}

pub struct Compressor {
    current: [f32; 3],
    smoothing: f32,
    gate_peak: Peak,
    lookahead: PeakWindow,

    engage: f64,
    recover: f64,
    sample_period: f64,
    reduction: f64,
    applied: f64,
    delay: [[f32; 2]; LATENCY],
    first: Average<27>,
    second: Average<38>,
    slot: usize,
}

fn levels([gate, compression, gain]: [f32; 3]) -> [f32; 3] {
    let linear = |db: f32| 10f32.powf(db / 20.);
    [
        if gate <= -80. { 0. } else { linear(gate) },
        linear(-compression),
        linear(gain),
    ]
}

impl Compressor {
    pub fn new(rate: f64) -> Self {
        let coefficient = |seconds: f64| -(-1. / (seconds * rate)).exp_m1();
        Self {
            current: [0., 1., 1.],
            smoothing: coefficient(0.005) as f32,
            gate_peak: Peak::new(rate, 0.010, 0.150),
            lookahead: PeakWindow::new(LATENCY),

            engage: coefficient(0.250),
            recover: coefficient(0.500),
            sample_period: 1. / rate,
            reduction: 1.,
            applied: 1.,
            delay: [[0.; 2]; LATENCY],
            first: Average::new(),
            second: Average::new(),
            slot: 0,
        }
    }

    pub fn reset(&mut self, db: [f32; 3]) {
        self.current = levels(db);
        self.gate_peak.level = 0.;
        self.gate_peak.remaining = 0;
        self.lookahead.reset();
        self.reduction = 1.;
        self.applied = 1.;
        self.delay.fill([0.; 2]);
        self.first = Average::new();
        self.slot = 0;
        self.second = Average::new();
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], db: [f32; 3]) {
        self.process_observed(left, right, db, |_, _, _| {});
    }

    /// Report the delayed input, output and pre-smoothing dynamics gain.
    pub fn process_observed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        db: [f32; 3],
        mut observe: impl FnMut([f32; 2], [f32; 2], f64),
    ) {
        let target = levels(db);
        for (l, r) in left.iter_mut().zip(right) {
            for (current, value) in self.current.iter_mut().zip(target) {
                *current += self.smoothing * (value - *current);
            }
            [*l, *r] = self.frame_observed([*l, *r], &mut observe);
        }
    }

    #[cfg(test)]
    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        self.frame_observed(input, |_, _, _| {})
    }

    fn frame_observed(
        &mut self,
        input: [f32; 2],
        observe: impl FnOnce([f32; 2], [f32; 2], f64),
    ) -> [f32; 2] {
        let level = input[0].abs().max(input[1].abs());
        let peak = self.gate_peak.follow(level);
        let [threshold, makeup, trim] = self.current;
        let gate = if peak < threshold {
            peak / threshold
        } else {
            1.
        };
        // Keep each peak protected through its delayed output frame.
        let gated = self.lookahead.push(level) * gate;
        let divisor = (1. + (makeup - 1.) * gated).max(makeup * gated);

        // Long bursts drive the slow envelope lower than brief transients.
        let instant = 1. / f64::from(divisor);
        let speed = if instant < self.reduction {
            self.engage
        } else {
            self.recover
        };
        self.reduction += (instant - self.reduction) * speed;
        let requested = instant.min(self.reduction);
        // Empirical release rate in inverse seconds, fitted to RVox bursts.
        // Recover quickly after brief peaks, easing off as the gain gap closes.
        let gap = (requested - self.applied).max(0.);
        let rate =
            2.1 + 22000. * self.reduction.powi(10) + (37. + 17000. * self.reduction.powi(4)) * gap;
        let step = (self.sample_period * rate).min(1.);
        // Let the slow envelope drive recovery after a large drop. Blend
        // back to the peak target for gaps below 0.025 in linear gain to
        // avoid following every trough of a sustained low note.
        let blend = (gap / 0.025).min(1.);
        let recovery = requested + blend * (self.reduction - requested);
        self.applied = requested.min(self.applied + step * (recovery - self.applied));
        let gain = (f64::from(0.99 * trim * gate * makeup) * self.applied) as f32;

        // Average the upcoming gain over the lookahead interval.
        let scale = self.second.push(self.first.push(f64::from(gain))) as f32;
        let delayed = std::mem::replace(&mut self.delay[self.slot], input);
        self.slot = (self.slot + 1) % LATENCY;
        let output = delayed.map(|x| x * scale);
        observe(delayed, output, f64::from(gate) * self.applied);
        output
    }
}

use baroque_dsp::history::{HistoryMeter, Record};

pub struct VocalMeter {
    pub history: HistoryMeter,
    first: Average<27>,
    second: Average<38>,
    warmup: usize,
}

impl VocalMeter {
    pub fn new(rate: u32) -> Self {
        Self {
            history: HistoryMeter::new(rate),
            first: Average::new(),
            second: Average::new(),
            warmup: LATENCY,
        }
    }

    pub fn push(&mut self, input: [f32; 2], output: [f32; 2], gain: f64) -> Option<Record> {
        // Mirror the audio filters without calibration, makeup or trim.
        let factor = self.second.push(self.first.push(gain)) as f32;
        if self.warmup > 0 {
            self.warmup -= 1;
            self.history.push([0.; 2], [0.; 2], 1.)
        } else {
            self.history.push(input, output, factor)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observation_aligns_delayed_stereo_without_changing_audio() {
        for rate in [44100., 48000., 96000.] {
            let mut plain = Compressor::new(rate);
            let mut observed = Compressor::new(rate);
            for db in [[-80., 0., 6.], [-30., -18., -3.]] {
                plain.reset(db);
                observed.reset(db);
                let mut left = [0.; 512];
                let mut right = [0.; 512];
                right[191] = -0.8;
                let (mut l, mut r) = (left, right);
                plain.process(&mut l, &mut r, db);
                let mut i = 0;
                for (a, b) in left.chunks_mut(37).zip(right.chunks_mut(37)) {
                    observed.process_observed(a, b, db, |input, output, gain| {
                        assert_eq!(output, [l[i], r[i]]);
                        if i == 191 + LATENCY {
                            assert_eq!(input, [0., -0.8]);
                            assert!(output[1] < 0.);
                            if db[1] == 0. {
                                assert_eq!(gain, 1.);
                            } else {
                                assert!(gain < 1.);
                            }
                        } else {
                            assert_eq!(input, [0.; 2]);
                        }
                        i += 1;
                    });
                }
                assert_eq!(i, left.len());
                assert_eq!((left, right), (l, r));
            }
        }
    }

    #[test]
    fn impulse_attack_matches_measured_weights() {
        let mut dsp = Compressor::new(44100.);
        dsp.reset([-80., -36., 0.]);
        let pilot = 0.001;
        for _ in 0..44100 {
            dsp.frame([0., pilot]);
        }
        let before = dsp.frame([0., pilot])[1];
        let attack: Vec<_> = (0..=LATENCY)
            .map(|i| dsp.frame([if i == 0 { 0.8 } else { 0. }, pilot])[1])
            .collect();
        let mut weight = 0;
        for (i, sample) in attack.iter().take(LATENCY).enumerate() {
            weight += (i + 1).min(27).min(LATENCY - i);
            let fraction = (before - sample) / (before - attack[LATENCY]);
            assert!((fraction - weight as f32 / 1026.).abs() < 1e-4);
        }
    }

    #[test]
    fn latency_reset_and_stereo_response() {
        let mut dsp = Compressor::new(44100.);
        for (settings, db, expected) in [
            ([-80., 0., 0.], -12., -12.09),
            ([-40., 0., 0.], -54., -68.10),
            ([-80., -18., 0.], -24., -9.24),
            ([-80., -36., 0.], -36., -6.04),
            ([-80., 0., -18.], -12., -30.09),
        ] {
            dsp.reset(settings);
            let a = 10f32.powf(db / 20.);
            let mut l = [a; 65];
            let mut r = [-a / 2.; 65];
            dsp.process(&mut l, &mut r, settings);
            assert_eq!(l[..64], [0.; 64]);
            assert!((20. * l[64].log10() - expected).abs() < 0.15);
            assert_eq!(r[64], -l[64] / 2.);
        }
    }

    #[test]
    fn short_burst_releases_within_ten_ms() {
        // RVox Stereo, 44.1 kHz. A 50 ms burst interrupts a -42 dBFS bed.
        for (compression, expected) in [(-18., 15.95), (-36., 29.92)] {
            let mut dsp = Compressor::new(44100.);
            dsp.reset([-80., compression, 0.]);
            let quiet = 0.007943282;
            for (frames, level) in [(132300, quiet), (2205, 1.), (441 + LATENCY, quiet)] {
                for _ in 0..frames {
                    dsp.frame([level; 2]);
                }
            }
            let gain = dsp.frame([quiet; 2])[0] / quiet;
            let error = 20. * gain.log10() - expected;
            assert!(error.abs() < 1., "early release error {error} dB");
        }
    }

    #[test]
    fn recovery_depends_on_burst_duration() {
        for rate in [44100., 48000., 96000.] {
            let mut dsp = Compressor::new(rate);
            for (burst, elapsed, expected) in [
                (0.05, 0.1, 16.21),
                (1., 0.1, 3.72),
                (1., 0.5, 14.13),
                (1., 1., 16.38),
            ] {
                dsp.reset([-80., -18., 0.]);
                let quiet = 0.007943282;
                for (seconds, level) in [(2., quiet), (burst, 1.), (elapsed, quiet)] {
                    for _ in 0..(seconds * rate).round() as usize {
                        dsp.frame([level; 2]);
                    }
                }
                for _ in 0..LATENCY {
                    dsp.frame([quiet; 2]);
                }
                let gain = dsp.frame([quiet; 2])[0] / quiet;
                assert!((20. * gain.log10() - expected).abs() < 0.75);
            }
        }
    }
}
