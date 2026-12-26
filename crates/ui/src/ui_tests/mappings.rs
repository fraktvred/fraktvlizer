//! Mappings: Map to control, Map mode, controller ranges, and mappings following layers and decks.

use super::*;

#[test]
fn map_to_control_from_a_menu_learns_in_place_and_the_controller_then_drives_it() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.get_by_label("Textures, column 2: Plasma").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Map to control…").click();
    harness.run_steps(2);
    assert!(harness.state().learning.is_some(), "learning, without leaving Perform");
    let pad = control::Source::Note { channel: 1, number: 41 };
    send(&mut harness, pad.clone(), 1.0);
    send(&mut harness, pad.clone(), 0.0);
    let mapping = harness.state().mappings.last().unwrap().clone();
    assert_eq!((mapping.source, mapping.target), (Some(pad.clone()), crate::controls::Target::Clip { layer: 1, column: 1 }));
    assert_eq!(harness.state().last_input.as_ref().map(|e| e.device.clone()), Some("Test controller".into()));
    send(&mut harness, pad, 1.0);
    assert_eq!(show(&harness).layers[1].playing, Some(1), "the pad plays the clip");

    // Esc while learning cancels and takes the empty row away again
    let rows = harness.state().mappings.len();
    harness.get_by_label("Tunnels, column 2: Grid").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Map to control…").click();
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!((harness.state().learning, harness.state().mappings.len()), (None, rows));
}

/// The fps readout's menu caps the frame rate and freezes; a pad mapped to a rate or Freeze does the same.
#[test]
fn the_fps_menu_caps_and_freezes_and_pads_do_too() {
    use crate::controls::{Mapping, Target};
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.get_by_label_contains("Frame rate, ").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("24 fps").click();
    harness.run_steps(2);
    assert_eq!((show(&harness).fps, show(&harness).master.freeze), (24, false));
    harness.get_by_label_contains("Frame rate, ").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Freeze").click();
    harness.run_steps(2);
    assert!(show(&harness).master.freeze, "Freeze from the menu");
    assert!(harness.query_by_label("FROZEN").is_some(), "a chip says the output is not the show");

    let (freeze, sixty) = (control::Source::Note { channel: 1, number: 40 }, control::Source::Note { channel: 1, number: 41 });
    harness.state_mut().mappings.push(Mapping::new(Some(freeze.clone()), Target::FrameRate(0)));
    harness.state_mut().mappings.push(Mapping::new(Some(sixty.clone()), Target::FrameRate(60)));
    send(&mut harness, freeze.clone(), 1.0);
    send(&mut harness, freeze, 0.0);
    assert!(!show(&harness).master.freeze, "the Freeze pad lets go");
    send(&mut harness, control::Source::Note { channel: 1, number: 40 }, 1.0);
    assert!(show(&harness).master.freeze, "and freezes again");
    send(&mut harness, sixty, 1.0);
    assert_eq!((show(&harness).fps, show(&harness).master.freeze), (60, false), "a rate pad caps and plays on");
}

/// Map to control from the fps menu's submenu learns, and one Esc cancels it with no row left.
#[test]
fn mapping_from_the_fps_menu_cancels_with_one_escape() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let rows = harness.state().mappings.len();
    harness.get_by_label_contains("Frame rate, ").click();
    harness.run_steps(2);
    harness.get_by_label("Map to control").hover();
    harness.run_steps(3);
    // the submenu's Freeze, after the menu's own
    harness.get_all_by_label("Freeze").last().unwrap().click();
    harness.run_steps(2);
    assert!(harness.state().learning.is_some(), "learning");
    assert!(harness.query_by_label("24 fps").is_none(), "the menu closed");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!((harness.state().learning, harness.state().mappings.len()), (None, rows), "one Esc cancels");
    assert_eq!(harness.state().status(), Ok("Learn cancelled".into()), "and the status no longer says Learning");

    // learning with a menu open: the same one Esc
    let shown = show(&harness).clone();
    harness.state_mut().map_to(crate::controls::Target::FrameRate(0), &shown);
    harness.get_by_label_contains("Frame rate, ").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("24 fps").is_some(), "a menu is open");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!((harness.state().learning, harness.state().mappings.len()), (None, rows), "one Esc cancels over a menu");
}

