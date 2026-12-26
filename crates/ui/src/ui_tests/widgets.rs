//! The shared widgets: value boxes, the Info View, context menus, the browser's folders.

use super::*;
use crate::files::InfoView;
use eframe::egui::Rect;

/// A harness drawing one value box, 200 points wide, over 0..1 with default 0.25.
fn value_box() -> Harness<'static, f32> {
    Harness::builder().with_size(Vec2::new(300.0, 80.0)).with_step_dt(STEP).build_ui_state(
        |ui, value: &mut f32| {
            Value::new("Scale", value, 0.0..=1.0).default(0.25).show(ui, 200.0).hint(ui, "value");
        },
        0.5,
    )
}

#[test]
fn a_value_box_drags_by_distance_fine_with_shift_types_and_resets() {
    let mut harness = value_box();
    style::theme(&harness.ctx);
    harness.run_steps(2);
    let rect = harness.get_by_label("Scale").rect();
    // a click does not jump the value to where it lands
    drag(&mut harness, rect.center(), Vec2::new(60.0, 0.0), Modifiers::NONE);
    let dragged = *harness.state();
    assert!(dragged > 0.65 && dragged < 0.81, "dragged a third of the box: {dragged}");
    drag(&mut harness, rect.center(), Vec2::new(60.0, 0.0), Modifiers::SHIFT);
    let fine = *harness.state() - dragged;
    assert!(fine > 0.0 && fine < 0.04, "a tenth as far with shift: {fine}");
    // up counts like right
    drag(&mut harness, rect.center(), Vec2::new(0.0, 40.0), Modifiers::NONE);
    assert!(*harness.state() < dragged + fine, "dragging down lowers it");

    // click without moving, wait past the double-click time, type
    click(&mut harness, rect.center());
    harness.run_steps(10);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("0.7".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!((*harness.state() - 0.7).abs() < 1e-6, "typed: {}", harness.state());

    click(&mut harness, rect.center());
    click(&mut harness, rect.center());
    harness.run_steps(10);
    assert_eq!(*harness.state(), 0.25, "a double-click resets and does not start typing");
    assert!(harness.query_by_role(egui::accesskit::Role::TextInput).is_none());
}

#[test]
fn tab_while_typing_commits_and_opens_the_next_box_for_typing() {
    let mut harness = Harness::builder().with_size(Vec2::new(300.0, 80.0)).with_step_dt(STEP).build_ui_state(
        |ui, (w, h): &mut (f32, f32)| {
            ui.horizontal(|ui| {
                Value::new("Width", w, 1.0..=8192.0).integer().show(ui, 140.0).hint(ui, "value");
                Value::new("Height", h, 1.0..=8192.0).integer().show(ui, 140.0).hint(ui, "value");
            });
        },
        (1920.0, 1080.0),
    );
    style::theme(&harness.ctx);
    harness.run_steps(2);
    let width = harness.get_by_label("Width").rect().center();
    click(&mut harness, width);
    harness.run_steps(10);
    harness.event(Event::Text("1280".into()));
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    harness.event(Event::Text("720".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(*harness.state(), (1280.0, 720.0));
}

#[test]
fn hovering_a_control_fills_the_info_view_and_it_stays() {
    let mut harness = value_box();
    style::theme(&harness.ctx);
    harness.run_steps(2);
    assert_eq!(info::current(&harness.ctx).title, "Info");
    harness.get_by_label("Scale").hover();
    harness.run_steps(2);
    assert_eq!(info::current(&harness.ctx).title, "Value");
    harness.event(Event::PointerMoved(Pos2::new(290.0, 70.0))); // empty space
    harness.run_steps(2);
    assert_eq!(info::current(&harness.ctx).title, "Value", "kept while the pointer crosses empty space");
}

/// A value box at the top and a left column's Info View at the foot, then the frame's end as the
/// app runs it (`info::card`), which writes a pin click into the state as `App::info_card` does.
fn column_foot(mode: InfoView) -> Harness<'static, InfoView> {
    Harness::builder().with_size(Vec2::new(crate::shell::LEFT - 1.0, 400.0)).with_step_dt(STEP).build_ui_state(
        |ui, mode: &mut InfoView| {
            if ui.ctx().cumulative_frame_nr() == 0 {
                style::theme(ui.ctx()); // the fonts are used from the next frame
                return;
            }
            let mut value = 0.5;
            Value::new("Scale", &mut value, 0.0..=1.0).default(0.25).show(ui, 200.0).hint(ui, "value");
            let full = ui.max_rect();
            // a second box just above the folded line, where the card would rise over it
            let low = Rect::from_min_size(Pos2::new(full.left(), full.bottom() - 60.0), Vec2::new(200.0, 22.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
                Value::new("Low", &mut value, 0.0..=1.0).show(ui, 200.0).hint(ui, "value");
            });
            let foot = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - info::foot_height(ui.ctx())), full.max);
            info::foot(ui, foot);
            if let Some(asked) = info::card(ui.ctx(), *mode) {
                *mode = asked;
            }
        },
        mode,
    )
}

