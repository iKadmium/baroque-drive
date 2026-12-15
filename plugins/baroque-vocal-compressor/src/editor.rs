// SPDX-License-Identifier: GPL-3.0-only
use super::Controls;
use baroque_dsp::history::Record;
use baroque_ui::{AMBER, History, MINT, VIOLET};
use crossbeam_queue::ArrayQueue;
use egui::*;
use nice_plug::{
    context::gui::GuiContext,
    editor::{SizeConstraints, dpi::LogicalSize},
    prelude::*,
};
use nice_plug_egui::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};

pub struct Display {
    repaint: RepaintNotifier,
    open: AtomicBool,
    generation: AtomicUsize,
    queue: ArrayQueue<(usize, Record, usize)>,
    lost: AtomicUsize,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            open: false.into(),
            repaint: RepaintNotifier::new(),
            generation: 1.into(),
            queue: ArrayQueue::new(512),
            lost: 0.into(),
        }
    }
}
impl Display {
    pub fn restart(&self) {
        self.generation.fetch_add(1, Relaxed);
        self.lost.store(0, Relaxed);
        self.repaint.request_repaint();
    }
    pub fn active(&self) -> Option<usize> {
        self.open
            .load(Relaxed)
            .then(|| self.generation.load(Relaxed))
    }
    pub fn publish(&self, generation: usize, r: Record) {
        let lost = self.lost.load(Relaxed);
        if self.queue.push((generation, r, lost)).is_err() {
            self.lost.store((lost + 1).min(6000), Relaxed);
        } else {
            self.lost.store(0, Relaxed);
            self.repaint.request_repaint();
        }
    }
}

pub struct App {
    controls: Arc<Controls>,
    display: Arc<Display>,
    gui: Option<GuiContext>,
    history: History,
    generation: usize,
    dragging: Option<usize>,
}
pub fn create(controls: Arc<Controls>, display: Arc<Display>) -> Option<EguiEditor<App>> {
    // Windows hosts query physical dimensions before the editor knows the monitor DPI.
    #[cfg(target_os = "windows")]
    let initial = nice_plug::editor::dpi::PhysicalSize::new(768u32, 512u32);
    #[cfg(not(target_os = "windows"))]
    let initial = LogicalSize::new(768., 512.);
    let hint = ResizeHint {
        size_constraints: SizeConstraints::Logical {
            min_size: Some(LogicalSize::new(384., 256.)),
            max_size: None,
        },
        ..ResizeHint::RESIZABLE
    };
    create_egui_editor(
        EguiEditorState::from_size(initial, 1.),
        display.repaint.clone(),
        EguiNiceSettings::new()
            .with_resize_hint(hint)
            .with_repaint_poll_interval(std::time::Duration::from_millis(17)),
        App {
            controls,
            display,
            gui: None,
            history: History::default(),
            generation: 0,
            dragging: None,
        },
    )
}

impl App {
    fn param(&self, i: usize) -> &FloatParam {
        [
            &self.controls.gate,
            &self.controls.compression,
            &self.controls.gain,
        ][i]
    }
    fn finish(&mut self) {
        if let Some(i) = self.dragging.take() {
            self.gui
                .as_ref()
                .unwrap()
                .param_setter()
                .end_set_parameter(self.param(i));
        }
    }
    fn edit(&mut self, i: usize, r: Response, value: f32) {
        if !r.changed() && !r.double_clicked() {
            return;
        }
        let setter = self.gui.as_ref().unwrap().param_setter();
        let param = self.param(i);
        if self.dragging.is_none() {
            setter.begin_set_parameter(param);
        }
        setter.set_parameter(
            param,
            if r.double_clicked() {
                param.default_plain_value()
            } else {
                value
            },
        );
        if r.dragged() {
            self.dragging = Some(i);
        } else if self.dragging.is_none() {
            setter.end_set_parameter(param);
        }
    }
    fn drain(&mut self) {
        let generation = self.display.generation.load(Relaxed);
        if self.generation != generation {
            self.generation = generation;
            self.history.clear();
        }
        for _ in 0..self.display.queue.capacity() {
            let Some((epoch, r, gaps)) = self.display.queue.pop() else {
                break;
            };
            if generation == epoch {
                for _ in 0..gaps {
                    self.history.push(None);
                }
                self.history.push(Some(r));
            }
        }
    }
}
impl NiceEguiApp for App {
    fn build(
        &mut self,
        _: Context,
        gui: GuiContext,
        _: &mut nice_plug_egui::Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(gui);
        self.display.restart();
        self.display.open.store(true, Relaxed);
        Ok(())
    }
    fn resized(&mut self, _: baseview::WindowSize) {
        self.display.repaint.request_repaint();
    }
    fn editor_closed(&mut self) {
        self.display.open.store(false, Relaxed);
        self.finish();
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut nice_plug_egui::Frame) {
        self.drain();
        self.layout(ui);
    }
}
impl App {
    fn layout(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 560. || ui.available_height() < 360.;
        let narrow = ui.available_width() < 480.;
        let bounds = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(bounds, 0., Color32::from_rgb(26, 28, 33));

        egui::Frame::new()
            .fill(Color32::from_rgb(26, 28, 33))
            .inner_margin(if compact { 6 } else { 18 })
            .show(ui, |ui| {
                ui.visuals_mut().widgets.noninteractive.fg_stroke.color = Color32::from_gray(215);
                if compact {
                    ui.spacing_mut().item_spacing.x = 4.;
                }
                ui.horizontal(|ui| {
                    ui.heading(
                        RichText::new(if narrow {
                            "Vocal Compressor"
                        } else {
                            "Baroque Vocal Compressor"
                        })
                        .strong()
                        .color(Color32::from_gray(240))
                        .size(if narrow {
                            15.
                        } else if compact {
                            17.
                        } else {
                            21.
                        }),
                    );
                    ui.add_space(
                        (ui.available_width() - if compact { 222. } else { 238. }).max(0.),
                    );
                    self.history.controls(ui);
                });
                ui.add_space(if compact { 2. } else { 12. });
                self.history.legend(ui);
                let mut gate = self.controls.gate.value();
                let r = self.history.graph(ui, &mut gate);
                self.edit(0, r, gate);
                ui.add_space(6.);
                ui.separator();
                ui.columns(3, |columns| {
                    for (i, col) in columns.iter_mut().enumerate() {
                        let param = self.param(i);
                        let color = [VIOLET, AMBER, MINT][i];
                        col.label(RichText::new(param.name()).strong().color(color));
                        let range = [-80.0..=0.0, 0.0..=-36.0, -36.0..=0.0][i].clone();
                        // The host may echo a graph edit only on the next audio block.
                        let mut value = if i == 0 { gate } else { param.value() };
                        col.spacing_mut().slider_width =
                            (col.available_width() - if narrow { 70. } else { 80. }).max(36.);
                        col.visuals_mut().selection.bg_fill = color;
                        let r = col.add(
                            Slider::new(&mut value, range)
                                // Never send automation just to round a displayed value.
                                .clamping(SliderClamping::Edits)
                                .suffix(" dB")
                                .fixed_decimals(1)
                                .step_by(0.1),
                        );
                        self.edit(i, r, value);
                    }
                });
            });
        if !ui.input(|i| i.pointer.primary_down()) {
            self.finish();
        }
    }
}

