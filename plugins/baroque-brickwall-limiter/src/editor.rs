// SPDX-License-Identifier: GPL-3.0-only
use super::Controls;
use baroque_ui::{
    MINT, Plot, VIOLET,
    editor::{Control, Panel},
};
#[cfg(test)]
use {baroque_ui::editor::App, egui::*};

impl Panel for Controls {
    const TITLE: &'static str = "Brickwall Limiter";
    const PLOT: Plot = Plot::Ceiling;
    const LINE: usize = 1;
    const CONTROLS: &'static [Control<Self>] = &[
        Control {
            param: |c| &c.gain,
            range: -24.0..=24.0,
            color: MINT,
        },
        Control {
            param: |c| &c.ceiling,
            range: -24.0..=0.0,
            color: VIOLET,
        },
    ];
}
#[test]
fn host_resizes_keep_controls_in_view() {
    let plugin = super::BaroqueBrickwallLimiter::default();
    let mut app = App::new(plugin.controls, plugin.display, None);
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