/// While it rises, the card (and so its pin) is there only while it is up.
fn card_up(harness: &Harness<InfoView>) -> bool {
    harness.query_by_label("Pin the Info View").is_some()
}

#[test]
fn pointing_at_a_value_box_raises_the_card_after_a_wait_and_leaving_sinks_it_after_a_delay() {
    let mut harness = column_foot(InfoView::Rises);
    harness.run_steps(2);
    assert_eq!(info::foot_height(&harness.ctx), info::FOLDED_HEIGHT);
    assert!(!card_up(&harness));
    harness.get_by_label("Scale").hover();
    // the first step after the hover is the pointer's first frame on it
    harness.run_steps(3); // 0.1 s on
    assert!(!card_up(&harness), "it waits before rising");
    harness.run_steps(4); // 0.3 s on
    assert!(card_up(&harness), "it rose");
    harness.event(Event::PointerMoved(Pos2::new(210.0, 60.0))); // empty space above the card
    harness.run_steps(4); // 0.2 s
    assert!(card_up(&harness), "it stays a moment after the pointer left");
    harness.run_steps(6); // 0.5 s
    assert!(!card_up(&harness), "it sank");

    // a control where the card would rise keeps its place under the pointer: no card over it
    harness.get_by_label("Low").hover();
    harness.run_steps(8);
    assert!(!card_up(&harness), "the card would cover the control the pointer is on");
    harness.get_by_label("Scale").hover();
    harness.run_steps(1);
    assert!(card_up(&harness), "pointed at since, so it rises at once off that control");
    harness.event(Event::PointerMoved(Pos2::new(210.0, 60.0)));
    harness.run_steps(10);

    // moving on down onto the risen card, towards a row under it (a list's end), sinks it at once and
    // keeps it down, so that row can be reached
    harness.get_by_label("Scale").hover();
    harness.run_steps(8);
    assert!(card_up(&harness));
    harness.get_by_label("Low").hover();
    harness.run_steps(2);
    assert!(!card_up(&harness), "the card sank under the pointer");
    harness.run_steps(8);
    assert!(!card_up(&harness), "and stays down while the pointer is on the row under it");
    harness.event(Event::PointerMoved(Pos2::new(210.0, 60.0)));
    harness.run_steps(10);

    // the pin keeps it open: the setting becomes Always open, and the box takes the foot
    harness.get_by_label("Scale").hover();
    harness.run_steps(8);
    harness.get_by_label("Pin the Info View").click();
    harness.run_steps(2);
    assert_eq!(*harness.state(), InfoView::Open);
    assert_eq!(info::foot_height(&harness.ctx), crate::shell::INFO_HEIGHT);
    assert!(card_up(&harness), "the open box has the pin, lit");
}

/// The window's rect and the left column's content rect in a 1440 × 900 window, with the setting as `mode`.
fn left_column(mode: InfoView) -> (Rect, Rect) {
    let mut harness = Harness::builder().with_size(Vec2::new(1440.0, 900.0)).with_step_dt(STEP).build_ui_state(
        |ui, state: &mut (InfoView, Rect, Rect)| {
            if ui.ctx().cumulative_frame_nr() == 0 {
                style::theme(ui.ctx()); // the fonts are used from the next frame
                return;
            }
            state.1 = ui.max_rect();
            let sides = crate::shell::Sides::new("Browser", "Inspector");
            crate::shell::columns(state, ui, &mut (), sides, |state, ui, _| state.2 = ui.max_rect(), |_, _, _| {}, |_, _, _| {});
            info::card(ui.ctx(), state.0);
        },
        (mode, Rect::NOTHING, Rect::NOTHING),
    );
    harness.run_steps(3);
    (harness.state().1, harness.state().2)
}

