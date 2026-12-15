// SPDX-License-Identifier: GPL-3.0-only
// Port of Matchering Hyrax, Copyright (C) 2016-2022 Sergree (GPL-3.0-or-later).
// Adapted for streaming by Baroque FX, 2026-12-15. See ../NOTICE.
use baroque_dsp::peak::PeakWindow;
use std::{collections::VecDeque, f64::consts::PI};

pub const CEILING: f32 = 32707. / 32768.;

// First-order Butterworth low-pass, matching scipy.signal.butter + lfilter.
struct LowPass {
    b: f64,
    state: f64,
}

impl LowPass {
    fn new(rate: f64, hz: f64) -> Self {
        let k = (PI * hz / rate).tan();
        Self {
            b: k / (1. + k),
            state: 0.,
        }
    }

    fn push(&mut self, x: f64) -> f64 {
        let y = self.b * x + self.state;
        self.state = self.b * x + (1. - 2. * self.b) * y;
        if self.state.abs() < 1e-30 {
            self.state = 0.;
        }
        y
    }
}

// SciPy's filtfilt needs future samples. Keep eleven attack intervals,
// computing one interval at a time with ten more for the reverse pass.
// The omitted tail has weight <= exp(-20).
struct Attack {
    pole: f64,
    forward: f64,
    filtered: VecDeque<f64>,
    ready: Vec<f64>,
    pos: usize,
}

impl Attack {
    fn new(samples: usize) -> Self {
        Self {
            pole: (-2. / samples as f64).exp(),
            forward: 0.,
            filtered: VecDeque::with_capacity(11 * samples),
            ready: vec![0.; samples],
            pos: 0,
        }
    }

    fn latency(&self) -> usize {
        11 * self.ready.len()
    }

    fn reset(&mut self) {
        self.filtered.clear();
        self.pos = 0;
        self.forward = 0.;
    }

    fn push(&mut self, x: f64) -> Option<f64> {
        // Initialize the forward pass with filtfilt's six-sample odd extension.
        const PAD: usize = 6;
        if self.filtered.len() < PAD {
            self.filtered.push_back(x);
            return None;
        }
        let step = 1. - self.pole;
        if self.filtered.len() == PAD {
            self.filtered.push_back(x);
            let twice_first = 2. * self.filtered[0];
            self.forward = twice_first - x;
            for &v in self.filtered.iter().skip(1).rev() {
                self.forward += step * (twice_first - v - self.forward);
            }
            for v in &mut self.filtered {
                self.forward += step * (*v - self.forward);
                *v = self.forward;
            }
        } else {
            self.forward += step * (x - self.forward);
            if self.forward.abs() < 1e-30 {
                self.forward = 0.;
            }
            self.filtered.push_back(self.forward);
        }
        if self.filtered.len() < self.latency() {
            return None;
        }
        if self.pos == 0 {
            let mut backward = self.forward;
            for (i, &v) in self.filtered.iter().enumerate().rev() {
                backward += step * (v - backward);
                if i < self.ready.len() {
                    self.ready[i] = backward;
                }
            }
        }
        self.filtered.pop_front();
        let out = self.ready[self.pos];
        self.pos = (self.pos + 1) % self.ready.len();
        Some(out)
    }
}

#[derive(Clone, Copy)]
struct Frame {
    audio: [f32; 2],
    hard: f64,
    release: f64,
}

pub struct Limiter {
    radius: usize,
    peak: PeakWindow,
    attack: Attack,
    hold: PeakWindow,
    hold_filter: LowPass,
    release_filter: LowPass,
    delay: VecDeque<Frame>,
}

impl Limiter {
    pub fn new(rate: f64) -> Self {
        let ms = (rate / 1000.).floor().max(1.) as usize;
        let radius = (ms | 1) - 1;
        let attack = Attack::new(ms);
        Self {
            radius,
            peak: PeakWindow::new(2 * radius),
            delay: VecDeque::with_capacity(radius + attack.latency()),
            attack,
            hold: PeakWindow::new(ms - 1),
            hold_filter: LowPass::new(rate, 7.),
            release_filter: LowPass::new(rate, 800. / 3000.),
        }
    }

    pub fn latency(&self) -> u32 {
        (self.radius + self.attack.latency() - 1) as u32
    }

