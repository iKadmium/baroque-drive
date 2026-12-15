// SPDX-License-Identifier: GPL-3.0-only
mod dsp;
mod editor;
use baroque_dsp::history::HistoryMeter;
use baroque_ui::editor as ui;

use dsp::Delay;
use nice_plug::prelude::*;
use std::sync::Arc;

// Keep the host parameter finite while reserving the bottom stop for silence.
const DRY_OFF: f32 = -90.;
fn dry_text(db: f32) -> String {
    if db <= DRY_OFF {
        "-inf".into()
    } else {
        format!("{db:.1}")
    }
}
fn parse_dry(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches("dB").trim();
    if text.eq_ignore_ascii_case("-inf") {
        Some(DRY_OFF)
    } else {
        text.parse::<f32>().ok().filter(|v| v.is_finite())
    }
}
fn division(s: &str) -> Option<f32> {
    let n = s.trim().trim_start_matches("1/").parse::<u32>().ok()?;
    (n.is_power_of_two() && n <= 32).then(|| n.ilog2() as f32)
}
fn db(name: &str, value: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, value, FloatRange::Linear { min, max }).with_unit(" dB")
}
fn hz(name: &str, value: f32) -> FloatParam {
    FloatParam::new(
        name,
        value,
        FloatRange::Skewed {
            min: 20.,
            max: 20000.,
            factor: FloatRange::skew_factor(-2.),
        },
    )
    .with_unit(" Hz")
}
#[derive(Params)]
struct Controls {
    #[id = "time"]
    time: FloatParam,
    #[id = "dotted"]
    dotted: BoolParam,
    #[id = "feedback"]
    feedback: FloatParam,
    #[id = "wet"]
    wet: FloatParam,
    #[id = "dry"]
    dry: FloatParam,
    #[id = "high"]
    high: FloatParam,
    #[id = "high_on"]
    high_on: BoolParam,
    #[id = "low"]
    low: FloatParam,
    #[id = "low_on"]
    low_on: BoolParam,
    #[id = "ping"]
    ping: BoolParam,
    #[id = "spread"]
    spread: FloatParam,
    #[id = "duck_on"]
    duck_on: BoolParam,
    #[id = "duck"]
    duck: FloatParam,
}

struct BaroqueDelay {
    controls: Arc<Controls>,
    delay: Delay,
    display: Arc<ui::Display>,
    meter: HistoryMeter,
    generation: usize,
    rate: u32,
}

impl Default for BaroqueDelay {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
                time: FloatParam::new("Time", 3., FloatRange::Linear { min: 0., max: 5. })
                    .with_step_size(1.)
                    .with_value_to_string(Arc::new(|x| format!("1/{}", 1 << x.round() as u32)))
                    .with_string_to_value(Arc::new(division)),
                dotted: BoolParam::new("Dotted", false),
                feedback: db("Feedback", -6., -60., -0.5),
                dry: db("Dry", DRY_OFF, DRY_OFF, 0.)
                    .with_value_to_string(Arc::new(dry_text))
                    .with_string_to_value(Arc::new(parse_dry)),
                wet: db("Wet", -6., -60., 0.),
                high: hz("High cut", 3000.),
                high_on: BoolParam::new("Enable high cut", true),
                low: hz("Low cut", 500.),
                low_on: BoolParam::new("Enable low cut", true),
                ping: BoolParam::new("Ping pong", false),
                spread: FloatParam::new("Spread", 100., FloatRange::Linear { min: 0., max: 100. })
                    .with_unit(" %"),
                duck_on: BoolParam::new("Enable duck", true),
                duck: db("Duck", 12., 0., 36.),
            }),
            delay: Delay::new(44100.),
            display: Arc::default(),
            meter: HistoryMeter::new(44100),
            generation: 0,
            rate: 44100,
        }
    }
}

impl Plugin for BaroqueDelay {
    const NAME: &'static str = "Baroque Delay";
    const VENDOR: &'static str = "Baroque FX";
    const URL: &'static str = "https://github.com/iKadmium/baroque-fx";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    type Editor = nice_plug_egui::EguiEditor<editor::App>;
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
        ui::resizable(
            self.display.repaint(),
            editor::App::new(self.controls.clone(), self.display.clone()),
        )
    }
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.controls.clone()
    }

    fn activate(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        _: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.delay = Delay::new(config.sample_rate);
        self.rate = config.sample_rate.round() as u32;

        self.reset();
        true
    }

    fn reset(&mut self) {
        self.display.restart();
        self.delay.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let [left, right] = buffer.as_slice() {
            let c = &self.controls;
            self.delay.configure(dsp::Settings {
                tempo: context.transport().tempo.unwrap_or(120.) as f32,
                division: c.time.value().round() as u32,
                dotted: c.dotted.value(),
                feedback: c.feedback.value(),
                wet: c.wet.value(),
                dry: if c.dry.value() <= DRY_OFF {
                    f32::NEG_INFINITY
                } else {
                    c.dry.value()
                },
                high: c.high_on.value().then(|| c.high.value()),
                low: c.low_on.value().then(|| c.low.value()),
                spread: c.ping.value().then(|| c.spread.value() / 100.),
                duck: if c.duck_on.value() {
                    c.duck.value()
                } else {
                    0.
                },
            });
            let active = self.display.active();
            if let Some(generation) = active
                && generation != self.generation
            {
                self.meter = HistoryMeter::new(self.rate);
                self.generation = generation;
            }

            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let input = [*l, *r];
                let (output, scale) = self.delay.tick(input);
                [*l, *r] = output;
                if let Some(generation) = active
                    && let Some(record) = self.meter.push(input, output, scale)
                {
                    self.display.publish(generation, record);
                }
            }
        }
        ProcessStatus::Tail(self.delay.tail())
    }
}

impl ClapPlugin for BaroqueDelay {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.delay";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Tempo-synced stereo delay with ducking");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Delay,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for BaroqueDelay {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxDelay01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

nice_export_clap!(BaroqueDelay);
nice_export_vst3!(BaroqueDelay);
