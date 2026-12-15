// SPDX-License-Identifier: GPL-3.0-only
use super::Controls;
use baroque_ui::{
    AMBER, MINT, Plot, VIOLET,
    editor::{Control, Panel},
};
#[cfg(test)]
use {baroque_ui::editor::App, egui::*};

impl Panel for Controls {
    const TITLE: &'static str = "Vocal Compressor";
    const PLOT: Plot = Plot::Gate;
    const LINE: usize = 0;
    const CONTROLS: &'static [Control<Self>] = &[
        Control {
            param: |c| &c.gate,
            range: -80.0..=0.0,
            color: VIOLET,
        },
        Control {
            param: |c| &c.compression,
            range: 0.0..=-36.0,
            color: AMBER,
        },
        Control {
            param: |c| &c.gain,
            range: -36.0..=0.0,
            color: MINT,
        },
    ];
}
#[test]
fn host_resizes_keep_controls_in_view() {
    let plugin = super::BaroqueVocalCompressor::default();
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

#[cfg(test)]
mod gate_drag {
    use super::*;
    use nice_plug::{context::gui::GuiContext, params::InternalParamMut, prelude::*};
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
        let mut app = App::new(
            plugin.controls.clone(),
            plugin.display.clone(),
            Some(GuiContext::new(host.clone())),
        );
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
