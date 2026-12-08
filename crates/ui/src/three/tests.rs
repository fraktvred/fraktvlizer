use super::*;

/// Import `file` and wait for its thread, as the frames would: the new source's id.
fn import_now(app: &mut App, file: &std::path::Path, show: &mut Show) -> u32 {
    app.import_model(file, show, None);
    let start = std::time::Instant::now();
    while !app.three.importing.is_empty() && start.elapsed().as_secs() < 10 {
        app.imports_done(show);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let path = file.to_string_lossy();
    show.objects.iter().find(|object| object.path() == Some(&*path)).expect("imported within 10 s").id
}

/// With 3D thumbnails Live, Jam's eight tiles take turns moving (only the hovered one moves at the
/// full rate); On hover they stand still. The middle tile, the source as it is, always moves.
#[test]
fn jam_tiles_take_turns_or_stand_still() {
    use crate::files::Thumbnails;
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::crazy("Torus knot")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.state_mut().prefs.thumbnails_3d = Thumbnails::Live;
    harness.run_steps(3);
    harness.get_by_label("Jam").click();
    harness.run_steps(1);
    // the pointer off the window: where Jam was clicked, a tile may be now
    harness.event(egui::Event::PointerGone);
    harness.run_steps(3);
    for (setting, turns) in [(Thumbnails::Live, true), (Thumbnails::Hover, false)] {
        harness.state_mut().prefs.thumbnails_3d = setting;
        harness.run_steps(3);
        let asked = harness.state().preview.lock().unwrap().wanted.clone();
        for tile in ALONE + 1..=ALONE + 8 {
            assert!(asked.clips.iter().any(|(at, _)| *at == tile), "tile {tile}");
            assert_eq!(asked.turn_clips.contains(&tile), turns, "tile {tile} at {setting:?}");
            assert_eq!(asked.still_clips.contains(&tile), !turns, "tile {tile} at {setting:?}");
        }
        let middle = ALONE + 9;
        assert!(!asked.still_clips.contains(&middle) && !asked.turn_clips.contains(&middle), "the middle tile moves");
    }
}

/// New makes a source from the menu; a source two clips play asks before Delete, empties both,
/// and one ⌘Z brings the source and both clips back.
#[test]
fn a_jam_pick_changes_the_source_and_undo_brings_its_tiles_back() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::crazy("Torus knot")];
    let id = start.objects[0].id;
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("Jam").click();
    harness.run_steps(3);
    assert!(harness.state().three.jam.on);
    let tiles = |harness: &egui_kittest::Harness<crate::App>| harness.state().three_jam_tiles(&show(harness));
    let before = (show(&harness).object(id).cloned().unwrap(), tiles(&harness));
    // key 3 picks the third tile: the source becomes it, in place
    harness.key_press(egui::Key::Num3);
    harness.run_steps(3);
    let picked = show(&harness).object(id).cloned().unwrap();
    assert_eq!(picked, jam::landed_like(&before.1[2].object, &picked), "the source is the third tile");
    assert_ne!(tiles(&harness), before.1, "eight new tiles");
    // one undo: the source and its eight tiles as they were
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!((show(&harness).object(id).cloned().unwrap(), tiles(&harness)), before);
    // R: other tiles, the same source
    harness.key_press(egui::Key::R);
    harness.run_steps(3);
    assert_ne!(tiles(&harness), before.1);
    assert_eq!(show(&harness).object(id), Some(&before.0));
    // a click on a tile picks it too, and Edit goes back to the view
    harness.get_by_label(&format!("{}: {}", tiles(&harness)[0].kind.name(), tiles(&harness)[0].label)).click();
    harness.run_steps(3);
    assert_ne!(show(&harness).object(id), Some(&before.0));
    harness.get_by_label("Edit").click();
    harness.run_steps(3);
    assert!(!harness.state().three.jam.on);
}

#[test]
fn a_jam_pick_starts_the_layer_s_transition_and_a_hand_edit_none() {
    use crate::ui_tests::{show, whole_app};
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::crazy("Torus knot")];
    let id = start.objects[0].id;
    start.layers[1].clips[0] = Some(Clip::of_object(&start.objects[0]));
    start.layers[1].playing = Some(0);
    start.layers[1].transition = engine::Transition { kind: engine::TransitionKind::Fade, length: 64.0, beats: true };
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    (harness.state_mut().three.picked, harness.state_mut().three.jam.on) = (Some(id), true);
    harness.run_steps(3);
    // a hand edit: instant, no fade (Decided 6)
    let mut edited = show(&harness);
    edited.object_mut(id).unwrap().placement[4].value = 0.9;
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(edited);
    harness.run_steps(3);
    assert!(show(&harness).layers[1].fade.is_none(), "a hand edit starts no transition");
    // a pick: the layer's own transition, from the object as it was
    let before = show(&harness).object(id).cloned().unwrap();
    harness.key_press(egui::Key::Num3);
    harness.run_steps(3);
    let fade = show(&harness).layers[1].fade.clone().expect("a pick starts the layer's transition");
    assert_eq!((fade.objects, fade.transition.kind), (vec![before], engine::TransitionKind::Fade));
    assert!(show(&harness).layers[0].fade.is_none(), "only layers playing the source");
}

