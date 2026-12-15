// SPDX-License-Identifier: GPL-3.0-only
use super::spectrum::{FLOOR, Spectrum};
use super::{Analyzer, Controls, Profile, Relaxed};
use baroque_ui::{AMBER, MINT, VIOLET};
use egui::*;
use nice_plug::context::gui::GuiContext;
use nice_plug_egui::*;
use std::{path::PathBuf, sync::Arc, thread::JoinHandle, time::Duration};

type LoadResult = Result<Option<(String, Profile)>, String>;

fn choose_reference() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose Matching EQ reference")
        .add_filter("Audio", &["wav", "flac", "mp3", "ogg", "aif", "aiff"])
        .pick_file()
}

fn start_load() -> Result<JoinHandle<LoadResult>, String> {
    // On Windows the modal shell dialog pumps messages. Running it inside
    // egui's frame callback can re-enter the host window procedure. Give it
    // a separate COM apartment. Cocoa needs its picker on the UI thread.
    #[cfg(not(windows))]
    let path = choose_reference();
    std::thread::Builder::new()
        .name("Matching EQ reference".into())
        .spawn(move || {
            #[cfg(windows)]
            let path = choose_reference();
            let Some(path) = path else { return Ok(None) };
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            crate::file::read(&path).map(|p| Some((name, p)))
        })
        .map_err(|e| e.to_string())
}

pub struct App {
    spectrum: Spectrum,
    controls: Arc<Controls>,
    gui: Option<GuiContext>,
    loading: Option<JoinHandle<LoadResult>>,
    error: String,
}

// Keep the library loaded until the picker and decoder have returned.
impl Drop for App {
    fn drop(&mut self) {
        if let Some(job) = self.loading.take() {
            let _ = job.join();
        }
    }
}

pub fn create(controls: Arc<Controls>) -> Option<EguiEditor<App>> {
    baroque_ui::editor::resizable(
        controls.display.repaint.clone(),
        App {
            spectrum: Default::default(),
            controls,
            gui: None,
            loading: None,
            error: String::new(),
        },
    )
}

impl NiceEguiApp for App {
    fn build(
        &mut self,
        _: Context,
        gui: GuiContext,
        _: &mut nice_plug_egui::Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(gui);
        self.controls
            .display
            .active
            .store(self.spectrum.visible.contains(&true), Relaxed);
        self.controls.display.repaint.request_repaint();
        Ok(())
    }
    fn resized(&mut self, _: baseview::WindowSize) {
        self.controls.display.repaint.request_repaint();
    }
    fn editor_closed(&mut self) {
        self.controls.display.active.store(false, Relaxed);
        self.spectrum.clear();
        self.gui = None
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut nice_plug_egui::Frame) {
        baroque_ui::editor::begin_frame(frame);
        self.layout(ui);
    }
}

