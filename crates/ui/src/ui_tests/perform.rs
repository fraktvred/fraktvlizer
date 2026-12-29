//! Perform: the deck, layers, decks, transitions, effects, video, text and image clips.

use super::*;

#[test]
fn perform_places_plays_cues_and_quantizes_clips() {
    use crate::clips::{Fire, Launch};
    let mut harness = whole_app(crate::Workspace::Perform);
    // a click on an empty slot lets go of the picked clip, a double-click places the armed source
    harness.state_mut().pick_clip((1, 1));
    let empty = slot_centre(&harness, (3, 5));
    click(&mut harness, empty);
    harness.run_steps(2);
    assert_eq!((harness.state().clip_picked, show(&harness).layers[3].clips[5].is_none()), (None, true));
    harness.run_steps(10); // past the double-click time
    double_click(&mut harness, empty);
    assert_eq!(show(&harness).layers[3].clips[5].as_ref().map(|clip| clip.generator.clone()), Some(engine::GENERATORS[2].name.to_string()));
    let filled = slot_centre(&harness, (1, 1));
    click(&mut harness, filled);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].playing, Some(1));
    // ⌥-click cues it for Preview instead
    let other = slot_centre(&harness, (1, 2));
    harness.event(Event::ModifiersChanged(Modifiers::ALT));
    harness.event(Event::PointerMoved(other));
    press(&harness, other, true, Modifiers::ALT);
    press(&harness, other, false, Modifiers::ALT);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
    assert_eq!((harness.state().cue, show(&harness).layers[1].playing), (Some((1, 2)), Some(1)));
    // with Launch on, a click waits for its bar
    edit_show(&mut harness, |show| show.launch = Launch::Bar);
    click(&mut harness, other);
    harness.run_steps(2);
    assert_eq!(harness.state().queued.iter().map(|(_, fire)| *fire).collect::<Vec<_>>(), vec![Fire::Clip((1, 2))]);
    assert_eq!(show(&harness).layers[1].playing, Some(1));
    harness.state_mut().queued[0].0 = f64::NEG_INFINITY; // the bar has come
    harness.run_steps(2);
    assert_eq!((show(&harness).layers[1].playing, harness.state().queued.len()), (Some(2), 0));
}

/// A group's row fires a column inside the group only; layers outside it play on.
#[test]
fn a_group_row_fires_its_own_column() {
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        show.launch = crate::clips::Launch::Off;
        show.groups = vec![engine::Group::new("Pair")];
        let clip = show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()).next().cloned();
        for (index, layer) in show.layers.iter_mut().enumerate() {
            layer.group = (index < 2).then_some(0);
            layer.clips[3] = clip.clone();
            layer.playing = None;
        }
    });
    harness.get_by_label("Fire column 4 in Pair").click();
    harness.run_steps(2);
    let playing: Vec<_> = show(&harness).layers.iter().map(|layer| layer.playing).collect();
    assert_eq!(playing[..3], [Some(3), Some(3), None]);
    // a key mapped to a group's column fires it the same way
    use crate::controls::{Mapping, Target};
    let target = Target::GroupColumn { group: 0, column: 3 };
    harness.state_mut().mappings.push(Mapping::new(Some(control::Source::Key("Q".into())), target));
    edit_show(&mut harness, |show| show.layers.iter_mut().for_each(|layer| layer.playing = None));
    harness.key_press(Key::Q);
    harness.run_steps(2);
    let playing: Vec<_> = show(&harness).layers.iter().map(|layer| layer.playing).collect();
    assert_eq!(playing[..3], [Some(3), Some(3), None]);
}

/// Several picked clips dragged together say what happens to all of them: "stops playing" where any
/// layer stops, nothing where one would land off the deck, and `drop_on` does just that.
#[test]
fn a_drop_of_several_picked_clips_says_what_it_does_to_all() {
    use crate::view::{Drag, Landing, group_landing};
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut before = show(&harness);
    before.layers.truncate(3);
    for layer in &mut before.layers {
        layer.clips.iter_mut().for_each(|clip| *clip = None);
        layer.playing = None;
    }
    before.layers[1].clips[1] = Some(engine::Clip::new("Plasma"));
    before.layers[1].playing = Some(1);
    before.layers[2].clips[0] = Some(engine::Clip::new("Rings"));
    let picked = vec![(2, 0), (1, 1)];
    let last = before.layers[2].clips.len() - 1;
    let cases: Vec<(crate::clips::Slot, bool, Option<Landing>)> = vec![
        // along the layers: Plasma plays on in its new column
        ((2, 1), false, Some(Landing { word: "Move all", stops: false })),
        // a layer down: Plasma leaves its layer, which stops
        ((1, 0), false, Some(Landing { word: "Move all", stops: true })),
        ((1, 0), true, Some(Landing { word: "Copy all", stops: false })),
        // Plasma would land past the last column
        ((2, last), false, None),
    ];
    for (at, alt, said) in cases {
        assert_eq!(group_landing(&before, &picked, (2, 0), at, alt, false), said, "onto {at:?}, ⌥ {alt}");
        let mut after = before.clone();
        let app = harness.state_mut();
        (app.clip_picked, app.also_picked) = (Some(picked[0]), vec![picked[1]]);
        app.drop_on(&mut after, at, &Drag::Clip((2, 0)), alt, false);
        let stopped = before.layers.iter().zip(&after.layers).any(|(was, now)| was.playing.is_some() && now.playing.is_none());
        match said {
            Some(landing) => assert_eq!(stopped, landing.stops, "onto {at:?}: stops as said"),
            None => assert_eq!(after.layers, before.layers, "onto {at:?}: nothing said, nothing done"),
        }
    }
}

