// SPDX-License-Identifier: GPL-3.0-only
//! Linear sample peaks over consecutive 5 ms intervals.

#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    /// Exclusive end position in output frames since reset.
    pub end: u64,
    pub input: f32,
    pub compressed: f32,
    pub output: f32,
    /// Largest fraction removed by gate and compression, before makeup.
    pub reduction: f32,
}

pub struct HistoryMeter {
    rate: u64,
    phase: u64,
    pending: Record,
}

impl HistoryMeter {
    pub fn new(rate: u32) -> Self {
        assert!(rate >= 200);
        Self {
            rate: rate.into(),
            // Round boundaries down, e.g. 220, 441, 661, ... at 44.1 kHz.
            phase: 199,
            pending: Record::default(),
        }
    }

    pub fn frames_remaining(&self) -> usize {
        (self.rate - self.phase).div_ceil(200) as usize
    }

    /// Input must be delayed to match output. Gain excludes makeup and trim.
    pub fn push(&mut self, input: [f32; 2], output: [f32; 2], gain: f32) -> Option<Record> {
        let peak = |[l, r]: [f32; 2]| l.abs().max(r.abs());
        let input = peak(input);
        let p = &mut self.pending;
        p.input = p.input.max(input);
        p.compressed = p.compressed.max(input * gain);
        p.output = p.output.max(peak(output));
        p.reduction = p.reduction.max(1. - gain);
        p.end += 1;
        self.phase += 200;
        if self.phase < self.rate {
            return None;
        }
        self.phase -= self.rate;
        let record = *p;
        *p = Record {
            end: record.end,
            ..Record::default()
        };
        Some(record)
    }
}

#[test]
fn preserves_extrema_and_fractional_boundaries() {
    for rate in [44100, 48000, 96000] {
        let mut meter = HistoryMeter::new(rate);
        let mut count = 0;
        for i in 0..rate {
            let bucket = match i {
                1 => meter.push([0., -0.8], [1.2, 0.], 0.5),
                2 => meter.push([0.; 2], [0.; 2], 0.25),
                _ => meter.push([0.; 2], [0.; 2], 1.),
            };
            if let Some(p) = bucket {
                count += 1;
                assert_eq!(p.end, count * u64::from(rate) / 200);
                assert_eq!(
                    [p.input, p.compressed, p.output, p.reduction],
                    if count == 1 {
                        [0.8, 0.4, 1.2, 0.75]
                    } else {
                        [0.; 4]
                    }
                );
            }
        }
        assert_eq!(count, 200);
    }
}