#[test]
fn overflow_reports_gap_and_reset_starts_new_history() {
    let display = Display::default();
    assert_eq!(display.active(), None);
    display.open.store(true, Relaxed);
    let generation = display.active().unwrap();
    for _ in 0..display.queue.capacity() + 3 {
        display.publish(generation, Record::default());
    }
    assert_eq!(display.queue.len(), 512);
    while display.queue.pop().is_some() {}
    display.publish(generation, Record::default());
    assert_eq!(display.queue.pop().unwrap().2, 3);
    display.restart();
    assert_ne!(display.active(), Some(generation));
}

#[test]
fn host_resizes_keep_controls_in_view() {
    let plugin = super::BaroqueVocalCompressor::default();
    let mut app = App {
        controls: plugin.controls,
        display: plugin.display,
        gui: None,
        history: History::default(),
        generation: 0,
        dragging: None,
    };
    let ctx = Context::default();
    for (w, h, scale) in [
        (768., 512., 1.),
        (512., 341., 1.5),
        (384., 256., 2.),
        (1024., 256., 1.),
        (480., 420., 1.),
        (560., 360., 1.),
        (1024., 700., 1.),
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
        let _ = ctx.run_ui(input, |ui| {
            app.layout(ui);
            assert!(
                rect.expand(1.).contains_rect(ui.min_rect()),
                "{rect:?} overflowed to {:?}",
                ui.min_rect()
            );
        });
    }
}

#[cfg(test)]
mod gate_drag {
    use super::*;
    use nice_plug::params::InternalParamMut;
    use std::sync::Mutex;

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
    fn drag_updates_host_and_attenuates_quiet_audio() {
        let mut plugin = super::super::BaroqueVocalCompressor::default();
        let mut quiet_level = |db| {
            let mut left = [0.01; 2048];
            let mut right = left;
            plugin.compressor.process(&mut left, &mut right, db);
            left[2047].abs()
        };
        let before = quiet_level(plugin.controls.db());
        assert!(before > 0.009);
        let host = Arc::new(Host::default());
        let mut app = App {
            controls: plugin.controls.clone(),
            display: plugin.display.clone(),
            gui: Some(GuiContext::new(host.clone())),
            history: History::default(),
            generation: 0,
            dragging: None,
        };
        let ctx = Context::default();
        let mut applied = 0;
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(768., 512.))),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| app.layout(ui));
            // Mimic a host applying automation after the GUI frame.
            let changes = host.changes.lock().unwrap();
            for &(ptr, v) in &changes[applied..] {
                assert_eq!(ptr, plugin.controls.gate.as_ptr());
                // Safety: the plugin owns this parameter throughout the test.
                unsafe {
                    plugin.controls.gate._internal_set_normalized_value(v);
                }
            }
            applied = changes.len();
            out
        };
        let out = frame(vec![]);
        let start = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Circle(c) if c.fill == VIOLET => Some(c.center),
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
        let end = start - vec2(0., 193.);
        for (index, dy) in [47., 121., 193.].into_iter().enumerate() {
            frame(vec![Event::PointerMoved(start - vec2(0., dy))]);
            let edits = host.changes.lock().unwrap();
            assert_eq!(edits.len(), index + 1, "unexpected automation: {edits:?}");
            assert!(edits.windows(2).all(|pair| pair[0].1 < pair[1].1));
        }
        frame(vec![button(end, false)]);
        frame(vec![]);
        assert_eq!(host.begins.load(Relaxed), 1, "{host:?}");
        assert_eq!(host.ends.load(Relaxed), 1);
        assert_eq!(host.changes.lock().unwrap().len(), 3);
        let db = plugin.controls.db();
        assert!((-23. ..-17.).contains(&db[0]), "{db:?} {host:?}");
        assert!(quiet_level(db) < before * 0.2);
    }
}