/// The word a slot shows under a drag is what the drop does: each case goes through `landing` and
/// then the real `drop_on`, and "stops playing" is said exactly where something leaves the output:
/// a layer stops, unless it played an effect clip whose effects now play on in the clip it landed on.
#[test]
fn a_drop_says_what_it_does() {
    use crate::view::{Drag, Landing, landing};
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut before = show(&harness);
    before.layers.truncate(3);
    for layer in &mut before.layers {
        layer.clips.iter_mut().for_each(|clip| *clip = None);
        layer.playing = None;
    }
    before.layers[1].clips[1] = Some(engine::Clip::new("Plasma"));
    before.layers[1].playing = Some(1);
    before.layers[2].clips[0] = Some(engine::Clip::new("Rings"));
    before.layers[2].clips[2] = engine::Clip::effect("Kaleido");
    before.layers[0].clips[3] = engine::Clip::effect("Kaleido");
    before.layers[0].playing = Some(3);
    let none = |word| Some(Landing { word, stops: false });
    let stops = |word| Some(Landing { word, stops: true });
    let cases: Vec<(Drag, crate::clips::Slot, bool, bool, Option<Landing>)> = vec![
        (Drag::Clip((2, 0)), (2, 5), false, false, none("Move")),
        (Drag::Clip((2, 0)), (2, 5), true, false, none("Copy")),
        (Drag::Clip((1, 1)), (1, 5), false, false, none("Move")),
        (Drag::Clip((1, 1)), (2, 5), false, false, stops("Move")),
        (Drag::Clip((1, 1)), (2, 5), true, false, none("Copy")),
        (Drag::Clip((2, 0)), (1, 1), false, false, stops("Swap")),
        (Drag::Clip((1, 1)), (1, 4), false, false, none("Move")),
        (Drag::Clip((2, 0)), (1, 1), true, false, stops("Replace")),
        (Drag::Clip((2, 0)), (1, 1), false, true, none("Add effects")),
        (Drag::Clip((1, 1)), (2, 0), false, true, stops("Add effects")),
        (Drag::Clip((2, 2)), (2, 0), false, false, none("Add effects")),
        // a playing effect clip onto a playing clip: its effects play on there
        (Drag::Clip((0, 3)), (1, 1), false, false, none("Add effects")),
        (Drag::Clip((0, 3)), (2, 0), false, false, stops("Add effects")),
        (Drag::Clip((2, 0)), (2, 0), false, false, None),
        (Drag::Source(0), (1, 1), false, false, none("Replace source")),
        (Drag::Source(0), (2, 5), false, false, none("Drop here")),
        (Drag::Effect("Kaleido".into()), (1, 1), false, false, none("Add effect")),
        (Drag::Shape(engine::ShapeKind::Chase), (1, 1), false, false, None),
        (Drag::Shape(engine::ShapeKind::Chase), (2, 5), false, false, none("Drop here")),
        (Drag::Layer(0), (1, 1), false, false, None),
        (Drag::Look(Box::new(engine::Clip::new("Tunnel"))), (1, 1), false, false, none("Replace")),
        (Drag::Look(Box::new(engine::Clip::new("Tunnel"))), (2, 5), false, false, none("Drop here")),
        (Drag::Folder(1), (2, 5), false, false, None),
    ];
    for (drag, at, alt, shift, said) in cases {
        let landed = landing(&before, at, &drag, alt, shift);
        assert_eq!(landed, said, "{drag:?} onto {at:?}, ⌥ {alt}, ⇧ {shift}");
        let mut after = before.clone();
        harness.state_mut().drop_on(&mut after, at, &drag, alt, shift);
        let effects_play_on = |was: &engine::Layer| {
            let fx = was.playing.and_then(|column| was.clips[column].as_ref()).is_some_and(|clip| clip.fx);
            fx && after.layers[at.0].playing == Some(at.1)
        };
        let stopped = before
            .layers
            .iter()
            .zip(&after.layers)
            .any(|(was, now)| was.playing.is_some() && now.playing.is_none() && !effects_play_on(was));
        match landed {
            Some(landing) => assert_eq!(stopped, landing.stops, "{drag:?} onto {at:?}: stops as said"),
            None => assert_eq!(after.layers, before.layers, "{drag:?} onto {at:?}: nothing said, nothing done"),
        }
    }
    // a swap trades the two clips
    let mut after = before.clone();
    harness.state_mut().drop_on(&mut after, (1, 1), &Drag::Clip((2, 0)), false, false);
    assert_eq!(
        (after.layers[1].clips[1].as_ref().map(|c| c.generator.as_str()), after.layers[2].clips[0].as_ref().map(|c| c.generator.as_str())),
        (Some("Rings"), Some("Plasma"))
    );
}

#[test]
fn perform_drags_clips_to_move_and_alt_drags_to_copy() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let (from, to) = (slot_centre(&harness, (2, 0)), slot_centre(&harness, (2, 6)));
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    let moved = show(&harness);
    assert_eq!(
        (moved.layers[2].clips[0].clone(), moved.layers[2].clips[6].as_ref().map(|c| c.generator.clone())),
        (None, Some("Rings".into()))
    );
    let (from, to) = (slot_centre(&harness, (2, 6)), slot_centre(&harness, (3, 7)));
    drag(&mut harness, from, to - from, Modifiers::ALT);
    harness.run_steps(2);
    let copied = show(&harness);
    assert!(copied.layers[2].clips[6].is_some() && copied.layers[3].clips[7].as_ref().is_some_and(|c| c.generator == "Rings"), "⌥ copies");
}

#[test]
fn perform_drags_a_layer_by_its_grip_onto_another() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let header = |harness: &Harness<_>, name: &str| harness.get_by_label(&format!("Layer {name}")).rect();
    let grip = header(&harness, "Overlay").min + Vec2::new(10.0, 13.0);
    let target = header(&harness, "Base").center();
    drag(&mut harness, grip, target - grip, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[0].name, "Overlay", "the dragged layer takes the place it was dropped on");
}

#[test]
fn perform_selects_layers_like_a_list_and_groups_them_with_cmd_g() {
    let select_and_group = |extra: Modifiers| {
        let mut harness = whole_app(crate::Workspace::Perform);
        let name =
            |harness: &Harness<_>, name: &str| harness.get_by_label(&format!("Layer {name}")).rect().left_top() + Vec2::new(60.0, 10.0);
        let base = name(&harness, "Base");
        click(&mut harness, base);
        harness.run_steps(2);
        let tunnels = name(&harness, "Tunnels");
        harness.event(Event::ModifiersChanged(extra));
        click(&mut harness, tunnels);
        harness.event(Event::ModifiersChanged(Modifiers::NONE));
        harness.run_steps(2);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
        harness.run_steps(3);
        let grouped = show(&harness);
        (
            grouped.layers.iter().map(|layer| layer.name.clone()).collect::<Vec<_>>(),
            grouped.layers.iter().map(|layer| layer.group).collect::<Vec<_>>(),
        )
    };
    // ⌘-click adds Tunnels alone: Base moves up to it
    assert_eq!(
        select_and_group(Modifiers::COMMAND),
        (vec!["Textures".into(), "Base".into(), "Tunnels".into(), "Overlay".into()], vec![None, Some(0), Some(0), None])
    );
    // ⇧-click takes the range Base to Tunnels
    assert_eq!(
        select_and_group(Modifiers::SHIFT),
        (vec!["Base".into(), "Textures".into(), "Tunnels".into(), "Overlay".into()], vec![Some(0), Some(0), Some(0), None])
    );
}

