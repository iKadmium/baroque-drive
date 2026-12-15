// SPDX-License-Identifier: GPL-3.0-only
use super::{BaroqueDrive, Controls, Display, Relaxed, spectrum};
use baroque_ui::{AMBER, History, MINT, Plot, VIOLET, editor::begin_frame};
use egui::*;
use nice_plug::{
    context::gui::GuiContext,
    prelude::{FloatParam, Param},
};
use nice_plug_egui::{NiceEguiApp, baseview};
use std::sync::Arc;

pub struct App {
    controls: Arc<Controls>,
    display: Arc<Display>,
    source: Arc<spectrum::Display>,
    history: History,
    spectrum: spectrum::Spectrum,
    generation: usize,
    spectral: bool,
    matched: bool,
    gui: Option<GuiContext>,
    drag: Option<usize>,
}

impl NiceEguiApp for App {
    fn build(
        &mut self,
        _: Context,
        gui: GuiContext,
        _: &mut nice_plug_egui::Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(gui);
        self.display.open();
        self.source.active.store(self.spectral, Relaxed);
        Ok(())
    }
    fn resized(&mut self, _: baseview::WindowSize) {
        self.display.repaint().request_repaint();
    }
    fn editor_closed(&mut self) {
        self.display.close();
        self.source.active.store(false, Relaxed);
        self.finish();
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut nice_plug_egui::Frame) {
        begin_frame(frame);
        let last = self.generation;
        self.display.drain(&mut self.history, &mut self.generation);
        if self.generation != last {
            self.spectrum.reset(&self.source);
        }
        self.layout(ui);
    }
}

impl App {
    pub fn new(plugin: &BaroqueDrive) -> Self {
        Self {
            controls: plugin.controls.clone(),
            display: plugin.display.clone(),
            source: plugin.spectrum.clone(),
            history: History::new(Plot::Drive),
            spectrum: Default::default(),
            generation: 0,
            spectral: false,
            matched: false,
            gui: None,
            drag: None,
        }
    }