#[test]
fn always_open_lays_the_left_column_out_as_before_and_rises_gives_its_lists_the_height() {
    let (window, open) = left_column(InfoView::Open);
    // as `columns` laid it out before the fold: the column's width less its edges, over a 200 px Info View
    let before =
        Rect::from_min_max(window.min, Pos2::new(window.left() + crate::shell::LEFT - 2.0, window.bottom() - crate::shell::INFO_HEIGHT));
    assert_eq!(open, before);
    let (_, rises) = left_column(InfoView::Rises);
    assert_eq!(rises, Rect::from_min_max(before.min, Pos2::new(before.right(), window.bottom() - info::FOLDED_HEIGHT)));
}

/// `FRAKTVLIZER_SHOT=<dir>`: Perform with the folded line, then the card risen over the browser.
#[test]
#[ignore]
fn render_the_info_card() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let dir = std::path::Path::new(&dir);
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(dir.join("info-folded.png")).unwrap();
    harness.get_all_by_label_contains("Speed").next().expect("a Speed box").hover();
    harness.run_steps(8);
    harness.render().unwrap().save(dir.join("info-card.png")).unwrap();
    harness.state_mut().prefs.info_view = InfoView::Open;
    harness.run_steps(4);
    harness.render().unwrap().save(dir.join("info-open.png")).unwrap();
}

#[test]
fn a_context_menu_opens_on_right_click_feeds_the_info_view_and_picks() {
    let mut harness = Harness::builder().with_size(Vec2::new(400.0, 400.0)).with_step_dt(STEP).build_ui_state(
        |ui, picked: &mut Vec<&'static str>| {
            let response = crate::widgets::Button::new("Clip").show(ui);
            crate::menu::context(&response, |ui| {
                if crate::menu::item(ui, "Play", "Click", "Plays this clip on its layer.") {
                    picked.push("play");
                }
                if crate::menu::item(ui, "Rename", "R", "Gives the clip its own name.") {
                    picked.push("rename");
                }
                if crate::menu::danger(ui, "Clear slot", "⌫", "Removes the clip.") {
                    picked.push("clear");
                }
            });
        },
        Vec::new(),
    );
    style::theme(&harness.ctx);
    harness.run_steps(2);
    harness.get_by_label("Clip").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Clear slot").hover();
    harness.run_steps(2);
    assert_eq!(info::current(&harness.ctx), info::Info::new("Clear slot", "Removes the clip.").key("⌫", "Clear slot"));
    harness.get_by_label("Play").click();
    harness.run_steps(2);
    assert_eq!(harness.state(), &vec!["play"]);
    assert!(harness.query_by_label("Clear slot").is_none(), "the menu closed");
    // a menu letter works while its menu is open, and only then
    harness.key_press(Key::R);
    harness.run_steps(2);
    assert_eq!(harness.state(), &vec!["play"]);
    harness.get_by_label("Clip").click_secondary();
    harness.run_steps(2);
    harness.key_press(Key::R);
    harness.run_steps(2);
    assert_eq!(harness.state(), &vec!["play", "rename"]);
}

#[test]
fn a_node_parameter_opens_its_modulation_under_the_value_not_beside_it() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.state_mut().node = Some(patch(&harness).nodes[1].id);
    harness.run_steps(3);
    let wave = harness.get_all_by_label("Modulation off").next().unwrap().rect();
    harness.get_all_by_label("Modulation off").next().unwrap().click();
    harness.run_steps(3);
    let source = harness.get_by_label_contains("Source: ").rect();
    assert!(source.top() > wave.bottom(), "the modulation row sits under the value: {source:?} vs {wave:?}");
    let fader = harness.get_all_by_label("Show in Perform").next().unwrap().rect();
    assert!((fader.center().y - wave.center().y).abs() < 1.0, "the fader stays on the value's line");
}