#[test]
fn perform_clears_from_the_menu_and_undoes_and_redoes() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.get_by_label("Textures, column 1: Noise flow").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Clear slot").click();
    harness.run_steps(2);
    assert!(show(&harness).layers[1].clips[0].is_none(), "cleared from the right-click menu");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert!(show(&harness).layers[1].clips[0].is_some(), "⌘Z brings it back");
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run_steps(2);
    assert!(show(&harness).layers[1].clips[0].is_none(), "⇧⌘Z clears it again");
    // ⌫ clears the picked clip
    let at = slot_centre(&harness, (1, 1));
    click(&mut harness, at);
    harness.run_steps(2);
    harness.key_press(Key::Backspace);
    harness.run_steps(2);
    assert!(show(&harness).layers[1].clips[1].is_none());
}

/// A click on a clip's name picks it for the inspector without playing it (Resolume's way); ⇧ and
/// ⌘ on names pick more, which ⌘C, ⌘V and ⌫ then take together. A click on the picture still plays.
#[test]
fn perform_picks_clips_by_name_without_playing_them() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let name = |harness: &Harness<crate::App>, at: (usize, usize)| {
        let rect = harness.state().slot_rects.iter().find(|(slot, _)| *slot == at).map(|(_, rect)| *rect).expect("on screen");
        Pos2::new(rect.center().x, rect.bottom() - 6.0)
    };
    let modified = |harness: &mut Harness<crate::App>, at: Pos2, modifiers: Modifiers| {
        harness.event(Event::ModifiersChanged(modifiers));
        harness.event(Event::PointerMoved(at));
        press(harness, at, true, modifiers);
        press(harness, at, false, modifiers);
        harness.event(Event::ModifiersChanged(Modifiers::NONE));
        harness.run_steps(2);
    };
    let before = show(&harness);
    let filled: Vec<usize> = (0..before.layers[1].clips.len())
        .filter(|c| before.layers[1].clips[*c].is_some() && before.layers[1].playing != Some(*c))
        .collect();
    let (first, last) = (filled[0], filled[2]);
    let at = name(&harness, (1, first));
    modified(&mut harness, at, Modifiers::NONE);
    assert_eq!(show(&harness).layers[1].playing, before.layers[1].playing, "a name click plays nothing");
    let state = harness.state();
    assert_eq!((state.clip_picked, state.selected), (Some((1, first)), 1));
    assert_eq!(state.inspected_column(&show(&harness), 1), Some(first), "the inspector shows the picked clip");

    // ⇧ picks every clip from the first to here; ⌘ takes one out again
    let at = name(&harness, (1, last));
    modified(&mut harness, at, Modifiers::SHIFT);
    assert_eq!(harness.state().picked_clips(), filled[..3].iter().map(|c| (1, *c)).collect::<Vec<_>>());
    let at = name(&harness, (1, filled[1]));
    modified(&mut harness, at, Modifiers::COMMAND);
    assert_eq!(harness.state().picked_clips(), [(1, first), (1, last)]);

    // copied, cleared and pasted on the layer below in the same shape
    harness.key_press_modifiers(Modifiers::COMMAND, Key::C);
    harness.key_press(Key::Backspace);
    harness.run_steps(2);
    assert!(show(&harness).layers[1].clips[first].is_none() && show(&harness).layers[1].clips[last].is_none());
    harness.state_mut().pick_clip((2, 0));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::V);
    harness.run_steps(2);
    let pasted = show(&harness);
    assert_eq!(
        pasted.layers[2].clips[last - first].as_ref().map(|clip| clip.title()),
        before.layers[1].clips[last].as_ref().map(|c| c.title())
    );

    // a click on the picture plays (⇧: now, whatever Launch waits for)
    let at = slot_centre(&harness, (1, filled[1]));
    modified(&mut harness, at, Modifiers::SHIFT);
    assert_eq!(show(&harness).layers[1].playing, Some(filled[1]));
}

#[test]
fn perform_effects_turn_off_and_reorder_and_clips_rename_and_take_dropped_sources() {
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let mut shared = harness.state().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        let clip = show.layers[1].clips[0].as_mut().unwrap();
        clip.effects = vec![engine::Effect::new("Hue").unwrap(), engine::Effect::new("Mirror").unwrap()];
        show.layers[1].playing = Some(0);
    }
    harness.run_steps(2);
    harness.get_all_by_label("Effect on").next().unwrap().click();
    harness.run_steps(2);
    assert!(!show(&harness).layers[1].clips[0].as_ref().unwrap().effects[0].enabled, "the dot turns Hue off");
    // drag Mirror's grip onto Hue's card: Mirror goes first
    let off = harness.get_by_label("Effect off").rect().center();
    let on = harness.get_by_label("Effect on").rect().center();
    let (hue_grip, mirror_grip) = (Pos2::new(1110.0, off.y), Pos2::new(1110.0, on.y));
    drag(&mut harness, mirror_grip, hue_grip - mirror_grip, Modifiers::NONE);
    harness.run_steps(2);
    let kinds: Vec<String> = show(&harness).layers[1].clips[0].as_ref().unwrap().effects.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, ["Mirror", "Hue"]);

    // a double-click renames a clip in place
    let at = slot_centre(&harness, (2, 1));
    click(&mut harness, at);
    click(&mut harness, at);
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Warm grid".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(show(&harness).layers[2].clips[1].as_ref().unwrap().title(), "Warm grid");

    // a source dragged from the browser replaces a clip's source and keeps its effects
    let source = harness.get_by_label("Tunnel").rect().center();
    let target = slot_centre(&harness, (1, 0));
    drag(&mut harness, source, target - source, Modifiers::NONE);
    harness.run_steps(2);
    let clip = show(&harness).layers[1].clips[0].clone().unwrap();
    assert_eq!((clip.generator.as_str(), clip.effects.len()), ("Tunnel", 2));
}