#[test]
fn back_and_forward_bring_rounds_again_per_source() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::crazy("Torus knot"), Object::shape("Cube")];
    let (knot, cube) = (start.objects[0].id, start.objects[1].id);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.state_mut().three.picked = Some(knot);
    harness.state_mut().three.jam.on = true;
    harness.run_steps(3);
    let now = |harness: &egui_kittest::Harness<crate::App>| {
        let show = show(harness);
        (show.object(harness.state().three.picked.unwrap()).cloned().unwrap(), harness.state().three_jam_tiles(&show))
    };
    let first = now(&harness);
    harness.key_press(egui::Key::Num1);
    harness.run_steps(3);
    let picked = now(&harness);
    harness.key_press(egui::Key::R);
    harness.run_steps(3);
    assert_eq!(now(&harness).0, picked.0);
    // a hand edit: the knot turned
    let mut edited = show(&harness);
    edited.object_mut(knot).unwrap().placement[4].value = 0.9;
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(edited);
    harness.run_steps(3);
    // Back: the round before the Reroll, then the one before the pick, each with its eight tiles
    let back = |harness: &mut egui_kittest::Harness<crate::App>| {
        let mut show = show(harness);
        harness.state_mut().three_jam_go(true, &mut show);
        *harness.state().show.lock().unwrap() = std::sync::Arc::new(show);
        harness.run_steps(3);
    };
    back(&mut harness);
    assert_eq!(now(&harness), picked, "Back after a Reroll and a hand edit: the round the Reroll left");
    back(&mut harness);
    assert_eq!(now(&harness), first, "Back again: the round the pick left");
    // Forward goes the other way; a new pick ends it
    harness.get_by_label("Forward").click();
    harness.run_steps(3);
    assert_eq!(now(&harness), picked);
    harness.key_press(egui::Key::Num2);
    harness.run_steps(3);
    assert!(!harness.state().three.jam.can_go(knot, false), "a new pick empties Forward");
    assert!(harness.state().three.jam.can_go(knot, true));
    // the cube's trail is its own: nothing to go back to there yet
    harness.state_mut().three.picked = Some(cube);
    harness.run_steps(3);
    assert!(!harness.state().three.jam.can_go(cube, true));
    let cube_before = now(&harness).0;
    back(&mut harness);
    assert_eq!(now(&harness).0, cube_before, "Back on a source without a trail changes nothing");
    assert!(harness.state().three.jam.can_go(knot, true), "the knot's trail is still there");
}

#[test]
fn deleting_a_source_in_use_asks_and_undo_brings_it_all_back() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    harness.get_by_label("New").click();
    harness.run_steps(2);
    harness.get_by_label("Torus").click();
    harness.run_steps(2);
    let torus = show(&harness).objects[0].clone();
    assert_eq!((torus.name.as_str(), harness.state().three.picked), ("Torus", Some(torus.id)));
    let mut placed = show(&harness);
    placed.layers[0].clips[6] = Some(Clip::of_object(&torus));
    placed.layers[2].clips[7] = Some(Clip::of_object(&torus));
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(placed.clone());
    harness.run_steps(2);
    // the history keeps this show as its start before the delete
    harness.state_mut().three_act(&mut placed, torus.id, "delete");
    assert_eq!(harness.state().three.deleting, Some(torus.id), "it asks first");
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    let deleted = show(&harness);
    assert!(deleted.objects.is_empty() && deleted.object_users(torus.id) == 0);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(2);
    let back = show(&harness);
    assert_eq!((back.objects.len(), back.object_users(torus.id)), (1, 2), "one undo brings source and clips back");
}

