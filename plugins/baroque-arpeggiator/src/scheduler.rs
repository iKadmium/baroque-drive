// SPDX-License-Identifier: GPL-3.0-only
use super::engine::{Engine, Output, Pattern, Settings};
use nice_plug::midi::{Channel, Key, NoteEvent, VoiceID};

type Midi = NoteEvent<()>;

#[derive(Default)]
pub struct Scheduler {
    channels: [Engine; 16],
    pub beat: f64,
}

// Always round forward to the first sample on or after a musical boundary.
pub fn advance(offset: u32, wait: f64, rate: f64, limit: u32) -> u32 {
    let samples = (wait / rate).ceil() as u32;
    offset.saturating_add(samples.max(1)).min(limit)
}

impl Scheduler {
    pub fn playhead(&self, settings: Settings, beat: f64, host: Option<f64>) -> Option<usize> {
        let position = if settings.host_sync {
            host?
        } else {
            beat - self.channels.iter().find_map(Engine::origin)?
        };
        Some(
            ((position / settings.step_beats() + 1e-9).floor() as i64)
                .rem_euclid(settings.steps as i64) as usize,
        )
    }
    pub fn reset(&mut self) {
        self.beat = 0.;
        for engine in &mut self.channels {
            // Keep the output voices until we can send their note-offs.
            engine.release_all();
        }
    }

    pub fn active(&self) -> bool {
        self.channels.iter().any(Engine::active)
    }

    pub fn consume(&mut self, event: Midi, beat: f64) -> bool {
        match event {
            Midi::NoteOn {
                channel: Channel::Number(ch),
                key: Key::Number(p),
                velocity,
                ..
            } if ch < 16 && p < 128 => {
                self.channels[ch as usize].key(p, velocity, beat);
            }
            Midi::NoteOff { channel, key, .. } | Midi::Choke { channel, key, .. } => {
                for (i, engine) in self.channels.iter_mut().enumerate() {
                    if channel.number().is_some_and(|ch| usize::from(ch) != i) {
                        continue;
                    }
                    match key {
                        Key::Number(p) if p < 128 => engine.key(p, 0., beat),
                        Key::Wildcard => engine.release_all(),
                        _ => (),
                    }
                }
            }
            Midi::MidiCC {
                channel,
                cc: 120 | 123,
                ..
            } if channel < 16 => {
                self.channels[channel as usize].release_all();
                return false;
            }
            _ => return false,
        }
        true
    }

    pub fn update(
        &mut self,
        pattern: &Pattern,
        settings: Settings,
        beat: f64,
        host: Option<f64>,
        timing: u32,
        mut send: impl FnMut(Midi),
    ) -> f64 {
        let mut wait = f64::INFINITY;
        for (i, engine) in self.channels.iter_mut().enumerate() {
            if !engine.active() {
                continue;
            }
            let channel = Channel::Number(i as u8);
            let voice_id = VoiceID::Wildcard;
            wait = wait.min(engine.update(pattern, settings, beat, host, |out| {
                send(match out {
                    Output::On(p, velocity) => Midi::NoteOn {
                        timing,
                        channel,
                        key: Key::Number(p),
                        voice_id,
                        velocity,
                    },
                    Output::Off(p) => Midi::NoteOff {
                        timing,
                        channel,
                        key: Key::Number(p),
                        voice_id,
                        velocity: 0.,
                    },
                })
            }));
        }
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn attack(channel: u8) -> Midi {
        Midi::NoteOn {
            timing: 0,
            channel: Channel::Number(channel),
            key: Key::Number(60),
            voice_id: VoiceID::Wildcard,
            velocity: 0.75,
        }
    }

    fn render(block: u32) -> Vec<(u32, bool)> {
        let mut scheduler = Scheduler::default();
        let rate = 123.0 / (60. * 44100.);
        let settings = Settings {
            steps: 1,
            triplet: true,
            ..Settings::default()
        };
        scheduler.consume(attack(0), 0.);
        let pattern = Pattern::default();
        let mut output = Vec::new();
        let mut start = 0;
        while start < 44100 {
            let frames = block.min(44100 - start);
            let mut offset = 0;
            while offset < frames {
                let beat = scheduler.beat + f64::from(offset) * rate;
                let wait = scheduler.update(&pattern, settings, beat, None, offset, |e| {
                    output.push((start + e.timing(), matches!(e, Midi::NoteOn { .. })));
                });
                offset = advance(offset, wait, rate, frames);
            }
            scheduler.beat += f64::from(frames) * rate;
            start += frames;
        }
        output
    }

    #[test]
    fn fractional_triplets_are_buffer_independent() {
        let samples = 44100. * 60. / 123. / 6.;
        let expected: Vec<_> = (0..13)
            .flat_map(|i| {
                let t = f64::from(i);
                [
                    ((t * samples).ceil() as u32, true),
                    (((t + 0.9) * samples).ceil() as u32, false),
                ]
            })
            .filter(|(time, _)| *time < 44100)
            .collect();
        for block in [17, 256, 1024, 44100] {
            assert_eq!(render(block), expected);
        }
    }

    #[test]
    fn channel_panic_and_reset_release_only_owned_notes() {
        let mut scheduler = Scheduler::default();
        let pattern = Pattern::default();
        let mut events = Vec::new();
        for channel in [1, 7] {
            assert!(scheduler.consume(attack(channel), 0.));
        }
        scheduler.update(&pattern, Settings::default(), 0., None, 0, |e| {
            events.push(e)
        });
        assert_eq!(events, [attack(1), attack(7)]);
        events.clear();
        assert!(!scheduler.consume(
            Midi::MidiCC {
                timing: 8,
                channel: 7,
                cc: 123,
                value: 0.
            },
            0.01
        ));
        scheduler.update(&pattern, Settings::default(), 0.01, None, 8, |e| {
            events.push(e)
        });
        assert!(matches!(
            events.as_slice(),
            [Midi::NoteOff {
                channel: Channel::Number(7),
                timing: 8,
                ..
            }]
        ));
        scheduler.reset();
        events.clear();
        scheduler.update(&pattern, Settings::default(), 0., None, 0, |e| {
            events.push(e)
        });
        assert!(matches!(
            events.as_slice(),
            [Midi::NoteOff {
                channel: Channel::Number(1),
                ..
            }]
        ));
        assert!(!scheduler.active());
    }

    #[test]
    fn host_seek_stop_and_restart() {
        let mut scheduler = Scheduler::default();
        let pattern = Pattern::default();
        let settings = Settings {
            host_sync: true,
            ..Settings::default()
        };
        scheduler.consume(attack(0), 0.);
        let mut events = Vec::new();
        for host in [Some(0.5), Some(0.), None, Some(4.)] {
            scheduler.update(&pattern, settings, 0., host, 0, |e| events.push(e));
        }
        assert!(matches!(
            events.as_slice(),
            [
                Midi::NoteOn { .. },
                Midi::NoteOff { .. },
                Midi::NoteOn { .. }
            ]
        ));
    }
}