#[test]
fn command_a_selects_every_layer_in_perform() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().selected = 1;
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run_steps(2);
    let app = harness.state();
    let layers = engine::lock(&app.show).layers.len();
    let mut picked: Vec<usize> = std::iter::once(app.selected).chain(app.also_selected.iter().copied()).collect();
    picked.sort();
    assert_eq!(picked, (0..layers).collect::<Vec<_>>());
    assert_eq!(app.selected, 1);
}

#[test]
fn perform_layers_columns_and_groups_change_from_their_menus_and_keys() {
    use crate::controls::{Mapping, Target};
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().mappings.push(Mapping::new(Some(control::Source::Key("Q".into())), Target::LayerOpacity(3)));
    // on the layer's name line: the rest of the header is its own controls
    let name = harness.get_by_label("Layer Tunnels").rect().left_top() + Vec2::new(60.0, 10.0);
    harness.event(Event::PointerMoved(name));
    harness.event(Event::PointerButton { pos: name, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    harness.event(Event::PointerButton { pos: name, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    harness.get_by_label("Insert layer above").click();
    harness.run_steps(3);
    assert_eq!(names(&harness), ["Base", "Textures", "Tunnels", "Layer 1", "Overlay"]);
    assert_eq!(harness.state().mappings.last().unwrap().target, Target::LayerOpacity(4), "the mapping followed Overlay");
    // ⌘G groups the selected layer with the one below; the group gets a row
    let name = harness.get_by_label("Layer Textures").rect().left_top() + Vec2::new(60.0, 10.0);
    click(&mut harness, name);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run_steps(3);
    let grouped = show(&harness);
    assert_eq!((grouped.groups.len(), grouped.layers[0].group, grouped.layers[1].group), (1, Some(0), Some(0)));
    assert!(harness.query_by_label("Group Group 1").is_some());
    // ⌥↑ at the group's top edge steps the layer out of it
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    harness.run_steps(3);
    assert_eq!(show(&harness).layers[1].group, None);
    // ⌥↑ again moves it above Tunnels
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    harness.run_steps(3);
    assert_eq!(names(&harness)[1..3], ["Tunnels", "Textures"]);
    // a column goes from its menu and comes back with + Column
    harness.get_by_label("Fire column 2").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete column").click();
    harness.run_steps(3);
    assert_eq!(show(&harness).layers[0].clips.len(), 7);
    harness.get_by_label("+ Column").click();
    harness.run_steps(3);
    assert_eq!(show(&harness).layers[0].clips.len(), 8);
    // ⇧⌘L adds a layer on top, and ⌘Z takes it away again
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::L);
    harness.run_steps(3);
    assert_eq!(show(&harness).layers.len(), 6);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert_eq!(show(&harness).layers.len(), 5);
}

#[test]
fn perform_decks_hold_what_plays_effect_clips_and_composition_settings() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let plasma = slot_centre(&harness, (1, 1));
    click(&mut harness, plasma);
    harness.run_steps(2);
    harness.get_by_label("New deck").click();
    harness.run_steps(3);
    let decked = show(&harness);
    assert_eq!((decked.decks.len(), decked.deck), (2, 1));
    assert!(decked.layers[1].clips.iter().all(Option::is_none), "the new deck is empty");
    assert_eq!(decked.layers[1].live().map(|clip| clip.generator.as_str()), Some("Plasma"), "what played keeps playing");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    harness.run_steps(3);
    assert_eq!((show(&harness).deck, show(&harness).layers[1].clips[1].is_some()), (0, true));
    // an effect dropped on an empty slot is an effect clip
    harness.get_by_label("Effects").click();
    harness.run_steps(2);
    let effect = harness.get_by_label("Invert").rect().center();
    let target = slot_centre(&harness, (3, 6));
    drag(&mut harness, effect, target - effect, Modifiers::NONE);
    harness.run_steps(2);
    let clip = show(&harness).layers[3].clips[6].clone().expect("an effect clip");
    assert!(clip.fx && clip.effects[0].kind == "Invert");
    // the composition's settings open in the inspector
    harness.get_by_label("Composition settings").click();
    harness.run_steps(3);
    assert_eq!(harness.state().inspect, crate::view::Inspect::Composition);
    harness.get_by_label("Size: 1920 × 1080, Full HD").click();
    harness.run_steps(2);
    harness.get_by_label("3840 × 1080").click();
    harness.run_steps(3);
    assert_eq!((show(&harness).width, show(&harness).height), (3840, 1080));
}

#[test]
fn a_layer_takes_a_new_blend_mode_from_its_picker() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.get_by_label("Lighten").click();
    harness.run_steps(2);
    harness.get_by_label("Luma key").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].blend, engine::Blend::LumaKey);
    assert!(harness.query_by_label("Luma key").is_some(), "the picker names it");
}

#[test]
fn perform_transitions_from_menus_and_inspector_and_the_crossfader() {
    use egui::accesskit::Role;
    let mut harness = whole_app(crate::Workspace::Perform);
    // Base's menu › Transition › Fade; the header then says so
    let name = harness.get_by_label("Layer Base").rect().left_top() + Vec2::new(30.0, 10.0);
    harness.event(Event::PointerMoved(name));
    harness.event(Event::PointerButton { pos: name, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    harness.event(Event::PointerButton { pos: name, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    // the menu's Transition, not the inspector's group heading of that name
    harness.get_by_role_and_label(Role::Button, "Transition").hover();
    harness.run_steps(3);
    harness.get_by_label("Fade").click();
    harness.run_steps(2);
    // the kind changes, the default's 8 beats stay
    assert_eq!(show(&harness).layers[0].transition.label(), "Fade 2 bars");
    // playing another clip on Base starts the transition from the clip it played
    let slot = slot_centre(&harness, (0, 1));
    click(&mut harness, slot);
    harness.run_steps(2);
    let fade = show(&harness).layers[0].fade.clone().expect("a transition runs");
    assert_eq!(fade.from.map(|clip| clip.generator), Some("Gradient".to_string()));
    // the click selected Base, so the inspector shows it: Type Liquid, Seconds, side B
    harness.get_by_label("Type: Fade").click();
    harness.run_steps(2);
    harness.get_by_label("Liquid").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Tab, "Seconds").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Tab, "B").click();
    harness.run_steps(2);
    let base = &show(&harness).layers[0];
    assert_eq!((base.transition.label(), base.side), ("Liquid 3 s".to_string(), Some(engine::Side::B)));
    // the crossfader drags by distance, double-click centres it; its curve has a picker
    let fader = harness.get_by_label("Crossfader").rect();
    drag(&mut harness, fader.center(), Vec2::new(fader.width() / 4.0, 0.0), Modifiers::NONE);
    assert!(show(&harness).crossfader.position > 0.7, "{}", show(&harness).crossfader.position);
    click(&mut harness, fader.center());
    harness.step();
    click(&mut harness, fader.center());
    harness.run_steps(2);
    assert_eq!(show(&harness).crossfader.position, 0.5);
    harness.get_by_label("Crossfade: Additive").click();
    harness.run_steps(2);
    harness.get_by_label("Cut").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).crossfader.curve, engine::Crossfade::Cut);
}

