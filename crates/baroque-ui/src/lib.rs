// SPDX-License-Identifier: GPL-3.0-only
pub mod editor;
pub mod spectrum;
use baroque_dsp::history::Record;
use egui::*;
use std::collections::VecDeque;

pub const MINT: Color32 = Color32::from_rgb(100, 220, 197);
pub const VIOLET: Color32 = Color32::from_rgb(169, 154, 245);
pub const AMBER: Color32 = Color32::from_rgb(243, 182, 107);
const COLORS: [Color32; 4] = [
    Color32::from_rgb(144, 160, 180),
    Color32::from_rgb(209, 200, 255),
    MINT,
    AMBER,
];
const NAMES: [&str; 4] = ["Input", "Compressed", "Output", "Gain reduction"];
const CAP: usize = 6000;

#[derive(Clone, Copy, PartialEq)]
pub enum Plot {
    Gate,
    Ceiling,
    Drive,
}

pub struct History {
    plot: Plot,
    live: VecDeque<Option<Record>>,
    frozen: Option<VecDeque<Option<Record>>>,
    seconds: usize,
    visible: [bool; 4],
}

impl History {
    pub fn new(plot: Plot) -> Self {
        Self {
            plot,
            live: VecDeque::with_capacity(CAP),
            frozen: None,
            seconds: 6,
            visible: [true, plot == Plot::Gate, true, true],
        }
    }
}

fn values(r: Record) -> [f32; 4] {
    [r.input, r.compressed, r.output, 1. - r.reduction].map(|v| 20. * v.log10())
}