impl App {
    fn layout(&mut self, ui: &mut Ui) {
        let compact = ui.available_height() < 360. || ui.available_width() < 560.;
        egui::Frame::new()
            .fill(Color32::from_rgb(26, 28, 33))
            .inner_margin(if compact { 6 } else { 16 })
            .show(ui, |ui| self.content(ui, compact));
    }
    fn content(&mut self, ui: &mut Ui, compact: bool) {
        let c = &self.controls;
        if self.loading.as_ref().is_some_and(|j| j.is_finished()) {
            match self
                .loading
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Decoder failed".into()))
            {
                Ok(None) => {}
                Ok(Some((name, p))) => {
                    let mut state = c.state.lock().unwrap();
                    state.reference = Some(p);
                    state.name = name;
                    state.update();
                }
                Err(e) => self.error = e,
            }
        }
        ui.spacing_mut().item_spacing = if compact { vec2(5., 2.) } else { vec2(8., 6.) };
        ui.visuals_mut().widgets.noninteractive.fg_stroke.color = Color32::from_gray(215);
        let narrow = ui.available_width() < 480.;
        let credit = "Adapted from Matchering by Sergree";
        ui.horizontal(|ui| {
            ui.heading(
                RichText::new("Baroque Matching EQ")
                    .strong()
                    .size(if compact { 16. } else { 22. })
                    .color(Color32::WHITE),
            );
            if !narrow {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(credit);
                });
            }
        });
        let action = |text| {
            Button::new(text).min_size(vec2(
                if compact { 130. } else { 148. },
                if compact { 20. } else { 25. },
            ))
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.loading.is_none(), action("Choose reference…"))
                .clicked()
            {
                self.error.clear();
                match start_load() {
                    Ok(job) => self.loading = Some(job),
                    Err(e) => self.error = e,
                }
            }
            if self.loading.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
                ui.label("Loading reference…");
            } else {
                let name = c.state.lock().unwrap().name.clone();
                ui.add(
                    Label::new(if name.is_empty() {
                        "Select a mono or stereo file".into()
                    } else {
                        name
                    })
                    .truncate(),
                );
            }
        });
        ui.horizontal(|ui| {
            let frames = c.capture.lock().unwrap().as_ref().map(|a| a.frames);
            let rate = c.rate.load(Relaxed) as f32;
            if let Some(n) = frames {
                if ui.add(action("Stop & match")).clicked() {
                    let analyzer = c.capture.lock().unwrap().take().unwrap();
                    match analyzer.profile() {
                        Ok(p) => {
                            let mut state = c.state.lock().unwrap();
                            state.target = Some(p);
                            state.update();
                        }
                        Err(e) => self.error = e,
                    }
                }
                ui.colored_label(MINT, format!("Capturing input   {:.1} s", n as f32 / rate));
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            } else {
                if ui.add(action("Capture input")).clicked() {
                    self.error.clear();
                    *c.capture.lock().unwrap() = Some(Analyzer::new(rate));
                }
                let state = c.state.lock().unwrap();
                ui.label(if state.curve.is_some() {
                    RichText::new("Match active").color(MINT).strong()
                } else if state.target.is_some() {
                    "Input captured".into()
                } else if compact {
                    "Play audio while capturing".into()
                } else {
                    "Play a representative section while capturing".into()
                });
            }
        });
        if !self.error.is_empty() {
            ui.add(Label::new(RichText::new(&self.error).color(baroque_ui::AMBER)).truncate())
                .on_hover_text(&self.error);
        }
        ui.horizontal(|ui| {
            ui.colored_label(MID, "Mid");
            ui.colored_label(SIDE, "Side");
            ui.weak("dB");
            ui.add_space(if compact { 6. } else { 22. });
            for (i, (name, color)) in [("Input", INPUT), ("Output", OUTPUT)]
                .into_iter()
                .enumerate()
            {
                if ui
                    .checkbox(
                        &mut self.spectrum.visible[i],
                        RichText::new(name).color(color),
                    )
                    .changed()
                {
                    self.spectrum.levels[i].fill(FLOOR);
                    c.display
                        .active
                        .store(self.spectrum.visible.contains(&true), Relaxed);
                }
            }
            ui.weak("dBFS");
        });
        self.spectrum.refresh(&c.display, ui.ctx());
        let curve = c.state.lock().unwrap().curve.clone();
        graph(ui, curve.as_ref(), compact, &self.spectrum);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Wetness").strong().color(MINT));
            if narrow {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(credit);
                });
            }
        });
        ui.visuals_mut().selection.bg_fill = MINT;
        ui.horizontal(|ui| {
            let mut value = c.wet.value();
            ui.spacing_mut().slider_width = (ui.available_width() - 88.).max(48.);
            let response = ui.add(
                Slider::new(&mut value, 0.0..=100.)
                    .clamping(SliderClamping::Edits)
                    .suffix(" %")
                    .fixed_decimals(1),
            );
            if response.changed() {
                let setter = self.gui.as_ref().unwrap().param_setter();
                setter.begin_set_parameter(&c.wet);
                setter.set_parameter(&c.wet, value);
                setter.end_set_parameter(&c.wet);
            }
        });
    }
}

const INPUT: Color32 = VIOLET;
const OUTPUT: Color32 = MINT;
const MID: Color32 = AMBER;
const SIDE: Color32 = Color32::from_rgb(108, 183, 255);