    fn layout(&mut self, ui: &mut Ui) {
        let compact = ui.available_height() < 360.;
        let narrow = ui.available_width() < 620.;
        egui::Frame::new()
            .fill(Color32::from_rgb(26, 28, 33))
            .inner_margin(if compact || narrow { 6 } else { 16 })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing =
                    vec2(if narrow { 4. } else { 8. }, if compact { 2. } else { 6. });
                ui.visuals_mut().widgets.noninteractive.fg_stroke.color = Color32::from_gray(225);
                let previous = self.spectral;
                ui.horizontal(|ui| {
                    ui.heading(
                        RichText::new("Baroque Drive")
                            .strong()
                            .size(if compact || narrow { 16. } else { 22. })
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.selectable_value(&mut self.spectral, true, "Spectrum");
                        ui.selectable_value(&mut self.spectral, false, "Dynamics");
                    });
                });
                if previous != self.spectral {
                    self.spectrum.reset(&self.source);
                    self.source.active.store(self.spectral, Relaxed);
                }
                if self.spectral {
                    ui.horizontal(|ui| {
                        for (i, name, color) in [(0, "Input", VIOLET), (1, "Output", MINT)] {
                            if ui
                                .checkbox(
                                    &mut self.spectrum.visible[i],
                                    RichText::new(name).color(color),
                                )
                                .changed()
                            {
                                self.spectrum.levels[i].fill(spectrum::FLOOR);
                            }
                        }
                        ui.checkbox(&mut self.matched, "Match levels")
                            .on_hover_text("Align output to input RMS for display only");
                    });
                    self.spectrum.refresh(&self.source, ui.ctx());
                } else if narrow {
                    ui.horizontal(|ui| self.history.controls(ui));
                    self.history.legend(ui);
                } else {
                    ui.horizontal(|ui| {
                        self.history.legend(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.horizontal(|ui| self.history.controls(ui));
                        });
                    });
                }
                let size = vec2(
                    ui.available_width(),
                    (ui.available_height() - if compact { 75. } else { 94. }).max(74.),
                );
                if self.spectral {
                    self.plot(ui, size);
                } else {
                    self.history.graph_sized(ui, &mut 0., 0., size);
                }
                ui.separator();
                ui.columns(3, |cols| {
                    for (i, col) in cols.iter_mut().enumerate() {
                        self.control(col, i);
                    }
                });
            });
        if !ui.input(|i| i.pointer.primary_down()) {
            self.finish();
        }
    }

    fn plot(&self, ui: &mut Ui, size: Vec2) {
        let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
        let rect = outer.shrink2(vec2(31., 19.));
        let p = ui.painter();
        let gray = Color32::from_gray(180);
        let grid = Stroke::new(1., Color32::from_gray(50));
        let x = |hz: f32| rect.left() + rect.width() * (hz / 20.).log10() / 3.;
        p.rect_filled(rect, 3., Color32::from_rgb(16, 17, 20));
        for i in 0..=4 {
            if rect.height() < 75. && i % 2 != 0 {
                continue;
            }
            let y = rect.top() + rect.height() * i as f32 / 4.;
            p.hline(rect.x_range(), y, grid);
            p.text(
                pos2(rect.left() - 5., y),
                Align2::RIGHT_CENTER,
                format!("{}", -24 * i),
                FontId::monospace(11.),
                gray,
            );
        }
        for (hz, label) in [
            (20., "20"),
            (50., "50"),
            (100., "100"),
            (200., "200"),
            (500., "500"),
            (1000., "1k"),
            (2000., "2k"),
            (5000., "5k"),
            (10000., "10k"),
            (20000., "20k"),
        ] {
            p.vline(x(hz), rect.y_range(), grid);
            p.text(
                pos2(x(hz), rect.bottom() + 4.),
                Align2::CENTER_TOP,
                label,
                FontId::monospace(11.),
                gray,
            );
        }
        let offset = if self.matched {
            self.spectrum.match_db()
        } else {
            0.
        };
        spectrum::draw_spectrum(p, rect, &self.spectrum, [VIOLET, MINT], offset);
        let (enabled, hz) = self.controls.filter();
        if enabled {
            p.vline(x(hz), rect.y_range(), Stroke::new(1.5, AMBER));
            p.text(
                pos2(x(hz), rect.top() - 3.),
                Align2::CENTER_BOTTOM,
                format!("{hz:.0} Hz"),
                FontId::monospace(11.),
                AMBER,
            );
        }
        let mut status = "Frequency (Hz) / Level (dBFS)".to_owned();
        if self.matched {
            status = format!("Display only    Output {offset:+.1} dB (RMS match)");
        }
        ui.label(RichText::new(status).monospace().size(12.));
    }

    fn finish(&mut self) {
        if let Some(i) = self.drag.take() {
            self.gui
                .as_ref()
                .unwrap()
                .param_setter()
                .end_set_parameter(self.param(i));
        }
    }
    fn param(&self, i: usize) -> &FloatParam {
        [
            &self.controls.cutoff,
            &self.controls.gain,
            &self.controls.trim,
        ][i]
    }

    fn control(&mut self, ui: &mut Ui, i: usize) {
        let color = [VIOLET, AMBER, MINT][i];
        let param = self.param(i);
        ui.visuals_mut().selection.bg_fill = color;
        ui.horizontal(|ui| {
            if i == 0 {
                let switch = &self.controls.low_cut;
                let mut enabled = switch.value();
                if ui
                    .checkbox(
                        &mut enabled,
                        RichText::new(switch.name()).strong().color(color),
                    )
                    .changed()
                {
                    let setter = self.gui.as_ref().unwrap().param_setter();
                    setter.begin_set_parameter(switch);
                    setter.set_parameter(switch, enabled);
                    setter.end_set_parameter(switch);
                }
            } else {
                ui.label(RichText::new(param.name()).strong().color(color));
            }
        });
        let mut value = param.value();
        let range = param.preview_plain(0.)..=param.preview_plain(1.);
        ui.spacing_mut().slider_width = (ui.available_width()
            - if ui.available_width() < 150. {
                72.
            } else {
                80.
            })
        .max(36.);
        let slider = Slider::new(&mut value, range)
            .clamping(SliderClamping::Edits)
            .suffix(param.unit())
            .fixed_decimals(if i == 0 { 0 } else { 1 })
            .step_by(if i == 0 { 1. } else { 0.1 })
            .logarithmic(i == 0);
        let response = ui.add(slider);
        if response.double_clicked() {
            value = param.default_plain_value();
        }
        if !response.changed() && !response.double_clicked() {
            return;
        }
        let setter = self.gui.as_ref().unwrap().param_setter();
        if self.drag.is_none() {
            setter.begin_set_parameter(param);
        }
        setter.set_parameter(param, value);
        if response.dragged() {
            self.drag = Some(i);
        } else if self.drag.is_none() {
            setter.end_set_parameter(param);
        }
    }
}

