// SPDX-License-Identifier: GPL-3.0-only
use baroque_dsp::limiter::{CEILING, LookaheadLimiter};

pub struct Drive {
    limiter: LookaheadLimiter,
    smoothing: f32,
    levels: [f32; 2],
}

fn linear(db: f32) -> f32 {
    10f32.powf(db / 20.)
}

impl Drive {
    pub fn new(rate: f64) -> Self {
        Self {
            limiter: LookaheadLimiter::new(rate),
            smoothing: -(-1. / (rate * 0.005)).exp_m1() as f32,
            levels: [1.; 2],
        }
    }

    pub fn latency(&self) -> u32 {
        self.limiter.latency() as u32
    }

    pub fn reset(&mut self, db: [f32; 2]) {
        self.limiter.reset();
        self.levels = db.map(linear);
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], db: [f32; 2]) {
        let targets = db.map(linear);
        for (l, r) in left.iter_mut().zip(right) {
            for (value, target) in self.levels.iter_mut().zip(targets) {
                *value += self.smoothing * (target - *value);
            }
            let input = [*l, *r].map(|x| {
                if x.abs() < 1e-20 {
                    0.
                } else {
                    x * self.levels[0]
                }
            });
            let output = self.limiter.process(input);
            let scale = self.levels[1] / CEILING;
            *l = output[0] * scale;
            *r = output[1] * scale;
        }
    }
}