fn graph(ui: &mut Ui, curve: Option<&Profile>, compact: bool, spectrum: &Spectrum) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            (ui.available_height() - if compact { 57. } else { 76. }).max(66.),
        ),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let plot = rect.shrink2(vec2(if rect.width() < 500. { 30. } else { 46. }, 18.));
    painter.rect_filled(plot, 3., Color32::from_rgb(16, 17, 20));
    let gray = Color32::from_gray(180);
    let detailed = plot.height() >= 100.;
    let grid = Stroke::new(1., Color32::from_gray(50));
    for db in [-12, -6, 0, 6, 12] {
        if !detailed && (db == 6 || db == -6) {
            continue;
        }
        let y = plot.center().y - db as f32 * plot.height() / 24.;
        painter.hline(plot.x_range(), y, grid);
        painter.text(
            pos2(plot.left() - 6., y),
            Align2::RIGHT_CENTER,
            db.to_string(),
            FontId::monospace(11.),
            gray,
        );
    }
    for hz in [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000] {
        let x = plot.left() + plot.width() * (hz as f32 / 20.).log10() / 3.;
        painter.vline(x, plot.y_range(), grid);
        painter.text(
            pos2(x, plot.bottom() + 4.),
            Align2::CENTER_TOP,
            if hz >= 1000 {
                format!("{}k", hz / 1000)
            } else {
                hz.to_string()
            },
            FontId::monospace(11.),
            gray,
        );
    }
    if spectrum.visible.contains(&true) {
        for db in [0, -24, -48, -72, -96] {
            if !detailed && (db == -24 || db == -72) {
                continue;
            }
            let y = plot.top() + plot.height() * db as f32 / FLOOR;
            painter.text(
                pos2(plot.right() + 5., y),
                Align2::LEFT_CENTER,
                db.to_string(),
                FontId::monospace(11.),
                gray,
            );
        }
        super::spectrum::draw_spectrum(&painter, plot, spectrum, [INPUT, OUTPUT], 0.);
    }
    if let Some(p) = curve {
        for (band, color) in p.bands.iter().zip([MID, SIDE]) {
            let points = band
                .iter()
                .enumerate()
                .filter_map(|(i, v)| {
                    let hz = i as f32 * p.rate / crate::dsp::N as f32;
                    (20.0..=20000.).contains(&hz).then(|| {
                        pos2(
                            plot.left() + plot.width() * (hz / 20.).log10() / 3.,
                            plot.center().y - plot.height() * 20. * v.log10() / 24.,
                        )
                    })
                })
                .collect();
            painter.add(Shape::line(points, Stroke::new(1.7, color)));
        }
    }
}

#[test]
fn host_resizes_fit_and_idle_repaints_stop() {
    let plugin = super::BaroqueMatchingEq::default();
    let mut app = App {
        controls: plugin.controls,
        gui: None,
        spectrum: Default::default(),
        loading: None,
        error: String::new(),
    };
    let ctx = Context::default();
    for (w, h, scale) in [
        (768., 512., 1.),
        (512., 341., 1.5),
        (384., 256., 2.),
        (1024., 256., 1.),
        (480., 420., 1.),
        (512., 360., 1.25),
        (1280., 800., 2.),
        (560., 360., 1.),
        (1024., 700., 1.),
    ] {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        for frame in 0..5 {
            let mut input = RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let output = ctx.run_ui(input, |ui| {
                app.layout(ui);
                assert!(
                    rect.expand(1.).contains_rect(ui.min_rect()),
                    "{rect:?} overflowed to {:?}",
                    ui.min_rect()
                );
            });
            if frame == 4 {
                let mut labels = Vec::new();
                for shape in output.shapes {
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
                                "{rect:?}: {} overlaps {name}",
                                text.galley.text()
                            );
                        }
                        labels.push((bounds, text.galley.text().to_owned()));
                    }
                }
                assert_eq!(
                    output.viewport_output[&ViewportId::ROOT].repaint_delay,
                    Duration::MAX
                );
            }
        }
    }
}
