// SPDX-License-Identifier: GPL-3.0-only
use super::Controls;
use baroque_ui::{
    AMBER, History, MINT, Plot, VIOLET,
    editor::{Display, begin_frame},
};
use egui::*;
use nice_plug::{
    context::gui::GuiContext,
    prelude::{BoolParam, FloatParam, Param},
};
use nice_plug_egui::{NiceEguiApp, baseview};
use std::sync::Arc;

pub struct App {
    controls: Arc<Controls>,
    display: Arc<Display>,
    history: History,
    generation: usize,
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
        Ok(())
    }
    fn resized(&mut self, _: baseview::WindowSize) {
        self.display.repaint().request_repaint();
    }
    fn editor_closed(&mut self) {
        self.display.close();
        self.finish();
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut nice_plug_egui::Frame) {
        begin_frame(frame);
        self.display.drain(&mut self.history, &mut self.generation);
        self.layout(ui);
    }
}
impl App {
    pub fn new(controls: Arc<Controls>, display: Arc<Display>) -> Self {
        Self {
            controls,
            display,
            history: History::new(Plot::Drive),
            generation: 0,
            gui: None,
            drag: None,
        }
    }
    fn param(&self, i: usize) -> &FloatParam {
        let c = &self.controls;
        [
            &c.time,
            &c.feedback,
            &c.wet,
            &c.spread,
            &c.low,
            &c.high,
            &c.duck,
            &c.dry,
        ][i]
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
    fn check(&self, ui: &mut Ui, p: &BoolParam, name: &str, color: Color32) {
        let mut v = p.value();
        if ui
            .checkbox(&mut v, RichText::new(name).strong().color(color))
            .changed()
        {
            let setter = self.gui.as_ref().unwrap().param_setter();
            setter.begin_set_parameter(p);
            setter.set_parameter(p, v);
            setter.end_set_parameter(p);
        }
    }
    fn slider(&mut self, ui: &mut Ui, i: usize) {
        let p = self.param(i);
        let color = [VIOLET, MINT, MINT, VIOLET, VIOLET, VIOLET, AMBER, VIOLET][i];
        match i {
            0 => {
                ui.horizontal(|ui| {
                    let short = ui.available_width() < 110.;
                    ui.label(RichText::new("Time").strong().color(color));
                    self.check(
                        ui,
                        &self.controls.dotted,
                        if short { "Dot" } else { "Dotted" },
                        color,
                    );
                });
            }
            3 => {
                let short = ui.available_width() < 150.;
                self.check(
                    ui,
                    &self.controls.ping,
                    if short {
                        "Ping pong"
                    } else {
                        "Ping pong spread"
                    },
                    color,
                );
            }
            4 => self.check(ui, &self.controls.low_on, p.name(), color),
            5 => self.check(ui, &self.controls.high_on, p.name(), color),
            6 => self.check(ui, &self.controls.duck_on, p.name(), color),
            _ => {
                ui.label(RichText::new(p.name()).strong().color(color));
            }
        }
        let mut v = p.value();
        let hz = i == 4 || i == 5;
        let range = match i {
            0 => 0.0..=5.,
            1 => -60.0..=-0.5,
            2 => -60.0..=0.,
            3 => 0.0..=100.,
            6 => 0.0..=36.,
            7 => super::DRY_OFF..=0.,
            _ => 20.0..=20000.,
        };
        let integer = hz || i == 0 || i == 3;
        ui.visuals_mut().selection.bg_fill = color;
        let small = ui.available_width() < 152.;
        ui.spacing_mut().slider_width = ui.available_width() - if small { 0. } else { 84. };
        let (track, value) = ui
            .horizontal_wrapped(|ui| {
                let slider = Slider::new(&mut v, range.clone())
                    .logarithmic(hz)
                    .show_value(false)
                    .clamping(SliderClamping::Edits)
                    .step_by(if integer { 1. } else { 0.1 });
                let track = ui.add(slider);
                let mut entry = DragValue::new(&mut v)
                    .range(range)
                    .clamp_existing_to_range(false)
                    .fixed_decimals(if integer { 0 } else { 1 })
                    .suffix(p.unit());
                if i == 0 {
                    entry = entry
                        .custom_formatter(|x, _| format!("1/{}", 1 << x.round() as u32))
                        .custom_parser(|s| super::division(s).map(f64::from));
                }
                if i == 7 {
                    entry = entry
                        .custom_formatter(|x, _| super::dry_text(x as f32))
                        .custom_parser(|s| super::parse_dry(s).map(f64::from));
                }
                let value = ui.add(entry);
                (track, value)
            })
            .inner;
        if track.changed() || track.double_clicked() || value.changed() {
            let setter = self.gui.as_ref().unwrap().param_setter();
            if self.drag.is_none() {
                setter.begin_set_parameter(p);
            }
            setter.set_parameter(
                p,
                if track.double_clicked() {
                    p.default_plain_value()
                } else {
                    v
                },
            );
            if track.dragged() || value.dragged() {
                self.drag = Some(i);
            } else if self.drag.is_none() {
                setter.end_set_parameter(p);
            }
        }
    }
    fn layout(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 680. || ui.available_height() < 360.;
        Frame::new()
            .inner_margin(if compact { 6 } else { 18 })
            .fill(Color32::from_rgb(26, 28, 33))
            .show(ui, |ui| {
                if compact {
                    ui.spacing_mut().item_spacing = vec2(4., 1.);
                    ui.spacing_mut().interact_size.y = 16.;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Baroque Delay")
                            .strong()
                            .color(Color32::from_gray(240))
                            .size(if compact { 16. } else { 21. }),
                    );
                    ui.add_space(
                        (ui.available_width() - if compact { 224. } else { 246. }).max(0.),
                    );
                    self.history.controls(ui);
                });
                self.history.legend(ui);
                let height = ui.available_height() - if compact { 136. } else { 124. };
                self.history
                    .graph_sized(ui, &mut 0., 0., vec2(ui.available_width(), height));
                ui.separator();
                for row in 0..2 {
                    ui.columns(4, |cols| {
                        for (j, col) in cols.iter_mut().enumerate() {
                            self.slider(col, [0, 1, 7, 2, 4, 5, 3, 6][row * 4 + j]);
                        }
                    });
                }
            });
        if !ui.input(|i| i.pointer.primary_down()) {
            self.finish();
        }
    }
}
#[test]
fn host_resizes_keep_controls_in_view() {
    let plugin = super::BaroqueDelay::default();
    let mut app = App::new(plugin.controls, plugin.display);
    let ctx = Context::default();
    for live in [false, true] {
        if live {
            for end in 1..=1200 {
                app.history.push(Some(baroque_dsp::history::Record {
                    end,
                    input: 0.7,
                    output: 0.8,
                    reduction: 0.4,
                    ..Default::default()
                }));
            }
        }
        for scale in [1., 1.5, 2.] {
            for (w, h) in [
                (384., 256.),
                (768., 512.),
                (1024., 256.),
                (1280., 850.),
                (680., 360.),
                (512., 341.),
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
                        "{live} {rect:?} overflowed to {:?}",
                        ui.min_rect()
                    );
                });
                let mut labels = Vec::new();
                for shape in out.shapes {
                    if let Shape::Text(text) = shape.shape
                        && !text.galley.text().is_empty()
                    {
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
}