#[test]
fn perform_makes_a_shape_effect_clip_and_output_shows_a_layer_alone() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "Effects").click();
    harness.state_mut().browser_find = "Chase".into(); // its folder is the last one, scrolled out of view
    harness.run_steps(2);
    // Chase dragged from Effects › Shape onto Textures' empty slot 8; a click plays and picks it
    let from = harness.get_by_label("Chase").rect().center();
    let to = slot_centre(&harness, (1, 7));
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(
        show(&harness).layers[1].clips[7].as_ref().and_then(|clip| clip.shape.as_ref()).map(|s| s.kind),
        Some(engine::ShapeKind::Chase)
    );
    click(&mut harness, to);
    harness.run_steps(2);
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "Sources").click(); // its Shape list also says Fill
    harness.run_steps(2);
    harness.get_by_label("Kind: Chase").click();
    harness.run_steps(2);
    harness.get_by_label("Fill").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].clips[7].as_ref().unwrap().shape.as_ref().unwrap().kind, engine::ShapeKind::Fill);
    // in Output the slice's Source picker shows a layer on its own
    harness.state_mut().workspace = crate::Workspace::Output;
    harness.run_steps(3);
    harness.get_by_label("Source: Composition").click();
    harness.run_steps(2);
    harness.get_by_label("Tunnels (layer)").click();
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].slices[0].source, output::SliceSource::Layer(2));
    assert!(
        harness.query_by_label_contains("takes Tunnels (layer)").is_some() || harness.query_by_label("Source: Tunnels (layer)").is_some()
    );
}

#[test]
fn perform_video_transport_and_cue_keys() {
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        // a video playing on Textures, the layer picked in Perform, its length known
        let state = harness.state_mut();
        state.durations.lock().unwrap().insert("/media/loop.mov".into(), Some(12.0));
        let mut shared = state.show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        show.layers[1].clips[7] = Some(engine::Clip::video(std::path::Path::new("/media/loop.mov")));
        show.layers[1].playing = Some(7);
    }
    harness.run_steps(3);
    let transport = |harness: &Harness<crate::App>| show(harness).layers[1].clips[7].as_ref().unwrap().transport.clone();
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "◀ Reverse").click();
    harness.run_steps(2);
    assert_eq!(transport(&harness).direction, engine::Direction::Reverse);
    harness.get_by_label("At end: Loop").click();
    harness.run_steps(2);
    harness.get_by_label("Hold").click();
    harness.run_steps(2);
    assert_eq!(transport(&harness).at_end, engine::AtEnd::Hold);
    // ⇧⌥1 sets cue 1 where the clip is; ⌥1 jumps there
    harness.key_press_modifiers(Modifiers::SHIFT | Modifiers::ALT, Key::Num1);
    harness.run_steps(2);
    let cue = transport(&harness).cues[0].expect("cue 1 set");
    assert!((0.0..=12.0).contains(&cue));
    harness.key_press_modifiers(Modifiers::ALT, Key::Num1);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].clock.and_then(|clock| clock.at), Some(cue));
    // a click on the scrub strip jumps the clip there
    let strip = harness.get_by_label("Scrub").rect();
    click(&mut harness, strip.left_center() + Vec2::new(strip.width() * 0.25, 0.0));
    harness.run_steps(2);
    let at = show(&harness).layers[1].clock.and_then(|clock| clock.at).unwrap();
    assert!((at - 3.0).abs() < 0.2, "{at}");
}

/// Not a check: renders the deck's states to FRAKTVLIZER_SHOT (a PNG path; `-drag` and `-violet`
/// beside it): a picked clip, a playing one, a queued one, two selected layers, then a clip held
/// mid-drag over the playing clip of another layer, with its tag, and the same in Violet.
#[test]
#[ignore]
fn render_the_deck_states() {
    use crate::clips::Fire;
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let sibling = |suffix: &str| path.replace(".png", &format!("-{suffix}.png"));
    for (accent, file) in [("Blue", path.clone()), ("Violet", sibling("violet"))] {
        style::set_accent(accent);
        let mut harness = whole_app(crate::Workspace::Perform);
        let live = show(&harness).layers[1].clips.iter().position(Option::is_some).expect("a clip on layer 2");
        edit_show(&mut harness, |show| show.layers[1].playing = Some(live));
        {
            let state = harness.state_mut();
            state.clip_picked = Some((2, 0));
            state.also_picked = vec![(2, 1), (3, 0)];
            state.selected = 1;
            state.also_selected = vec![2];
            state.queued = vec![(f64::INFINITY, Fire::Clip((3, 1)))];
        }
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(&file).unwrap();
        if accent == "Blue" {
            let slot = harness.state().slot_rects.iter().find(|(at, _)| *at == (0, 1)).expect("a clip").1;
            harness.event(Event::PointerMoved(slot.center_bottom() - Vec2::new(0.0, 6.0)));
            harness.run_steps(2);
            harness.render().expect("a GPU to render with").save(sibling("name")).unwrap();
            // held, not let go: the drag's tag, the dimmed source and the live slot's landing
            let (from, to) = (slot_centre(&harness, (2, 0)), slot_centre(&harness, (1, live)));
            harness.event(Event::PointerMoved(from));
            press(&harness, from, true, Modifiers::NONE);
            for step in 1..=8 {
                harness.event(Event::PointerMoved(from + (to - from) * (step as f32 / 8.0)));
                harness.run_steps(1);
            }
            harness.run_steps(2);
            harness.render().expect("a GPU to render with").save(sibling("drag")).unwrap();
        }
    }
}

