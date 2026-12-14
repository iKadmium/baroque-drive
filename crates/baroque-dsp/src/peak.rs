// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;

/// Maximum of this frame and the previous window frames.
/// Storage is allocated only at construction.
pub struct PeakWindow {
    frame: u64,
    window: u64,
    peaks: VecDeque<(u64, f32)>,
}
impl PeakWindow {
    pub fn new(window: usize) -> Self {
        Self {
            frame: 0,
            window: window as u64,
            peaks: VecDeque::with_capacity(window + 1),
        }
    }
    pub fn reset(&mut self) {
        self.frame = 0;
        self.peaks.clear();
    }
    pub fn push(&mut self, peak: f32) -> f32 {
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

        self.frame += 1;
        self.peaks[0].1
    }
}
#[test]
fn retains_peak_through_the_delayed_frame() {
    let mut window = PeakWindow::new(3);
    let capacity = window.peaks.capacity();
    for (input, expected) in [(5., 5.), (4., 5.), (3., 5.), (2., 5.), (1., 4.), (3., 3.)] {
        assert_eq!(window.push(input), expected);
    }
    assert_eq!(window.peaks.capacity(), capacity);
    window.reset();
    assert_eq!(window.push(0.), 0.);
}