#[test]
fn resize_both_views() {
    let mut app = App::new(&BaroqueDrive::default());
    let ctx = Context::default();
    for spectral in [false, true] {
        app.spectral = spectral;
        for (w, h, scale) in [
            (768., 512., 1.),
            (512., 341., 1.5),
            (384., 256., 2.),
            (1024., 256., 1.),
            (384., 360., 1.),
            (620., 360., 1.25),
            (1280., 850., 2.),
        ] {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            let mut input = RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let out = ctx.run_ui(input, |ui| {
                app.layout(ui);
                assert!(
                    rect.expand(1.).contains_rect(ui.min_rect()),
                    "{spectral} {rect:?} overflowed to {:?}",
                    ui.min_rect()
                );
            });
            let mut labels = Vec::new();
            for shape in out.shapes {
                if let Shape::Text(text) = shape.shape {
                    let bounds = text.visual_bounding_rect().shrink(1.);
                    assert!(
                        rect.expand(1.).contains_rect(bounds),
                        "{rect:?}: {} at {bounds:?}",
                        text.galley.text()
                    );
                    for (other, name) in &labels {
                        assert!(
                            !bounds.intersects(*other),
                            "{rect:?}: {} at {bounds:?} overlaps {name} at {other:?}",
                            text.galley.text()
                        );
                    }
                    labels.push((bounds, text.galley.text().to_owned()));
                }
            }
        }
    }
}

#[cfg(test)]
mod gestures {
    use super::*;
    use nice_plug::{context::gui::GuiContext, prelude::*};
    use std::sync::Mutex;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };

    #[derive(Default, Debug)]
    struct Host {
        begins: AtomicUsize,
        ends: AtomicUsize,
        changes: Mutex<Vec<(ParamPtr, f32)>>,
    }
    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {
            self.begins.fetch_add(1, Relaxed);
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {
            self.ends.fetch_add(1, Relaxed);
        }
        unsafe fn raw_set_parameter_normalized(&self, p: ParamPtr, v: f32) {
            self.changes.lock().unwrap().push((p, v));
        }
        fn get_state(&self) -> PluginState {
            unreachable!()
        }
        fn set_state(&self, _: PluginState) {
            unreachable!()
        }
        fn request_restart(&self) {
            unreachable!()
        }
    }

    #[test]
    fn gain_drag_sends_one_host_gesture() {
        let plugin = BaroqueDrive::default();
        let host = Arc::new(Host::default());
        let mut app = App::new(&plugin);
        app.gui = Some(GuiContext::new(host.clone()));
        let ctx = Context::default();
        let mut frame = |events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(768., 512.))),
                    events,
                    ..Default::default()
                },
                |ui| app.layout(ui),
            )
        };
        let out = frame(vec![]);
        let start = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "30.0" => {
                    Some(t.visual_bounding_rect().left_center() - vec2(32., 0.))
                }
                _ => None,
            })
            .unwrap();
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        let end = start - vec2(32., 0.);
        frame(vec![Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        assert_eq!(host.begins.load(Relaxed), 1);
        assert_eq!(host.ends.load(Relaxed), 1);
        let changes = host.changes.lock().unwrap();
        let (ptr, value) = changes.last().unwrap();
        assert_eq!(*ptr, plugin.controls.gain.as_ptr());
        assert!(*value < 1.);
    }
}