/// Not a check: renders Perform with a video playing on the picked layer to the PNG named by
/// FRAKTVLIZER_SHOT, since `--screenshot` cannot show a playing clip (a loaded show starts dark).
#[test]
#[ignore]
fn render_the_video_inspector() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let state = harness.state_mut();
        state.durations.lock().unwrap().insert("/media/intro.mov".into(), Some(42.0));
        let mut shared = state.show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        let transport = engine::Transport {
            start: 3.2,
            end: Some(38.0),
            bars: Some(8.0),
            cues: [Some(9.3), Some(23.1), Some(30.6), None],
            ..Default::default()
        };
        show.layers[1].clips[5] = Some(engine::Clip { transport, ..engine::Clip::video(std::path::Path::new("/media/intro.mov")) });
        show.layers[1].playing = Some(5);
    }
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// Not a check: renders Perform with a browser search finding sources, effects and media, under
/// their kinds' headings, to the PNG named by FRAKTVLIZER_SHOT.
#[test]
#[ignore]
fn render_a_browser_search() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    let state = harness.state_mut();
    (state.browser_find, state.browser_tab) = ("t".into(), 1);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

#[test]
fn perform_places_a_text_clip_and_sets_its_type_and_motion() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().browser_find = "Text".into(); // its folder is the last one, scrolled out of view
    harness.run_steps(2);
    harness.get_by_label("Text").click(); // arms the Text source
    harness.run_steps(2);
    harness.state_mut().browser_find.clear();
    harness.run_steps(2);
    let slot = slot_centre(&harness, (1, 7));
    click(&mut harness, slot); // places it
    harness.run_steps(2);
    click(&mut harness, slot); // plays it
    harness.run_steps(3);
    let text =
        |harness: &Harness<crate::App>| show(harness).layers[1].clips[7].as_ref().and_then(|clip| clip.text.clone()).expect("a text clip");
    assert_eq!(text(&harness).lines, "FRAKTVRED");
    assert_eq!(show(&harness).layers[1].clips[7].as_ref().unwrap().params.len(), engine::TEXT_PARAMS.len());
    harness.get_by_label("Font: Russo One").click();
    harness.run_steps(2);
    harness.get_by_label("Inter").click();
    harness.run_steps(2);
    harness.get_by_label("Advance: All lines").click();
    harness.run_steps(2);
    harness.get_by_label("Line a bar").click();
    harness.run_steps(2);
    let set = text(&harness);
    assert_eq!((set.font, set.advance), (engine::Font::Inter, engine::Advance::Bar));
    assert!(harness.query_by_label("Size").is_some() && harness.query_by_label("Tracking").is_some(), "its parameters show");
}

/// The new custom sources in the inspector: an image clip shows its parameters (Every only for a
/// folder), a countdown its Until field, a Shader clip Edit shader, which opens its one node.
#[test]
fn image_countdown_and_shader_clips_show_their_inspectors() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let play = |harness: &mut Harness<crate::App>, clip: engine::Clip| {
        {
            let mut shared = harness.state_mut().show.lock().unwrap();
            let show = std::sync::Arc::make_mut(&mut shared);
            show.layers[1].clips[6] = Some(clip);
            show.layers[1].playing = Some(6);
        }
        harness.state_mut().selected = 1;
        harness.run_steps(3);
    };
    play(&mut harness, engine::Clip::video(std::path::Path::new("/pictures/logo.png")));
    assert!(harness.query_by_label("Turn").is_some() && harness.query_by_label("Every").is_none(), "a picture has nothing to step");
    play(&mut harness, engine::Clip::video(std::path::Path::new("/pictures/flyers")));
    assert!(harness.query_by_label("Every").is_some() && harness.query_by_label("Picture…").is_some());
    play(&mut harness, crate::clips::countdown(22.0 * 3600.0));
    assert!(harness.query_by_label("Until").is_some(), "the Until field shows");
    play(&mut harness, engine::Clip::shader());
    harness.get_by_label("Edit shader").click();
    harness.run_steps(3);
    assert_eq!((harness.state().workspace, harness.state().node), (crate::Workspace::Patch, Some(2)));
}

/// Not a check: Perform with a text clip playing on the picked layer, to the PNG named by
/// FRAKTVLIZER_SHOT (see `render_the_video_inspector`).
#[test]
#[ignore]
fn render_the_text_inspector() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        let text = engine::Text {
            lines: "FRAKTVRED\nWURST & BASS · 23:00".into(),
            advance: engine::Advance::Bar,
            flash: engine::Flash::Beat,
            motion: engine::Motion::ScrollLeft,
            ..Default::default()
        };
        // FRAKTVLIZER_LOOK="Text surface": that source, with its Look row, in place of a plain text
        let look = std::env::var("FRAKTVLIZER_LOOK").ok().and_then(|name| crate::text_looks::source(&name));
        show.layers[1].clips[6] = Some(look.unwrap_or(engine::Clip { text: Some(text), ..engine::Clip::text() }));
        show.layers[1].playing = Some(6);
    }
    harness.run_steps(4);
    // FRAKTVLIZER_FONTS=1: with the Font picker open, each name in its own font
    if std::env::var("FRAKTVLIZER_FONTS").is_ok() {
        harness.get_by_label("Font: Russo One").click();
        harness.run_steps(3);
    }
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// The Look row of a text source sets its font and effects in one click and leaves the words; a plain text has none.
#[test]
fn a_text_sources_look_is_one_click() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut source = crate::text_looks::source("Text surface").unwrap();
    source.text.as_mut().unwrap().lines = "ANNA".into();
    edit_show(&mut harness, |show| {
        show.layers[1].clips[6] = Some(source.clone());
        show.layers[1].playing = Some(6);
    });
    harness.run_steps(4);
    harness.get_by_label("Cheesy").click();
    harness.run_steps(3);
    let after = show(&harness).layers[1].clips[6].clone().unwrap();
    assert_eq!(crate::text_looks::picked(&after), Some(2));
    let text = after.text.unwrap();
    assert_eq!((text.lines.as_str(), text.font), ("ANNA", engine::Font::Monoton));
    edit_show(&mut harness, |show| show.layers[1].clips[6] = Some(engine::Clip::text()));
    harness.run_steps(3);
    assert!(harness.query_by_label("Cheesy").is_none());
}

