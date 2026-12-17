// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Controls,
    engine::Pattern,
    roll::{Cell, Roll, Snapshot, State, notes},
};
use baroque_ui::{AMBER, MINT, VIOLET};
use egui::*;
use nice_plug::{
    context::gui::GuiContext,
    prelude::{BoolParam, Param},
};
use nice_plug_egui::{NiceEguiApp, RepaintNotifier, baseview};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

pub struct Display {
    pub repaint: RepaintNotifier,
    step: AtomicUsize,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            repaint: RepaintNotifier::new(),
            step: AtomicUsize::new(usize::MAX),
        }
    }
}
impl Display {
    pub fn publish(&self, step: Option<usize>) {
        let step = step.unwrap_or(usize::MAX);
        if self.step.swap(step, Relaxed) != step {
            self.repaint.request_repaint();
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Fill,
    Erase,
}
#[derive(Clone, Copy)]
enum Action {
    Select,
    Move(bool),
    Resize(Cell),
    Draw,
    Fill,
    Erase,
}
struct Gesture {
    origin: Cell,
    action: Action,
    before: Snapshot,
    base: Snapshot,
}
pub struct App {
    controls: Arc<Controls>,
    display: Arc<Display>,
    gui: Option<GuiContext>,
    roll: Roll,
    revision: u64,
    tool: Tool,
    gesture: Option<Gesture>,
    last_click: Option<(Cell, f64)>,
    anchor: Option<Cell>,
    slider: Option<usize>,
    inspector_start: Option<Snapshot>,
}
impl NiceEguiApp for App {
    fn build(
        &mut self,
        _: Context,
        gui: GuiContext,
        _: &mut nice_plug_egui::Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(gui);
        Ok(())
    }
    fn resized(&mut self, _: baseview::WindowSize) {
        self.display.repaint.request_repaint();
    }
    fn editor_closed(&mut self) {
        self.finish();
        self.end_inspector();
        self.end_slider();
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut nice_plug_egui::Frame) {
        baroque_ui::editor::begin_frame(frame);
        self.layout(ui);
    }
}

impl App {
    pub fn new(controls: Arc<Controls>, display: Arc<Display>) -> Self {
        Self {
            controls,
            display,
            gui: None,
            roll: Roll::default(),
            tool: Tool::Select,
            revision: 0,
            gesture: None,
            last_click: None,
            anchor: None,
            slider: None,
            inspector_start: None,
        }
    }
    fn refresh(&mut self) {
        let state = self.controls.state.lock().unwrap();
        if self.revision != state.revision {
            self.roll = Roll::default();
            self.roll.current.pattern = state.pattern.clone();
            self.revision = state.revision;
            self.gesture = None;
            self.inspector_start = None;
            self.last_click = None;
            self.anchor = None;
        }
        self.roll.bounds = self.controls.settings();
        self.roll.trim();
    }
    fn publish(&mut self) {
        let mut state = self.controls.state.lock().unwrap();
        if self.revision == state.revision {
            *state = State::new(self.roll.current.pattern.clone());
            self.revision = state.revision;
        }
    }
    fn commit(&mut self, before: Snapshot) {
        if self.roll.commit(before) {
            self.publish();
        }
    }
    fn finish(&mut self) {
        if let Some(g) = self.gesture.take() {
            self.commit(g.before);
        }
    }
    fn press(&mut self, cell: Cell, edge: bool, time: f64, m: Modifiers) {
        let (x, y) = cell;
        let hit = self
            .roll
            .current
            .pattern
            .at(y, x)
            .map(|(start, _)| (start, y));
        let before = self.roll.current.clone();
        let double = self
            .last_click
            .take()
            .is_some_and(|(c, t)| c == cell && time - t <= 0.35);
        let action = match self.tool {
            Tool::Fill => Action::Fill,
            Tool::Erase => Action::Erase,
            Tool::Select => {
                if !double {
                    self.last_click = Some((cell, time));
                }
                if double && !m.command && !m.shift {
                    if let Some(start) = hit {
                        self.roll.current.selected = vec![start];
                        self.roll.delete();
                        self.commit(before);
                        return;
                    }
                    Action::Draw
                } else if m.shift
                    && let Some(anchor) = self.anchor
                {
                    self.roll.select(anchor, cell);
                    return;
                } else if let Some(start) = hit {
                    self.anchor = Some(start);
                    let selected = &mut self.roll.current.selected;
                    if m.command {
                        if selected.contains(&start) {
                            selected.retain(|c| *c != start);
                        } else {
                            selected.push(start);
                        }
                    } else if !selected.contains(&start) {
                        *selected = vec![start];
                    }
                    if edge && !m.command {
                        Action::Resize(start)
                    } else {
                        Action::Move(m.command)
                    }
                } else {
                    self.roll.cursor = x;
                    self.anchor = Some(cell);
                    self.roll.current.selected.clear();
                    Action::Select
                }
            }
        };
        let mut base = self.roll.current.clone();
        if matches!(action, Action::Move(true)) {
            if before.selected.contains(&hit.unwrap()) {
                base = before.clone();
            } else {
                base.selected = vec![hit.unwrap()];
            }
        }
        self.gesture = Some(Gesture {
            origin: cell,
            action,
            before,
            base,
        });
        self.drag(cell);
    }
    fn drag(&mut self, cell: Cell) {
        let Some(g) = &self.gesture else { return };
        let (x, y) = cell;
        let (a, b) = g.origin;
        if cell != g.origin {
            self.last_click = None;
        }
        if !matches!(g.action, Action::Erase) {
            if matches!(g.action, Action::Move(_)) && cell == g.origin {
                if self.last_click.is_none() {
                    self.roll.current.clone_from(&g.base);
                }
                return;
            }
            self.roll.current.clone_from(&g.base);
        }
        match g.action {
            Action::Select => self.roll.select(g.origin, cell),
            Action::Move(copy) => {
                self.roll
                    .shift(x as isize - a as isize, y as isize - b as isize, 0, copy)
            }
            Action::Fill => self.roll.fill(g.origin, cell),
            Action::Draw => {
                self.roll.current.pattern.write(b, a, x.max(a) + 1, Some(0));
                self.roll.current.selected = vec![(a, b)];
            }
            Action::Resize((start, lane)) => {
                let p = &mut self.roll.current.pattern;
                if let Some((_, note)) = p.at(lane, start) {
                    p.write(lane, start, start + note.length, None);
                    p.write(lane, start, x.max(start) + 1, Some(note.octave));
                }
            }
            Action::Erase => {
                if let Some((start, n)) = self.roll.current.pattern.at(y, x) {
                    self.roll
                        .current
                        .pattern
                        .write(y, start, start + n.length, None);
                    self.roll.current.selected.clear();
                }
            }
        }
    }

    fn action_button(&self, ui: &mut Ui, cmd: &str) -> bool {
        let hint = match cmd {
            "Split" => {
                "Click a step number to set the edit line, then split selected notes there (S)"
            }
            "Split on Grid" => "Split selected notes into one-step events (Shift+S)",
            _ => return ui.button(cmd).clicked(),
        };
        let enabled = self.roll.current.selected.iter().any(|&(x, y)| {
            self.roll.current.pattern.at(y, x).is_some_and(|(_, e)| {
                if cmd == "Split" {
                    x < self.roll.cursor && self.roll.cursor < x + e.length
                } else {
                    e.length > 1
                }
            })
        });
        ui.add_enabled(enabled, Button::new(cmd))
            .on_hover_text(hint)
            .on_disabled_hover_text(hint)
            .clicked()
    }
    fn command(&mut self, command: &str) {
        self.last_click = None;
        if matches!(command, "Undo" | "Redo") {
            if self.roll.history(command == "Redo") {
                self.publish();
            }
            return;
        }
        let before = self.roll.current.clone();
        match command {
            "Copy" => self.roll.copy(),
            "Cut" => {
                self.roll.copy();
                self.roll.delete();
            }
            "Paste" => self.roll.paste(),
            "Split" => self.roll.split(false),
            "Split on Grid" => self.roll.split(true),
            "Clear" => {
                self.roll.current = Snapshot {
                    pattern: Box::new(Pattern::empty()),
                    selected: vec![],
                };
                self.roll.cursor = 0;
            }
            "All" => self.roll.select((0, 0), (63, 15)),
            "Delete" => self.roll.delete(),
            "Escape" => self.roll.current.selected.clear(),
            "Left" => self.roll.shift(-1, 0, 0, false),
            "Right" => self.roll.shift(1, 0, 0, false),
            "Up" => self.roll.shift(0, 1, 0, false),
            "Down" => self.roll.shift(0, -1, 0, false),
            "Raise" => self.roll.shift(0, 0, 1, false),
            "Lower" => self.roll.shift(0, 0, -1, false),
            _ => return,
        }
        self.commit(before);
    }
    fn keys(&mut self, ui: &Ui) {
        if self.gesture.is_some() || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        let cmd = ui.input(|i| {
            let k = |key| i.key_pressed(key);
            let m = i.modifiers;
            if i.events.contains(&Event::Copy) || m.command && k(Key::C) {
                "Copy"
            } else if i.events.contains(&Event::Cut) || m.command && k(Key::X) {
                "Cut"
            } else if i.events.iter().any(|e| matches!(e, Event::Paste(_)))
                || m.command && k(Key::V)
            {
                "Paste"
            } else if !m.command && !m.alt && k(Key::S) {
                if m.shift { "Split on Grid" } else { "Split" }
            } else if m.command && k(Key::A) {
                "All"
            } else if m.command && (k(Key::Y) || m.shift && k(Key::Z)) {
                "Redo"
            } else if m.command && k(Key::Z) {
                "Undo"
            } else if k(Key::Delete) || k(Key::Backspace) {
                "Delete"
            } else if k(Key::Escape) {
                "Escape"
            } else if k(Key::ArrowLeft) {
                "Left"
            } else if k(Key::ArrowRight) {
                "Right"
            } else if k(Key::ArrowUp) {
                if m.shift { "Raise" } else { "Up" }
            } else if k(Key::ArrowDown) {
                if m.shift { "Lower" } else { "Down" }
            } else {
                ""
            }
        });
        if !cmd.is_empty() {
            self.command(cmd);
        }
    }

    fn grid(&mut self, ui: &mut Ui, height: f32, compact: bool) {
        let s = self.roll.bounds;
        let w = if compact { 29. } else { 43. };
        let h = if compact { 21. } else { 37. };
        let header = 19.;
        let gutter = 43.;
        let size = vec2(ui.available_width(), height);
        let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
        let bg = Color32::from_rgb(16, 17, 20);
        ui.painter().rect_filled(outer, 4., bg);
        let mut area = ui.new_child(UiBuilder::new().max_rect(outer));
        ScrollArea::both()
            .auto_shrink([false, false])
            .min_scrolled_height(30.)
            .stick_to_bottom(true)
            .show(&mut area, |ui| {
                let width = (s.steps as f32 * w + gutter).max(ui.available_width());
                let height = (s.lanes as f32 * h + header).max(ui.available_height());
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
                let view = ui.clip_rect().intersect(outer);
                let grid = Rect::from_min_max(view.min + vec2(gutter, header), view.max);
                let left = rect.left() + gutter;
                let bottom = rect.bottom();
                let pos =
                    |x: usize, y: usize| pos2(left + x as f32 * w, bottom - (y + 1) as f32 * h);
                let hit = |p: Pos2| {
                    (
                        ((p.x - left) / w).floor() as usize,
                        ((bottom - p.y) / h).floor() as usize,
                    )
                };
                let pointer = ui.input(|i| i.pointer.interact_pos());
                let mut hover = None;
                if let Some(p) = pointer {
                    let (x, y) = hit(p);
                    if response.hovered() && p.y < grid.top() && p.x >= grid.left() && x < s.steps {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        if ui.input(|i| i.pointer.primary_pressed()) {
                            self.roll.cursor = x;
                            self.last_click = None;
                        }
                    }
                    if response.hovered() && grid.contains(p) && x < s.steps && y < s.lanes {
                        let edge = self
                            .roll
                            .current
                            .pattern
                            .at(y, x)
                            .is_some_and(|(start, n)| pos(start + n.length, y).x - p.x < 7.);
                        hover = Some((x, y));
                        ui.ctx()
                            .set_cursor_icon(if edge && self.tool == Tool::Select {
                                CursorIcon::ResizeHorizontal
                            } else {
                                CursorIcon::Crosshair
                            });
                        if ui.input(|i| i.pointer.primary_pressed()) {
                            let (t, m) = ui.input(|i| (i.time, i.modifiers));
                            self.press((x, y), edge, t, m);
                        }
                    }
                    if self.gesture.is_some() {
                        self.drag((x.min(s.steps - 1), y.min(s.lanes - 1)));
                    }
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.finish();
                }
                let painter = ui.painter().with_clip_rect(view);
                let body = painter.with_clip_rect(grid);
                let font = FontId::monospace(11.);
                let played = self.display.step.load(Relaxed);
                let muted = Color32::from_gray(170);
                let line = Color32::from_gray(50);
                let label = |r: Rect, t: String, color| {
                    if view.contains_rect(r) {
                        painter.text(r.center(), Align2::CENTER_CENTER, t, font.clone(), color);
                    }
                };
                for y in 0..s.lanes {
                    let top = pos(0, y).y;
                    if y % 2 == 1 {
                        body.rect_filled(
                            Rect::from_min_size(pos(0, y), vec2(w * s.steps as f32, h)),
                            0.,
                            Color32::from_white_alpha(6),
                        );
                    }
                    body.hline(left..=left + s.steps as f32 * w, top, Stroke::new(1., line));
                    if top >= grid.top() {
                        label(
                            Rect::from_min_size(pos2(view.left(), top), vec2(gutter, h)),
                            format!("Key {}", y + 1),
                            muted,
                        );
                    }
                }
                for x in 0..=s.steps {
                    let px = pos(x, 0).x;
                    body.vline(
                        px,
                        pos(0, s.lanes - 1).y..=bottom,
                        Stroke::new(
                            1.,
                            if x % 4 == 0 {
                                Color32::from_gray(80)
                            } else {
                                line
                            },
                        ),
                    );
                    if x == s.steps {
                        break;
                    }
                    if x == played {
                        body.rect_filled(
                            Rect::from_min_size(pos(x, s.lanes - 1), vec2(w, h * s.lanes as f32)),
                            0.,
                            AMBER.gamma_multiply(0.15),
                        );
                    }
                    if px >= grid.left() {
                        label(
                            Rect::from_min_size(pos2(px, view.top()), vec2(w, header)),
                            (x + 1).to_string(),
                            if x == played { AMBER } else { muted },
                        );
                    }
                }
                for n in notes(&self.roll.current.pattern, s.steps, s.lanes) {
                    let (x, y) = n.cell;
                    let stop = (x + n.len).min(s.steps);
                    let r = Rect::from_min_size(pos(x, y), vec2((stop - x) as f32 * w, h))
                        .shrink2(vec2(1., 2.));
                    if !grid.intersects(r) {
                        continue;
                    }
                    let selected = self.roll.current.selected.contains(&n.cell);
                    let color = if selected { MINT } else { VIOLET };
                    body.rect_filled(r, 3., color);
                    if selected {
                        body.rect_stroke(
                            r,
                            3.,
                            Stroke::new(1., Color32::WHITE),
                            StrokeKind::Inside,
                        );
                    }
                    if selected || hover.is_some_and(|(a, b)| b == y && (x..stop).contains(&a)) {
                        body.vline(
                            r.right() - 4.,
                            r.top() + 4.0..=r.bottom() - 4.,
                            Stroke::new(1., bg),
                        );
                    }
                    if n.octave != 0 && grid.contains_rect(r) {
                        body.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            format!("{:+}", n.octave),
                            font.clone(),
                            bg,
                        );
                    }
                }
                if let Some(g) = &self.gesture
                    && matches!(g.action, Action::Select | Action::Fill)
                    && let Some(p) = pointer
                {
                    let r = Rect::from_two_pos(pos(g.origin.0, g.origin.1) + vec2(w, h) * 0.5, p);
                    body.rect_filled(r, 0., MINT.gamma_multiply(0.13));
                    body.rect_stroke(r, 0., Stroke::new(1., MINT), StrokeKind::Inside);
                }
                for (x, color) in [(self.roll.cursor, MINT), (played, AMBER)] {
                    if x < s.steps {
                        body.vline(pos(x, 0).x, grid.y_range(), Stroke::new(1.5, color));
                    }
                }
            });
    }

    fn check(&self, ui: &mut Ui, param: &BoolParam, name: &str) {
        let mut on = param.value();
        if ui.checkbox(&mut on, name).changed()
            && let Some(gui) = &self.gui
        {
            let setter = gui.param_setter();
            setter.begin_set_parameter(param);
            setter.set_parameter(param, on);
            setter.end_set_parameter(param);
        }
    }
    fn end_slider(&mut self) {
        if let Some(i) = self.slider.take()
            && let Some(gui) = &self.gui
        {
            let setter = gui.param_setter();
            let c = &self.controls;
            match i {
                0 => setter.end_set_parameter(&c.steps),
                1 => setter.end_set_parameter(&c.keys),
                2 => setter.end_set_parameter(&c.sync),
                _ => setter.end_set_parameter(&c.gate),
            }
        }
    }
    fn control(&mut self, ui: &mut Ui, i: usize) {
        let c = &self.controls;
        let (name, color, mut v, min, max) = match i {
            0 => ("Steps", VIOLET, c.steps.value() as f32, 1., 64.),
            1 => ("Keys", MINT, c.keys.value() as f32, 1., 16.),
            2 => ("Sync", VIOLET, c.sync.value() as f32, 0., 6.),
            _ => ("Gate", AMBER, c.gate.value(), 1., 100.),
        };
        ui.label(RichText::new(name).strong().color(color));
        ui.visuals_mut().selection.bg_fill = color;
        let wide = ui.available_width() >= 152.;
        ui.spacing_mut().slider_width = ui.available_width() - if wide { 76. } else { 0. };
        let (track, value) = ui
            .horizontal_wrapped(|ui| {
                let track = ui.add(
                    Slider::new(&mut v, min..=max)
                        .show_value(false)
                        .step_by(if i == 3 { 0.1 } else { 1. })
                        .clamping(SliderClamping::Edits),
                );
                let mut entry = DragValue::new(&mut v)
                    .range(min..=max)
                    .clamp_existing_to_range(false)
                    .fixed_decimals(if i == 3 { 1 } else { 0 });
                if i == 2 {
                    entry = entry
                        .custom_formatter(|x, _| format!("1/{}", 1 << x as u32))
                        .custom_parser(|s| {
                            let n = s.trim().trim_start_matches("1/").parse::<u32>().ok()?;
                            (n.is_power_of_two() && n <= 64).then(|| f64::from(n.ilog2()))
                        });
                } else if i == 3 {
                    entry = entry.suffix(" %");
                }
                (track, ui.add(entry))
            })
            .inner;
        if (track.changed() || track.double_clicked() || value.changed())
            && let Some(gui) = &self.gui
        {
            let setter = gui.param_setter();
            macro_rules! set {
                ($p:expr,$v:expr) => {{
                    let p = &$p;
                    if self.slider.is_none() {
                        setter.begin_set_parameter(p);
                    }
                    setter.set_parameter(
                        p,
                        if track.double_clicked() {
                            p.default_plain_value()
                        } else {
                            $v
                        },
                    );
                    if track.dragged() || value.dragged() {
                        self.slider = Some(i);
                    } else if self.slider.is_none() {
                        setter.end_set_parameter(p);
                    }
                }};
            }
            match i {
                0 => set!(c.steps, v as i32),
                1 => set!(c.keys, v as i32),
                2 => set!(c.sync, v as i32),
                _ => set!(c.gate, v),
            }
        }
    }
    fn end_inspector(&mut self) {
        if let Some(before) = self.inspector_start.take() {
            self.commit(before);
        }
    }
    fn inspector(&mut self, ui: &mut Ui, compact: bool) {
        let mut events = self.roll.selection();
        ui.horizontal(|ui| {
            if events.is_empty() {
                ui.label(if compact {
                    "Double-click to add a note. Drag its end to resize."
                } else {
                    "Double-click to add or delete a note. Drag its right edge to resize."
                });
                return;
            }
            ui.label(RichText::new(format!("{} selected", events.len())).color(MINT));
            for (i, name) in ["Key", "Octave", "Length"].iter().enumerate() {
                ui.label(*name);
                let get = |n: &crate::roll::Note| {
                    [n.cell.1 as i32 + 1, i32::from(n.octave), n.len as i32][i]
                };
                let mut v = get(&events[0]);
                let mixed = events.iter().any(|n| get(n) != v);
                let range = match i {
                    0 => 1..=self.roll.bounds.lanes as i32,
                    1 => -4..=4,
                    _ => 1..=self.roll.bounds.steps as i32,
                };
                let mut edit = DragValue::new(&mut v)
                    .range(range)
                    .clamp_existing_to_range(false)
                    .speed(0.15);
                if mixed {
                    edit = edit.custom_formatter(|_, _| "—".into());
                }
                let response = ui.add(edit);
                if response.changed() {
                    if self.inspector_start.is_none() {
                        self.inspector_start = Some(self.roll.current.clone());
                    }
                    for n in &mut events {
                        match i {
                            0 => n.cell.1 = v as usize - 1,
                            1 => n.octave = v as i8,
                            _ => n.len = (v as usize).min(self.roll.bounds.steps - n.cell.0),
                        }
                    }
                    self.roll.apply(events.clone(), false);
                    if !response.dragged() {
                        self.end_inspector();
                    }
                }
            }
        });
    }
    fn layout(&mut self, ui: &mut Ui) {
        self.refresh();
        self.keys(ui);
        let compact = ui.available_width() < 670. || ui.available_height() < 360.;
        let narrow = ui.available_width() < 540.;
        Frame::new()
            .inner_margin(if compact { 6 } else { 17 })
            .fill(Color32::from_rgb(26, 28, 33))
            .show(ui, |ui| {
                if compact {
                    ui.spacing_mut().item_spacing = vec2(3., 1.);
                    ui.spacing_mut().button_padding = vec2(3., 1.);
                    ui.spacing_mut().interact_size = vec2(31., 17.);
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if narrow {
                            "Arpeggiator"
                        } else {
                            "Baroque Arpeggiator"
                        })
                        .size(if compact { 16. } else { 21. })
                        .strong()
                        .color(Color32::from_gray(240)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.check(
                            ui,
                            &self.controls.wrap,
                            if narrow {
                                "Wrap +8ve"
                            } else {
                                "Wrap with octave"
                            },
                        );
                        self.check(ui, &self.controls.host, "Host sync");
                        self.check(ui, &self.controls.triplet, "Triplet");
                    });
                });
                ui.horizontal(|ui| {
                    for (t, name) in [
                        (Tool::Select, "Select"),
                        (Tool::Fill, "Fill"),
                        (Tool::Erase, "Erase"),
                    ] {
                        if ui.selectable_value(&mut self.tool, t, name).clicked() {
                            self.last_click = None;
                        }
                    }
                    ui.separator();
                    let menu = ui.available_width() < 530.;
                    let commands = if menu {
                        &["Undo", "Redo"][..]
                    } else {
                        &[
                            "Undo",
                            "Redo",
                            "Cut",
                            "Copy",
                            "Paste",
                            "Split",
                            "Split on Grid",
                            "Clear",
                        ][..]
                    };
                    for &cmd in commands {
                        if self.action_button(ui, cmd) {
                            self.command(cmd);
                        }
                    }
                    if menu {
                        ui.menu_button("Edit", |ui| {
                            for cmd in ["Cut", "Copy", "Paste", "Split", "Split on Grid", "Clear"] {
                                if self.action_button(ui, cmd) {
                                    self.command(cmd);
                                    ui.close();
                                }
                            }
                        });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("Presets", |ui| {
                            for (i, name) in crate::roll::PRESETS.iter().enumerate() {
                                if ui.button(*name).clicked() {
                                    let before = self.roll.current.clone();
                                    self.roll.current = Snapshot {
                                        pattern: Box::new(crate::roll::preset(i)),
                                        selected: vec![],
                                    };
                                    self.roll.cursor = 0;
                                    self.commit(before);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                let h = ui.available_height() - if compact { 85. } else { 91. };
                self.grid(ui, h.max(45.), compact);
                self.inspector(ui, compact);
                ui.separator();
                ui.columns(4, |cols| {
                    for (i, col) in cols.iter_mut().enumerate() {
                        self.control(col, i);
                    }
                });
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.end_inspector();
                    self.end_slider();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut a = App::new(Arc::default(), Arc::default());
        a.refresh();
        a
    }
    #[test]
    fn draw_fill_and_undo() {
        let mut a = app();
        for t in [1., 1.2] {
            a.press((1, 0), false, t, Modifiers::NONE);
            if t > 1. {
                a.drag((7, 0));
            }
            a.finish();
        }
        assert_eq!(a.roll.current.pattern.at(0, 3).unwrap().1.length, 7);
        a.tool = Tool::Fill;
        a.press((2, 0), false, 2., Modifiers::NONE);
        a.drag((4, 2));
        a.finish();
        assert_eq!(a.roll.selection().len(), 9);
        assert_eq!(a.roll.current.pattern.at(0, 7).unwrap().0, 5);
        a.command("Undo");
        assert_eq!(a.roll.current.pattern.at(0, 3).unwrap().1.length, 7);
        a.command("Redo");
        assert_eq!(a.roll.selection().len(), 9);
        let json = serde_json::to_string(&*a.controls.state.lock().unwrap()).unwrap();
        let restored: State = serde_json::from_str(&json).unwrap();
        assert!(restored.pattern == a.roll.current.pattern);
        assert!(serde_json::from_str::<State>(r#"[{"cell":[64,1],"len":1,"octave":0}]"#).is_err());
    }
    #[test]
    fn clipboard_keeps_gaps_lanes_and_length() {
        let mut a = app();
        a.roll.current.pattern.write(2, 2, 4, Some(-1));
        a.command("All");
        a.command("Cut");
        a.roll.cursor = 4;
        a.command("Paste");
        a.command("Paste");
        assert_eq!(a.roll.cursor, 12);
        assert_eq!(a.roll.selection()[1].cell, (10, 2));
        assert_eq!(a.roll.selection()[1].len, 2);
        a.command("Raise");
        assert_eq!(a.roll.selection()[1].octave, 0);
        a.command("Left");
        assert_eq!(a.roll.selection()[1].cell, (9, 2));
        a.command("Undo");
        assert_eq!(a.roll.selection()[1].cell, (10, 2));
    }
    #[test]
    fn layout() {
        let mut app = app();
        let ctx = Context::default();
        for live in [false, true] {
            *app.roll.current.pattern = Pattern::empty();
            if live {
                app.roll.fill((0, 0), (15, 7));
                app.display.publish(Some(3));
                app.roll.current.pattern.write(0, 0, 1, Some(-4));
            }
            for scale in [1., 1.5, 2.] {
                for (w, h) in [
                    (768., 512.),
                    (384., 256.),
                    (1024., 256.),
                    (1280., 850.),
                    (540., 360.),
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
                            "{rect:?} overflow {:?}",
                            ui.min_rect()
                        );
                    });
                    let mut labels = Vec::new();
                    for shape in out.shapes {
                        if let Shape::Text(text) = shape.shape
                            && !text.galley.text().is_empty()
                        {
                            let bounds = text.visual_bounding_rect().shrink(1.);
                            let label = text.galley.text();
                            assert!(
                                rect.expand(1.).contains_rect(bounds),
                                "{rect:?}: {label} at {bounds:?}"
                            );
                            for (other, name) in &labels {
                                assert!(
                                    !bounds.intersects(*other),
                                    "{rect:?}: {label} at {bounds:?} overlaps {name} at {other:?}"
                                );
                            }
                            labels.push((bounds, label.to_owned()));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    #[test]
    fn pointer_draws_moves_and_splits_at_ruler() {
        let ctx = Context::default();
        let mut app = App::new(Arc::default(), Arc::default());
        let mut t = 0.;
        let mut frame = |events: Vec<Event>| {
            t += 0.03;
            let input = RawInput {
                time: Some(t),
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(768., 512.))),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| app.layout(ui));
        };
        frame(vec![]);
        let start = pos2(121., 380.);
        let end = start + vec2(86., 0.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        frame(vec![button(start, false)]);
        frame(vec![button(start, true)]);
        frame(vec![Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        frame(vec![Event::Key {
            key: Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        let ruler = pos2(164., 76.);
        frame(vec![Event::PointerMoved(ruler)]);
        frame(vec![button(ruler, true)]);
        frame(vec![button(ruler, false)]);
        frame(vec![Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(app.roll.cursor, 2);
        assert_eq!(app.roll.selection().len(), 2);
        assert_eq!(app.roll.current.pattern.at(1, 1).unwrap().1.length, 1);
        assert_eq!(app.roll.current.pattern.at(1, 2).unwrap().1.length, 2);
    }
    #[test]
    fn split_selected_notes_at_edit_line_and_undo() {
        let mut app = App::new(Arc::default(), Arc::default());
        app.refresh();
        let r = &mut app.roll;
        for y in 0..3 {
            r.current.pattern.write(y, 0, 16, Some(y as i8 - 1));
        }
        r.current.pattern.write(3, 4, 8, Some(2));
        r.current.pattern.write(3, 8, 10, Some(3));
        r.current.selected = vec![(0, 0), (0, 1), (4, 3), (8, 3)];
        r.cursor = 8;
        let original = r.current.clone();
        app.command("Split");
        assert_eq!(app.roll.selection().len(), 6);
        for y in 0..2 {
            for start in [0, 8] {
                let (x, n) = app.roll.current.pattern.at(y, start).unwrap();
                assert_eq!((x, n.length, n.octave), (start, 8, y as i8 - 1));
            }
        }
        assert_eq!(app.roll.current.pattern.at(2, 8).unwrap().1.length, 16);
        app.command("Split");
        app.command("Undo");
        assert!(app.roll.current.pattern == original.pattern);
        assert_eq!(app.roll.current.selected, original.selected);
        app.command("Redo");
        assert_eq!(app.roll.selection().len(), 6);
    }
    #[test]
    fn grid_split_creates_sixteen_independent_notes() {
        let mut app = App::new(Arc::default(), Arc::default());
        app.refresh();
        app.roll.current.pattern.write(1, 0, 16, Some(-3));
        app.roll.current.selected = vec![(0, 1)];
        app.command("Split on Grid");
        let notes = app.roll.selection();
        assert_eq!(notes.len(), 16);
        for (x, n) in notes.iter().enumerate() {
            assert_eq!((n.cell, n.len, n.octave), ((x, 1), 1, -3));
        }
        app.command("Undo");
        assert_eq!(app.roll.selection()[0].len, 16);
    }
    #[test]
    fn factory_patterns_roundtrip() {
        for i in 0..crate::roll::PRESETS.len() {
            let pattern = crate::roll::preset(i);
            let state = State::new(Box::new(pattern.clone()));
            let json = serde_json::to_string(&state).unwrap();
            let restored: State = serde_json::from_str(&json).unwrap();
            assert!(*restored.pattern == pattern);
        }
    }
}
