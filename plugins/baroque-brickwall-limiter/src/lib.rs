// SPDX-License-Identifier: GPL-3.0-only
mod dsp;
mod editor;
use baroque_dsp::history::HistoryMeter;
use baroque_ui::editor as ui;

use dsp::Limiter;
use nice_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
struct Controls {
    #[id = "gain"]
    gain: FloatParam,
    #[id = "ceiling"]
    ceiling: FloatParam,
}

struct BaroqueBrickwallLimiter {
    controls: Arc<Controls>,
    limiter: Limiter,
    display: Arc<ui::Display>,
    meter: HistoryMeter,
    generation: usize,
    rate: u32,
}

impl Default for BaroqueBrickwallLimiter {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
                gain: FloatParam::new(
                    "Input Gain",
                    0.,
                    FloatRange::Linear {
                        min: -24.,
                        max: 24.,
                    },
                )
                .with_unit(" dB"),
                ceiling: FloatParam::new(
                    "Ceiling",
                    20. * dsp::CEILING.log10(),
                    FloatRange::Linear { min: -24., max: 0. },
                )
                .with_unit(" dB"),
            }),
            limiter: Limiter::new(44100.),
            display: Arc::default(),
            meter: HistoryMeter::new(44100),
            generation: 0,
            rate: 44100,
        }
    }
}

impl Plugin for BaroqueBrickwallLimiter {
    const NAME: &'static str = "Baroque Brickwall Limiter";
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
    type Editor = ui::HistoryEditor<Controls>;
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
        ui::create(self.controls.clone(), self.display.clone())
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
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.limiter = Limiter::new(config.sample_rate as f64);
        self.rate = config.sample_rate.round() as u32;
        context.set_latency_samples(self.limiter.latency());
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.display.restart();
        self.limiter.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let [left, right] = buffer.as_slice() {
            let linear = |db: f32| 10f32.powf(db / 20.);
            let gain = linear(self.controls.gain.value());
            let ceiling = linear(self.controls.ceiling.value());
            if let Some(generation) = self.display.active() {
                if generation != self.generation {
                    self.meter = HistoryMeter::new(self.rate);
                    self.generation = generation;
                }
                self.limiter.process_observed(
                    left,
                    right,
                    gain,
                    ceiling,
                    |input, output, scale| {
                        if let Some(record) = self.meter.push(input, output, scale) {
                            self.display.publish(generation, record);
                        }
                    },
                );
            } else {
                self.limiter.process(left, right, gain, ceiling);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for BaroqueBrickwallLimiter {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.brickwall-limiter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Stereo sample-peak limiter based on Matchering Hyrax by Sergree");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Limiter,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for BaroqueBrickwallLimiter {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxBrick01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(BaroqueBrickwallLimiter);
nice_export_vst3!(BaroqueBrickwallLimiter);