/// The tree driven as a person would: tiles double-clicked in, the Add menu, the eye, ⌫, a
/// reorder; a mapping of a child's value follows it and comes back with it on undo.
#[test]
fn the_tree_adds_removes_reorders_and_switches_off() {
    use crate::controls::{Mapping, Target};
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::shape("Cube")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    let kinds = |harness: &egui_kittest::Harness<crate::App>| -> Vec<(String, bool)> {
        show(harness).objects[0].children.iter().map(|child| (child.kind.clone(), child.enabled)).collect()
    };
    let double = |harness: &mut egui_kittest::Harness<crate::App>, label: &str| {
        // well after any click before, or egui counts this one's first click as that one's second
        harness.run_steps(10);
        let at = harness.get_by_label(label).rect().center();
        crate::ui_tests::click(harness, at);
        harness.run_steps(1);
        crate::ui_tests::click(harness, at);
        harness.run_steps(2);
    };
    double(&mut harness, "Spin");
    harness.get_by_label("Deform").click();
    harness.run_steps(2);
    double(&mut harness, "Twist");
    assert_eq!(kinds(&harness), [("Spin".into(), true), ("Twist".into(), true)], "a double-click adds below the picked row");
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Ring").click();
    harness.run_steps(2);
    assert_eq!(kinds(&harness).len(), 3);
    harness.get_by_label("Switch Twist off").click();
    harness.run_steps(2);
    assert_eq!(kinds(&harness)[1], ("Twist".into(), false), "the eye closes");
    // a mapping of Twist's Amount follows it up a row
    let twist = |harness: &egui_kittest::Harness<crate::App>| Target::ObjectValue {
        object: 0,
        child: Some(harness_row(harness, "Twist")),
        param: 0,
    };
    fn harness_row(harness: &egui_kittest::Harness<crate::App>, kind: &str) -> usize {
        show(harness).objects[0].children.iter().position(|child| child.kind == kind).unwrap()
    }
    let target = twist(&harness);
    harness.state_mut().mappings = vec![Mapping::new(None, target)];
    // dragged by its row onto the top half of the row above
    let from = harness.get_by_label("Twist row").rect().center();
    // a frame between each move, as a hand drags: the row above reads the payload a frame after it is set
    let to = from - egui::vec2(0.0, (crate::style::ROW + 4.0) * 1.3);
    harness.event(egui::Event::PointerMoved(from));
    crate::ui_tests::press(&harness, from, true, egui::Modifiers::NONE);
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(egui::Event::PointerMoved(from + (to - from) * (step as f32 / 6.0)));
        harness.run_steps(1);
    }
    crate::ui_tests::press(&harness, to, false, egui::Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(kinds(&harness)[0].0, "Twist", "dragged up a row");
    assert_eq!(harness.state().mappings[0].target, Target::ObjectValue { object: 0, child: Some(0), param: 0 }, "the mapping follows");
    // ⌫ removes the picked row; its mapping is parked and ⌘Z brings both back
    harness.get_by_label("Twist row").click();
    harness.run_steps(2);
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(2);
    assert!(!kinds(&harness).iter().any(|(kind, _)| kind == "Twist") && harness.state().mappings.is_empty());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(2);
    assert_eq!(harness_row(&harness, "Twist"), 0);
    assert_eq!(harness.state().mappings.len(), 1, "the mapping came back with it");
}

/// Post-Processing: its tab shows one category's effects at a time, a double-click on Bloom (Glow)
/// and on Trails (Motion) adds each, and the Add menu finds Pixelate by typing; all are rows of
/// kind Post with the effects' own values, and none counts as a mesh row.
#[test]
fn post_processing_presets_come_from_their_drawer_tab_and_the_add_menu() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::shape("Cube")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("Post").click();
    harness.run_steps(10);
    assert_eq!(harness.state().three.drawer, engine::PresetKind::Post);
    let at = harness.get_by_label("Bloom").rect().center();
    crate::ui_tests::click(&mut harness, at);
    harness.run_steps(1);
    crate::ui_tests::click(&mut harness, at);
    harness.run_steps(2);
    // another category shows its own tiles alone
    assert!(harness.query_by_label("Trails").is_none(), "Motion's tiles wait for their category");
    harness.get_by_label("Motion").click();
    harness.run_steps(10);
    assert!(harness.query_by_label("Bloom").is_none(), "Glow's tiles are gone");
    let at = harness.get_by_label("Trails").rect().center();
    crate::ui_tests::click(&mut harness, at);
    harness.run_steps(1);
    crate::ui_tests::click(&mut harness, at);
    harness.run_steps(2);
    // the filter as typed into the menu
    harness.state_mut().three.add_find = "pixel".into();
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(2);
    let children = show(&harness).objects[0].children.clone();
    let kinds: Vec<&str> = children.iter().map(|child| child.kind.as_str()).collect();
    assert_eq!(kinds, ["Bloom", "Trails", "Pixelate"]);
    for child in &children {
        let effect = engine::EFFECTS.iter().find(|def| def.name == child.kind).unwrap();
        assert_eq!(engine::preset(&child.kind).unwrap().kind, engine::PresetKind::Post);
        assert_eq!(child.params.iter().map(|param| param.value).collect::<Vec<_>>(), effect.params.iter().map(|p| p.1).collect::<Vec<_>>());
    }
    // below as many mesh rows as an object runs (16), every Post row is still drawn
    let mut full = show(&harness).objects[0].clone();
    let posts = std::mem::take(&mut full.children);
    full.children = (0..16).filter_map(|_| engine::Child::new("Spin")).chain(posts).collect();
    assert!(engine::not_drawn(&full).is_empty(), "Post rows are no mesh rows");
}

/// A source's right-click menu: Add to layer, Rename, Duplicate, Replace file… (a model only),
/// Delete last in red; Duplicate and Delete do what they say.
#[test]
fn a_source_has_a_right_click_menu() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::shape("Cube")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("Cube").click_secondary();
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_label("Add to layer").count(), 2, "the menu's beside the column's button");
    for item in ["Rename", "Duplicate", "Delete"] {
        assert!(harness.query_by_label(item).is_some(), "{item} in the menu");
    }
    assert!(harness.query_by_label("Replace file…").is_none(), "a shape has no file");
    harness.get_by_label("Duplicate").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).objects.len(), 2);
    harness.get_by_label("Cube").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).objects.len(), 1, "no clip plays it: deleted at once");
}

