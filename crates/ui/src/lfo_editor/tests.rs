//! The curve editor's edits, and the editor drawn for a look (`render_the_lfo_editor`, ignored).

use super::curve::{Fill, add_at, bend_by, fill, flip, free_x, move_point, reverse, smooth_all};
use super::*;
use engine::lfo::{MOST_POINTS, Point, Segment};

fn line() -> Vec<Point> {
    vec![Point { x: 0.0, y: 0.0, ..Point::default() }, Point { x: 1.0, y: 1.0, ..Point::default() }]
}

#[test]
fn a_point_added_keeps_the_shape_and_one_past_the_most_is_refused() {
    let ctx = egui::Context::default();
    let mut points = line();
    let i = add_at(&mut points, 0.25, &ctx).unwrap();
    assert_eq!(i, 1);
    assert!((points[1].y - 0.25).abs() < 1e-5);
    let mut k = 0;
    while points.len() < MOST_POINTS {
        add_at(&mut points, 0.3 + k as f32 * 0.01, &ctx).unwrap();
        k += 1;
    }
    assert!(add_at(&mut points, 0.1, &ctx).is_none());
    let asks = take_asks(&ctx);
    assert!(matches!(asks.as_slice(), [Ask::Refuse(words)] if words.starts_with(&format!("{MOST_POINTS} points at most"))));
}

#[test]
fn snap_gives_way_to_a_point_already_on_the_grid_line() {
    let points = line();
    assert_eq!(free_x(&points, 0.5, 0.47), 0.5);
    assert_eq!(free_x(&points, 0.0, 0.03), 0.03);
}

#[test]
fn an_option_drag_bends_a_line_the_way_the_pointer_goes() {
    let rising = Point { x: 1.0, y: 1.0, ..Point::default() };
    let mut a = Point::default();
    bend_by(&mut a, &rising, 0.2);
    // up on a rising line: it starts fast, so its middle lies above the straight line
    assert_eq!(a.after, Segment::Bend);
    assert!(engine::lfo::segment(&a, &rising, 0.5) > 0.5);
    let falling = Point { x: 1.0, y: 0.0, ..Point::default() };
    let mut a = Point { y: 1.0, ..Point::default() };
    bend_by(&mut a, &falling, 0.2);
    assert!(engine::lfo::segment(&a, &falling, 0.5) > 0.5);
    let mut held = Point { after: Segment::Hold, ..Point::default() };
    bend_by(&mut held, &rising, 0.2);
    assert_eq!(held.after, Segment::Hold);
}

#[test]
fn a_point_stays_between_its_neighbours_and_the_ends_stay_put() {
    let mut points = line();
    points.insert(1, Point { x: 0.5, y: 0.5, ..Point::default() });
    move_point(&mut points, 1, 2.0, 3.0, false);
    assert!(points[1].x < 1.0 && points[1].y == 1.0);
    move_point(&mut points, 0, 0.3, 0.4, true);
    assert_eq!((points[0].x, points[0].y, points[2].y), (0.0, 0.4, 0.4));
}

