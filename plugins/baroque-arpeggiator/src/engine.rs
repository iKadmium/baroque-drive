//! Lane and step indices are zero-based internally.
pub const LANES: usize = 16;
pub const STEPS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub length: usize,
    pub octave: i8,
}

// Only the first cell of an event stores its length.
#[derive(Clone, PartialEq, Eq)]
pub struct Pattern([[Option<Event>; STEPS]; LANES]);

impl Default for Pattern {
    fn default() -> Self {
        let mut pattern = Self::empty();
        pattern.write(0, 0, 1, Some(0));
        pattern
    }
}

impl Pattern {
    pub fn empty() -> Self {
        Self([[None; STEPS]; LANES])
    }

    /// Replace [start, end), preserving both tails. None clears the interval.
    pub fn write(&mut self, lane: usize, start: usize, end: usize, octave: Option<i8>) {
        assert!(start < end && end <= STEPS);
        assert!(octave.is_none_or(|o| (-4..=4).contains(&o)));
        let row = &mut self.0[lane];
        for i in 0..end {
            let Some(event) = row[i] else { continue };
            let stop = i + event.length;
            if stop <= start {
                continue;
            }
            if stop > end {
                row[end] = Some(Event {
                    length: stop - end,
                    ..event
                });
            }
            row[i] = if i < start {
                Some(Event {
                    length: start - i,
                    ..event
                })
            } else {
                None
            };
        }
        row[start] = octave.map(|octave| Event {
            length: end - start,
            octave,
        });
    }

    pub fn at(&self, lane: usize, step: usize) -> Option<(usize, Event)> {
        let row = &self.0[lane];
        let start = row[..=step].iter().rposition(Option::is_some)?;
        let event = row[start]?;
        (start + event.length > step).then_some((start, event))
    }
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub steps: usize,
    pub lanes: usize,
    pub denominator: u8,
    pub triplet: bool,
    pub gate: f64,
    pub wrap: bool,
    pub host_sync: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            steps: 16,
            lanes: 8,
            denominator: 16,
            triplet: false,
            gate: 0.9,
            wrap: true,
            host_sync: false,
        }
    }
}

impl Settings {
    pub fn step_beats(self) -> f64 {
        4.0 / f64::from(self.denominator) * if self.triplet { 2.0 / 3.0 } else { 1.0 }
    }
}

#[derive(Debug, PartialEq)]
pub enum Output {
    On(u8, f32),
    Off(u8),
}

#[derive(Clone, Copy, PartialEq)]
struct Voice {
    pitch: u8,
    onset: i64,
}

pub struct Engine {
    held: [f32; 128],
    origin: Option<f64>,
    voices: [Option<Voice>; LANES],
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            held: [0.0; 128],
            origin: None,
            voices: [None; LANES],
        }
    }
}

impl Engine {
    /// Feed all input changes at a timestamp before calling update.
    /// A zero velocity releases the key.
    pub fn key(&mut self, pitch: u8, velocity: f32, beat: f64) {
        self.held[pitch as usize] = velocity;
        if velocity > 0.0 {
            self.origin.get_or_insert(beat);
        } else if !self.held.iter().any(|v| *v > 0.0) {
            self.origin = None;
            // A release and new attack can share a timestamp.
            for voice in self.voices.iter_mut().flatten() {
                voice.onset = i64::MIN;
            }
        }
    }

    pub fn active(&self) -> bool {
        self.origin.is_some() || self.voices.iter().any(Option::is_some)
    }

    pub fn origin(&self) -> Option<f64> {
        self.origin
    }
    pub fn release_all(&mut self) {
        self.held.fill(0.0);
        self.origin = None;
    }

    /// Returns beats until the next gate or step boundary.
    /// Call on input, edit, transport, step and gate boundaries.
    /// Local beats must advance even with stopped transport in retrigger mode.
    pub fn update(
        &mut self,
        pattern: &Pattern,
        settings: Settings,
        beat: f64,
        host_beat: Option<f64>,
        mut emit: impl FnMut(Output),
    ) -> f64 {
        let mut remaining = f64::INFINITY;
        let mut next = [None; LANES];
        let mut attacks = [0.0; 128];
        let mut chord = [0; 128];
        let mut count = 0;
        for (pitch, velocity) in self.held.iter().enumerate() {
            if *velocity > 0.0 {
                chord[count] = pitch;
                count += 1;
            }
        }
        let position = self.origin.and_then(|origin| {
            if settings.host_sync {
                host_beat
            } else {
                Some(beat - origin)
            }
        });
        if let Some(position) = position {
            // Snap sub-sample roundoff at exact step and gate boundaries.
            let phase = position / settings.step_beats() + 1e-9;
            let fraction = phase - phase.floor();
            let boundary = if fraction < settings.gate {
                settings.gate
            } else {
                1.0
            };
            remaining = (boundary - fraction) * settings.step_beats();
            let tick = phase.floor() as i64;
            let step = tick.rem_euclid(settings.steps as i64) as usize;
            for (lane, slot) in next.iter_mut().enumerate().take(settings.lanes) {
                let Some((start, event)) = pattern.at(lane, step) else {
                    continue;
                };
                let end = (start + event.length).min(settings.steps);
                if (step + 1 == end && fraction >= settings.gate)
                    || (!settings.wrap && lane >= count)
                {
                    continue;
                }
                let source = chord[lane % count];
                let pitch = source as i16 + 12 * (i16::from(event.octave) + (lane / count) as i16);
                if !(0..128).contains(&pitch) {
                    continue;
                }
                *slot = Some(Voice {
                    pitch: pitch as u8,
                    onset: tick - (step - start) as i64,
                });
                if *slot != self.voices[lane] {
                    attacks[pitch as usize] = self.held[source];
                }
            }
        }
        // Balance a single MIDI note per pitch, including retriggers.
        let mut released = [false; 128];
        for old in self.voices.iter().flatten() {
            let p = old.pitch as usize;
            if !released[p]
                && (attacks[p] > 0.0 || !next.iter().flatten().any(|v| v.pitch == old.pitch))
            {
                emit(Output::Off(old.pitch));
                released[p] = true;
            }
        }
        for (pitch, velocity) in attacks.into_iter().enumerate() {
            if velocity > 0.0 {
                emit(Output::On(pitch as u8, velocity));
            }
        }
        self.voices = next;
        remaining
    }
}

