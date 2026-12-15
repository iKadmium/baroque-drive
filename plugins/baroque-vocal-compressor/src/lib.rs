// SPDX-License-Identifier: GPL-3.0-only
mod dsp;
mod editor;
use baroque_ui::editor as ui;

use dsp::Compressor;
use nice_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
struct Controls {
    #[id = "gate"]
    gate: FloatParam,
    #[id = "compression"]
    compression: FloatParam,
    #[id = "gain"]
    gain: FloatParam,
}

impl Controls {
    fn db(&self) -> [f32; 3] {
        [
            self.gate.value(),
            self.compression.value(),
            self.gain.value(),
        ]
    }
}

struct BaroqueVocalCompressor {
    controls: Arc<Controls>,
    compressor: Compressor,
    display: Arc<ui::Display>,
    meter: dsp::VocalMeter,
    generation: usize,
    rate: u32,
}

impl Default for BaroqueVocalCompressor {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
                gate: FloatParam::new("Gate", -80., FloatRange::Linear { min: -80., max: 0. })
                    .with_unit(" dB"),
                compression: FloatParam::new(
                    "Compression",
                    0.,
                    FloatRange::Linear { min: -36., max: 0. },
                )
                .with_unit(" dB"),
                gain: FloatParam::new("Gain", 0., FloatRange::Linear { min: -36., max: 0. })
                    .with_unit(" dB"),
            }),
            compressor: Compressor::new(44100.),
            display: Arc::default(),
            meter: dsp::VocalMeter::new(44100),
            generation: 0,
            rate: 44100,
        }
    }
}

impl Plugin for BaroqueVocalCompressor {
    const NAME: &'static str = "Baroque Vocal Compressor";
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
        self.compressor = Compressor::new(config.sample_rate as f64);
        self.rate = config.sample_rate.round() as u32;
        context.set_latency_samples(dsp::LATENCY as u32);
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.display.restart();
        self.compressor.reset(self.controls.db());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let [left, right] = buffer.as_slice() {
            let db = self.controls.db();
            if let Some(generation) = self.display.active() {
                if self.generation != generation {
                    self.meter = dsp::VocalMeter::new(self.rate);
                    self.generation = generation;
                }
                self.compressor
                    .process_observed(left, right, db, |input, output, gain| {
                        if let Some(record) = self.meter.push(input, output, gain) {
                            self.display.publish(generation, record);
                        }
                    });
            } else {
                self.compressor.process(left, right, db);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for BaroqueVocalCompressor {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.compressor";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Vocal compressor");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Compressor,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for BaroqueVocalCompressor {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxVocal01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(BaroqueVocalCompressor);
nice_export_vst3!(BaroqueVocalCompressor);