/// In Map mode the fps menu opens too; Esc closes it, the next Esc ends Map mode.
#[test]
fn escape_closes_the_fps_menu_then_ends_map_mode() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run_steps(2);
    harness.get_by_label_contains("Frame rate, ").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("24 fps").is_some(), "the menu opens in Map mode");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(harness.query_by_label("24 fps").is_none() && harness.state().map_mode, "Esc closes the menu first");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().map_mode, "then ends Map mode");
}

#[test]
fn map_mode_badges_controls_and_a_click_then_a_key_links_one() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run_steps(2);
    assert!(harness.state().map_mode);
    harness.get_by_label("Map Column 3 › fire").click();
    harness.run_steps(2);
    harness.key_press(Key::Q);
    harness.run_steps(2);
    assert_eq!(harness.state().badge_for(crate::controls::Target::Column(2)).as_deref(), Some("Q"));
    assert_eq!(
        harness.state().badge_for(crate::controls::Target::BlackoutToggle).as_deref(),
        Some("B"),
        "the built-in key shows as a badge too"
    );
    // a taken key asks first, even outside Control
    harness.get_by_label("Map Column 4 › fire").click();
    harness.run_steps(2);
    harness.key_press(Key::Q);
    harness.run_steps(2);
    assert!(harness.state().conflict.is_some());
    harness.get_by_label("Replace").click();
    harness.run_steps(2);
    assert_eq!(harness.state().badge_for(crate::controls::Target::Column(3)).as_deref(), Some("Q"));
    assert_eq!(
        harness.state().badge_for(crate::controls::Target::Column(2)).as_deref(),
        Some("3"),
        "Q moved; column 3 keeps its built-in key"
    );
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().map_mode, "Esc ends Map mode");
}

#[test]
fn a_mapping_spreads_its_controller_over_its_range_and_can_turn_it_around() {
    let mut mapping = crate::controls::Mapping::new(None, crate::controls::Target::MasterOpacity);
    mapping.range = [0.2, 0.8];
    assert!((mapping.value(0.5) - 0.5).abs() < 1e-6 && (mapping.value(1.0) - 0.8).abs() < 1e-6);
    mapping.invert = true;
    assert!((mapping.value(1.0) - 0.2).abs() < 1e-6);
    assert_eq!(mapping.range_meta().spoken(), "0.20–0.80, inv");
    // and a file keeps both, while an old row without them loads at the full range
    let json = serde_json::to_string(&mapping).unwrap();
    assert_eq!(serde_json::from_str::<crate::controls::Mapping>(&json).unwrap(), mapping);
    let old: crate::controls::Mapping = serde_json::from_str(r#"{"source":null,"target":"Tap"}"#).unwrap();
    assert_eq!((old.range, old.invert), ([0.0, 1.0], false));
}

/// Undoing a layer move is not a change of what plays: no layer starts a transition, what plays
/// finds its layer by name, and a mapping on the layer moves back with it.
#[test]
fn undoing_a_layer_move_starts_no_transition_and_moves_mappings_back() {
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        for layer in &mut show.layers {
            layer.transition = fading();
        }
        (show.layers[0].playing, show.layers[1].playing) = (Some(0), Some(1));
    });
    harness.state_mut().mappings.push(user_mapping(crate::controls::Target::Stop(0)));
    let names = |harness: &Harness<crate::App>| show(harness).layers.iter().map(|l| (l.name.clone(), l.playing)).collect::<Vec<_>>();
    let before = names(&harness);
    harness.state_mut().pending.push(crate::deck::Act::MoveLayer(0, true));
    harness.run_steps(2);
    assert_ne!(names(&harness), before, "the layer moved");
    assert_eq!(harness.state().mappings.last().unwrap().target, crate::controls::Target::Stop(1));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(names(&harness), before, "undone, with what plays on the same layers");
    assert!(show(&harness).layers.iter().all(|layer| layer.fade.is_none()), "no transition");
    assert_eq!(harness.state().mappings.last().unwrap().target, crate::controls::Target::Stop(0));
}

/// Deleting a deck renumbers mappings on the decks after it and drops those on it.
#[test]
fn deleting_a_deck_moves_deck_mappings() {
    use crate::controls::Target;
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().pending.extend([crate::deck::Act::AddDeck, crate::deck::Act::AddDeck]);
    harness.run_steps(2);
    assert_eq!(show(&harness).decks.len(), 3);
    harness.state_mut().mappings.extend([user_mapping(Target::Deck(1)), user_mapping(Target::Deck(2))]);
    harness.state_mut().pending.push(crate::deck::Act::DeleteDeck(1));
    harness.run_steps(2);
    let decks: Vec<_> = harness.state().mappings.iter().filter(|m| matches!(m.target, Target::Deck(_))).map(|m| m.target).collect();
    assert_eq!(decks, [Target::Deck(1)]);
}