#[cfg(test)]
mod tests {
    use super::{Output::*, *};

    fn run(e: &mut Engine, p: &Pattern, s: Settings, t: f64) -> Vec<Output> {
        let mut out = vec![];
        e.update(p, s, t, Some(t), |v| out.push(v));
        out
    }

    #[test]
    fn split_preserves_tails_and_other_lanes() {
        let mut p = Pattern::default();
        p.write(1, 0, 8, Some(-1));
        p.write(1, 2, 4, Some(2));
        assert_eq!(
            p.at(1, 1),
            Some((
                0,
                Event {
                    length: 2,
                    octave: -1
                }
            ))
        );
        assert_eq!(
            p.at(1, 3),
            Some((
                2,
                Event {
                    length: 2,
                    octave: 2
                }
            ))
        );
        assert_eq!(
            p.at(1, 7),
            Some((
                4,
                Event {
                    length: 4,
                    octave: -1
                }
            ))
        );
        p.write(1, 0, 64, None);
        assert!(p == Pattern::default());
    }

    #[test]
    fn final_gate_and_temporary_loop_clip() {
        let mut p = Pattern::empty();
        p.write(0, 0, 8, Some(0));
        let mut e = Engine::default();
        let s = Settings {
            steps: 4,
            gate: 0.5,
            ..Settings::default()
        };
        e.key(60, 0.7, 1.0);
        assert_eq!(run(&mut e, &p, s, 1.0), [On(60, 0.7)]);
        assert!(run(&mut e, &p, s, 1.8).is_empty());
        assert_eq!(run(&mut e, &p, s, 1.875), [Off(60)]);
        assert_eq!(run(&mut e, &p, s, 2.0), [On(60, 0.7)]);
        assert_eq!(p.at(0, 7).unwrap().1.length, 8);
    }

    #[test]
    fn immediate_retarget_without_restart() {
        let mut e = Engine::default();
        let p = Pattern::default();
        let s = Settings::default();
        e.key(65, 0.4, 2.0);
        assert_eq!(run(&mut e, &p, s, 2.0), [On(65, 0.4)]);
        e.key(60, 0.8, 2.1);
        assert_eq!(run(&mut e, &p, s, 2.1), [Off(65), On(60, 0.8)]);
        assert_eq!(run(&mut e, &p, s, 2.24), [Off(60)]);
        e.key(60, 0.0, 2.3);
        e.key(65, 0.0, 2.3);
        e.key(62, 0.5, 2.4);
        assert_eq!(run(&mut e, &p, s, 2.4), [On(62, 0.5)]);
        e.key(62, 0.0, 2.41);
        assert_eq!(run(&mut e, &p, s, 2.41), [Off(62)]);
    }

    #[test]
    fn wrapped_unison_retriggers_and_survives_shorter_owner() {
        let mut e = Engine::default();
        let mut p = Pattern::empty();
        p.write(0, 0, 4, Some(1));
        p.write(1, 1, 2, Some(0));
        let s = Settings::default();
        e.key(60, 1.0, 0.0);
        assert_eq!(run(&mut e, &p, s, 0.0), [On(72, 1.0)]);
        assert_eq!(run(&mut e, &p, s, 0.25), [Off(72), On(72, 1.0)]);
        assert!(run(&mut e, &p, s, 0.5).is_empty());
        assert_eq!(run(&mut e, &p, s, 1.0), [Off(72)]);
    }

    #[test]
    fn triplet_host_phase_and_missing_key_rest() {
        let mut e = Engine::default();
        let mut p = Pattern::empty();
        p.write(1, 3, 4, Some(0));
        let s = Settings {
            host_sync: true,
            triplet: true,
            wrap: false,
            ..Settings::default()
        };
        e.key(60, 1.0, 0.5);
        assert!(run(&mut e, &p, s, 0.5).is_empty());
        e.key(67, 0.6, 0.51);
        assert_eq!(run(&mut e, &p, s, 0.51), [On(67, 0.6)]);
        assert_eq!(run(&mut e, &p, s, 0.7), [Off(67)]);
    }
}