/// An image's tile shows its file, and once it wears effects the clip as it plays: a dark logo's
/// tile was black on black without the light ground its look draws (user, 2026-12-29).
#[test]
fn an_image_with_effects_is_pictured_as_it_plays() {
    let file = std::env::temp_dir().join(format!("fraktvlizer-logo-tile-{}.png", std::process::id()));
    engine::save_picture(&file, (2, 2), &[0; 16]).unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().prefs.thumbnails = crate::files::Thumbnails::Still;
    let asked = |harness: &Harness<crate::App>| harness.state().preview.lock().unwrap().wanted.stills.contains(&(1, 6));
    edit_show(&mut harness, |show| show.layers[1].clips[6] = Some(engine::Clip::video(&file)));
    harness.run_steps(4);
    assert!(!asked(&harness));
    edit_show(&mut harness, |show| crate::text_looks::apply_logo(show.layers[1].clips[6].as_mut().unwrap(), 1, 0));
    harness.run_steps(4);
    let pictured = asked(&harness);
    let _ = std::fs::remove_file(&file);
    assert!(pictured);
}

/// An Image clip takes a text look as a logo in two clicks, and None takes it off again.
/// `FRAKTVLIZER_SHOT=out.png` also draws the inspector with one on.
#[test]
fn an_image_wears_a_logo_look() {
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        show.layers[1].clips[6] = Some(engine::Clip::video("/gone/logo.png".as_ref()));
        show.layers[1].playing = Some(6);
    });
    harness.run_steps(4);
    let worn = |harness: &Harness<crate::App>| crate::text_looks::logo_worn(show(harness).layers[1].clips[6].as_ref().unwrap());
    assert!(harness.query_by_label("Cheesy").is_none());
    harness.get_by_label("Surface").click();
    harness.run_steps(3);
    assert_eq!(worn(&harness), (4, Some(0)));
    harness.get_by_label("Cheesy").click();
    harness.run_steps(3);
    assert_eq!(worn(&harness), (4, Some(2)));
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().unwrap().save(path).unwrap();
    }
    harness.get_by_label("None").click();
    harness.run_steps(3);
    assert_eq!(worn(&harness), (0, None));
}

/// Stop deck stops what a deck has on the output, also held while another deck shows, and
/// leaves the other decks' clips playing.
#[test]
fn stop_deck_stops_only_that_decks_clips() {
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        show.layers[0].clips[0] = Some(engine::Clip::new("Solid"));
        show.layers[0].playing = Some(0);
    });
    harness.state_mut().pending.push(crate::deck::Act::AddDeck);
    harness.run_steps(2);
    edit_show(&mut harness, |show| {
        show.layers[1].clips[0] = Some(engine::Clip::new("Grid"));
        show.layers[1].playing = Some(0);
    });
    harness.state_mut().pending.push(crate::deck::Act::StopDeck(0));
    harness.run_steps(2);
    let after = show(&harness);
    assert!(after.layers[0].live().is_none(), "deck 1's held clip stopped");
    assert_eq!(after.layers[1].playing, Some(0), "deck 2's clip plays on");
}

/// Layers picked together share one inspector: what differs reads "Mixed", and a change goes to
/// every picked layer, over what each had; a layer not picked keeps its own.
#[test]
fn picked_layers_are_edited_together_and_differences_read_mixed() {
    use egui::accesskit::Role;
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        show.layers[0].transition = fading();
        show.layers[0].side = Some(engine::Side::A);
        // one bar like Base's, so only the kinds differ
        show.layers[1].transition.length = 4.0;
        show.layers[2].transition.length = 4.0;
        show.layers[1].blend = engine::Blend::Add;
        show.layers[3].transition = fading();
    });
    let name = |harness: &Harness<_>, name: &str| harness.get_by_label(&format!("Layer {name}")).rect().left_top() + Vec2::new(60.0, 10.0);
    let base = name(&harness, "Base");
    click(&mut harness, base);
    harness.run_steps(2);
    let tunnels = name(&harness, "Tunnels");
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.event(Event::PointerMoved(tunnels));
    press(&harness, tunnels, true, Modifiers::SHIFT);
    press(&harness, tunnels, false, Modifiers::SHIFT);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
    // Base, Textures and Tunnels: their transitions, sides and blends differ
    harness.get_by_label("Blend: Mixed");
    harness.get_by_label("Type: Mixed").click();
    harness.run_steps(2);
    harness.get_by_label("Liquid").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Tab, "B").click();
    harness.run_steps(2);
    harness.get_by_label("Blend: Mixed").click();
    harness.run_steps(2);
    harness.get_all_by_label("Lighten").last().expect("the picker lists Lighten").click();
    harness.run_steps(2);
    let show = show(&harness);
    for layer in &show.layers[..3] {
        assert_eq!(
            (layer.transition.label(), layer.side, layer.blend),
            ("Liquid 1 bar".to_string(), Some(engine::Side::B), engine::Blend::Lighten),
            "{}",
            layer.name
        );
    }
    let overlay = &show.layers[3];
    assert_eq!((overlay.transition, overlay.side), (fading(), None), "a layer not picked keeps its own");
    harness.get_by_label("Type: Liquid");
}

/// A playing clip's parameter takes an LFO from its wave button in the inspector, and Source › Off
/// takes it away again: both reach the clip's `Param` in the show.
#[test]
fn the_inspector_puts_a_modulator_on_a_clip_parameter_and_takes_it_off() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let plasma = slot_centre(&harness, (1, 1));
    click(&mut harness, plasma); // plays Plasma and picks its layer
    harness.run_steps(3);
    let scale = |harness: &Harness<crate::App>| show(harness).layers[1].clips[1].as_ref().unwrap().params[0].clone();
    assert_eq!(scale(&harness).modulation, None);
    let row = harness.get_by_label("Scale").rect().center().y;
    let wave = harness.get_all_by_label("Modulation off").map(|node| node.rect()).find(|rect| (rect.center().y - row).abs() < 2.0);
    click(&mut harness, wave.expect("a wave button beside Scale").center());
    harness.run_steps(3);
    harness.get_by_label("Source: Off").click();
    harness.run_steps(2);
    harness.get_by_label("LFO").click();
    harness.run_steps(3);
    assert_eq!(scale(&harness).modulation.map(|m| m.source), Some(engine::Source::Lfo));
    assert_eq!(scale(&harness).value, 0.5, "the value stays where it was");
    harness.get_by_label("Source: LFO").click();
    harness.run_steps(2);
    harness.get_by_label("Off").click();
    harness.run_steps(3);
    assert_eq!(scale(&harness).modulation, None, "Off takes it away");
}

