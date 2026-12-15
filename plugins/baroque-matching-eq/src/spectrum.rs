// SPDX-License-Identifier: GPL-3.0-only
use crate::dsp::N;
use nice_plug_egui::RepaintNotifier;
use rustfft::{Fft, FftPlanner, num_complex::Complex32 as C};
use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, atomic::AtomicBool},
};

type Frame = [[f32; 2]; 2];

struct Snapshot {
    audio: Vec<Frame>,
    rate: f32,
    fresh: bool,
}

pub struct Display {
    pub repaint: RepaintNotifier,
    pub active: AtomicBool,
    latest: Mutex<Snapshot>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            repaint: RepaintNotifier::new(),
            active: false.into(),
            latest: Mutex::new(Snapshot {
                audio: vec![Frame::default(); N],
                rate: 0.,
                fresh: false,
            }),
        }
    }
}

// Keep a rolling window on the audio thread. Only the newest complete
// snapshot matters. Never wait for the editor or queue up stale frames.
pub struct Tap {
    ring: Vec<Frame>,
    next: usize,
    countdown: usize,
    silent: usize,
}
impl Default for Tap {
    fn default() -> Self {
        Self {
            ring: vec![Frame::default(); N],
            next: 0,
            countdown: N,
            silent: N + 1,
        }
    }
}
impl Tap {
    pub fn reset(&mut self) {
        self.countdown = N;
        self.silent = 0;
    }
    pub fn push(&mut self, display: &Display, rate: f32, input: [f32; 2], output: [f32; 2]) {
        self.ring[self.next] = [input, output];
        self.next = (self.next + 1) % N;
        if input == [0.; 2] && output == [0.; 2] {
            self.silent = self.silent.saturating_add(1);
        } else {
            self.silent = 0
        }
        self.countdown -= 1;
        if self.countdown != 0 {
            return;
        }
        self.countdown = (rate / 30.).round().max(1.) as usize;
        if self.silent > N + self.countdown {
            return;
        }
        if let Ok(mut s) = display.latest.try_lock() {
            let (head, tail) = self.ring.split_at(self.next);
            s.audio[..tail.len()].copy_from_slice(tail);
            s.audio[tail.len()..].copy_from_slice(head);
            s.rate = rate;
            s.fresh = true;
            display.repaint.request_repaint();
        }
    }
}

pub const FLOOR: f32 = -96.;
pub struct Spectrum {
    audio: Vec<Frame>,
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<C>,
    work: Vec<C>,
    window: Vec<f32>,
    pub rate: f32,
    pub levels: [Vec<f32>; 2],
    pub visible: [bool; 2],
    pub last: Option<std::time::Instant>,
}
impl Default for Spectrum {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(N);
        Self {
            audio: vec![Frame::default(); N],
            scratch: vec![C::default(); fft.get_inplace_scratch_len()],
            fft,
            work: vec![C::default(); N],
            window: (0..N)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
                .collect(),
            rate: 0.,
            levels: std::array::from_fn(|_| vec![FLOOR; N / 2]),
            visible: [true, true],
            last: None,
        }
    }
}
impl Spectrum {
    pub fn clear(&mut self) {
        self.last = None;
        self.rate = 0.;
        for levels in &mut self.levels {
            levels.fill(FLOOR)
        }
    }
    pub fn update(&mut self, display: &Display) {
        {
            let mut s = display.latest.lock().unwrap();
            if !s.fresh {
                return;
            }
            s.fresh = false;
            std::mem::swap(&mut s.audio, &mut self.audio);
            if s.rate != self.rate {
                self.clear()
            }
            self.rate = s.rate;
            self.last = Some(std::time::Instant::now());
        }
        for channel in 0..2 {
            if !self.visible[channel] {
                continue;
            }
            for ((z, frame), w) in self.work.iter_mut().zip(&self.audio).zip(&self.window) {
                let [l, r] = frame[channel];
                *z = C::new(l * w, r * w);
            }
            self.fft
                .process_with_scratch(&mut self.work, &mut self.scratch);
            // L + iR packs both channels into one FFT. Summing the two
            // mirror bins gives stereo power without phase cancellation.
            // A full-scale bin-centered sine in both channels reads 0 dBFS.
            for (i, db) in self.levels[channel].iter_mut().enumerate().skip(1) {
                let power =
                    (self.work[i].norm_sqr() + self.work[N - i].norm_sqr()) * 4. / (N * N) as f32;
                let level = (10. * power.log10()).max(FLOOR);
                *db = level.max(*db - 2.);
            }
        }
    }
}

#[test]
fn stereo_tone_and_attenuated_output_are_calibrated() {
    let display = Display::default();
    let mut tap = Tap::default();
    let mut spectrum = Spectrum::default();
    for i in 0..N {
        let x = (TAU * 85. * i as f32 / N as f32).sin();
        tap.push(&display, 48000., [x, -x], [x * 0.5, -x * 0.5]);
    }
    spectrum.update(&display);
    assert!(spectrum.levels[0][85].abs() < 0.01);
    assert!((spectrum.levels[1][85] + 6.0206).abs() < 0.01);
    assert!(spectrum.levels[0][100] < -90.);
}

#[test]
fn snapshots_follow_the_mixed_signal_and_skip_busy_editor() {
    use crate::dsp::{Engine, LATENCY, Profile};
    let mut engine = Engine::new(48000.);
    engine.set_filter(Some(&Profile {
        rate: 48000.,
        bands: [vec![0.5; N / 2 + 1], vec![1.; N / 2 + 1]],
    }));
    let mut tap = Tap::default();
    let display = Display::default();
    let lock = display.latest.lock().unwrap();
    for i in 0..N {
        tap.push(&display, 48000., [i as f32; 2], [0.; 2]);
    }
    assert!(!lock.fresh);
    drop(lock);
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
    for frame in s.audio {
        assert!((frame[0][0] * 0.75 - frame[1][0]).abs() < 1e-5);
    }
}
