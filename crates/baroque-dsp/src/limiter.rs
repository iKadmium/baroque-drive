// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;

pub const CEILING: f32 = 0.37;

pub struct LookaheadLimiter {
    delay: Vec<[f32; 2]>,
    gains: Vec<f32>,
    sum: f64,
    slot: usize,
    frame: u64,
    window: u64,
    peaks: VecDeque<(u64, f32)>,
}

impl LookaheadLimiter {
    pub fn new(rate: f64) -> Self {
        let frames = (rate * 0.002).round().max(1.) as usize;
        let window = frames + (rate * 0.00009).round() as usize;
        Self {
            delay: vec![[0.; 2]; frames],
            gains: vec![1.; frames],
            sum: frames as f64,
            slot: 0,
            frame: 0,
            window: window as u64,
            peaks: VecDeque::with_capacity(window + 1),
        }
    }

    pub fn latency(&self) -> usize {
        self.delay.len()
    }

    pub fn reset(&mut self) {
        self.delay.fill([0.; 2]);
        self.gains.fill(1.);
        self.sum = self.latency() as f64;
        self.peaks.clear();
        self.slot = 0;
        self.frame = 0;
    }

    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let peak = input[0].abs().max(input[1].abs());
        // Descending queue holds at most one entry per frame, including the current frame.
        while self
            .peaks
            .front()
            .is_some_and(|&(at, _)| self.frame - at > self.window)
        {
            self.peaks.pop_front();
        }
        while self.peaks.back().is_some_and(|&(_, v)| v <= peak) {
            self.peaks.pop_back();
        }
        self.peaks.push_back((self.frame, peak));
        let target = CEILING / CEILING.max(self.peaks[0].1);
        self.sum += f64::from(target) - f64::from(self.gains[self.slot]);
        self.gains[self.slot] = target;
        let gain = (self.sum / self.latency() as f64) as f32;
        let delayed = std::mem::replace(&mut self.delay[self.slot], input);
        self.slot = (self.slot + 1) % self.latency();
        self.frame += 1;
        delayed.map(|x| x * gain)
    }
}

#[test]
fn stereo_peak_delay_recovery_and_reset() {
    for (rate, delay) in [(44100., 88), (48000., 96), (96000., 192)] {
        let mut limiter = LookaheadLimiter::new(rate);
        assert_eq!(limiter.latency(), delay);
        let quiet = [0.01, -0.01];
        for _ in 0..delay {
            assert_eq!(limiter.process(quiet), [0.; 2]);
        }
        assert_eq!(limiter.process(quiet), quiet);
        limiter.process([4., 0.01]);
        for _ in 1..delay {
            limiter.process(quiet);
        }
        let peak = limiter.process(quiet);
        assert!((peak[0] - CEILING).abs() < 1e-6);
        assert!((peak[1] - CEILING * 0.01 / 4.).abs() < 1e-6);
        for _ in 0..3 * delay {
            limiter.process(quiet);
        }
        assert_eq!(limiter.process(quiet), quiet);
        limiter.reset();
        assert_eq!(limiter.process(quiet), [0.; 2]);
    }
}
