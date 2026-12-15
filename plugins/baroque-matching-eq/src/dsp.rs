// SPDX-License-Identifier: GPL-3.0-only
// Adapted 2026-12-15 from Matchering, Copyright (C) 2016-2022 Sergree.
// See ../NOTICE for source, changes and licensing.
use rustfft::{Fft, FftPlanner, num_complex::Complex32 as C};
use serde::{Deserialize, Serialize};
use std::{f32::consts::PI, sync::Arc};

pub const N: usize = 4096;
const BINS: usize = N / 2 + 1;
pub const LATENCY: usize = N + N / 2;

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub rate: f32,
    pub bands: [Vec<f32>; 2],
}

pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    work: Vec<C>,
    scratch: Vec<C>,
    sums: [Vec<f32>; 2],
    pub frames: usize,
    rate: f32,
}

impl Analyzer {
    pub fn new(rate: f32) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(N);
        Self {
            scratch: vec![C::default(); fft.get_inplace_scratch_len()],
            fft,
            work: vec![C::default(); N],
            sums: std::array::from_fn(|_| vec![0.; BINS]),
            frames: 0,
            rate,
        }
    }
    pub fn capture(&mut self, rate: f32, left: &[f32], right: &[f32]) {
        if self.frames == 0 {
            self.rate = rate
        }
        if self.rate != rate {
            self.rate = 0.;
            return;
        }
        for (&l, &r) in left.iter().zip(right) {
            self.push(l, r)
        }
    }
    // Pack mid and side into one complex transform. Conjugate symmetry
    // isolates both real spectra without a second FFT.
    pub fn push(&mut self, l: f32, r: f32) {
        self.work[self.frames % N] = C::new((l + r) * 0.5, (l - r) * 0.5);
        self.frames += 1;
        if self.frames.is_multiple_of(N) {
            self.fft
                .process_with_scratch(&mut self.work, &mut self.scratch);
            for i in 0..BINS {
                let a = self.work[i];
                let b = self.work[(N - i) % N].conj();
                self.sums[0][i] += (a + b).norm();
                self.sums[1][i] += (a - b).norm();
            }
        }
    }
    pub fn profile(&self) -> Result<Profile, String> {
        if self.rate <= 0. {
            return Err("Sample rate changed. Capture again.".into());
        }
        if self.frames < N {
            return Err("Need at least 4096 samples of audio".into());
        }
        let mut bands = self.sums.clone();
        // Packed FFT roundoff leaks a little of the louder component into
        // the silent one. Never normalize that residue into a full profile.
        let levels = bands
            .each_ref()
            .map(|band| band[1..].iter().map(|x| x * x).sum::<f32>().sqrt());
        let floor = levels[0].max(levels[1]).max(1.) * 1e-6;
        for (band, power) in bands.iter_mut().zip(levels) {
            if !power.is_finite() {
                return Err("Invalid audio samples".into());
            }
            if power < floor {
                band.clear()
            } else {
                for x in band {
                    *x /= power
                }
            }
        }
        if bands.iter().all(Vec::is_empty) {
            return Err("No signal detected".into());
        }
        Ok(Profile {
            rate: self.rate,
            bands,
        })
    }
}

fn sample(values: &[f32], x: f32) -> f32 {
    let i = (x as usize).min(values.len() - 1);
    values[i] + x.fract() * (values[(i + 1).min(values.len() - 1)] - values[i])
}

// Matchering's log-frequency LOWESS span, using linear interpolation
// and tricube weights on a uniform log grid.
pub fn match_eq(reference: &Profile, target: &Profile) -> Profile {
    let rate = reference.rate.min(target.rate);
    let bands = std::array::from_fn(|ch| {
        let a = &reference.bands[ch];
        let b = &target.bands[ch];
        if a.len() != BINS || b.len() != BINS {
            return vec![1.; BINS];
        }
        let ratio = |bin: f32| {
            let magnitude = |v: &[f32], sr: f32| sample(v, bin * rate / sr) * (rate / sr).sqrt();
            ((magnitude(a, reference.rate) + 1e-5) / (magnitude(b, target.rate) + 1e-5))
                .clamp(0.25118864, 3.9810717)
        };
        let step = ((N / 4) as f32).ln() / (BINS - 1) as f32;
        let log: Vec<_> = (0..BINS)
            .map(|i| ratio(2. * (step * i as f32).exp()))
            .collect();
        let radius = (BINS as f32 * 0.0375 / 2.).round() as usize;
        let smooth: Vec<_> = (0..BINS)
            .map(|i| {
                // Fit y = a + bx around this bin. The asymmetric neighborhoods
                // at the ends need the slope term to avoid flattening the curve.
                let start = i.saturating_sub(radius).min(BINS - 2 * radius - 1);
                let span = (i - start).max(start + 2 * radius - i) as f32;
                let (mut sw, mut sx, mut sy, mut sxx, mut sxy) = (0., 0., 0., 0., 0.);
                for (j, y) in log[start..=start + 2 * radius].iter().enumerate() {
                    let x = ((start + j) as f32 - i as f32) / span;
                    let w = (1. - x.abs().powi(3)).powi(3);
                    sw += w;
                    sx += w * x;
                    sy += w * y;
                    sxx += w * x * x;
                    sxy += w * x * y;
                }
                ((sy * sxx - sx * sxy) / (sw * sxx - sx * sx)).clamp(0.25118864, 3.9810717)
            })
            .collect();
        (0..BINS)
            .map(|i| match i {
                0 => 0.,
                1 => ratio(1.),
                _ => sample(&smooth, (i as f32 / 2.).ln() / step),
            })
            .collect()
    });
    Profile { rate, bands }
}