/// A1: an envelope's row shows its start and four stages inside the row's width, and picking a
/// gate as its start keeps its times.
#[test]
fn an_envelope_shows_its_start_and_stages_and_a_gate_keeps_its_times() {
    let envelope = engine::Envelope { attack: 40, ..Default::default() };
    let modulation = engine::Modulation {
        source: engine::Source::Envelope(envelope),
        amount: 0.5,
        shape: engine::Shape::Sine,
        beats: 1.0,
        gate: 0.0,
        ..Default::default()
    };
    let param = engine::Param { value: 0.2, modulation: Some(modulation) };
    let mut harness = Harness::builder()
        .with_size(Vec2::new(300.0, 160.0))
        .with_step_dt(STEP)
        .build_ui_state(|ui, param: &mut engine::Param| crate::params::modulation_row(ui, param, 260.0, false, 0.0), param);
    harness.run_steps(2);
    let left = harness.get_by_label_contains("Start: Kick").rect().left();
    for label in ["Attack", "Decay", "Sustain %", "Release"] {
        let rect = harness.get_by_label_contains(label).rect();
        assert!(rect.right() <= left + 260.5, "{label} runs past the row: {rect:?}");
    }
    harness.get_by_label_contains("Start: ").click();
    harness.run_steps(2);
    harness.get_by_label("Gate 2").click();
    harness.run_steps(2);
    let Some(engine::Modulation { source: engine::Source::Envelope(now), .. }) = harness.state().modulation else {
        panic!("still an envelope")
    };
    assert_eq!(now, engine::Envelope { trigger: 2, ..envelope });
}

fn on(source: engine::Source) -> engine::Param {
    engine::Param { value: 0.2, modulation: Some(engine::Modulation { source, ..Default::default() }) }
}

/// A value's modulation row, open, 280 wide, at the beat in `beat`.
fn modulation_rows(param: engine::Param, height: f32, beat: f32) -> Harness<'static, engine::Param> {
    Harness::builder().with_size(Vec2::new(300.0, height)).with_step_dt(STEP).build_ui_state(
        move |ui, param: &mut engine::Param| {
            if ui.ctx().cumulative_frame_nr() == 0 {
                style::theme(ui.ctx()); // the fonts are used from the next frame
                ui.data_mut(|data| data.insert_temp(egui::Id::unique(("param", "zoom")).with("open"), true));
                return;
            }
            ui.painter().rect_filled(ui.max_rect(), 0.0, style::PANEL);
            let signals = engine::Signals { beat, bpm: 128.0, bands: [0.6, 0.3, 0.2], ..Default::default() };
            let meta = (0.5, engine::Reading::Plain, "");
            crate::params::param_with(ui, "zoom", "Zoom", param, meta, &signals, 280.0, 0.0, |_| {});
        },
        param,
    )
}

fn pick(harness: &mut Harness<'static, engine::Param>, picker: &str, option: &str) {
    harness.get_by_label_contains(picker).click();
    harness.run_steps(3);
    harness.get_by_label(option).click();
    harness.run_steps(3);
}

/// + Modulator puts a sound beside an LFO, Mix changes how it joins, and Off takes away only its own row.
#[test]
fn a_value_takes_a_second_modulator_and_gives_up_either() {
    let mut harness = modulation_rows(on(engine::Source::Lfo), 420.0, 1.0);
    harness.run_steps(3);
    harness.get_by_label("+ Modulator").click();
    harness.run_steps(3);
    let with = |harness: &Harness<'static, engine::Param>| harness.state().modulation.as_ref().unwrap().with.clone();
    assert_eq!((with(&harness).len(), with(&harness)[0].how), (1, engine::How::Add));
    assert_eq!(with(&harness)[0].modulation.source, engine::Source::Bass);
    pick(&mut harness, "Mix: ", "Multiply");
    assert_eq!(with(&harness)[0].how, engine::How::Multiply);
    let mut other = modulation_rows(harness.state().clone(), 420.0, 1.0);
    other.run_steps(3);
    // the second's Off leaves the first
    pick(&mut harness, "Source: Bass", "Off");
    assert_eq!((harness.state().modulation.as_ref().unwrap().source, with(&harness).len()), (engine::Source::Lfo, 0));
    // the first's Off moves the second up
    pick(&mut other, "Source: LFO", "Off");
    assert_eq!((other.state().modulation.as_ref().unwrap().source, with(&other).len()), (engine::Source::Bass, 0));
}