    pub fn reset(&mut self) {
        self.peak.reset();
        self.attack.reset();
        self.hold.reset();
        self.hold_filter.state = 0.;
        self.release_filter.state = 0.;
        self.delay.clear();
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], gain: f32, ceiling: f32) {
        self.process_observed(left, right, gain, ceiling, |_, _, _| {});
    }

    /// Report the driven stereo pair, its aligned output and the linked gain.
    pub fn process_observed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        gain: f32,
        ceiling: f32,
        mut observe: impl FnMut([f32; 2], [f32; 2], f32),
    ) {
        for (l, r) in left.iter_mut().zip(right) {
            let audio = [*l * gain, *r * gain];
            let level = audio[0].abs().max(audio[1].abs()).max(ceiling);
            let hard = 1. - f64::from(ceiling) / f64::from(level);
            let peak = self.peak.push(hard as f32);
            self.delay.push_back(Frame {
                audio,
                hard,
                release: 0.,
            });
            [*l, *r] = [0.; 2];
            if self.delay.len() <= self.radius {
                observe([0.; 2], [0.; 2], 1.);
                continue;
            }
            // The trailing peak window is centered on the frame one radius back.
            let held = f64::from(self.hold.push(peak));
            let hold = self.hold_filter.push(held);
            let release = self.release_filter.push(held.max(hold));
            let center = self.delay.len() - 1 - self.radius;
            self.delay[center].release = hold.max(release);

            if let Some(attack) = self.attack.push(peak.into()) {
                let frame = self.delay.pop_front().unwrap();
                let scale = 1. - frame.hard.max(attack).max(frame.release);
                [*l, *r] = frame.audio.map(|v| {
                    let sample = (f64::from(v) * scale) as f32;
                    if sample.is_subnormal() { 0. } else { sample }
                });
                observe(frame.audio, [*l, *r], scale as f32);
            } else {
                observe([0.; 2], [0.; 2], 1.);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_hyrax_across_attack_hold_and_release() {
        // Right-channel samples from Matchering 49ee375, limit(x, Config(internal_sample_rate=rate)).
        // Two seconds of 0.25 stereo with the three edits below.
        for (rate, expected) in [
            (
                44100,
                [0.1859608, 0.15406019, 0.11967875, 0.21979281, 0.23974802],
            ),
            (
                48000,
                [0.18607933, 0.15423778, 0.11963636, 0.21978953, 0.23974615],
            ),
            (
                96000,
                [0.18673143, 0.1552147, 0.1195461, 0.21978652, 0.23974515],
            ),
        ] {
            let mut limiter = Limiter::new(rate as f64);
            let delay = limiter.latency() as usize;
            let mut left = vec![0.25; 2 * rate];
            let mut right = left.clone();
            right[0] = -2.;
            left[rate / 10..rate / 5].fill(4.);
            right[rate / 2] = 1.5;
            for (l, r) in left.chunks_mut(127).zip(right.chunks_mut(127)) {
                limiter.process(l, r, 1., CEILING);
            }
            assert!(right[..delay].iter().all(|&v| v == 0.));
            assert_eq!(right[delay], -CEILING);
            assert_eq!(right[delay + rate / 2], CEILING);
            let indices = [
                rate / 1000,
                rate / 10 - rate / 1000,
                rate / 5 + rate / 100,
                rate / 3,
                rate,
            ];
            for (i, target) in indices.into_iter().zip(expected) {
                assert!(
                    (right[delay + i] - target).abs() < 1e-6,
                    "rate {rate}, frame {i}"
                );
            }
        }
    }

    #[test]
    fn stereo_gain_ceiling_and_reset() {
        let mut limiter = Limiter::new(48000.);
        let delay = limiter.latency() as usize;
        assert_eq!(delay, 575);
        let mut left = vec![0.5; delay * 3];
        let mut right = vec![-0.25; delay * 3];
        limiter.process(&mut left, &mut right, 4., 0.75);
        assert_eq!(left[delay], 0.75);
        for (&l, &r) in left.iter().zip(&right) {
            assert!(l.abs() <= 0.75);
            assert_eq!(r, -0.5 * l);
        }
        limiter.reset();
        left.fill(0.125);
        right.fill(0.);
        limiter.process(&mut left, &mut right, 2., 0.75);
        assert!(left[..delay].iter().all(|&v| v == 0.));
        assert!(left[delay..].iter().all(|&v| v == 0.25));
        assert!(right.iter().all(|&v| v == 0.));
    }

    #[test]
    fn ceiling_changes_follow_delayed_audio() {
        let mut limiter = Limiter::new(48000.);
        let mut left = vec![1.; 8192];
        let mut right = left.clone();
        for ((l, r), ceiling) in left
            .chunks_mut(2048)
            .zip(right.chunks_mut(2048))
            .zip([1., 0.0631, 1., 0.0631])
        {
            limiter.process(l, r, 1., ceiling);
        }
        let start = limiter.latency() as usize;
        for (i, &sample) in left.iter().enumerate().skip(start) {
            let ceiling = if ((i - start) / 2048).is_multiple_of(2) {
                1.
            } else {
                0.0631
            };
            assert!(sample <= ceiling);
        }
        // Exclude the transition from latency padding to the first nonzero sample.
        let max_step = left[start..]
            .windows(2)
            .map(|p| (p[0] - p[1]).abs())
            .fold(0., f32::max);
        assert!(max_step < 0.1, "{max_step}");
    }

    #[test]
    fn metering_is_aligned_and_does_not_change_audio() {
        for rate in [44100, 48000, 96000] {
            let mut plain = Limiter::new(rate as f64);
            let mut observed = Limiter::new(rate as f64);
            let mut left = vec![0.; 4096];
            let mut right = left.clone();
            right[173] = -1.;
            left[173] = 0.5;
            let (mut l, mut r) = (left.clone(), right.clone());
            plain.process(&mut left, &mut right, 2., 0.5);
            let mut index = 0;
            let peak = 173 + plain.latency() as usize;
            for (a, b) in l.chunks_mut(37).zip(r.chunks_mut(37)) {
                observed.process_observed(a, b, 2., 0.5, |input, output, scale| {
                    assert_eq!(output, [left[index], right[index]]);
                    if index == peak {
                        assert_eq!(input, [1., -2.]);
                        assert_eq!(output, [0.25, -0.5]);
                        assert_eq!(scale, 0.25);
                    } else {
                        assert_eq!(input, [0.; 2]);
                    }
                    index += 1;
                });
            }
            assert_eq!(index, left.len());
            assert_eq!((l, r), (left, right));
        }
    }
}