/// A generator dragged from the browser onto an empty slot becomes a clip of it there; one clicked
/// in the browser is armed, and the next double-click on an empty slot places it.
#[test]
fn a_generator_dropped_or_armed_onto_an_empty_slot_fills_it() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let generator = |harness: &Harness<crate::App>, at: (usize, usize)| {
        show(harness).layers[at.0].clips[at.1].as_ref().map(|clip| clip.generator.clone())
    };
    assert_eq!(generator(&harness, (3, 5)), None);
    let source = harness.get_by_label("Tunnel").rect().center();
    let target = slot_centre(&harness, (3, 5));
    drag(&mut harness, source, target - source, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(generator(&harness, (3, 5)).as_deref(), Some("Tunnel"));

    harness.get_by_label("Rings").click();
    harness.run_steps(2);
    assert_eq!(generator(&harness, (3, 6)), None);
    let empty = slot_centre(&harness, (3, 6));
    harness.run_steps(10); // past the double-click time of the click on Rings
    double_click(&mut harness, empty);
    assert_eq!(generator(&harness, (3, 6)).as_deref(), Some("Rings"));
}

/// The plugins the FFGL tests find, made up, no plugin loaded: an effect, one that can't run here and
/// a source. The same list from every test, as the found plugins are one for the process and the
/// tests run side by side.
fn made_up_plugins() {
    use engine::ffgl::{Found, ParamInfo, ParamKind, PluginInfo, PluginKind};
    let param = |name: &str, kind: ParamKind, default: f32| ParamInfo { name: name.into(), kind, default };
    let effect = PluginInfo {
        name: "Kaleido Pro".into(),
        id: "KPro".into(),
        kind: PluginKind::Effect,
        params: vec![
            param("Segments", ParamKind::Whole { min: 2.0, max: 12.0 }, 0.4),
            param("Mode", ParamKind::Choice { names: vec!["Square".into(), "Triangle".into()], values: vec![0.0, 1.0] }, 1.0),
            param("Mirror edges", ParamKind::Toggle, 1.0),
            param("Label", ParamKind::Unsupported(100), 0.0),
        ],
    };
    let source = PluginInfo {
        name: "Aurora".into(),
        id: "Auro".into(),
        kind: PluginKind::Source,
        params: vec![param("Drift", ParamKind::Number { min: 0.0, max: 1.0 }, 0.25)],
    };
    engine::ffgl::set_found(vec![
        Found { path: "/plugins/KaleidoPro.bundle".into(), modified: 0, info: Ok(effect) },
        Found { path: "/plugins/Ripple Warp.bundle".into(), modified: 0, info: Err("Built for Intel Macs only: ask its maker".into()) },
        Found { path: "/plugins/Aurora.bundle".into(), modified: 0, info: Ok(source) },
    ]);
}

/// The browser's Plugin sources folder lists a source; dragged onto an empty slot it becomes a clip
/// of it, named by the plugin, with the plugin's values; the clip's inspector shows them, and a
/// clip of a source this computer does not have says so. FRAKTVLIZER_SHOT=<file>.png saves the picture.
#[test]
fn an_ffgl_source_is_dragged_from_the_browser_onto_a_slot() {
    made_up_plugins();
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        show.layers[1].clips[0] = Some(engine::Clip::new(&engine::ffgl::kind("Plasma", "Plasma.bundle")));
    });
    let app = harness.state_mut();
    app.browser_tab = 0;
    // the built-in folders folded, so the FFGL folder is in view
    app.browser_folded.extend(crate::view::SOURCE_FOLDERS.iter().map(|(folder, _, _)| *folder));
    harness.run_steps(4);
    let row = harness.get_by_label("Aurora").rect().center();
    let target = slot_centre(&harness, (3, 5));
    drag(&mut harness, row, target - row, Modifiers::NONE);
    harness.run_steps(2);
    let placed = show(&harness).layers[3].clips[5].clone().expect("the source was placed");
    assert_eq!(placed.generator, engine::ffgl::kind("Aurora", "Aurora.bundle"));
    assert_eq!(placed.title(), "Aurora");
    assert_eq!(placed.params.iter().map(|param| param.value).collect::<Vec<_>>(), [0.25]);
    edit_show(&mut harness, |show| show.layers[3].playing = Some(5));
    harness.state_mut().selected = 3;
    harness.run_steps(4);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    assert!(harness.query_all_by_label_contains("Drift").next().is_some(), "the source's value is not shown");
    assert!(harness.query_all_by_label_contains("Plasma").next().is_some(), "the missing source's clip is not in the deck");
}

/// The browser's FFGL folder lists a plugin found and one that can't run here with why; a clip's
/// card shows the plugin's values by kind and marks one the computer does not have. No plugin is
/// loaded: the scan's results are made up. FRAKTVLIZER_SHOT=<file>.png saves the picture.
#[test]
fn ffgl_plugins_show_in_the_browser_and_their_effect_cards() {
    made_up_plugins();
    let mut harness = whole_app(crate::Workspace::Perform);
    edit_show(&mut harness, |show| {
        let mut clip = engine::Clip::new("Solid");
        clip.effects.push(engine::Effect::new(&engine::ffgl::kind("Kaleido Pro", "KaleidoPro.bundle")).expect("a plugin found"));
        let missing = engine::ffgl::kind("Plasma", "Plasma.bundle");
        assert_eq!(engine::Effect::new(&missing), None, "a plugin not found makes no new effect");
        clip.effects.push(engine::Effect {
            kind: missing,
            params: vec![engine::Param::new(0.5)],
            enabled: true,
            colours: Vec::new(),
            device: None,
        });
        show.layers[0].clips[0] = Some(clip);
        show.layers[0].playing = Some(0);
    });
    let app = harness.state_mut();
    (app.browser_tab, app.selected) = (1, 0);
    // the built-in folders folded, so the FFGL folder is in view
    app.browser_folded.extend(crate::view::EFFECT_FOLDERS.iter().map(|(folder, _, _)| *folder));
    harness.run_steps(4);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    // the browser's tags are painted, out of the tree: the picture shows "Intel only"
    for shown in ["Kaleido Pro", "Ripple Warp", "Segments", "Mode", "Mirror edges", "Plasma", "missing", "Find plugin…"] {
        assert!(harness.query_all_by_label_contains(shown).next().is_some(), "{shown} is not shown");
    }
    assert!(harness.query_all_by_label_contains("Label").next().is_none(), "a text parameter is not shown");
}