/// The LFO editor opened from a further modulator names that one, and leaves the value alone once it is gone from there.
#[test]
fn the_lfo_editor_opens_on_a_second_modulator() {
    let mut param = on(engine::Source::Bass);
    let lfo = on(engine::Source::Lfo).modulation.unwrap();
    param.modulation.as_mut().unwrap().with = vec![engine::With { how: engine::How::Add, modulation: lfo }];
    let mut harness = modulation_rows(param, 420.0, 1.0);
    harness.set_size(Vec2::new(1400.0, 1000.0));
    harness.run_steps(3);
    harness.get_by_label("Edit LFO…").click();
    harness.run_steps(4);
    // drawn inside the harness's own window, as it has only one
    assert!(harness.query_by_label_contains("modulator 2").is_some(), "the editor names the second modulator");
    assert_eq!(harness.state().modulation.as_ref().unwrap().with.len(), 1);
    // as Off on the first leaves it (the editor covers its picker here, in the app it is a window of its own)
    let promoted = on(engine::Source::Lfo);
    *harness.state_mut() = promoted.clone();
    harness.run_steps(4);
    assert_eq!(*harness.state(), promoted, "an editor whose modulator moved up changes nothing");
}

/// Every type of Random shows its own values inside the row, and one never touched stays as it was.
#[test]
fn random_shows_what_its_type_has_and_a_locked_loop_keeps_what_plays() {
    let mut harness = modulation_rows(on(engine::Source::Random), 300.0, 100.0);
    harness.run_steps(3);
    assert_eq!(harness.state().modulation.as_ref().unwrap().random, None, "looking changes nothing");
    let types: [(&str, &[&str]); 5] = [
        ("Perlin", &["Octaves", "Roughness"]),
        ("Loop", &["Steps", "Lock", "Glide"]),
        ("Attractor", &["System: Lorenz", "Axis: X"]),
        ("Bernoulli", &["Chance", "Glide"]),
        ("S&H", &["Glide"]),
    ];
    for (name, values) in types {
        pick(&mut harness, "Type: ", name);
        for value in values {
            let rect = harness.get_by_label_contains(value).rect();
            assert!(rect.right() <= 290.0, "{name}'s {value} runs past the row: {rect:?}");
        }
    }
    pick(&mut harness, "Type: ", "Loop");
    let random = |harness: &Harness<'static, engine::Param>| harness.state().modulation.as_ref().unwrap().random.clone().unwrap();
    let before = random(&harness);
    let heard: Vec<f32> = (96..104).map(|step| before.at(step as f32)).collect();
    let lock = harness.get_by_label_contains("Lock").rect();
    drag(&mut harness, lock.center(), Vec2::new(200.0, 0.0), Modifiers::NONE);
    let locked = random(&harness);
    assert_eq!(locked.lock, 1.0);
    let after: Vec<f32> = (960..968).map(|step| locked.at(step as f32)).collect();
    assert_eq!(after, heard, "locked, the loop goes on as it was heard");
}

/// `FRAKTVLIZER_SHOT=<folder>`: each type of Random, and a value with three modulators.
#[test]
#[ignore = "writes pictures"]
fn render_the_modulators() {
    let Ok(out) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let save = |name: String, param, height| {
        let mut harness = modulation_rows(param, height, 1.25);
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(std::path::Path::new(&out).join(name)).unwrap();
    };
    for kind in engine::random::RandomKind::ALL {
        let mut param = on(engine::Source::Random);
        param.modulation.as_mut().unwrap().random = Some(Box::new(engine::Random { kind, ..Default::default() }));
        save(format!("random-{kind:?}.png"), param, 160.0);
    }
    let mut param = on(engine::Source::Lfo);
    let with = |how, source| engine::With { how, modulation: on(source).modulation.unwrap() };
    param.modulation.as_mut().unwrap().with =
        vec![with(engine::How::Multiply, engine::Source::Bass), with(engine::How::Add, engine::Source::Random)];
    save("stack.png".into(), param, 410.0);
}

const TYPES: [&str; 7] = ["Cut", "Fade", "Wipe", "Slide", "Zoom", "Luma", "Dissolve"];

/// A picker set to Fade, and a button whose right-click menu runs do, edit, map, destroy.
fn picker_and_menu() -> Harness<'static> {
    Harness::builder().with_size(Vec2::new(520.0, 420.0)).with_step_dt(STEP).build_ui(|ui| {
        style::theme(ui.ctx());
        ui.add_space(200.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            crate::widgets::picker(ui, "Type", "Fade", 200.0, |ui| {
                for name in TYPES {
                    crate::menu::choice(ui, name, "", name == "Fade");
                }
            });
            ui.add_space(20.0);
            let clip = crate::widgets::Button::new("Clip").show(ui);
            crate::menu::context(&clip, |ui| {
                for (label, key) in [("Cut", "⌘X"), ("Copy", "⌘C"), ("Paste", "⌘V"), ("Duplicate", "⌘D")] {
                    crate::menu::item(ui, label, key, "");
                }
                crate::menu::separator(ui);
                crate::menu::item(ui, "Rename", "", "");
                crate::menu::submenu(ui, "Transition in", "", |ui| crate::menu::item(ui, "Fade", "", ""));
                crate::menu::item(ui, "Map to control…", "", "");
                crate::menu::danger(ui, "Delete", "⌫", "");
            });
        });
    })
}