/// Rename from the menu edits the name in its row: Enter keeps the new name (its clips follow,
/// ⌘Z brings the old one back) without starting another rename, Esc drops what was typed, an
/// empty name keeps the old one, and clicking away keeps what was typed.
#[test]
fn renaming_a_source_in_its_row() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    let cube = Object::shape("Cube");
    start.layers[0].clips[6] = Some(Clip::of_object(&cube));
    start.objects = vec![cube];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    let rename = |harness: &mut egui_kittest::Harness<crate::App>, from: &str| {
        harness.get_by_label(from).click_secondary();
        harness.run_steps(2);
        harness.get_by_label("Rename").click();
        harness.run_steps(3);
        let field = harness.state().renaming.clone();
        assert!(matches!(field, Some((crate::view::Rename::Object(_), _))), "{field:?}");
        assert!(harness.ctx.text_edit_focused(), "the field takes the keys");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    };
    let name = |harness: &egui_kittest::Harness<crate::App>| show(harness).objects[0].name.clone();
    rename(&mut harness, "Cube");
    harness.event(egui::Event::Text("Dice".into()));
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(name(&harness), "Dice");
    assert_eq!(show(&harness).layers[0].clips[6].as_ref().map(|clip| clip.generator.clone()), Some("Dice".into()), "its clip follows");
    assert!(harness.state().renaming.is_none(), "Enter ends it and starts no other");
    rename(&mut harness, "Dice");
    harness.event(egui::Event::Text("Nope".into()));
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert_eq!((name(&harness), harness.state().renaming.is_none()), ("Dice".into(), true), "Esc drops it");
    rename(&mut harness, "Dice");
    harness.key_press(egui::Key::Backspace);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(name(&harness), "Dice", "an empty name keeps the old one");
    rename(&mut harness, "Dice");
    harness.event(egui::Event::Text("Away".into()));
    harness.run_steps(1);
    crate::ui_tests::click(&mut harness, egui::pos2(720.0, 400.0));
    harness.run_steps(3);
    assert_eq!((name(&harness), harness.state().renaming.is_none()), ("Away".into(), true), "clicking away keeps it");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(2);
    assert_eq!(name(&harness), "Dice", "⌘Z brings the name before back");
}

/// The board's keys: ⌘D and ⌘M on a picked row duplicate it and map its first value; with the
/// object's own row picked, ↵ renames the source, ⌘D duplicates it and ⌫ deletes it.
#[test]
fn the_keys_act_on_the_picked_row_else_the_source() {
    use crate::controls::Target;
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    let mut cube = Object::shape("Cube");
    cube.children.push(engine::Child::new("Spin").unwrap());
    start.objects = vec![cube];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("Spin row").click();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    harness.run_steps(2);
    assert_eq!(show(&harness).objects.len(), 1, "a row picked: ⌘D is the row's");
    assert_eq!(show(&harness).objects[0].children.len(), 2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::M);
    harness.run_steps(2);
    let learning = harness.state().learning.and_then(|row| harness.state().mappings.get(row).map(|mapping| mapping.target));
    assert_eq!(learning, Some(Target::ObjectValue { object: 0, child: Some(1), param: 0 }), "⌘M maps the copy's first value");
    harness.state_mut().cancel_learning();
    harness.state_mut().three.child = None;
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(2);
    assert!(harness.state().renaming.is_some(), "↵ renames the source");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(harness.state().renaming.is_none(), "Esc ends the rename");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    harness.run_steps(2);
    assert_eq!(show(&harness).objects.len(), 2, "the object's row picked: ⌘D duplicates the source");
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(2);
    assert_eq!(show(&harness).objects.len(), 1, "⌫ deletes the picked source (no clip plays it)");
}