#[test]
fn flip_reverse_and_smooth_all_keep_a_valid_curve() {
    let ctx = egui::Context::default();
    let mut points = line();
    add_at(&mut points, 0.3, &ctx);
    points[0].after = Segment::Bend;
    points[0].bend = 0.5;
    let before = points.clone();
    flip(&mut points);
    flip(&mut points);
    assert_eq!(points, before);
    reverse(&mut points);
    assert_eq!(points.first().unwrap().x, 0.0);
    assert_eq!(points.last().unwrap().x, 1.0);
    assert_eq!(points.last().unwrap().after, Segment::Line);
    reverse(&mut points);
    for (a, b) in points.iter().zip(&before) {
        assert!((a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6 && a.after == b.after && (a.bend - b.bend).abs() < 1e-6);
    }
    smooth_all(&mut points);
    assert!(points.iter().all(|p| p.after == Segment::Smooth));
    assert_eq!((points[0].slope, points.last().unwrap().slope), (0.0, 0.0));
}

#[test]
fn a_spike_adds_its_top_and_a_full_curve_refuses_it() {
    let ctx = egui::Context::default();
    let mut points = line();
    assert_eq!(fill(&mut points, 0, Fill::Peak, &ctx), 1);
    assert_eq!(points.len(), 3);
    assert_eq!(points[1].y, 1.0);
    assert_eq!(fill(&mut points, 0, Fill::Exp, &ctx), 0);
    assert_eq!((points[0].after, points[0].bend), (Segment::Bend, 0.6));
    // Exp keeps a bend already its way; Log turns it round
    points[0].bend = 0.3;
    fill(&mut points, 0, Fill::Exp, &ctx);
    assert_eq!(points[0].bend, 0.3);
    fill(&mut points, 0, Fill::Log, &ctx);
    assert_eq!(points[0].bend, -0.6);
}

/// The editor's inside, as its window draws it, on one value: its state and the value in the harness's state.
fn editor_harness(width: f32, param: Param) -> egui_kittest::Harness<'static, (State, Param)> {
    let state = State { open: true, name: "Zoom".into(), ..State::default() };
    egui_kittest::Harness::builder().with_size(Vec2::new(width, 620.0)).with_step_dt(crate::ui_tests::STEP).build_ui_state(
        |ui, (state, param): &mut (State, Param)| {
            if ui.ctx().cumulative_frame_nr() == 0 {
                crate::style::theme(ui.ctx()); // the fonts are used from the next frame
                return;
            }
            let signals = Signals { beat: 1.25, bpm: 128.0, ..Signals::default() };
            ui.painter().rect_filled(ui.max_rect(), 0.0, crate::style::PANEL);
            window::editor(ui, state, Some(param), &signals);
        },
        (state, param),
    )
}

fn on_lfo(lfo: Option<Lfo>) -> Param {
    Param { value: 0.4, modulation: Some(Modulation { lfo: lfo.map(Box::new), ..fresh() }) }
}

#[test]
fn looking_changes_nothing_and_a_shape_picked_is_the_value_s() {
    use egui_kittest::kittest::Queryable;
    // an old show's LFO, opened in the editor, stays on its old path until something is changed
    let mut harness = editor_harness(1080.0, on_lfo(None));
    harness.run_steps(4);
    assert_eq!(harness.state().1.modulation.as_ref().unwrap().lfo, None);
    harness.get_by_label("Pulse").click();
    harness.run_steps(3);
    let lfo = harness.state().1.modulation.as_ref().unwrap().lfo.clone().expect("an LFO of its own");
    assert_eq!(lfo.shape, Wave::Pulse);
    // narrow, the catalogue folds into the header's picker
    harness.set_size(Vec2::new(720.0, 620.0));
    harness.run_steps(3);
    assert!(harness.query_by_label("Offbeat gate").is_none());
}

#[test]
fn draw_curve_starts_from_the_wave_shown_and_done_leaves_it_playing() {
    use egui_kittest::kittest::Queryable;
    // a preset picked over points drawn earlier: Draw curve edits the preset's wave, not the old drawing
    let kick = engine::lfo::built_in().iter().find(|preset| preset.name == "Kick pump").unwrap();
    let mut modulation = kick.modulation();
    let shown = modulation.lfo.clone().unwrap();
    let stale = Lfo { shape: Wave::Saw, ..Lfo::default() }.points_from(0.5);
    modulation.lfo.as_mut().unwrap().points = stale.clone();
    let amount = modulation.amount;
    let mut harness = editor_harness(1080.0, Param { value: 0.4, modulation: Some(modulation) });
    harness.run_steps(4);
    harness.get_by_label("Draw curve").click();
    harness.run_steps(3);
    let lfo = harness.state().1.modulation.as_ref().unwrap().lfo.clone().unwrap();
    assert_eq!(lfo.shape, Wave::Draw);
    assert_eq!(lfo.points, shown.points_from(amount));
    assert_ne!(lfo.points, stale);
    // a catalogue row: only the catalogue shows it
    assert!(harness.query_by_label("Offbeat gate").is_none(), "the curve editor takes the catalogue's room");
    // Done: the drawn wave plays on, shown as the other waves are, with the catalogue back
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert!(!harness.state().0.curve.editing);
    assert_eq!(harness.state().1.modulation.as_ref().unwrap().lfo.as_ref().unwrap().shape, Wave::Draw);
    assert!(harness.query_by_label("Offbeat gate").is_some());
    // Draw curve again edits the drawing as it is
    let drawn = harness.state().1.modulation.as_ref().unwrap().lfo.as_ref().unwrap().points.clone();
    harness.get_by_label("Draw curve").click();
    harness.run_steps(3);
    assert!(harness.state().0.curve.editing);
    assert_eq!(harness.state().1.modulation.as_ref().unwrap().lfo.as_ref().unwrap().points, drawn);
}