#[test]
fn a_picker_opens_with_its_choice_over_it() {
    let mut harness = picker_and_menu();
    harness.run_steps(2);
    let picker = harness.get_by_label("Type: Fade").rect();
    harness.get_by_label("Type: Fade").click();
    harness.run_steps(4);
    let fade = harness.get_all_by_label("Fade").map(|node| node.rect()).find(|rect| *rect != picker).expect("the list's Fade");
    assert!(picker.contains(fade.center()), "Fade at {fade:?} over the picker at {picker:?}");
}

/// `FRAKTVLIZER_SHOT=<dir>`: a picker's list open (`menus-picker.png`) and a context menu with
/// Delete under the pointer (`menus-context.png`), to set beside the `CMenus` board.
#[test]
#[ignore]
fn render_the_menus() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let dir = std::path::Path::new(&dir);
    let mut harness = picker_and_menu();
    harness.run_steps(2);
    harness.get_by_label("Type: Fade").click();
    harness.run_steps(4);
    let wipe = harness.get_by_label("Wipe").rect().center();
    harness.event(Event::PointerMoved(wipe));
    harness.run_steps(2);
    harness.render().expect("a GPU to render with").save(dir.join("menus-picker.png")).unwrap();
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    harness.get_by_label("Clip").click_secondary();
    harness.run_steps(4);
    let delete = harness.get_by_label("Delete").rect().center();
    harness.event(Event::PointerMoved(delete));
    harness.run_steps(2);
    harness.render().unwrap().save(dir.join("menus-context.png")).unwrap();
}

/// `FRAKTVLIZER_SHOT=<file>.png`: lines where Geist Mono shares a baseline with Inter (a readout, a
/// value box, a strip's right text), at 2× so a half-point shift shows: for judging `style::MONO_NUDGE`.
#[test]
#[ignore]
fn render_mixed_baselines() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = Harness::builder().with_size(Vec2::new(360.0, 120.0)).with_pixels_per_point(2.0).build_ui(|ui| {
        style::theme(ui.ctx());
        egui::Frame::new().fill(style::PANEL).inner_margin(10.0).show(ui, |ui| {
            crate::meta::Meta::new().keyed("Screen 1", "1920 × 1080", style::DIM).show(ui);
            let mut speed = 1.0;
            Value::new("Speed", &mut speed, 0.0..=4.0).default(1.0).suffix("×").show(ui, 200.0);
            ui.label(egui::RichText::new("BPM").font(style::body(12.0)));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Layer effects").font(style::medium(11.5)));
                ui.label(egui::RichText::new("0 1 2 60 fps").font(style::mono(11.0)));
                ui.label(egui::RichText::new("Settings 60 fps").font(style::body(11.0)));
            });
        });
    });
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// `FRAKTVLIZER_SHOT=<dir>`: every button kind in every state on one sheet (`buttons.png`), to set
/// beside the `CButtons` board, then each kind's first button hovered and held down
/// (`buttons-hover-<kind>.png`, `buttons-pressed-<kind>.png`): one pointer can't hover them all.
#[test]
#[ignore]
fn render_the_buttons() {
    use crate::widgets::{Button, segmented};
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let dir = std::path::Path::new(&dir);
    // each kind: its name, its text, and its button with the state switches given (on, enabled)
    type Kind = (&'static str, &'static str, fn(&'static str, bool, bool) -> Button<'static>);
    const KINDS: [Kind; 8] = [
        ("button", "Store A", |text, on, enabled| Button::new(text).on(on).enabled(enabled)),
        ("quiet", "Identify", |text, on, enabled| Button::new(text).quiet().on(on).enabled(enabled)),
        ("toggle", "Snap", |text, on, enabled| Button::new(text).toggle(on).enabled(enabled)),
        ("not-the-show", "Test pattern", |text, on, enabled| Button::new(text).toggle(on).not_the_show().enabled(enabled)),
        ("danger", "Delete", |text, on, enabled| Button::new(text).danger().on(on).enabled(enabled)),
        ("key", "Still", |text, on, enabled| Button::new(text).key("F10").on(on).enabled(enabled)),
        ("default", "Load, keep it", |text, _, enabled| Button::new(text).key("↵").default().enabled(enabled)),
        ("picked", "Deck 2", |text, on, enabled| Button::new(text).quiet().picked(on).enabled(enabled)),
    ];
    let mut harness = Harness::builder().with_size(Vec2::new(720.0, 330.0)).build_ui(|ui| {
        style::theme(ui.ctx());
        egui::Frame::new().fill(style::GROUND).inner_margin(12.0).show(ui, |ui| {
            egui::Grid::new("buttons").spacing(Vec2::new(18.0, 8.0)).show(ui, |ui| {
                for heading in ["", "Rest", "On", "Disabled", "Disabled, on"] {
                    ui.label(style::caps(heading));
                }
                ui.end_row();
                for (name, text, button) in KINDS {
                    ui.label(name);
                    for (on, enabled) in [(false, true), (true, true), (false, false), (true, false)] {
                        button(text, on, enabled).show(ui);
                    }
                    ui.end_row();
                }
                ui.label("segmented");
                segmented(ui, &["Content", "Outlines"], 0, None);
                ui.end_row();
            });
        });
    });
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("buttons.png")).unwrap();
    for (name, text, _) in KINDS {
        let at = harness.get_all_by_label(text).next().expect("the kind's rest button").rect().center();
        harness.event(Event::PointerMoved(at));
        harness.run_steps(2);
        harness.render().unwrap().save(dir.join(format!("buttons-hover-{name}.png"))).unwrap();
        press(&harness, at, true, Modifiers::NONE);
        harness.run_steps(2);
        harness.render().unwrap().save(dir.join(format!("buttons-pressed-{name}.png"))).unwrap();
        press(&harness, at, false, Modifiers::NONE);
        harness.run_steps(2);
    }
}

