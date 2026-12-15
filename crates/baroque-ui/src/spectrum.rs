// SPDX-License-Identifier: GPL-3.0-only
use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2};
pub const N: usize = 4096;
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
    pub fn frames(&self) -> &[[[f32; 2]; 2]] {
        &self.audio
    }
    /// Display offset for equal stereo RMS over the current analysis window.
    pub fn match_db(&self) -> f32 {
        if self.rate == 0. {
            return 0.;
        }
        let mut power = [0.; 2];
        for frame in &self.audio {
            for (p, [l, r]) in power.iter_mut().zip(frame) {
                *p += l * l + r * r;
            }
        }
        if power.iter().all(|p| *p > 1e-12) {
            10. * (power[0] / power[1]).log10()
        } else {
            0.
        }
    }
    pub fn reset(&mut self, display: &Display) {
        display.latest.lock().unwrap().fresh = false;
        self.clear();
    }

    pub fn clear(&mut self) {
        self.last = None;
        self.rate = 0.;
        for levels in &mut self.levels {
            levels.fill(FLOOR)
        }
    }
    pub fn refresh(&mut self, display: &Display, ctx: &egui::Context) {
        self.update(display);
        if let Some(last) = self.last {
            if let Some(delay) = std::time::Duration::from_millis(200).checked_sub(last.elapsed()) {
                ctx.request_repaint_after(delay);
            } else {
                self.clear();
            }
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
    assert!((spectrum.match_db() - 6.0206).abs() < 0.01);
    assert!(spectrum.levels[0][85].abs() < 0.01);
    assert!((spectrum.levels[1][85] + 6.0206).abs() < 0.01);
    assert!(spectrum.levels[0][100] < -90.);
}

pub fn draw_spectrum(
    painter: &Painter,
    plot: Rect,
    spectrum: &Spectrum,
    colors: [Color32; 2],
    match_db: f32,
) {
    if spectrum.rate == 0. {
        return;
    }
    let painter = painter.with_clip_rect(plot.intersect(painter.clip_rect()));
    for (idx, color) in colors.into_iter().enumerate() {
        if !spectrum.visible[idx] {
            continue;
        }
        let mut points: Vec<Pos2> = Vec::new();
        for (bin, db) in spectrum.levels[idx].iter().enumerate().skip(1) {
            let hz = bin as f32 * spectrum.rate / N as f32;
            if !(20.0..=20000.).contains(&hz) {
                continue;
            }
            let x = (plot.left() + plot.width() * (hz / 20.).log10() / 3.).round();
            let y = plot.top()
                + plot.height()
                    * (if idx == 1 && *db > FLOOR {
                        db + match_db
                    } else {
                        *db
                    })
                    .clamp(FLOOR, 0.)
                    / FLOOR;
            if let Some(last) = points.last_mut()
                && last.x == x
            {
                last.y = last.y.min(y);
            } else {
                points.push(pos2(x, y))
            }
        }
        if idx == 0 {
            let mut mesh = Mesh::default();
            for (i, p) in points.iter().enumerate() {
                let j = 2 * i as u32;
                mesh.colored_vertex(*p, color.gamma_multiply(0.32));
                mesh.colored_vertex(pos2(p.x, plot.bottom()), color.gamma_multiply(0.04));
                if i > 0 {
                    mesh.add_triangle(j - 2, j - 1, j);
                    mesh.add_triangle(j, j - 1, j + 1);
                }
            }
            painter.add(mesh);
        }
        painter.add(Shape::line(
            points,
            Stroke::new(if idx == 0 { 2.5 } else { 1.3 }, color),
        ));
    }
}

#[test]
fn skips_busy_editor() {
    let display = Display::default();
    let mut tap = Tap::default();
    let lock = display.latest.lock().unwrap();
    for _ in 0..N {
        tap.push(&display, 48000., [1.; 2], [0.; 2]);
    }
    assert!(!lock.fresh);
}
