// SPDX-License-Identifier: GPL-3.0-only
mod editor;
mod engine;
mod roll;
mod scheduler;

use engine::{Pattern, Settings};
use nice_plug::prelude::*;
use scheduler::Scheduler;
use std::sync::Arc;

#[derive(Params)]
struct Controls {
    #[persist = "pattern"]
    state: std::sync::Mutex<roll::State>,
    #[id = "steps"]
    steps: IntParam,
    #[id = "keys"]
    keys: IntParam,
    #[id = "sync"]
    sync: IntParam,
    #[id = "triplet"]
    triplet: BoolParam,
    #[id = "gate"]
    gate: FloatParam,
    #[id = "host"]
    host: BoolParam,
    #[id = "wrap"]
    wrap: BoolParam,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            state: Default::default(),
            steps: IntParam::new("Steps", 16, IntRange::Linear { min: 1, max: 64 }),
            keys: IntParam::new("Keys", 8, IntRange::Linear { min: 1, max: 16 }),
            sync: IntParam::new("Sync", 4, IntRange::Linear { min: 0, max: 6 })
                .with_value_to_string(Arc::new(|v| format!("1/{}", 1 << v)))
                .with_string_to_value(Arc::new(|s| {
                    let n = s.trim().trim_start_matches("1/").parse::<u32>().ok()?;
                    (n.is_power_of_two() && n <= 64).then(|| n.ilog2() as i32)
                })),
            triplet: BoolParam::new("Triplet", false),
            gate: FloatParam::new("Gate", 90., FloatRange::Linear { min: 1., max: 100. })
                .with_unit(" %"),
            host: BoolParam::new("Host sync", false),
            wrap: BoolParam::new("Wrap with octave", true),
        }
    }
}

impl Controls {
    fn settings(&self) -> Settings {
        Settings {
            steps: self.steps.value() as usize,
            lanes: self.keys.value() as usize,
            denominator: 1 << self.sync.value(),
            triplet: self.triplet.value(),
            gate: f64::from(self.gate.value()) / 100.,
            host_sync: self.host.value(),
            wrap: self.wrap.value(),
        }
    }
}

#[derive(Default)]
struct Arpeggiator {
    controls: Arc<Controls>,
    pattern: Pattern,
    revision: u64,
    display: Arc<editor::Display>,
    scheduler: Scheduler,
}

impl Plugin for Arpeggiator {
    const NAME: &'static str = "Baroque Arpeggiator";
    const VENDOR: &'static str = "Baroque FX";
    const URL: &'static str = "https://github.com/iKadmium/baroque-fx";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout::const_default()];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    type Editor = nice_plug_egui::EguiEditor<editor::App>;
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
        baroque_ui::editor::resizable(
            self.display.repaint.clone(),
            editor::App::new(self.controls.clone(), self.display.clone()),
        )
    }
    type SysExMessage = ();
    type BackgroundTask = ();
    fn params(&self) -> Arc<dyn Params> {
        self.controls.clone()
    }

    fn reset(&mut self) {
        self.scheduler.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let tempo = transport
            .tempo
            .filter(|b| b.is_finite() && *b > 0.)
            .unwrap_or(120.);
        let rate = tempo / (60. * f64::from(transport.sample_rate));
        let host = if transport.playing {
            transport.pos_beats()
        } else {
            None
        };
        if let Ok(state) = self.controls.state.try_lock()
            && state.revision != self.revision
        {
            self.pattern.clone_from(&state.pattern);
            self.revision = state.revision;
        }
        let settings = self.controls.settings();
        let mut input = context.next_event();
        let mut offset = 0;
        let frames = buffer.samples() as u32;
        while offset < frames {
            let beat = self.scheduler.beat + f64::from(offset) * rate;
            while let Some(event) = input.filter(|e| e.timing() <= offset) {
                if !self.scheduler.consume(event, beat) {
                    let _ = context.try_send_event(event);
                }
                input = context.next_event();
            }
            let wait = self.scheduler.update(
                &self.pattern,
                settings,
                beat,
                host.map(|h| h + f64::from(offset) * rate),
                offset,
                |e| {
                    let _ = context.try_send_event(e);
                },
            );
            offset = scheduler::advance(
                offset,
                wait,
                rate,
                input.map_or(frames, |e| e.timing().min(frames)),
            );
        }
        self.scheduler.beat += f64::from(frames) * rate;
        self.display.publish(self.scheduler.playhead(
            settings,
            self.scheduler.beat,
            host.map(|v| v + f64::from(frames) * rate),
        ));
        if self.scheduler.active() {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for Arpeggiator {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.arpeggiator";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Polyphonic chord-relative MIDI arpeggiator");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect];
}
impl Vst3Plugin for Arpeggiator {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxArp0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}
nice_export_clap!(Arpeggiator);
nice_export_vst3!(Arpeggiator);