/// What the picker test draws: the colour, the channel Map to control… came back with, whether the swatch is drawn.
type PickerTest = (engine::Colour, Option<usize>, bool);

/// The colour picker opens from its swatch; a channel's Source menu and its Map to control…, picked from inside
/// it, leave it open; a click outside closes it and puts the colour first in Recent; a picker whose swatch
/// stopped drawing while open comes back closed.
#[test]
fn the_colour_picker_modulates_a_channel_and_remembers_the_colour_it_closed_on() {
    let mut harness = Harness::builder().with_size(Vec2::new(400.0, 400.0)).with_step_dt(STEP).build_ui_state(
        |ui, (colour, mapped, drawn): &mut PickerTest| {
            if !*drawn {
                return;
            }
            let offers = crate::colour_picker::Offers::ALL;
            let hint = || crate::info::Info::new("Colour", "");
            let size = Vec2::new(40.0, 22.0);
            *mapped = crate::colour_picker::colour_button(ui, "test", colour, &engine::Signals::default(), size, offers, hint).or(*mapped);
        },
        (engine::Colour::from([0.565, 0.271, 0.98]), None, true),
    );
    style::theme(&harness.ctx);
    harness.run_steps(2);
    harness.get_by_label("Colour #9045FA").click();
    harness.run_steps(3);
    assert!(crate::colour_picker::popup_open(&harness.ctx), "key handlers see it open");
    let waves = harness.get_all_by_label("Modulation off").count();
    assert_eq!(waves, 3, "one wave button a channel");
    harness.get_all_by_label("Modulation off").next().unwrap().click();
    harness.run_steps(3);
    harness.get_by_label("Source: Off").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Hue").is_some(), "the Source menu left the picker open");
    harness.get_by_label("LFO").click();
    harness.run_steps(3);
    assert!(harness.state().0.hue.modulation.is_some(), "the Hue is on an LFO");
    assert!(harness.query_by_label("Hue").is_some(), "the picker stayed open");
    harness.get_by_label("Saturation").click_secondary();
    harness.run_steps(3);
    harness.get_by_label("Map to control…").click();
    harness.run_steps(3);
    assert_eq!(harness.state().1, Some(1), "Map to control… on Saturation");
    assert!(harness.query_by_label("Hue").is_some(), "the menu left the picker open");
    click(&mut harness, Pos2::new(390.0, 390.0));
    harness.run_steps(3);
    assert!(harness.query_by_label("Hue").is_none(), "a click outside closed it");
    let recent = harness.ctx.data(|data| data.get_temp::<Vec<[f32; 3]>>(crate::colour_picker::recent_id())).unwrap();
    assert_eq!(recent.iter().map(|&rgb| crate::colour_picker::hex(rgb)).collect::<Vec<_>>(), ["#9045FA"]);

    // open, then the swatch goes (another workspace, another clip) and comes back: closed, nothing remembered
    harness.get_by_label("Colour #9045FA").click();
    harness.run_steps(3);
    harness.state_mut().2 = false;
    harness.run_steps(3);
    harness.state_mut().2 = true;
    harness.run_steps(3);
    assert!(harness.query_by_label("Hue").is_none(), "it came back closed");
    assert!(!crate::colour_picker::popup_open(&harness.ctx));
}