/// Import makes a source of a model file with its Clip, finds the same file's source again,
/// refuses an FBX and a broken file; the file is in the show's media, follows a relink and shows
/// as missing once gone.
#[test]
fn importing_makes_a_source_and_its_file_is_media() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-import-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("slide.gltf");
    std::fs::write(&file, engine::test_gltf(true, false)).unwrap();
    std::fs::write(dir.join("broken.glb"), b"no").unwrap();
    let mut app = crate::test_app(crate::Workspace::ThreeD);
    let mut show = Show::demo();
    // the files are read on threads: the frames go on until they are in
    let read = |app: &mut App, show: &mut Show| {
        let start = std::time::Instant::now();
        while !app.three.importing.is_empty() && start.elapsed().as_secs() < 10 {
            app.imports_done(show);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.three.importing.is_empty(), "read within 10 s");
    };
    app.import_model(&file, &mut show, None);
    app.import_model(&file, &mut show, Some((0, 0)));
    assert!(show.objects.is_empty(), "nothing added before the file is read");
    assert_eq!(app.three.importing.len(), 1, "the same file is read once");
    read(&mut app, &mut show);
    assert_eq!(show.objects.len(), 1);
    let id = show.objects[0].id;
    assert_eq!(show.layers[0].clips[0].as_ref().and_then(|clip| clip.object), Some(id), "dropped on a slot: plays there");
    app.import_model(&file, &mut show, Some((0, 1)));
    assert!(app.three.importing.is_empty(), "the same file: the same source, at once");
    assert_eq!(show.objects.len(), 1);
    assert_eq!(show.layers[0].clips[1].as_ref().and_then(|clip| clip.object), Some(id));
    let object = &show.objects[0];
    assert_eq!((object.name.as_str(), object.children[0].kind.as_str()), ("slide", "Clip"));
    app.import_model(&dir.join("thing.fbx"), &mut show, None);
    assert!(app.three.importing.is_empty(), "an FBX is refused at once");
    app.import_model(&dir.join("broken.glb"), &mut show, None);
    read(&mut app, &mut show);
    assert!(matches!(&app.status(), Err(said) if said.starts_with("broken.glb could not be imported")), "{:?}", app.status());
    assert_eq!(show.objects.len(), 1);
    let path = file.to_string_lossy().into_owned();
    assert_eq!(crate::media::used(&show)[&path], vec!["3D › slide".to_string()]);
    assert!(!missing(&show.objects[0]));
    crate::media::relink(&mut show, &path, "/gone/slide.gltf");
    assert!(missing(&show.objects[0]), "a file not there is marked missing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another show coming in moves no 3D mapping, though it has an object of the same id (ids are
/// small and repeat across shows): mapping files are positional.
#[test]
fn a_loaded_show_leaves_3d_mappings_where_they_point() {
    use crate::controls::{Mapping, Target};
    let mut app = crate::test_app(crate::Workspace::ThreeD);
    let mut before = Show::demo();
    let mut object = Object::shape("Cube");
    object.children = ["Spin", "Twist"].iter().filter_map(|name| engine::Child::new(name)).collect();
    before.objects = vec![object.clone()];
    let target = Target::ObjectValue { object: 0, child: Some(1), param: 0 };
    app.mappings = vec![Mapping::new(None, target)];
    let mut opened = before.clone();
    opened.objects[0].children = vec![engine::Child::new("Twist").unwrap()];
    app.loaded();
    app.follow_objects(&before, &opened);
    assert_eq!((app.mappings.len(), app.mappings[0].target), (1, target));
    // the same change made in the show (a row removed) parks it
    app.follow_objects(&before, &opened);
    assert!(app.mappings.is_empty() && app.parked.len() == 1);
}

/// An imported model's Clip is named after its animation, its Which picks by name, it can be
/// neither duplicated nor added twice, and comes back by the Add menu once removed. The view's
/// Pause holds the view's copy only; the show's Clip is untouched.
#[test]
fn an_imported_clip_goes_by_its_animation_and_pauses_in_the_view_only() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("fraktvlizer-clip-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("slide.gltf");
    std::fs::write(&file, engine::test_gltf(true, false)).unwrap();
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    let id = import_now(harness.state_mut(), &file, &mut start);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    // the file's one animation is called "Slide" (`engine::test_gltf`)
    harness.get_by_label("Slide row").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Which: Slide").is_some(), "Which by the animation's name");
    assert!(harness.query_by_label("Clip: Slide").is_some(), "the view's Clip picker");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    harness.run_steps(2);
    assert_eq!(show(&harness).objects[0].children.len(), 1, "a Clip is not duplicated");
    let before = show(&harness).objects[0].children[0].clone();
    harness.get_by_label("Pause imported animation").click();
    harness.run_steps(2);
    assert!(harness.state().three.held.is_some_and(|(held, _)| held == id));
    assert!(harness.state().preview.lock().unwrap().wanted.view_held.is_some(), "the view is held");
    assert_eq!(show(&harness).objects[0].children[0], before, "the show's Clip plays on");
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(2);
    assert!(show(&harness).objects[0].children.is_empty());
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Clip").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).objects[0].children[0].kind, "Clip", "added back by the Add menu");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Plays on" lists every deck's slots, as many as the source's badge counts.
#[test]
fn plays_on_counts_every_deck() {
    let mut show = Show::demo();
    let object = Object::shape("Cube");
    show.layers[0].clips[0] = Some(Clip::of_object(&object));
    let mut other = vec![vec![None; 2]; show.layers.len()];
    other[1][1] = Some(Clip::of_object(&object));
    // the deck shown keeps its place in the list (its clips live in the layers)
    while show.decks.len() <= show.deck {
        show.decks.push(engine::Deck { name: "Shown".into(), clips: Vec::new(), autopilot: Vec::new() });
    }
    show.decks.push(engine::Deck { name: "Late".into(), clips: other, autopilot: Vec::new() });
    let slots = playing(&show, object.id);
    assert_eq!(slots.len(), show.object_users(object.id));
    assert!(slots.contains(&(Some(show.decks.len() - 1), 1, 1)), "{slots:?}");
}

/// Dice gives a preset new values, stepped ones on a step, and leaves Colour and mapped values.
#[test]
fn dice_keeps_colour_and_lands_on_steps() {
    let mut rng = crate::graph::Rng(7);
    let mut ring = engine::Child::new("Ring").unwrap();
    let mut neon = engine::Child::new("Neon rim").unwrap();
    for _ in 0..5 {
        assert_eq!(tree::dice(&mut ring, &[1], &mut rng), 5);
        let count = engine::COUNT;
        assert_eq!(ring.params[0].value, count.value(count.index(ring.params[0].value)));
        assert_eq!(ring.params[1].value, 0.5, "a mapped value stays");
        tree::dice(&mut neon, &[], &mut rng);
        assert_eq!(neon.params[2].value, 0.0, "Colour stays white");
    }
}

/// Settings › 3D thumbnails, not the deck's Thumbnails: Live by default (old settings files
/// without it too), Still asks for the drawer's tiles, the source wells and New's tiles as stills.
#[test]
fn the_3d_pictures_follow_their_thumbnails_setting() {
    use crate::files::{Settings, Thumbnails};
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    assert_eq!(Settings::default().thumbnails_3d, Thumbnails::Live);
    let older: Settings = serde_json::from_str(r#"{"thumbnails": "Still"}"#).unwrap();
    assert_eq!((older.thumbnails, older.thumbnails_3d), (Thumbnails::Still, Thumbnails::Live));
    let kept: Settings =
        serde_json::from_str(&serde_json::to_string(&Settings { thumbnails_3d: Thumbnails::Hover, ..older }).unwrap()).unwrap();
    assert_eq!(kept.thumbnails_3d, Thumbnails::Hover, "written and read back");
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::shape("Cube")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.state_mut().prefs.thumbnails = Thumbnails::Still;
    harness.run_steps(3);
    assert!(harness.state().preview.lock().unwrap().wanted.still_clips.is_empty(), "the deck's setting is not the 3D tab's");
    harness.state_mut().prefs.thumbnails_3d = Thumbnails::Still;
    harness.get_by_label("New").click();
    harness.run_steps(3);
    let asked = harness.state().preview.lock().unwrap().wanted.clone();
    for number in [ALONE + 1, SOURCES, NEW_TILES] {
        assert!(asked.clips.iter().any(|(at, _)| *at == number) && asked.still_clips.contains(&number), "{number}");
    }
    harness.state_mut().prefs.thumbnails_3d = Thumbnails::Live;
    harness.run_steps(2);
    assert!(harness.state().preview.lock().unwrap().wanted.still_clips.is_empty());
}

/// The drawer's Clone tiles are stills even at 3D thumbnails Live: each draws the object once a
/// copy, over a Clone row already there once a copy of every copy (user, 2026-11-20).
#[test]
fn clone_tiles_stand_still() {
    use crate::files::Thumbnails;
    use crate::ui_tests::{show, whole_app};
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    start.objects = vec![Object::shape("Cube")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.state_mut().prefs.thumbnails_3d = Thumbnails::Live;
    for (drawer, still) in [(engine::PresetKind::Clone, true), (engine::PresetKind::Animate, false)] {
        harness.state_mut().three.drawer = drawer;
        harness.run_steps(3);
        let asked = harness.state().preview.lock().unwrap().wanted.clone();
        assert!(asked.clips.iter().any(|(at, _)| *at == ALONE + 1), "{drawer:?} tiles are drawn");
        assert_eq!(asked.still_clips.contains(&(ALONE + 1)), still, "{drawer:?}");
    }
}

/// Not a check: the 3D tab with New open, a preset tile dragged over the tree (its tag at the
/// pointer), a text's values, a model's Clip overlay and Twist's strip, a boned model pointed
/// at (`new.png`, `drag.png`, `text.png`, `model.png`, `bones.png`) and the show as `3d.json`,
/// in the folder FRAKTVLIZER_SHOT names. The harness has no pictures thread: views and tiles are black.
#[test]
#[ignore]
fn render_the_3d_tab() {
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let dir = std::path::Path::new(&dir);
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    let mut cube = Object::shape("Cube");
    cube.children = ["Spin", "Twist", "Neon rim", "Bloom"].iter().filter_map(|name| engine::Child::new(name)).collect();
    start.objects = vec![cube, Object::text("FRAKTVRED")];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("New").click();
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("new.png")).unwrap();
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    // the Post-Processing tab, its tiles under their categories
    harness.state_mut().three.drawer = engine::PresetKind::Post;
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("post.png")).unwrap();
    harness.state_mut().three.drawer = engine::PresetKind::Animate;
    // Spin picked, Spin and Neon rim changed by the last Jam pick: their "jam" tags
    let cube = show(&harness).objects[0].clone();
    let (spin, neon) = (cube.children[0].id, cube.children[2].id);
    let jam = &mut harness.state_mut().three.jam;
    (jam.touched, jam.after) = (vec![spin, neon], Some(cube.clone()));
    (harness.state_mut().three.picked, harness.state_mut().three.child) = (Some(cube.id), Some(spin));
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("jam-tag.png")).unwrap();
    harness.state_mut().three.child = None;
    harness.run_steps(3);
    let from = harness.get_by_label("Pulse").rect().center();
    let to = harness.get_by_label("Twist row").rect().center();
    harness.event(egui::Event::PointerMoved(from));
    crate::ui_tests::press(&harness, from, true, egui::Modifiers::NONE);
    harness.run_steps(1);
    for step in 1..=8 {
        harness.event(egui::Event::PointerMoved(from + (to - from) * (step as f32 / 8.0)));
        harness.run_steps(1);
    }
    harness.render().expect("a GPU to render with").save(dir.join("drag.png")).unwrap();
    crate::ui_tests::press(&harness, to, false, egui::Modifiers::NONE);
    harness.run_steps(2);
    // the text's own values: Words, Font, Depth with its wave and fader, Bevel, Spacing
    let text = show(&harness).objects[1].id;
    (harness.state_mut().three.picked, harness.state_mut().three.child) = (Some(text), None);
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("text.png")).unwrap();
    // an imported model: the view's Clip overlay, the floor, the Clip row by its animation's
    // name, and Twist's strip with its role and Dice
    let file = dir.join("slide.gltf");
    std::fs::write(&file, engine::test_gltf(true, false)).unwrap();
    let mut start = show(&harness);
    let id = import_now(harness.state_mut(), &file, &mut start);
    let twist = engine::Child::new("Twist").unwrap();
    let twist_id = twist.id;
    start.object_mut(id).unwrap().children.push(twist);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    (harness.state_mut().three.picked, harness.state_mut().three.child) = (Some(id), Some(twist_id));
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("model.png")).unwrap();
    // a model with bones, pointed at: its Info text says its animation is not played yet
    let bony = dir.join("bony.gltf");
    std::fs::write(&bony, engine::test_gltf(false, true)).unwrap();
    let mut start = show(&harness);
    import_now(harness.state_mut(), &bony, &mut start);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    let at = harness.get_by_label("bony").rect().center();
    harness.event(egui::Event::PointerMoved(at));
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("bones.png")).unwrap();
    // a source's right-click menu, then its name being edited in its row
    harness.get_by_label("FRAKTVRED").click_secondary();
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("menu.png")).unwrap();
    harness.get_by_label("Rename").click();
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("rename.png")).unwrap();
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    // Jam on the cube, a tile pointed at, at 1440 then 720 wide (pictures need the app: kittest draws none)
    // the cube playing on a layer, so the Info text names its transition; the tile with the longest text pointed at
    let mut playing = show(&harness);
    let cube = playing.objects[0].id;
    playing.layers[0].clips[0] = Some(Clip::of_object(&playing.objects[0]));
    playing.layers[0].playing = Some(0);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(playing);
    (harness.state_mut().three.picked, harness.state_mut().three.child) = (Some(cube), None);
    harness.state_mut().three.jam.on = true;
    harness.set_size(egui::Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    let tiles = harness.state().three_jam_tiles(&show(&harness));
    let tile = tiles.iter().max_by_key(|tile| tile.label.len() + tile.kind.name().len()).unwrap().clone();
    let at = harness.get_by_label(&format!("{}: {}", tile.kind.name(), tile.label)).rect().center();
    harness.event(egui::Event::PointerMoved(at));
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("jam.png")).unwrap();
    harness.set_size(egui::Vec2::new(720.0, 900.0));
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(dir.join("jam-720.png")).unwrap();
    harness.state_mut().three.jam.on = false;
    // the show, for `cargo shot <png> <dir>/3d.json --3d`, where the pictures thread draws
    std::fs::write(dir.join("3d.json"), serde_json::to_string(&show(&harness)).unwrap()).unwrap();
}