#[test]
fn save_as_preset_names_it_inline_in_the_catalogue() {
    use egui_kittest::kittest::Queryable;
    let mut harness = editor_harness(1080.0, on_lfo(Some(Lfo { shape: Wave::Pulse, ..Lfo::default() })));
    harness.run_steps(4);
    harness.get_by_label("Save as preset…").click();
    harness.run_steps(3);
    assert_eq!(harness.state().0.saving.as_ref().map(|naming| naming.text.as_str()), Some("My LFO"));
    // a built-in's name can't be saved
    harness.state_mut().0.saving.as_mut().unwrap().text = "Sine".into();
    harness.run_steps(3);
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    assert!(take_asks(&harness.ctx).is_empty());
    harness.state_mut().0.saving.as_mut().unwrap().text = "Mine".into();
    harness.run_steps(3);
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    let asks = take_asks(&harness.ctx);
    assert!(matches!(asks.as_slice(), [Ask::Store(draft)] if draft.name == "Mine" && draft.saving.is_some()), "{asks:?}");
    assert!(harness.state().0.saving.is_none(), "the row goes back to its button");
    assert!(harness.query_by_label("Save as preset…").is_some());
}

#[test]
fn the_header_s_picker_names_a_preset_in_its_own_place() {
    use egui_kittest::kittest::Queryable;
    // narrow, the catalogue is the header's picker: Save as preset… there turns the picker into the name's line
    let mut harness = editor_harness(720.0, on_lfo(Some(Lfo { shape: Wave::Pulse, ..Lfo::default() })));
    harness.run_steps(4);
    // the menu's presets scroll, so Save as preset… under them is in sight in the editor's 620 px
    harness.get_by_label("Preset: Custom").click();
    harness.run_steps(3);
    harness.run_steps(3);
    harness.get_by_label("Save as preset…").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Preset: Custom").is_none(), "the line takes the picker's place");
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    let asks = take_asks(&harness.ctx);
    assert!(matches!(asks.as_slice(), [Ask::Store(draft)] if draft.name == "My LFO"), "{asks:?}");
    assert!(harness.query_by_label("Preset: Custom").is_some(), "the picker is back");
}

#[test]
fn rename_types_the_name_on_the_preset_s_row() {
    use egui_kittest::kittest::Queryable;
    let mut harness = editor_harness(1080.0, on_lfo(None));
    let mine = engine::lfo::Preset::from("Mine", engine::lfo::YOURS, &fresh());
    share(&harness.ctx, Shared { presets: Arc::new(vec![mine]), ..Shared::default() });
    // searched for, so its row is in sight (Yours comes after the built-in folders)
    harness.state_mut().0.search = "Mine".into();
    harness.run_steps(4);
    harness.get_by_label("Mine").click_secondary();
    harness.run_steps(3);
    harness.get_by_label("Rename").click();
    harness.run_steps(3);
    assert!(harness.state().0.renaming.is_some());
    // a built-in's name is refused, and the row keeps typing
    harness.state_mut().0.renaming.as_mut().unwrap().1.text = "Sine".into();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert!(matches!(take_asks(&harness.ctx).as_slice(), [Ask::Refuse(_)]));
    assert!(harness.state().0.renaming.is_some());
    harness.state_mut().0.renaming.as_mut().unwrap().1.text = "Ours".into();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    let asks = take_asks(&harness.ctx);
    assert!(
        matches!(asks.as_slice(), [Ask::Store(draft)] if draft.name == "Ours" && draft.renaming.as_deref() == Some("Mine")),
        "{asks:?}"
    );
    assert!(harness.state().0.renaming.is_none());
}

#[test]
fn a_value_moved_by_another_source_offers_use_lfo() {
    use egui_kittest::kittest::Queryable;
    let mut param = on_lfo(None);
    param.modulation.as_mut().unwrap().source = Source::Bass;
    let mut harness = editor_harness(1080.0, param);
    harness.run_steps(3);
    harness.get_by_label("Use LFO").click();
    harness.run_steps(3);
    assert_eq!(harness.state().1.modulation.as_ref().unwrap().source, Source::Lfo);
}

