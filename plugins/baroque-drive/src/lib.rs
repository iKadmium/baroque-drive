// SPDX-License-Identifier: GPL-3.0-only
mod dsp;

use dsp::Drive;
use nice_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
struct Controls {
    #[id = "gain"]
    gain: FloatParam,
    #[id = "output_trim"]
    trim: FloatParam,
}

impl Controls {
    fn db(&self) -> [f32; 2] {
        [self.gain.value(), self.trim.value()]
    }
}

struct BaroqueDrive {
    controls: Arc<Controls>,
    drive: Drive,
}

impl Default for BaroqueDrive {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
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
    type Editor = ();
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
        context.set_latency_samples(self.drive.latency());
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.drive.reset(self.controls.db());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let [left, right] = buffer.as_slice() {
            self.drive.process(left, right, self.controls.db());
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
