// SPDX-License-Identifier: GPL-3.0-only
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub struct Settings {
    pub tempo: f32,
    pub division: u32,
    pub dotted: bool,
    pub feedback: f32,
    pub wet: f32,
    pub dry: f32,
    pub high: Option<f32>,
    pub low: Option<f32>,
    pub spread: Option<f32>,
    pub duck: f32,
}

#[derive(Default)]
pub struct Delay {
    ring: Vec<[f32; 2]>,
    pos: usize,
    rate: f32,
    samples: usize,
    previous: usize,
    fade: f32,
    bass: [f32; 2],
    treble: [f32; 2],
    hp: f32,
    lp: f32,
    feedback: f32,
    wet: f32,
    dry: f32,
    spread: Option<f32>,
    duck: f32,
    envelope: f32,
    attack: f32,
    release: f32,
    tail: u32,
}

impl Delay {
    pub fn new(rate: f32) -> Self {
        Self {
            // A dotted whole note at 20 BPM.
            ring: vec![[0.; 2]; (18. * rate).ceil() as usize],
            rate,
            attack: 1. - (-1. / (0.005 * rate)).exp(),
            release: 1. - (-1. / (0.18 * rate)).exp(),
            ..Self::default()
        }
    }
    pub fn reset(&mut self) {
        self.ring.fill([0.; 2]);
        self.samples = 0;
        self.fade = 0.;
        self.bass = [0.; 2];
        self.treble = [0.; 2];
        self.envelope = 0.;
    }
    pub fn configure(&mut self, s: Settings) {
        let bpm = if s.tempo.is_finite() && s.tempo > 0. {
            s.tempo
        } else {
            120.
        };
        let seconds = if s.dotted { 360. } else { 240. } / bpm / (1 << s.division) as f32;
        let samples = ((seconds * self.rate).round() as usize).clamp(1, self.ring.len());
        if self.samples != samples {
            if self.samples != 0 {
                self.previous = self.samples;
                self.fade = 1.;
            }
            self.samples = samples;
        }
        let coefficient = |hz: f32| 1. - (-TAU * hz / self.rate).exp();
        self.hp = s.low.map_or(0., coefficient);
        self.lp = s.high.map_or(1., coefficient);
        self.feedback = 10f32.powf(s.feedback / 20.);
        self.dry = 10f32.powf(s.dry / 20.);
        self.wet = 10f32.powf(s.wet / 20.);
        self.spread = s.spread;
        self.duck = s.duck;
        self.tail = (samples as f32 * (1. + (-100. / s.feedback).ceil())) as u32;
    }
    pub fn tail(&self) -> u32 {
        self.tail
    }
    pub fn tick(&mut self, input: [f32; 2]) -> ([f32; 2], f32) {
        let read = |offset| self.ring[(self.pos + self.ring.len() - offset) % self.ring.len()];
        let mut echo = read(self.samples);
        if self.fade > 0. {
            let old = read(self.previous);
            for i in 0..2 {
                echo[i] += self.fade * (old[i] - echo[i]);
            }
            self.fade = (self.fade - 100. / self.rate).max(0.);
        }
        for (i, x) in echo.iter_mut().enumerate() {
            self.bass[i] += self.hp * (*x - self.bass[i]);
            if self.hp > 0. {
                *x -= self.bass[i];
            } else {
                self.bass[i] = 0.;
            }
            self.treble[i] += self.lp * (*x - self.treble[i]);
            *x = self.treble[i];
        }
        let mut wet = echo;
        if let Some(width) = self.spread {
            // Inject mono on the left and swap channels on every trip.
            self.ring[self.pos] = [
                (input[0] + input[1]) * 0.5 + self.feedback * echo[1],
                self.feedback * echo[0],
            ];
            let mid = (echo[0] + echo[1]) * 0.5;
            wet = echo.map(|x| mid + width * (x - mid));
        } else {
            self.ring[self.pos] = std::array::from_fn(|i| input[i] + self.feedback * echo[i]);
        }
        self.pos = (self.pos + 1) % self.ring.len();
        // Linked dry peak detector. Full ducking at -18 dBFS, outside feedback.
        let peak = input[0].abs().max(input[1].abs());
        let speed = if peak > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope += speed * (peak - self.envelope);
        let gain = 10f32.powf(-self.duck * (self.envelope * 7.943282).min(1.) / 20.);
        (
            std::array::from_fn(|i| self.dry * input[i] + self.wet * gain * wet[i]),
            gain,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: Settings = Settings {
        tempo: 120.,
        division: 3,
        dotted: false,
        feedback: -6.,
        wet: 0.,
        dry: 0.,
        high: None,
        low: None,
        spread: None,
        duck: 0.,
    };
    #[test]
    fn timing_and_feedback() {
        for division in 0..=5 {
            for dotted in [false, true] {
                let mut d = Delay::new(8000.);
                d.configure(Settings {
                    division,
                    dotted,
                    ..BASE
                });
                let n = if dotted { 24000 } else { 16000 } >> division;
                assert_eq!(d.tick([1., 0.]).0, [1., 0.]);
                for _ in 1..n {
                    assert_eq!(d.tick([0.; 2]).0, [0.; 2]);
                }
                assert_eq!(d.tick([0.; 2]).0, [1., 0.]);
                for _ in 1..n {
                    d.tick([0.; 2]);
                }
                assert!((d.tick([0.; 2]).0[0] - 0.501187).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn ping_and_duck() {
        let mut d = Delay::new(1000.);
        d.configure(Settings {
            spread: Some(1.),
            duck: 12.,
            ..BASE
        });
        for _ in 0..250 {
            d.tick([1.; 2]);
        }
        let (first, gain) = d.tick([1.; 2]);
        assert!((gain - 0.251189).abs() < 1e-5);
        assert_eq!(first, [1. + gain, 1.]);
        for _ in 1..250 {
            d.tick([0.; 2]);
        }
        let (second, gain) = d.tick([0.; 2]);
        assert!((second[1] / gain - 0.501187).abs() < 1e-5);
        d.reset();
        assert_eq!(d.tick([0.; 2]), ([0.; 2], 1.));
    }

    #[test]
    fn filters_and_spread_only_affect_repeats() {
        for (low, high) in [
            (Some(500.), None),
            (None, Some(3000.)),
            (Some(500.), Some(3000.)),
        ] {
            let mut d = Delay::new(48000.);
            d.configure(Settings {
                low,
                high,
                spread: Some(0.),
                tempo: 60.,
                ..BASE
            });
            assert_eq!(d.tick([1.; 2]).0, [1.; 2]);
            for _ in 1..24000 {
                assert_eq!(d.tick([0.; 2]).0, [0.; 2]);
            }
            let y = d.tick([0.; 2]).0;
            assert_eq!(y[0], y[1]);
            assert!(y[0] > 0. && y[0] < 0.5);
        }
    }

    #[test]
    fn muted_dry_still_feeds_delay_and_duck() {
        let mut d = Delay::new(1000.);
        d.configure(Settings {
            dry: f32::NEG_INFINITY,
            duck: 12.,
            ..BASE
        });
        for _ in 0..250 {
            assert_eq!(d.tick([1.; 2]).0, [0.; 2]);
        }
        let (echo, gain) = d.tick([1.; 2]);
        assert!((gain - 0.251189).abs() < 1e-5);
        assert_eq!(echo, [gain; 2]);
    }
}
