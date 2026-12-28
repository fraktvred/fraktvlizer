//! Interaction tests: simulated pointer and key input through egui_kittest, since nobody clicks
//! through the real window during an agent's run. Each drives the real widgets or the whole app.
use crate::info::{self, Hint};
use crate::style;
use crate::widgets::Value;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

mod app;
mod benchmark_dialog;
mod capture_tab;
mod depth_band;
mod dock;
mod jam;
mod mappings;
mod output_tab;
mod package_dialog;
mod pane;
mod patch_tab;
mod people_dialog;
mod perform;
mod widgets;

/// Steps short enough that two clicks in a row count as a double-click.
pub const STEP: f32 = 0.05;

pub fn press(harness: &Harness<impl Sized>, at: Pos2, pressed: bool, modifiers: Modifiers) {
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
}

/// Press at `from`, move by `by` in a few steps, let go.
pub fn drag(harness: &mut Harness<impl Sized>, from: Pos2, by: Vec2, modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(from));
    press(harness, from, true, modifiers);
    for step in 1..=8 {
        harness.event(Event::PointerMoved(from + by * (step as f32 / 8.0)));
    }
    press(harness, from + by, false, modifiers);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
}

pub fn click(harness: &mut Harness<impl Sized>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    press(harness, at, true, Modifiers::NONE);
    press(harness, at, false, Modifiers::NONE);
}

/// Two clicks at `at`, a step apart: one double-click.
pub fn double_click(harness: &mut Harness<impl Sized>, at: Pos2) {
    click(harness, at);
    harness.run_steps(1);
    click(harness, at);
    harness.run_steps(2);
}

/// The whole app in a harness, 1440 × 1300, in `workspace`.
pub(crate) fn whole_app(workspace: crate::Workspace) -> Harness<'static, crate::App> {
    // the fonts go in on the first frame and are used from the next
    let mut themed = false;
    // tall enough that the last rows of the source and node lists (Text, Kaleido) are in view to click
    let mut harness = Harness::builder().with_size(Vec2::new(1440.0, 1300.0)).with_step_dt(STEP).build_ui_state(
        move |ui, app: &mut crate::App| {
            if !themed {
                style::theme(ui.ctx());
                themed = true;
                return;
            }
            app.frame_ui(ui);
        },
        crate::test_app(workspace),
    );
    harness.run_steps(3);
    harness
}

fn slot_centre(harness: &Harness<crate::App>, at: (usize, usize)) -> Pos2 {
    harness.state().slot_rects.iter().find(|(slot, _)| *slot == at).map(|(_, rect)| rect.center()).expect("the slot is on screen")
}

pub(crate) fn show(harness: &Harness<crate::App>) -> engine::Show {
    (**harness.state().show.lock().unwrap()).clone()
}

fn patch(harness: &Harness<crate::App>) -> engine::Patch {
    show(harness).layers[0].clips[4].as_ref().unwrap().patch.clone().unwrap()
}

fn setup(harness: &Harness<crate::App>) -> output::Setup {
    (**harness.state().setup.lock().unwrap()).clone()
}

/// Two slices side by side on the one screen, the first picked.
fn output_app() -> Harness<'static, crate::App> {
    let mut harness = whole_app(crate::Workspace::Output);
    {
        let state = harness.state_mut();
        state.out.screen = 0;
        let mut shared = state.setup.lock().unwrap();
        let setup = std::sync::Arc::make_mut(&mut shared);
        let rect = |x: f32, y: f32| [[x, y], [x + 0.3, y], [x + 0.3, y + 0.4], [x, y + 0.4]];
        setup.screens[0].slices = vec![
            output::Slice { name: "Left".into(), corners: rect(0.1, 0.2), ..Default::default() },
            output::Slice { name: "Right".into(), corners: rect(0.6, 0.3), ..Default::default() },
        ];
    }
    harness.run_steps(3);
    harness
}

fn send(harness: &mut Harness<crate::App>, source: control::Source, value: f32) {
    harness.state().feed.send(control::Event { device: "Test controller".into(), ..control::Event::new(source, value) }).unwrap();
    harness.run_steps(2);
}

fn names(harness: &Harness<crate::App>) -> Vec<String> {
    show(harness).layers.iter().map(|layer| layer.name.clone()).collect()
}

/// Put `edit` into the shared show between frames, as the render thread would see it.
pub(crate) fn edit_show(harness: &mut Harness<crate::App>, edit: impl FnOnce(&mut engine::Show)) {
    let mut show = show(harness);
    edit(&mut show);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(show);
    harness.run_steps(2);
}

fn fading() -> engine::Transition {
    engine::Transition { kind: engine::TransitionKind::Fade, length: 4.0, beats: true }
}

fn user_mapping(target: crate::controls::Target) -> crate::controls::Mapping {
    crate::controls::Mapping { source: None, target, builtin: None, range: [0.0, 1.0], invert: false, steps: None }
}
