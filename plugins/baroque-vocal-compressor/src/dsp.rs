// SPDX-License-Identifier: GPL-3.0-only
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

pub struct Compressor {
    current: [f32; 3],
    smoothing: f32,
    gate_peak: Peak,
    fast_peak: Peak,
    engage: f64,
    recover: f64,
    release_step: f64,
    reduction: f64,
    applied: f64,
    delay: [[f32; 2]; LATENCY],
    gains: [f32; LATENCY],
    sum: f64,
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
            fast_peak: Peak::new(rate, 0.003, 0.001),
            engage: coefficient(0.250),
            recover: coefficient(0.500),
            release_step: 1. / (0.165 * rate),
            reduction: 1.,
            applied: 1.,
            delay: [[0.; 2]; LATENCY],
            gains: [0.; LATENCY],
            sum: 0.,
            slot: 0,
        }
    }

    pub fn reset(&mut self, db: [f32; 3]) {
        self.current = levels(db);
        for peak in [&mut self.gate_peak, &mut self.fast_peak] {
            peak.level = 0.;
            peak.remaining = 0;
        }
        self.reduction = 1.;
        self.applied = 1.;
        self.delay.fill([0.; 2]);
        self.gains.fill(0.);
        self.slot = 0;
        self.sum = 0.;
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], db: [f32; 3]) {
        let target = levels(db);
        for (l, r) in left.iter_mut().zip(right) {
            for (current, value) in self.current.iter_mut().zip(target) {
                *current += self.smoothing * (value - *current);
            }
            [*l, *r] = self.frame([*l, *r]);
        }
    }

    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        let level = input[0].abs().max(input[1].abs());
        let peak = self.gate_peak.follow(level);
        let [threshold, makeup, trim] = self.current;
        let gate = if peak < threshold {
            peak / threshold
        } else {
            1.
        };
        let gated = self.fast_peak.follow(level) * gate;
        let divisor = (1. + (makeup - 1.) * gated).max(makeup * gated);

        // Preserve the DPF model's double precision for the slow release.
        let instant = 1. / f64::from(divisor);
        let speed = if instant < self.reduction {
            self.engage
        } else {
            self.recover
        };
        self.reduction += (instant - self.reduction) * speed;
        let relative = self.reduction / 0.21;
        let step = (self.release_step * (1. + relative * relative * relative)).min(1.);
        let requested = instant.min(self.reduction);
        self.applied = requested.min(self.applied + step * (requested - self.applied));
        let gain = (f64::from(0.99 * trim * gate * makeup) * self.applied) as f32;

        // Average the upcoming gain over the lookahead interval.
        self.sum += f64::from(gain) - f64::from(self.gains[self.slot]);
        self.gains[self.slot] = gain;
        let delayed = std::mem::replace(&mut self.delay[self.slot], input);
        self.slot = (self.slot + 1) % LATENCY;
        let scale = (self.sum / LATENCY as f64) as f32;
        delayed.map(|x| x * scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
