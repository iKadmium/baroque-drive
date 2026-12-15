// SPDX-License-Identifier: GPL-3.0-only
use crate::{History, Plot};
use baroque_dsp::history::Record;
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
    pub fn repaint(&self) -> RepaintNotifier {
        self.repaint.clone()
    }
    pub fn open(&self) {
        self.restart();
        self.open.store(true, Relaxed);
    }
    pub fn close(&self) {
        self.open.store(false, Relaxed);
    }
    pub fn drain(&self, history: &mut History, epoch_id: &mut usize) {
        let generation = self.generation.load(Relaxed);
        if *epoch_id != generation {
            *epoch_id = generation;
            history.clear();
        }
        for _ in 0..self.queue.capacity() {
            let Some((epoch, r, gaps)) = self.queue.pop() else {
                break;
            };
            if generation == epoch {
                for _ in 0..gaps {
                    history.push(None);
                }
                history.push(Some(r));
            }
        }
    }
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

pub struct Control<T> {
    pub param: fn(&T) -> &FloatParam,
    pub range: std::ops::RangeInclusive<f32>,
    pub color: Color32,
}

pub trait Panel: Send + Sync + Sized + 'static {
    const TITLE: &'static str;
    const PLOT: Plot;
    const LINE: usize;
    const CONTROLS: &'static [Control<Self>];
}

pub type HistoryEditor<T> = EguiEditor<App<T>>;

pub struct App<T: Panel> {
    controls: Arc<T>,
    display: Arc<Display>,
    gui: Option<GuiContext>,
    history: History,
    generation: usize,
    dragging: Option<usize>,
}
pub fn create<T: Panel>(controls: Arc<T>, display: Arc<Display>) -> Option<HistoryEditor<T>> {
    resizable(display.repaint.clone(), App::new(controls, display, None))
}

pub fn resizable<A: NiceEguiApp>(repaint: RepaintNotifier, app: A) -> Option<EguiEditor<A>> {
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
        repaint,
        EguiNiceSettings::new()
            .with_resize_hint(hint)
            .with_repaint_poll_interval(std::time::Duration::from_millis(17)),
        app,
    )
}

impl<T: Panel> App<T> {
    pub fn new(controls: Arc<T>, display: Arc<Display>, gui: Option<GuiContext>) -> Self {
        Self {
            controls,
            display,
            gui,
            history: History::new(T::PLOT),
            generation: 0,
            dragging: None,
        }
    }
    fn param(&self, i: usize) -> &FloatParam {
        (T::CONTROLS[i].param)(&self.controls)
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
        self.display.drain(&mut self.history, &mut self.generation);
    }
}

/// Baseview 0.4.2 validates only the visible update rectangle on Windows.
/// When the host clips the editor, damage outside that rectangle can keep
/// WM_PAINT pending indefinitely and starve the host's timers. Each egui
/// frame draws the full client area, so consume its entire update region.
pub fn begin_frame(_frame: &nice_plug_egui::Frame) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = _frame.baseview_window().window_handle()
            && let RawWindowHandle::Win32(window) = handle.as_raw()
        {
            // SAFETY: the frame borrows the live editor window on its UI
            // thread. A null rectangle targets the entire client area.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::ValidateRect(
                    window.hwnd.get() as _,
                    std::ptr::null(),
                );
            }
        }
    }
}

impl<T: Panel> NiceEguiApp for App<T> {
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
        self.display.repaint.request_repaint();
    }
    fn editor_closed(&mut self) {
        self.display.close();
        self.finish();
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut nice_plug_egui::Frame) {
        begin_frame(frame);
        self.drain();
        self.layout(ui);
    }
}
impl<T: Panel> App<T> {
    pub fn layout(&mut self, ui: &mut Ui) {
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
                            T::TITLE.to_owned()
                        } else {
                            format!("Baroque {}", T::TITLE)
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
                let param = self.param(T::LINE);
                let mut line = param.value();
                let default = param.default_plain_value();
                let r = self.history.graph(ui, &mut line, default);
                self.edit(T::LINE, r, line);
                ui.add_space(6.);
                ui.separator();
                ui.columns(T::CONTROLS.len(), |columns| {
                    for (i, col) in columns.iter_mut().enumerate() {
                        let param = self.param(i);
                        let color = T::CONTROLS[i].color;
                        col.label(RichText::new(param.name()).strong().color(color));
                        let range = T::CONTROLS[i].range.clone();
                        // The host may echo a graph edit only on the next audio block.
                        let mut value = if i == T::LINE { line } else { param.value() };
                        col.spacing_mut().slider_width = (col.available_width()
                            - if T::PLOT == Plot::Ceiling {
                                96.
                            } else if narrow {
                                70.
                            } else {
                                80.
                            })
                        .max(36.);
                        col.visuals_mut().selection.bg_fill = color;
                        let fine = matches!(T::PLOT, Plot::Ceiling) && i == T::LINE;
                        let r = col.add(
                            Slider::new(&mut value, range)
                                // Never send automation just to round a displayed value.
                                .clamping(SliderClamping::Edits)
                                .suffix(" dB")
                                .fixed_decimals(if fine { 3 } else { 1 })
                                .step_by(if fine { 0.001 } else { 0.1 }),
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
