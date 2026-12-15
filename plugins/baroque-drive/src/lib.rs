// SPDX-License-Identifier: GPL-3.0-only
mod dsp;
mod editor;
use baroque_dsp::history::HistoryMeter;
use baroque_ui::{editor::Display, spectrum};
use std::sync::atomic::Ordering::Relaxed;

use dsp::Drive;
use nice_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
struct Controls {
    #[id = "gain"]
    gain: FloatParam,
    #[id = "output_trim"]
    trim: FloatParam,
    #[id = "low_cut"]
    low_cut: BoolParam,
    #[id = "low_cut_hz"]
    cutoff: FloatParam,
}

impl Controls {
    fn filter(&self) -> (bool, f32) {
        (self.low_cut.value(), self.cutoff.value())
    }

    fn db(&self) -> [f32; 2] {
        [self.gain.value(), self.trim.value()]
    }
}

struct BaroqueDrive {
    controls: Arc<Controls>,
    drive: Drive,
    display: Arc<Display>,
    spectrum: Arc<spectrum::Display>,
    tap: spectrum::Tap,
    meter: HistoryMeter,
    generation: usize,
    analyzing: bool,
    rate: f32,
}

impl Default for BaroqueDrive {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
                low_cut: BoolParam::new("Low Cut", false),
                cutoff: FloatParam::new(
                    "Low Cut Frequency",
                    400.,
                    FloatRange::Skewed {
                        min: 20.,
                        max: 1000.,
                        factor: FloatRange::skew_factor(-1.),
                    },
                )
                .with_value_to_string(Arc::new(|hz| format!("{hz:.0}")))
                .with_unit(" Hz"),
                gain: FloatParam::new(
                    "Gain",
                    30.,
                    FloatRange::Linear {
                        min: -30.,
                        max: 30.,
                    },
                )
                .with_unit(" dB"),
                trim: FloatParam::new(
                    "Output Trim",
                    0.,
                    FloatRange::Linear {
                        min: -18.,
                        max: 18.,
                    },
                )
                .with_unit(" dB"),
            }),
            drive: Drive::new(44100.),
            display: Arc::default(),
            spectrum: Arc::default(),
            tap: Default::default(),
            meter: HistoryMeter::new(44100),
            generation: 0,
            analyzing: false,
            rate: 44100.,
        }
    }
}

impl Plugin for BaroqueDrive {
    const NAME: &'static str = "Baroque Drive";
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
        baroque_ui::editor::resizable(self.display.repaint(), editor::App::new(self))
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
        self.drive = Drive::new(config.sample_rate as f64);
        self.rate = config.sample_rate;
        context.set_latency_samples(self.drive.latency());
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.display.restart();
        self.drive.reset(self.controls.db(), self.controls.filter());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let [left, right] = buffer.as_slice() {
            let active = self.display.active();
            let analyze = active.is_some() && self.spectrum.active.load(Relaxed);
            if let Some(epoch) = active
                && epoch != self.generation
            {
                self.generation = epoch;
                self.meter = HistoryMeter::new(self.rate.round() as u32);
                self.analyzing = false;
            }
            if analyze && !self.analyzing {
                self.tap.reset();
            }
            self.analyzing = analyze;
            self.drive.process(
                left,
                right,
                self.controls.db(),
                self.controls.filter(),
                |dry, out, gain| {
                    if let Some(epoch) = active {
                        if let Some(record) = self.meter.push(dry, out, gain) {
                            self.display.publish(epoch, record);
                        }
                        if analyze {
                            self.tap.push(&self.spectrum, self.rate, dry, out);
                        }
                    }
                },
            );
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for BaroqueDrive {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.drive";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Vocal distortion");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for BaroqueDrive {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxDrive01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(BaroqueDrive);
nice_export_vst3!(BaroqueDrive);