impl History {
    pub fn clear(&mut self) {
        self.live.clear();
        self.frozen = None;
    }
    pub fn push(&mut self, record: Option<Record>) {
        if self.live.len() == CAP {
            self.live.pop_front();
        }
        self.live.push_back(record);
    }
    pub fn controls(&mut self, ui: &mut Ui) {
        for s in [2, 6, 12, 30] {
            ui.selectable_value(&mut self.seconds, s, format!("{s} s"));
        }
        if ui
            .selectable_label(self.frozen.is_some(), "Freeze")
            .clicked()
        {
            self.frozen = if self.frozen.is_some() {
                None
            } else {
                Some(self.live.clone())
            };
        }
    }
    fn input_color(&self) -> Color32 {
        if self.plot == Plot::Drive {
            VIOLET
        } else {
            COLORS[0]
        }
    }
    pub fn legend(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if ui.available_width() < 460. { 6. } else { 26. };
            let input = self.input_color();
            for i in 0..4 {
                if self.plot != Plot::Gate && i == 1 {
                    continue;
                }
                ui.checkbox(
                    &mut self.visible[i],
                    RichText::new(NAMES[i]).color(if i == 0 { input } else { COLORS[i] }),
                );
            }
        });
    }

    pub fn graph(&self, ui: &mut Ui, threshold: &mut f32, default: f32) -> Response {
        let size = vec2(ui.available_width(), (ui.available_height() - 82.).max(84.));
        self.graph_sized(ui, threshold, default, size)
    }
    pub fn graph_sized(
        &self,
        ui: &mut Ui,
        threshold: &mut f32,
        default: f32,
        size: Vec2,
    ) -> Response {
        let drive = self.plot == Plot::Drive;
        let reduction_step = if drive { 8 } else { 5 };
        let (outer, hover) = ui.allocate_exact_size(size, Sense::hover());
        let rect = outer.shrink2(vec2(if outer.width() < 500. { 30. } else { 46. }, 22.));
        let p = ui.painter();
        let limiter = self.plot == Plot::Ceiling;
        // Leave headroom above full scale to show peaks entering the limiter.
        let (top, step) = if drive {
            (12, 12)
        } else if limiter {
            (12, 6)
        } else {
            (0, 10)
        };
        let span = (6 * step) as f32;
        let y = |db: f32| rect.top() + rect.height() * ((top as f32 - db) / span).clamp(0., 1.);
        let label = |at, anchor, text: String, color| {
            p.text(at, anchor, text, FontId::monospace(11.), color);
        };
        let gray = Color32::from_gray(180);
        let grid = Stroke::new(1., Color32::from_gray(50));
        p.rect_filled(rect, 3., Color32::from_rgb(16, 17, 20));
        for i in 0..=6 {
            if rect.height() < 100. && i % 2 == 1 {
                continue;
            }
            let tick = top - step * i;
            let h = y(tick as f32);
            p.hline(rect.x_range(), h, grid);
            if self.visible[..3].contains(&true) {
                label(
                    pos2(rect.left() - 8., h),
                    Align2::RIGHT_CENTER,
                    format!("{tick}"),
                    gray,
                );
            }
            if self.visible[3] {
                label(
                    pos2(rect.right() + 8., h),
                    Align2::LEFT_CENTER,
                    format!("{}", reduction_step * i),
                    AMBER,
                );
            }
        }
        for i in 0..=6 {
            if rect.width() < 400. && i % 2 == 1 {
                continue;
            }
            let x = rect.left() + rect.width() * i as f32 / 6.;
            p.vline(x, rect.y_range(), grid);
            let t = self.seconds as f32 * (6 - i) as f32 / 6.;
            label(
                pos2(x, rect.bottom() + 10.),
                Align2::CENTER_TOP,
                if i == 6 {
                    "0 s".into()
                } else {
                    format!("-{t:.1} s")
                },
                gray,
            );
        }
        let data = self.frozen.as_ref().unwrap_or(&self.live);
        let n = self.seconds * 200;
        let at = |i: usize| {
            (data.len() + i)
                .checked_sub(n)
                .and_then(|j| data.get(j))
                .copied()
                .flatten()
        };
        let width = (rect.width() as usize).max(1).min(n);
        let mut prev = [None; 4];
        for col in 0..width {
            let x = rect.left() + (col as f32 + 0.5) * rect.width() / width as f32;
            let mut peak = [f32::NEG_INFINITY; 4];
            let mut gap = false;
            for i in col * n / width..(col + 1) * n / width {
                if let Some(r) = at(i) {
                    let mut v = values(r);
                    v[3] *= -1.;
                    for (a, b) in peak.iter_mut().zip(v) {
                        *a = a.max(b);
                    }
                } else {
                    gap = true;
                }
            }
            if gap {
                prev = [None; 4];
                continue;
            }
            if self.visible[0] {
                p.vline(
                    x,
                    y(peak[0])..=rect.bottom(),
                    Stroke::new(
                        rect.width() / width as f32 + 0.1,
                        self.input_color().gamma_multiply(0.45),
                    ),
                );
            }
            for i in 1..4 {
                if !self.visible[i] {
                    continue;
                }
                let height = if i == 3 {
                    rect.top()
                        + rect.height() * (peak[i] / (6 * reduction_step) as f32).clamp(0., 1.)
                } else {
                    y(peak[i])
                };
                let point = pos2(x, height);
                if let Some(last) = prev[i] {
                    p.line_segment(
                        [last, point],
                        Stroke::new(if i == 1 { 1. } else { 1.8 }, COLORS[i]),
                    );
                }
                prev[i] = Some(point);
            }
            if self.visible[2] && peak[2] > 0. {
                p.circle_filled(pos2(x, rect.top()), 3., Color32::from_rgb(255, 98, 109));
            }
        }
        let response = if drive {
            hover
        } else {
            let hit_y = y(*threshold);
            let mut response = ui
                .interact(
                    Rect::from_center_size(pos2(rect.center().x, hit_y), vec2(rect.width(), 16.)),
                    ui.scope_id().with("threshold"),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeVertical);
            if response.dragged()
                && let Some(pos) = response.interact_pointer_pos()
            {
                let db = (top as f32 - span * (pos.y - rect.top()) / rect.height())
                    .clamp(if limiter { -24. } else { -80. }, 0.);
                let next = (db * 10.).round() / 10.;
                if *threshold != next {
                    *threshold = next;
                    response.mark_changed();
                }
            }
            if response.double_clicked() {
                *threshold = default;
                response.mark_changed();
            }
            let line = y(*threshold);
            p.extend(Shape::dashed_line(
                &[pos2(rect.left(), line), pos2(rect.right(), line)],
                Stroke::new(1.5, VIOLET),
                6.,
                4.,
            ));
            p.circle_filled(pos2(rect.left() + 5., line), 5., VIOLET);
            let caption = if limiter {
                format!("Ceiling {:.3} dB", *threshold)
            } else if *threshold <= -80. {
                "Gate off".into()
            } else {
                format!("Gate {:.1} dB", *threshold)
            };
            let text = p.layout_no_wrap(caption, FontId::monospace(11.), VIOLET);
            let corner = pos2(rect.left() + 14., line - 4. - text.size().y);
            p.rect_filled(
                Rect::from_min_size(corner, text.size()).expand(2.),
                2.,
                Color32::from_rgb(16, 17, 20),
            );
            p.galley(corner, text, VIOLET);
            response
        };
        let short = outer.width() < 760.;
        let mut status = if drive {
            "Level (dBFS) / Gain reduction (dB)"
        } else if limiter {
            "Input after gain (dBFS) / Reduction (dB)"
        } else if outer.width() < 500. {
            "Level (dBFS) / Reduction incl. gate (dB)"
        } else {
            "Level in dBFS     /     Gain reduction in dB including gate"
        }
        .to_owned();
        if let Some(pos) = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p)) {
            let i = (((pos.x - rect.left()) / rect.width() * n as f32) as usize).min(n - 1);
            p.vline(pos.x, rect.y_range(), Stroke::new(1., gray));
            if let Some(r) = at(i) {
                status = format!("{:.3} s", (i + 1) as f32 / 200. - self.seconds as f32);
                for (j, v) in values(r).into_iter().enumerate() {
                    if self.visible[j] {
                        let db = if j == 3 { -v } else { v };
                        if short {
                            status += &format!("  {} {db:.1}", ["In", "Comp", "Out", "GR"][j]);
                        } else {
                            status += &format!("    {} {db:.1} dB", NAMES[j]);
                        }
                    }
                }
            } else {
                status = "No measurement".into();
            }
        }
        ui.add(
            Label::new(
                RichText::new(status)
                    .monospace()
                    .size(if outer.width() < 500. { 11. } else { 13. }),
            )
            .truncate(),
        );
        response
    }
}

#[test]
fn ceiling_drag_tracks_db_and_stops_at_parameter_limits() {
    let ctx = Context::default();
    let history = History::new(Plot::Ceiling);
    let default = -0.016;
    let mut threshold = default;
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(768., 486.))),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            history.graph(ui, &mut threshold, default);
        });
        (out, threshold)
    };
    let start = frame(vec![])
        .0
        .shapes
        .into_iter()
        .find_map(|s| match s.shape {
            Shape::Circle(c) if c.fill == VIOLET => Some(c.center),
            _ => None,
        })
        .unwrap();
    frame(vec![
        Event::PointerMoved(start),
        Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::default(),
        },
    ]);
    for (dy, db) in [(60., -6.), (300., -24.), (-90., 0.)] {
        assert_eq!(frame(vec![Event::PointerMoved(start + vec2(0., dy))]).1, db);
    }
}