/// A fader swept from a controller over many frames is one undo step, not one per frame.
#[test]
fn a_controller_sweep_is_one_undo_step() {
    use crate::controls::Target;
    let mut harness = whole_app(crate::Workspace::Perform);
    let source = control::Source::Cc { channel: 1, number: 7 };
    harness.state_mut().mappings.push(crate::controls::Mapping { source: Some(source.clone()), ..user_mapping(Target::LayerOpacity(1)) });
    let start = show(&harness).layers[1].opacity.value;
    for value in [0.9, 0.7, 0.5, 0.3] {
        harness.state().feed.send(control::Event::new(source.clone(), value)).unwrap();
        harness.run_steps(1);
    }
    harness.run_steps(2);
    assert!((show(&harness).layers[1].opacity.value - 0.3).abs() < 1e-6);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].opacity.value, start, "one ⌘Z takes the whole sweep back");
}

/// A NaN any writer puts into the show is mended by the next frame (a NaN never equals itself, so
/// that frame counts as changed), so a save or autosave never writes a `null` that won't load
/// (`mend_if_changed`).
#[test]
fn a_nan_in_the_show_is_mended_by_the_next_frame() {
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| show.layers[1].opacity.value = f32::NAN);
    let published = show(&harness);
    assert!(published.layers[1].opacity.value.is_finite());
    let written = serde_json::to_string(&engine::ShowFile::from(&published)).unwrap();
    assert!(serde_json::from_str::<engine::ShowFile>(&written).is_ok(), "{written}");
}

/// A mapping goes with its layer or group and comes back with it: undoing Insert layer parks the
/// mappings made on it and redo returns them; undoing Delete layer brings its mapping back to its
/// row; a group mapping follows its group when the group before it is ungrouped.
#[test]
fn mappings_leave_and_come_back_with_their_layer_or_group() {
    use crate::controls::Target;
    let mut harness = whole_app(crate::Workspace::Perform);
    let stops = |harness: &Harness<crate::App>| {
        harness.state().mappings.iter().filter(|m| m.builtin.is_none()).map(|m| m.target).collect::<Vec<_>>()
    };
    harness.state_mut().pending.push(crate::deck::Act::InsertLayer { at: 0, group: None });
    harness.run_steps(2);
    let layers = show(&harness).layers.len();
    harness.state_mut().mappings.push(user_mapping(Target::Stop(0)));
    harness.state_mut().mappings.push(user_mapping(Target::Stop(2)));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers.len(), layers - 1, "undone");
    assert_eq!(stops(&harness), [Target::Stop(1)], "the inserted layer's mapping is parked, the other follows its layer");
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run_steps(2);
    assert_eq!(stops(&harness), [Target::Stop(0), Target::Stop(2)], "redo brings it back to its row");

    harness.state_mut().pending.push(crate::deck::Act::DeleteLayer(0));
    harness.run_steps(2);
    assert_eq!(stops(&harness), [Target::Stop(1)]);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(stops(&harness), [Target::Stop(0), Target::Stop(2)], "undone Delete layer");

    edit_show(&mut harness, |show| {
        crate::structure::group_layers(show, &[0]).unwrap();
        crate::structure::group_layers(show, &[2]).unwrap();
    });
    harness.state_mut().mappings.retain(|m| m.builtin.is_some());
    harness.state_mut().mappings.push(user_mapping(Target::GroupSolo(1)));
    harness.state_mut().pending.push(crate::deck::Act::Ungroup(0));
    harness.run_steps(2);
    assert_eq!(stops(&harness), [Target::GroupSolo(0)], "follows its group");
    harness.state_mut().pending.push(crate::deck::Act::DeleteGroup(0));
    harness.run_steps(2);
    assert_eq!(stops(&harness), []);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    let back = show(&harness).groups.iter().position(|group| group.name == "Group 2");
    assert_eq!((stops(&harness), back), (vec![Target::GroupSolo(0)], Some(0)), "undone Delete group");

    // columns: deleting one parks its mappings and moves the ones after it; undo puts both back
    let fire = |column| Target::Clip { layer: 0, column };
    harness.state_mut().mappings.retain(|m| m.builtin.is_some());
    harness.state_mut().mappings.extend([user_mapping(fire(1)), user_mapping(fire(3)), user_mapping(Target::Column(3))]);
    harness.state_mut().pending.push(crate::deck::Act::DeleteColumn(1));
    harness.run_steps(2);
    assert_eq!(stops(&harness), [fire(2), Target::Column(2)]);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(stops(&harness), [fire(1), fire(3), Target::Column(3)], "undone Delete column");
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run_steps(2);
    assert_eq!(stops(&harness), [fire(2), Target::Column(2)], "redone");
}