/// `FRAKTVLIZER_SHOT=<dir>`: the editor wide and narrow (lfo-wide.png, lfo-narrow.png), a preset pointed at
/// (lfo-pointed.png), Draw's curve editor with a point picked (lfo-draw.png) and Save as preset's dialog
/// (lfo-save.png).
#[test]
#[ignore]
fn render_the_lfo_editor() {
    let Ok(out) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let out = std::path::Path::new(&out);
    let kick = engine::lfo::built_in().iter().find(|preset| preset.name == "Kick pump").unwrap();
    let mut harness = editor_harness(1080.0, Param { value: 0.4, modulation: Some(kick.modulation()) });
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(out.join("lfo-wide.png")).unwrap();
    harness.state_mut().0.pointed = engine::lfo::built_in().iter().find(|preset| preset.name == "Wobble").cloned();
    harness.run_steps(1);
    harness.render().unwrap().save(out.join("lfo-pointed.png")).unwrap();
    harness.state_mut().0.pointed = None;
    harness.set_size(Vec2::new(720.0, 620.0));
    harness.run_steps(4);
    harness.render().unwrap().save(out.join("lfo-narrow.png")).unwrap();
    // the header's picker naming a preset in its place (lfo-narrow-save.png)
    let header = Id::unique("lfo header naming");
    harness.ctx.data_mut(|data| data.insert_temp(header, naming::Naming::new("Kick pump 2")));
    harness.run_steps(3);
    harness.render().unwrap().save(out.join("lfo-narrow-save.png")).unwrap();
    harness.ctx.data_mut(|data| data.remove::<naming::Naming>(header));
    let mut draw = Lfo { shape: Wave::Draw, ..Lfo::default() };
    draw.points = draw.points_from(0.5);
    let ctx = egui::Context::default();
    curve::add_at(&mut draw.points, 0.3, &ctx);
    harness.state_mut().1 = on_lfo(Some(draw));
    harness.state_mut().0.curve.picked = Some(1);
    harness.set_size(Vec2::new(1080.0, 620.0));
    harness.run_steps(4);
    harness.render().unwrap().save(out.join("lfo-draw.png")).unwrap();
    // the segment row with the least room (lfo-draw-narrow.png)
    harness.set_size(Vec2::new(720.0, 620.0));
    harness.run_steps(4);
    harness.render().unwrap().save(out.join("lfo-draw-narrow.png")).unwrap();
    harness.set_size(Vec2::new(1080.0, 620.0));
    // Save as preset's name typed at the catalogue's foot, one of the built-ins' (lfo-save.png)
    harness.state_mut().1 = Param { value: 0.4, modulation: Some(kick.modulation()) };
    harness.state_mut().0.saving = Some(naming::Naming::new("Kick pump"));
    harness.run_steps(4);
    harness.render().unwrap().save(out.join("lfo-save.png")).unwrap();
    harness.state_mut().0.saving = None;
    // the value's row in an inspector, its modulation open on the preset (lfo-row.png)
    let mut row = egui_kittest::Harness::builder().with_size(Vec2::new(300.0, 190.0)).with_step_dt(crate::ui_tests::STEP).build_ui_state(
        |ui, param: &mut Param| {
            if ui.ctx().cumulative_frame_nr() == 0 {
                crate::style::theme(ui.ctx());
                ui.data_mut(|data| data.insert_temp(Id::unique(("param", "zoom")).with("open"), true));
                return;
            }
            ui.painter().rect_filled(ui.max_rect(), 0.0, crate::style::PANEL);
            let signals = Signals { beat: 1.25, bpm: 128.0, ..Signals::default() };
            let meta = (0.5, engine::Reading::Plain, "");
            crate::params::param_with(ui, "zoom", "Zoom", param, meta, &signals, 280.0, 0.0, |_| {});
        },
        Param { value: 0.4, modulation: Some(kick.modulation()) },
    );
    row.run_steps(4);
    row.render().unwrap().save(out.join("lfo-row.png")).unwrap();
}

#[test]
fn a_preset_s_label_says_when_it_was_edited() {
    let shared = Shared::default();
    let preset = &engine::lfo::built_in()[0];
    let mut m = preset.modulation();
    assert_eq!(window::preset_label(&m, &shared), preset.name);
    m.amount = -m.amount + 0.1;
    assert_eq!(window::preset_label(&m, &shared), format!("{} (edited)", preset.name));
    assert_eq!(window::preset_label(&fresh(), &shared), "Custom");
}