/// The view's copy turns with the orbit and, framed, stands in the middle; the object itself is untouched.
#[test]
fn the_view_turns_a_copy() {
    let mut object = Object::shape("Cube");
    object.placement[1].value = 0.9;
    let three = Three { orbit: [std::f32::consts::PI, 0.0], framed: true, ..Three::default() };
    let copy = viewed(&object, &three);
    assert_eq!((copy.id, copy.placement[1].value), (VIEWED, 0.5));
    assert!((copy.placement[4].value - 0.0).abs() < 1e-6 || (copy.placement[4].value - 1.0).abs() < 1e-6);
    assert_eq!(object.placement[1].value, 0.9);
}

/// Move object's drag turns and tilts the object itself, ⇧ rolls it, wrapping round a whole turn.
#[test]
fn a_drag_with_move_object_turns_the_object() {
    let mut object = Object::shape("Cube");
    let tau = std::f32::consts::TAU;
    drag_object(&mut object, Vec2::new(tau * 25.0, -tau * 50.0), false);
    let value = |object: &Object, at: usize| object.placement[at].value;
    assert!((value(&object, 4) - 0.75).abs() < 1e-5, "a quarter turn across");
    assert!((value(&object, 5) - 0.0).abs() < 1e-5, "half a turn back up");
    drag_object(&mut object, Vec2::new(tau * 25.0, 99.0), true);
    assert!((value(&object, 6) - 0.75).abs() < 1e-5, "⇧ rolls");
    assert!((value(&object, 4) - 0.75).abs() < 1e-5 && (value(&object, 5) - 0.0).abs() < 1e-5, "and turns nothing else");
}