/// The mapping table (Decision 6): the built-in keys fold under one heading, kept in the settings;
/// Learn shows only on the row under the pointer; a context key's row puts its catch in the Info View.
#[test]
fn built_in_keys_fold_learn_shows_where_pointed_and_a_context_key_says_why() {
    let mut harness = whole_app(crate::Workspace::Control);
    harness.run_steps(3);
    assert!(harness.query_by_label("Learn").is_none(), "no Learn on rows at rest");
    harness.get_by_label("Key T to Tempo › tap").hover();
    harness.run_steps(2);
    assert_eq!(harness.get_all_by_label("Learn").count(), 1, "Learn on the pointed row only");
    // the pointer reaches it: moving onto Learn keeps it, and a click there learns for that row
    let learn = harness.get_by_label("Learn").rect().center();
    harness.event(Event::PointerMoved(learn));
    harness.run_steps(2);
    click(&mut harness, learn);
    harness.run_steps(2);
    let tap = harness.state().mappings.iter().position(|m| m.target == crate::controls::Target::Tap);
    assert_eq!(harness.state().learning, tap);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().learning, None);
    // and the keyboard: a row in focus shows it too
    harness.event(Event::PointerMoved(Pos2::new(5.0, 1290.0)));
    harness.get_by_label("Key 1 to Column 1 › fire").focus();
    harness.run_steps(2);
    assert_eq!(harness.get_all_by_label("Learn").count(), 1, "Learn on the focused row");
    harness.get_by_label("Key F to Jam › favourite").hover();
    harness.run_steps(2);
    let info = info::current(&harness.ctx);
    assert_eq!(info.title, "Key F");
    assert!(info.body.contains("there this mapping does not fire"), "{}", info.body);

    assert!(!harness.state().prefs.builtins_folded, "open at first");
    harness.get_by_label("Built-in keys").click();
    harness.run_steps(2);
    assert!(harness.state().prefs.builtins_folded);
    assert!(harness.query_by_label("Key T to Tempo › tap").is_none(), "folded away");
    harness.get_by_label("Built-in keys").click();
    harness.run_steps(2);
    assert!(!harness.state().prefs.builtins_folded && harness.query_by_label("Key T to Tempo › tap").is_some());
}

