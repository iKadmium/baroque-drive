// SPDX-License-Identifier: GPL-3.0-only
mod dsp;
mod editor;
mod file;
mod spectrum;
#[cfg(test)]
mod tests;
use dsp::{Analyzer, Engine, Profile};
use nice_plug::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

fn revision() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Relaxed)
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    name: String,
    reference: Option<Profile>,
    target: Option<Profile>,
    curve: Option<Profile>,
    #[serde(skip, default = "revision")]
    revision: usize,
}
impl State {
    fn update(&mut self) {
        self.curve = self
            .reference
            .as_ref()
            .zip(self.target.as_ref())
            .map(|(a, b)| dsp::match_eq(a, b));
        self.revision = revision();
    }
}
#[derive(Params)]
struct Controls {
    #[id = "wet"]
    wet: FloatParam,
    #[persist = "match"]
    state: Mutex<State>,
    capture: Mutex<Option<Analyzer>>,
    rate: AtomicUsize,
    display: spectrum::Display,
}
struct BaroqueMatchingEq {
    controls: Arc<Controls>,
    engine: Engine,
    tap: spectrum::Tap,
    revision: usize,
}
impl Default for BaroqueMatchingEq {
    fn default() -> Self {
        Self {
            controls: Arc::new(Controls {
                wet: FloatParam::new("Wetness", 100., FloatRange::Linear { min: 0., max: 100. })
                    .with_unit(" %")
                    .with_smoother(SmoothingStyle::Linear(20.)),
                state: Mutex::default(),
                capture: Mutex::default(),
                rate: 44100.into(),
                display: Default::default(),
            }),
            engine: Engine::new(44100.),
            tap: Default::default(),
            revision: usize::MAX,
        }
    }
}
impl Plugin for BaroqueMatchingEq {
    const NAME: &'static str = "Baroque Matching EQ";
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
        editor::create(self.controls.clone())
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
        self.engine = Engine::new(config.sample_rate);
        self.tap.reset();
        self.engine.set_filter(None);
        self.controls
            .rate
            .store(config.sample_rate.round() as usize, Relaxed);
        self.revision = usize::MAX;
        context.set_latency_samples(dsp::LATENCY as u32);
        true
    }
    fn reset(&mut self) {
        self.tap.reset();
        self.engine.reset()
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if let Ok(state) = self.controls.state.try_lock()
            && state.revision != self.revision
        {
            self.engine.set_filter(state.curve.as_ref());
            self.revision = state.revision;
        }
        if let [left, right] = buffer.as_slice() {
            if let Ok(mut capture) = self.controls.capture.try_lock()
                && let Some(analyzer) = capture.as_mut()
            {
                analyzer.capture(self.engine.rate, left, right);
            }
            let display = &self.controls.display;
            let visible = display.active.load(Relaxed);
            if !visible {
                self.tap.reset()
            }
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let input = self.engine.delayed_input();
                [*l, *r] = self
                    .engine
                    .tick(*l, *r, self.controls.wet.smoothed.next() * 0.01);
                if visible {
                    self.tap.push(display, self.engine.rate, input, [*l, *r]);
                }
            }
        }
        ProcessStatus::Tail((dsp::N * 2) as u32)
    }
}
impl ClapPlugin for BaroqueMatchingEq {
    const CLAP_ID: &'static str = "io.github.ikadmium.baroque-fx.matching-eq";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Mid/side matching EQ adapted from Matchering by Sergree");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for BaroqueMatchingEq {
    const VST3_CLASS_ID: [u8; 16] = *b"BaroqueFxMatch01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(BaroqueMatchingEq);
nice_export_vst3!(BaroqueMatchingEq);