// Overlap-save convolution. Each hop keeps the previous N input samples
// and discards the first N circular convolution outputs.
pub struct Engine {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    scratch: Vec<C>,
    work: Vec<C>,
    input: [Vec<C>; 2],
    filter: [Vec<C>; 2],
    output: Vec<[f32; 2]>,
    dry: Vec<[f32; 2]>,
    pos: usize,
    delay: usize,
    pub rate: f32,
}
impl Engine {
    pub fn new(rate: f32) -> Self {
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(2 * N);
        let inverse = planner.plan_fft_inverse(2 * N);
        let scratch = vec![
            C::default();
            forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len())
        ];
        let zeros = || vec![C::default(); 2 * N];
        Self {
            forward,
            inverse,
            scratch,
            work: zeros(),
            input: [zeros(), zeros()],
            filter: [zeros(), zeros()],
            output: vec![[0.; 2]; N],
            dry: vec![[0.; 2]; LATENCY],
            pos: 0,
            delay: 0,
            rate,
        }
    }
    pub fn reset(&mut self) {
        for v in &mut self.input {
            v.fill(C::default())
        }
        self.output.fill([0.; 2]);
        self.dry.fill([0.; 2]);
        self.pos = 0;
        self.delay = 0;
    }
    pub fn set_filter(&mut self, curve: Option<&Profile>) {
        for (ch, h) in self.filter.iter_mut().enumerate() {
            h.fill(C::default());
            if let Some(p) = curve.filter(|p| p.bands[ch].len() == BINS && p.rate > 0.) {
                // Duplicating the N-point spectrum in a 2N inverse FFT
                // would change the time grid. Use even bins only, then
                // take one period and center it under a Hann window.
                for i in 0..N {
                    let x = i.min(N - i) as f32 * self.rate / p.rate;
                    h[2 * i].re = if x > BINS as f32 - 1. {
                        1.
                    } else {
                        sample(&p.bands[ch], x)
                    };
                }
                self.inverse.process_with_scratch(h, &mut self.scratch);
                h[..N].rotate_left(N / 2);
                for (i, z) in h[..N].iter_mut().enumerate() {
                    *z = C::new(
                        z.re * (0.5 - 0.5 * (2. * PI * i as f32 / N as f32).cos()) / N as f32,
                        0.,
                    );
                }
                h[N..].fill(C::default());
            } else {
                h[N / 2].re = 1.
            }
            self.forward.process_with_scratch(h, &mut self.scratch);
        }
    }
    /// Input aligned with the output of the next tick.
    pub fn delayed_input(&self) -> [f32; 2] {
        self.dry[self.delay]
    }

    pub fn tick(&mut self, l: f32, r: f32, wet: f32) -> [f32; 2] {
        let [m, s] = self.output[self.pos];
        let dry = std::mem::replace(&mut self.dry[self.delay], [l, r]);
        self.delay = (self.delay + 1) % LATENCY;
        self.input[0][N + self.pos].re = (l + r) * 0.5;
        self.input[1][N + self.pos].re = (l - r) * 0.5;
        self.pos += 1;
        if self.pos == N {
            self.pos = 0;
            for ch in 0..2 {
                self.work.copy_from_slice(&self.input[ch]);
                self.input[ch].copy_within(N.., 0);
                self.forward
                    .process_with_scratch(&mut self.work, &mut self.scratch);
                for (x, h) in self.work.iter_mut().zip(&self.filter[ch]) {
                    *x *= h
                }
                self.inverse
                    .process_with_scratch(&mut self.work, &mut self.scratch);
                for (out, z) in self.output.iter_mut().zip(&self.work[N..]) {
                    out[ch] = z.re / (2 * N) as f32
                }
            }
        }
        [
            dry[0] * (1. - wet) + (m + s) * wet,
            dry[1] * (1. - wet) + (m - s) * wet,
        ]
    }
}
