// SPDX-License-Identifier: GPL-3.0-only
use baroque_dsp::limiter::{CEILING, LookaheadLimiter};

// State-variable Butterworth high-pass with two integrators per channel.
#[derive(Default)]
struct LowCut {
    state: [[f64; 2]; 2],
    g: f64,
    mix: f64,
}

impl LowCut {
    fn process(&mut self, mut input: [f32; 2]) -> [f32; 2] {
        let g = self.g;
        let damping = std::f64::consts::SQRT_2;
        let scale = 1. / (1. + g * (g + damping));
        for (x, [band, low]) in input.iter_mut().zip(&mut self.state) {
            let dry = f64::from(*x);
            let high = (dry - (damping + g) * *band - *low) * scale;
            let mid = *band + g * high;
            *band = mid + g * high;
            *low += 2. * g * mid;
            if self.mix > 0. {
                *x = (dry + self.mix * (high - dry)) as f32;
            }
        }
        input
    }
}

pub struct Drive {
    rate: f64,
    filter: LowCut,
    limiter: LookaheadLimiter,
    dry: Vec<[f32; 2]>,
    slot: usize,
    smoothing: f32,
    levels: [f32; 2],
}

fn linear(db: f32) -> f32 {
    10f32.powf(db / 20.)
}

impl Drive {
    pub fn new(rate: f64) -> Self {
        let limiter = LookaheadLimiter::new(rate);
        Self {
            rate,
            dry: vec![[0.; 2]; limiter.latency()],
            slot: 0,
            filter: LowCut::default(),
            limiter,
            smoothing: -(-1. / (rate * 0.005)).exp_m1() as f32,
            levels: [1.; 2],
        }
    }

    pub fn latency(&self) -> u32 {
        self.limiter.latency() as u32
    }

    fn coefficient(&self, hz: f32) -> f64 {
        (std::f64::consts::PI * (f64::from(hz) / self.rate).min(0.49)).tan()
    }

    pub fn reset(&mut self, db: [f32; 2], (enabled, hz): (bool, f32)) {
        self.filter = LowCut {
            g: self.coefficient(hz),
            mix: f64::from(enabled),
            ..LowCut::default()
        };
        self.limiter.reset();
        self.slot = 0;
        self.dry.fill([0.; 2]);
        self.levels = db.map(linear);
    }

    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        db: [f32; 2],
        (enabled, hz): (bool, f32),
        mut observe: impl FnMut([f32; 2], [f32; 2], f32),
    ) {
        let g = self.coefficient(hz);
        let step = 1. / (0.005 * self.rate);
        let targets = db.map(linear);
        for (l, r) in left.iter_mut().zip(right) {
            for (value, target) in self.levels.iter_mut().zip(targets) {
                *value += self.smoothing * (target - *value);
            }
            // Keep the filter warm in bypass and crossfade toggles over 5 ms.
            self.filter.g += f64::from(self.smoothing) * (g - self.filter.g);
            self.filter.mix += (f64::from(enabled) - self.filter.mix).clamp(-step, step);
            let dry = std::mem::replace(&mut self.dry[self.slot], [*l, *r]);
            self.slot = (self.slot + 1) % self.dry.len();
            let input = self.filter.process([*l, *r]).map(|x| {
                if x.abs() < 1e-20 {
                    0.
                } else {
                    x * self.levels[0]
                }
            });
            let (output, gain) = self.limiter.process_with_gain(input);
            let scale = self.levels[1] / CEILING;
            *l = output[0] * scale;
            *r = output[1] * scale;
            observe(dry, [*l, *r], gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_cut_response_and_channel_isolation() {
        for rate in [44100., 48000., 96000.] {
            let mut drive = Drive::new(rate);
            for (hz, expected) in [
                (20., 0.06238),
                (80., std::f64::consts::FRAC_1_SQRT_2),
                (800., 0.99995),
            ] {
                drive.reset([0.; 2], (true, 80.));
                let mut power = 0.;
                for i in 0..rate as usize {
                    let x = (std::f64::consts::TAU * hz * i as f64 / rate).sin();
                    let [left, right] = drive.filter.process([x as f32, 0.]);
                    assert_eq!(right, 0.);
                    if i >= rate as usize / 2 {
                        power += f64::from(left).powi(2);
                    }
                }
                assert!(((4. * power / rate).sqrt() - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn bypass_returns_to_exact_dry_signal() {
        let mut drive = Drive::new(48000.);
        drive.reset([0.; 2], (true, 80.));
        drive.process(
            &mut [0.1; 120],
            &mut [0.; 120],
            [0.; 2],
            (false, 500.),
            |_, _, _| {},
        );
        assert!((drive.filter.mix - 0.5).abs() < 1e-10);
        drive.process(
            &mut [0.1; 121],
            &mut [0.; 121],
            [0.; 2],
            (false, 500.),
            |_, _, _| {},
        );
        assert_eq!(drive.filter.mix, 0.);
        assert_eq!(drive.filter.process([0.2, -0.3]), [0.2, -0.3]);
    }
}

#[test]
fn metering_tracks_delayed_dry_and_actual_limiter_gain() {
    let mut drive = Drive::new(48000.);
    drive.reset([30., -6.], (false, 400.));
    let mut left = [0.; 256];
    left[12] = 1.;
    let mut seen = 0;
    let latency = drive.latency() as usize;
    drive.process(
        &mut left,
        &mut [0.; 256],
        [30., -6.],
        (false, 400.),
        |dry, out, gain| {
            if seen == latency + 12 {
                assert_eq!(dry, [1., 0.]);
                assert!((gain - CEILING / linear(30.)).abs() < 1e-5);
                assert!((out[0] - linear(-6.)).abs() < 1e-5);
            } else {
                assert_eq!(dry, [0.; 2]);
                assert_eq!(out, [0.; 2]);
            }
            seen += 1;
        },
    );
    assert_eq!(seen, 256);
}