/// A pad mapped to a row's switch flips it once a press; one mapped to its Dice dices it but
/// leaves the mapped value; both follow the row by id when the rows are reordered.
#[test]
fn a_pad_switches_and_dices_a_row_and_follows_it() {
    use crate::controls::{Mapping, Target};
    use control::{Event, Source};
    let mut app = crate::test_app(crate::Workspace::ThreeD);
    let mut show = Show::demo();
    let mut object = Object::shape("Cube");
    object.children = ["Spin", "Twist"].iter().filter_map(|name| engine::Child::new(name)).collect();
    show.objects = vec![object];
    let (switch, dice, knob) =
        (Source::Note { channel: 0, number: 36 }, Source::Note { channel: 0, number: 37 }, Source::Cc { channel: 0, number: 1 });
    app.mappings = vec![
        Mapping::new(Some(switch.clone()), Target::ObjectSwitch { object: 0, child: 1 }),
        Mapping::new(Some(dice.clone()), Target::ObjectDice { object: 0, child: 1 }),
        Mapping::new(Some(knob), Target::ObjectValue { object: 0, child: Some(1), param: 0 }),
    ];
    let press = |app: &mut App, show: &mut Show, source: &Source, value: f32| {
        app.control(Event { source: source.clone(), value, device: String::new() }, show)
    };
    press(&mut app, &mut show, &switch, 1.0);
    assert!(!show.objects[0].children[1].enabled, "a press switches Twist off");
    press(&mut app, &mut show, &switch, 1.0);
    assert!(!show.objects[0].children[1].enabled, "held on, no second press");
    press(&mut app, &mut show, &switch, 0.0);
    press(&mut app, &mut show, &switch, 1.0);
    assert!(show.objects[0].children[1].enabled, "the next press switches it back on");
    let twist = show.objects[0].children[1].clone();
    press(&mut app, &mut show, &dice, 1.0);
    let diced = &show.objects[0].children[1];
    assert_ne!(diced.params, twist.params, "Dice moved values");
    assert_eq!(diced.params[0], twist.params[0], "not the mapped one");
    let before = show.clone();
    show.objects[0].children.swap(0, 1);
    app.follow_objects(&before, &show);
    let targets: Vec<Target> = app.mappings.iter().map(|mapping| mapping.target).collect();
    assert_eq!(
        targets,
        [
            Target::ObjectSwitch { object: 0, child: 0 },
            Target::ObjectDice { object: 0, child: 0 },
            Target::ObjectValue { object: 0, child: Some(0), param: 0 }
        ],
        "all three follow Twist"
    );
}