/// Not a check: Control with Blackout on (its row reads "on"), the T row picked, an own fader mapping
/// after the built-in keys and the pointer on the F row (Learn and the warning's Info), to the PNG
/// named by FRAKTVLIZER_SHOT; with FRAKTVLIZER_FOLDED set, the built-in keys folded.
#[test]
#[ignore]
fn render_the_mapping_table() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Control);
    edit_show(&mut harness, |show| show.master.blackout = true);
    harness.state_mut().mapping_picked = Some(1);
    let fader = control::Source::Cc { channel: 1, number: 7 };
    harness.state_mut().mappings.push(crate::controls::Mapping::new(Some(fader), crate::controls::Target::MasterOpacity));
    harness.state_mut().prefs.builtins_folded = std::env::var("FRAKTVLIZER_FOLDED").is_ok();
    harness.run_steps(3);
    if let Some(row) = harness.query_by_label("Key F to Jam › favourite") {
        row.hover();
    }
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// A modulator's Amount is mapped from its menu and a loop's Lock in Map mode; each knob moves its own, and one
/// stays on its modulator when the one before it goes and comes back.
#[test]
fn a_modulators_amount_and_lock_are_mapped_and_follow_it() {
    use crate::controls::{Dial, Target};
    let mut harness = whole_app(crate::Workspace::Perform);
    let plasma = slot_centre(&harness, (1, 1));
    click(&mut harness, plasma);
    harness.run_steps(3);
    let mut random = engine::Random { kind: engine::random::RandomKind::Loop, seed: 3, ..Default::default() };
    random.mend();
    let of = |source, random| engine::Modulation { source, random, ..Default::default() };
    let looped = engine::With { how: engine::How::Add, modulation: of(engine::Source::Random, Some(Box::new(random))) };
    edit_show(&mut harness, |show| {
        let scale = &mut show.layers[1].clips[1].as_mut().unwrap().params[0];
        scale.modulation = Some(engine::Modulation { with: vec![looped], ..of(engine::Source::Bass, None) });
    });
    harness.run_steps(3);
    let modulation =
        |harness: &Harness<crate::App>| show(harness).layers[1].clips[1].as_ref().unwrap().params[0].modulation.clone().unwrap();
    let row = harness.get_by_label("Scale").rect().center().y;
    let wave = harness.get_all_by_label("Modulation on").map(|node| node.rect()).find(|rect| (rect.center().y - row).abs() < 2.0);
    click(&mut harness, wave.expect("a wave button beside Scale").center());
    harness.run_steps(3);

    // the first's Amount, from its menu
    harness.get_all_by_label("Amount").next().unwrap().click_secondary();
    harness.run_steps(3);
    harness.get_by_label("Map to control…").click();
    harness.run_steps(3);
    let scale = Target::ClipParam { layer: 1, column: 1, param: 0 };
    let knob = |number| control::Source::Cc { channel: 1, number };
    send(&mut harness, knob(20), 0.5);
    let mapping = harness.state().mappings.last().unwrap().clone();
    assert_eq!((mapping.target, mapping.range), (scale.knob(0, Dial::Amount).unwrap(), [0.5, 1.0]));
    // the knob all the way down is no swing, not a backwards one
    for (value, amount) in [(1.0, 1.0), (0.0, 0.0)] {
        send(&mut harness, knob(20), value);
        assert_eq!((modulation(&harness).amount, modulation(&harness).with[0].modulation.amount), (amount, 0.5));
    }

    // the loop's Lock, in Map mode
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run_steps(3);
    let label = scale.knob(1, Dial::Lock).unwrap().label(&show(&harness));
    harness.get_by_label(&format!("Map {label}")).click();
    harness.run_steps(3);
    send(&mut harness, knob(21), 0.5);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    let lock = |modulation: &engine::Modulation| modulation.random.as_ref().map(|random| random.lock);
    // a knob takes a value over only once it passes it
    let sweep = |harness: &mut Harness<crate::App>, number, to| [0.0, 1.0, to].map(|value| send(harness, knob(number), value));
    sweep(&mut harness, 21, 0.25);
    assert_eq!(lock(&modulation(&harness).with[0].modulation), Some(0.25), "mapped as {label}");

    // Off on the first moves the loop up: its Lock's knob goes with it, the first's rests
    harness.get_by_label("Source: Bass").click();
    harness.run_steps(3);
    harness.get_by_label("Off").click();
    harness.run_steps(3);
    sweep(&mut harness, 21, 0.75);
    sweep(&mut harness, 20, 1.0);
    assert_eq!((lock(&modulation(&harness)), modulation(&harness).amount), (Some(0.75), 0.5));
    // and undo brings the first back under its own knob
    for _ in 0..10 {
        if modulation(&harness).with.is_empty() {
            harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            harness.run_steps(3);
        }
    }
    assert_eq!(modulation(&harness).with.len(), 1, "undone");
    sweep(&mut harness, 20, 0.0);
    sweep(&mut harness, 21, 1.0);
    let now = modulation(&harness);
    assert_eq!((now.source, now.amount, lock(&now.with[0].modulation)), (engine::Source::Bass, 0.0, Some(1.0)));
}

/// A port draft stays open while it is typed in (it is edited where it lives, never taken out and
/// put back) and Enter applies and closes it.
#[test]
fn the_osc_port_draft_stays_open_while_typed_in_and_enter_applies_it() {
    let mut harness = whole_app(crate::Workspace::Control);
    harness.state_mut().osc_port_draft = Some(String::new());
    harness.run_steps(3);
    harness.event(Event::Text("8000".into()));
    harness.run_steps(3);
    assert_eq!(harness.state().osc_port_draft.as_deref(), Some("8000"), "still open, with what was typed");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!((harness.state().osc_port_draft.clone(), harness.state().osc_port), (None, 8000));
}