/// The board "B · Hue on an LFO, its row open" redrawn by the app at 2×, the swatch where the board has it
/// (`FRAKTVLIZER_SHOT=<file>.png cargo test -p fraktvlizer render_the_colour_picker -- --ignored`), to lay
/// over the board's frame pixel for pixel.
#[test]
#[ignore]
fn render_the_colour_picker() {
    let Ok(file) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut colour = engine::Colour::from([0.565, 0.271, 0.98]);
    colour.hue.modulation = Some(engine::Modulation {
        source: engine::Source::Lfo,
        amount: 0.25,
        shape: engine::Shape::Sine,
        beats: 1.0,
        gate: 0.0,
        ..Default::default()
    });
    let mut harness = Harness::builder().with_size(Vec2::new(360.0, 440.0)).with_pixels_per_point(2.0).with_step_dt(STEP).build_ui_state(
        |ui, colour: &mut engine::Colour| {
            let swatch = Rect::from_min_size(Pos2::new(62.0, 32.0), Vec2::new(40.0, 22.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(swatch), |ui| {
                let offers = crate::colour_picker::Offers::ALL;
                let hint = || crate::info::Info::new("Colour", "");
                // beat 0.58: the sine's live hue lands near the board's 318°
                let signals = engine::Signals { beat: 0.58, ..engine::Signals::default() };
                crate::colour_picker::colour_button(ui, "board", colour, &signals, swatch.size(), offers, hint);
            });
        },
        colour,
    );
    style::theme(&harness.ctx);
    let board = ["#00E5FF", "#FF2D95", "#FFFFFF", "#47FF6A", "#FF7A00", "#3A3AFF", "#FFE600", "#8A2BE2"];
    for hex in board.iter().rev() {
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap() as f32 / 255.0;
        crate::colour_picker::remember(&harness.ctx, [byte(1), byte(3), byte(5)]);
    }
    harness.run_steps(2);
    harness.get_by_label("Colour #9045FA").click();
    harness.run_steps(3);
    harness.get_by_label("Modulation on").click();
    harness.run_steps(3);
    harness.render().unwrap().save(file).unwrap();
}

/// An Alt-click on a browser folder's heading folds every folder, and another unfolds them all;
/// the Fold all and Unfold all buttons under the tabs too.
#[test]
fn an_alt_click_or_a_button_folds_and_unfolds_every_browser_folder() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let first = crate::view::SOURCE_FOLDERS[0].0;
    harness.get_by_label(first).click_modifiers(egui::Modifiers::ALT);
    harness.run_steps(3);
    let folded = &harness.state().browser_folded;
    assert!(crate::view::SOURCE_FOLDERS.iter().all(|(folder, ..)| folded.contains(folder)), "{folded:?}");
    // the tab's folders only: Favourites, in the Yours tab, keeps its fold
    let none_folded =
        |folded: &std::collections::BTreeSet<&str>| crate::view::SOURCE_FOLDERS.iter().all(|(folder, ..)| !folded.contains(folder));
    harness.get_by_label(first).click_modifiers(egui::Modifiers::ALT);
    harness.run_steps(3);
    assert!(none_folded(&harness.state().browser_folded));
    // the buttons under the tabs do the same
    harness.get_by_label("Fold all").click();
    harness.run_steps(3);
    assert!(harness.state().browser_folded.contains(first));
    harness.get_by_label("Unfold all").click();
    harness.run_steps(3);
    assert!(none_folded(&harness.state().browser_folded));
}