/// Map mode outlines the 3D tab's values, the eyes and Dice; ⌘M over a value maps that value.
#[test]
fn map_mode_reaches_the_3d_values_eyes_and_dice() {
    use crate::controls::Target;
    use crate::ui_tests::{show, whole_app};
    use egui_kittest::kittest::Queryable;
    let mut harness = whole_app(crate::Workspace::ThreeD);
    let mut start = show(&harness);
    let mut object = Object::shape("Cube");
    object.children = ["Spin", "Twist"].iter().filter_map(|name| engine::Child::new(name)).collect();
    start.objects = vec![object];
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(start);
    harness.run_steps(3);
    harness.get_by_label("Twist row").click();
    harness.run_steps(2);
    harness.state_mut().map_mode = true;
    harness.run_steps(2);
    for label in ["Map 3D › Cube › Placement › Size", "Map 3D › Cube › Twist › on / off", "Map 3D › Cube › Twist › Dice"]
    {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let amount = engine::preset("Twist").unwrap().params[0].0;
    assert!(harness.query_by_label(&format!("Map 3D › Cube › Twist › {amount}")).is_some(), "the picked row's values");
    harness.state_mut().map_mode = false;
    harness.run_steps(2);
    harness.get_by_label("Switch Twist off").hover();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::M);
    harness.run_steps(2);
    let learning = harness.state().learning.and_then(|row| harness.state().mappings.get(row).map(|mapping| mapping.target));
    assert_eq!(learning, Some(Target::ObjectSwitch { object: 0, child: 1 }), "⌘M maps what is under the pointer");
}

/// A parked 3D mapping coming back moves the rows after it, so a pick by row number is dropped, as
/// it is when a layer's mapping comes back (`return_parked`).
#[test]
fn a_3d_mapping_coming_back_drops_the_picks_by_row() {
    use crate::controls::{Mapping, Target};
    let mut app = crate::test_app(crate::Workspace::ThreeD);
    let mut with = Show::demo();
    with.objects = vec![Object::shape("Cube")];
    let mut without = with.clone();
    without.objects.clear();
    let of_object = Target::ObjectValue { object: 0, child: None, param: 0 };
    app.mappings = vec![Mapping::new(None, of_object), Mapping::new(None, Target::StrobeToggle)];
    app.follow_objects(&with, &without);
    assert_eq!((app.mappings.len(), app.parked.len()), (1, 1), "parked with its object");
    app.mapping_picked = Some(0);
    app.follow_objects(&without, &with);
    assert_eq!(app.mappings[0].target, of_object, "back in its row");
    assert_eq!(app.mapping_picked, None, "row 0 is another mapping now");
}
