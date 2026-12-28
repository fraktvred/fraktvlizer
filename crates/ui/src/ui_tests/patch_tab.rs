//! The Patch workspace.

use super::*;

#[test]
fn patch_wires_out_into_empty_space_inserts_on_wires_moves_selects_and_undoes() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(3);
    // drag from Plasma's out into empty canvas: the node search opens there; pick Hue
    let out = harness.get_by_label("Plasma out").rect().center();
    let empty = Pos2::new(out.x + 60.0, out.y + 220.0);
    drag(&mut harness, out, empty - out, Modifiers::NONE);
    harness.run_steps(2);
    assert!(harness.state().quick.is_some(), "the node search opened");
    harness.get_by_label("Quick add Hue").click();
    harness.run_steps(2);
    let wired = patch(&harness);
    let hue = wired.nodes.iter().find(|n| n.kind == "Hue").expect("Hue added").id;
    assert!(wired.wires.iter().any(|w| w.from == 2 && w.to == hue), "wired after Plasma");

    // ⌘Z takes it back
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert!(patch(&harness).nodes.iter().all(|n| n.kind != "Hue"));

    // a node dragged from the library onto the Plasma → Output wire goes into it
    let wire_mid = {
        let (a, b) = (harness.get_by_label("Plasma out").rect().center(), harness.get_by_label("Output input image").rect().center());
        Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    };
    harness.state_mut().find = "Kaleido".into(); // its folder is scrolled out of view
    harness.run_steps(2);
    let kaleido = harness.get_by_label("Kaleido").rect().center();
    drag(&mut harness, kaleido, wire_mid - kaleido, Modifiers::NONE);
    harness.run_steps(2);
    let inserted = patch(&harness);
    let k = inserted.nodes.iter().find(|n| n.kind == "Kaleido").expect("Kaleido placed").id;
    assert_eq!((inserted.source(k, 0).map(|n| n.id), inserted.source(1, 0).map(|n| n.id)), (Some(2), Some(k)), "inserted into the wire");

    // a node moves by its drag; a box selects several; Tidy puts them back in a row
    let before = patch(&harness).node(2).unwrap().pos;
    let plasma = harness.get_by_label("Plasma node").rect();
    let grab = Pos2::new(plasma.center().x, plasma.top() + 8.0);
    drag(&mut harness, grab, Vec2::new(0.0, 80.0), Modifiers::NONE);
    harness.run_steps(2);
    assert!(patch(&harness).node(2).unwrap().pos[1] > before[1] + 30.0, "moved down");
    let canvas = harness.get_by_label("Output node").rect();
    let corner = Pos2::new(canvas.right() + 40.0, canvas.bottom() + 120.0);
    let far = Pos2::new(plasma.left() - 200.0, plasma.top() - 60.0);
    drag(&mut harness, corner, far - corner, Modifiers::NONE);
    harness.run_steps(2);
    assert!(harness.state().nodes_picked.len() >= 2, "box selected: {:?}", harness.state().nodes_picked);
    harness.key_press(Key::L);
    harness.run_steps(2);
    let tidy = patch(&harness);
    let y = |id: u32| tidy.node(id).unwrap().pos[1];
    assert_eq!(y(2), y(k), "lined up in a row");

    // Dice changes the picked node's values
    harness.state_mut().node = Some(k);
    harness.state_mut().nodes_picked.clear();
    let values = |p: &engine::Patch| p.node(k).unwrap().ports.iter().map(|port| port.param.value).collect::<Vec<_>>();
    let was = values(&patch(&harness));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::R);
    harness.run_steps(2);
    assert_ne!(values(&patch(&harness)), was);
}

/// Bypass in a node's header skips it; Delete from its menu joins the wires around it.
#[test]
fn patch_node_bypass_and_delete_joins_the_chain() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let hue = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        crate::patch::add_after(show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap(), Some(2), "Hue")
    };
    harness.run_steps(3);
    harness.get_by_label("Bypass Hue").click();
    harness.run_steps(2);
    assert!(patch(&harness).node(hue).unwrap().bypass, "Bypass skips the node");
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.get_by_label("Hue node").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    assert_eq!(patch(&harness).source(1, 0).map(|node| node.id), Some(2), "Plasma feeds Output again");
}

/// A node's out dragged onto its own input makes a loop: a Lighten and a Last frame come with it, in one undo step.
/// With `FRAKTVLIZER_SHOT` it saves the canvas with the loop.
#[test]
fn a_wire_dragged_back_makes_a_loop() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let hue = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        crate::patch::add_after(show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap(), Some(2), "Hue")
    };
    harness.run_steps(3);
    let before = patch(&harness);
    let out = harness.get_by_label("Hue out").rect().center();
    let input = harness.get_by_label("Hue input in").rect().center();
    drag(&mut harness, out, input - out, Modifiers::NONE);
    harness.run_steps(2);
    let looped = patch(&harness);
    let kind = |id: u32, input: usize| looped.source(id, input).map(|node| (node.id, node.kind.as_str()));
    let (lighten, _) = kind(hue, 0).filter(|(_, kind)| *kind == "Lighten").expect("a Lighten before Hue");
    let (last, _) = kind(lighten, 1).filter(|(_, kind)| *kind == engine::LAST_FRAME_NODE).expect("the loop comes back into it");
    assert_eq!((kind(lighten, 0).map(|(id, _)| id), kind(last, 0).map(|(id, _)| id)), (Some(2), Some(hue)));
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.key_press(Key::F);
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(patch(&harness), before, "one step back");
}

// A mapping stays on its patch value when a value before it is shown in Perform, is parked while its node is
// deleted, and comes back to it with undo.
#[test]
fn a_patch_mapping_stays_on_its_value_when_others_are_shown() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let hue = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
        let hue = crate::patch::add_after(patch, Some(2), "Hue");
        patch.nodes.iter_mut().find(|node| node.id == hue).unwrap().ports[0].exposed = true;
        hue
    };
    let names = |harness: &Harness<crate::App>| -> Vec<String> { patch(harness).exposed().into_iter().map(|(name, _)| name).collect() };
    let mapped = |harness: &Harness<crate::App>| -> Vec<usize> {
        let index = |m: &crate::controls::Mapping| match m.target {
            crate::controls::Target::PatchParam { layer: 0, column: 4, index } => Some(index),
            _ => None,
        };
        harness.state().mappings.iter().filter_map(index).collect()
    };
    let at = names(&harness).iter().position(|name| name.starts_with("Hue")).unwrap();
    let target = crate::controls::Target::PatchParam { layer: 0, column: 4, index: at };
    harness.state_mut().mappings.push(crate::controls::Mapping::new(None, target));
    harness.run_steps(3);
    // Plasma comes before Hue: showing its values pushes Hue's down the list
    harness.get_by_label("Plasma node").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Show all in Perform").click();
    harness.run_steps(3);
    let now = names(&harness);
    assert!(now.len() > 1 && mapped(&harness).iter().all(|index| now[*index].starts_with("Hue")), "{now:?}, {:?}", mapped(&harness));
    harness.get_by_label("Hue node").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(3);
    assert!(mapped(&harness).is_empty(), "parked while its value is gone");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert!(patch(&harness).node(hue).is_some(), "undo brings Hue back");
    let now = names(&harness);
    assert_eq!(mapped(&harness).iter().map(|index| now[*index].starts_with("Hue")).collect::<Vec<_>>(), [true], "back with undo");
}

// Map to control… on a value not shown yet shows it, then learns it a frame later, named by its place.
#[test]
fn a_patch_value_mapped_from_its_node_learns_that_value() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(2);
    harness.get_by_label("Plasma node").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Map to control…").click();
    harness.run_steps(4);
    let learning = harness.state().learning.expect("learning");
    let crate::controls::Target::PatchParam { layer: 0, column: 4, index } = harness.state().mappings[learning].target else {
        panic!("a patch value");
    };
    assert!(patch(&harness).exposed()[index].0.starts_with("Plasma"));
}

// Save as template asks the name beside the picker; ↵ keeps the name typed, and Your templates deletes it.
#[test]
fn a_template_is_named_as_it_is_saved_and_deleted_from_the_picker() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(2);
    harness.get_by_label("Base › column 5").click();
    harness.run_steps(2);
    harness.get_by_label("Save as template…").click();
    harness.run_steps(3);
    assert!(harness.state().template_renaming.is_some(), "the name is asked");
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Acid tunnel".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    let names: Vec<&str> = harness.state().templates.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Acid tunnel"]);
    harness.get_by_label("Base › column 5").click();
    harness.run_steps(2);
    harness.get_by_label("Your templates").hover();
    harness.run_steps(2);
    harness.get_by_label("Acid tunnel").hover();
    harness.run_steps(2);
    harness.get_by_label("Delete template").click();
    harness.run_steps(2);
    assert!(harness.state().templates.is_empty());
}

// Two broken nodes are two rows under the header, neither hiding the other, and a click on one picks it.
#[test]
fn every_node_that_breaks_the_patch_has_a_row_that_picks_it() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let ids = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
        ["Left", "Right"].map(|name| {
            let id = crate::patch::add_after(patch, Some(2), engine::SHADER);
            let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
            node.set_code("fn node(uv: vec2f) -> vec3f { return colr; }".into());
            node.name = Some(name.into());
            id
        })
    };
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Left: ").is_some() && harness.query_by_label_contains("Right: ").is_some());
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.get_by_label_contains("Right: ").click();
    harness.run_steps(2);
    assert_eq!(harness.state().node, Some(ids[1]), "the row picks its node");
}

// A Ramp's bar: a stop dragged moves, Add puts one between the picked and the next and picks it, Remove takes the
// picked one off, the inspector shows only the picked stop's Position, and its colour picker shows a channel in
// Perform. `FRAKTVLIZER_SHOT=<file>.png` saves the tab with the picker open.
#[test]
fn a_ramp_s_stops_drag_add_and_remove_on_its_bar() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let ramp = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        crate::patch::add_after(show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap(), Some(2), engine::RAMP_NODE)
    };
    harness.state_mut().node = Some(ramp);
    harness.run_steps(3);
    let place =
        |harness: &Harness<crate::App>, stop: usize| patch(harness).node(ramp).unwrap().ports[engine::ramp_port(stop, 0)].param.value;
    let white = harness.get_by_label("Stop 2").rect().center();
    drag(&mut harness, white, Vec2::new(-40.0, 0.0), Modifiers::NONE);
    harness.run_steps(2);
    assert!(place(&harness, 1) < 0.9, "dragged left: {}", place(&harness, 1));
    assert_eq!(harness.state().ramp_stop, 1, "and picked");
    harness.get_by_label("Add stop").click();
    harness.run_steps(2);
    let stops = engine::ramp_stops(patch(&harness).node(ramp).unwrap(), &engine::Signals::default()).0;
    assert_eq!((stops.len(), harness.state().ramp_stop), (3, 2), "a third stop, picked");
    assert!((stops[2].at - place(&harness, 1) / 2.0).abs() < 1e-4, "halfway down from the top stop to the black one");
    assert!(harness.query_by_label("Position").is_some(), "the picked stop's Position row");
    assert!(harness.query_by_label("Brightness").is_none(), "its colour only in the picker, no rows beside it");
    // the picker's fader shows the stop's Hue in Perform, as a value row's does
    let swatch = harness.get_all_by_label_contains("Colour #").next().unwrap().rect().center();
    click(&mut harness, swatch);
    harness.run_steps(3);
    harness.get_all_by_label("Show in Perform").next().unwrap().click();
    harness.run_steps(2);
    let ports = patch(&harness).node(ramp).unwrap().ports.clone();
    assert!(ports[engine::ramp_port(2, 1)].exposed && !ports[engine::ramp_port(2, 0)].exposed, "the third stop's Hue, not its Position");
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.get_by_label("Remove").click();
    harness.run_steps(2);
    let count = |harness: &Harness<crate::App>| engine::ramp_stops(patch(harness).node(ramp).unwrap(), &engine::Signals::default()).0.len();
    assert_eq!(count(&harness), 2);
    // a double-click on the bar puts a stop there (past the double-click time after Remove's click first)
    harness.run_steps(10);
    let bar = harness.get_by_label("Stop 1").rect().center() + Vec2::new(60.0, -20.0);
    click(&mut harness, bar);
    click(&mut harness, bar);
    harness.run_steps(2);
    assert_eq!(count(&harness), 3, "double-clicked onto the bar");
}

/// A Text node's inspector has the settings of a Text clip (user, 2026-12-28: it had no font to pick): a font is
/// picked from its list, and the node's values stand among them. `FRAKTVLIZER_SHOT=<file>.png` saves the tab.
#[test]
fn a_text_node_has_a_text_clip_s_settings() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let text = {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        crate::patch::add_after(show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap(), Some(2), engine::TEXT_NODE)
    };
    harness.state_mut().node = Some(text);
    harness.run_steps(3);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    for label in ["Move: Still", "Advance: All lines", "Flash: Off", "Text colour 2"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    harness.get_by_label("Font: Russo One").click();
    harness.run_steps(3);
    harness.get_by_label("Monoton").click();
    harness.run_steps(2);
    harness.get_by_label("Text colour 2").click();
    harness.run_steps(2);
    let node = patch(&harness).node(text).unwrap().clone();
    let set = node.text.expect("a Text node's settings");
    assert_eq!((set.font, set.lines.as_str()), (engine::Font::Monoton, "FRAKTVRED"));
    assert_ne!(set.colour.rgb(), [1.0; 3]);
}

/// Delete in a node's right-click menu: the loop over the nodes went on with the indices of the
/// patch before, which aborted the app.
#[test]
fn patch_deletes_a_node_from_its_menu() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(3);
    harness.get_by_label("Plasma node").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    assert!(patch(&harness).nodes.iter().all(|node| node.kind != "Plasma"));
}

/// A fitted node canvas fits again when the window shrinks: at 720 × 500 the view of 1440 × 1300
/// showed no node at all. A view panned by hand stays where it was.
#[test]
fn patch_canvas_fits_again_on_a_resize_unless_panned() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.set_size(Vec2::new(720.0, 500.0));
    harness.run_steps(3);
    let window = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 500.0));
    assert!(window.contains_rect(harness.get_by_label("Plasma node").rect()), "Plasma in view after the resize");

    let mut harness = whole_app(crate::Workspace::Patch);
    harness.state_mut().patch_view.pan += Vec2::new(30.0, 20.0);
    harness.run_steps(2);
    let panned = harness.state().patch_view;
    harness.set_size(Vec2::new(1024.0, 640.0));
    harness.run_steps(3);
    let after = harness.state().patch_view;
    assert_eq!((after.zoom, after.pan), (panned.zoom, panned.pan), "a hand pan is kept");
}

#[test]
fn an_empty_patch_offers_templates_and_a_clip_converts_with_its_mappings() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.state_mut().mappings.push(crate::controls::Mapping::new(
        Some(control::Source::Cc { channel: 1, number: 9 }),
        crate::controls::Target::ClipParam { layer: 0, column: 0, param: 1 },
    ));
    harness.state_mut().selected = 0;
    harness.get_by_label("Base › column 5").click();
    harness.run_steps(2);
    harness.get_by_label("New patch…").click();
    harness.run_steps(3);
    let at = harness.state().patch_at;
    assert_ne!(at, (0, 4), "a new patch clip");
    // the template tiles stand still unless pointed at (Settings › Thumbnails, On hover): a dozen playing lagged
    let asked = harness.state().preview.lock().unwrap().wanted.clone();
    let templates: Vec<usize> = asked.clips.iter().filter(|(_, clip)| clip.patch.is_some()).map(|(number, _)| *number).collect();
    assert!(!templates.is_empty() && templates.iter().all(|n| asked.still_clips.contains(n)), "{templates:?} {:?}", asked.still_clips);
    harness.get_by_label("Template Kick corridor").click();
    harness.run_steps(2);
    let loaded = show(&harness).layers[at.0].clips[at.1].as_ref().unwrap().patch.clone().unwrap();
    assert!(loaded.nodes.iter().any(|n| n.kind == "Corridor") && loaded.nodes.iter().flat_map(|n| &n.ports).any(|p| p.exposed));
    // Convert to patch from the Perform clip menu: the mapping on its parameter follows it
    harness.state_mut().workspace = crate::Workspace::Perform;
    harness.run_steps(2);
    harness.get_by_label("Base, column 1: Gradient").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Convert to patch").click();
    harness.run_steps(2);
    let converted = show(&harness).layers[0].clips[0].clone().unwrap();
    assert!(converted.patch.is_some() && converted.title() == "Gradient");
    assert_eq!(harness.state().mappings.last().unwrap().target, crate::controls::Target::PatchParam { layer: 0, column: 0, index: 1 });
    assert_eq!(harness.state().workspace, crate::Workspace::Patch);
}

/// The start page of an empty patch, with New patch pressed on Base (selected).
fn start_page() -> Harness<'static, crate::App> {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.state_mut().selected = 0;
    harness.get_by_label("Base › column 5").click();
    harness.run_steps(2);
    harness.get_by_label("New patch…").click();
    harness.run_steps(3);
    harness
}

// A generator tile on the start page opens as its code (Open as patch) in the empty patch, on its shader node.
#[test]
fn a_generator_on_the_start_page_opens_as_its_code() {
    let mut harness = start_page();
    let at = harness.state().patch_at;
    harness.get_by_label("Generator Bars").click();
    harness.run_steps(2);
    let clip = show(&harness).layers[at.0].clips[at.1].clone().unwrap();
    let patch = clip.patch.as_ref().unwrap();
    assert_eq!((patch.nodes[1].kind.as_str(), clip.title().as_ref()), (engine::SHADER, "Bars"));
    assert_eq!(harness.state().node, Some(patch.nodes[1].id));
}

// With no patch clip in the show, ↵ makes one; its start page shows no Tidy or Mutate, which have no nodes to act on.
#[test]
fn enter_starts_a_patch_and_the_start_page_hides_the_tools() {
    let mut harness = whole_app(crate::Workspace::Patch);
    assert!(harness.query_by_label("Tidy").is_some(), "Tidy shows over a patch with nodes");
    let mut bare = show(&harness);
    for clip in bare.layers.iter_mut().flat_map(|layer| &mut layer.clips) {
        clip.take_if(|clip| clip.patch.is_some());
    }
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(bare);
    harness.run_steps(2);
    assert!(harness.query_by_label("Tidy").is_none() && harness.query_by_label("New patch").is_some());
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let at = harness.state().patch_at;
    assert!(show(&harness).layers[at.0].clips[at.1].as_ref().and_then(|clip| clip.patch.as_ref()).is_some(), "↵ made a patch");
    assert!(harness.query_by_label("Tidy").is_none(), "no tools over the start page");
}

/// Not a check: the start page at 1440 and 720 wide, to `FRAKTVLIZER_SHOT` with `-wide` / `-narrow` before `.png`.
#[test]
#[ignore]
fn render_the_patch_start_page() {
    let Ok(file) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = start_page();
    for (width, name) in [(1440.0, "wide"), (720.0, "narrow")] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(6);
        harness.render().expect("a GPU to render with").save(file.replace(".png", &format!("-{name}.png"))).unwrap();
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Other clip").click();
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(file.replace(".png", "-other-clip.png")).unwrap();
}

/// The shader editor on Gradient opened as code, with its Ask bar open, as if its first suggestions
/// were already asked for (no Claude in tests); and that node's place.
fn ask_bar() -> (Harness<'static, crate::App>, ((usize, usize), u32)) {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.run_steps(2);
    harness.get_by_label("Base, column 1: Gradient").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Open as patch").click();
    harness.run_steps(2);
    let app = harness.state_mut();
    let place = (app.patch_at, app.node.unwrap());
    app.shader_ask = crate::patch::ShaderAsk { open: true, node: Some(place), ideas: Some(1), sent: 1, ..Default::default() };
    harness.run_steps(2);
    (harness, place)
}

/// A request on its way, as `ask_shader` leaves the bar, under number `number`.
fn asked(harness: &mut Harness<'static, crate::App>, number: u64, code: &str) {
    let ask = &mut harness.state_mut().shader_ask;
    (ask.waiting, ask.sent, ask.asked, ask.base) = (Some(number), number, Some("thinner lines".into()), Some(code.into()));
}

// Ask Agent: the rewrite waits under Keep with its suggestions, an answer to an older request is
// dropped, and Keep puts the code in and starts the bar over.
#[test]
fn ask_agent_shows_the_rewrite_until_keep() {
    let (mut harness, (at, id)) = ask_bar();
    let code = show(&harness).layers[at.0].clips[at.1].as_ref().unwrap().patch.as_ref().unwrap().node(id).unwrap().code.clone();
    asked(&mut harness, 5, &code);
    let reply =
        |say: &str, suggestions: Vec<String>| crate::agent::NodeReply { say: say.into(), code: format!("{code}\n// thinner"), suggestions };
    let send = |harness: &mut Harness<'static, crate::App>, answer| harness.state().agent.node_answer.send(answer).unwrap();
    send(&mut harness, crate::agent::NodeAnswer::Reply(4, Ok(reply("Too late.", Vec::new()))));
    send(&mut harness, crate::agent::NodeAnswer::Reply(5, Ok(reply("Thinner lines.", vec!["Subtler".into(), " ".into()]))));
    harness.run_steps(3);
    assert!(harness.query_by_label("Too late.").is_none() && harness.query_by_label("Thinner lines.").is_some());
    assert!(harness.query_by_label("thinner lines").is_some(), "what was asked stays above the field");
    assert_eq!(harness.state().shader_ask.suggestions, ["Subtler"]);
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    let kept = show(&harness).layers[at.0].clips[at.1].as_ref().unwrap().patch.as_ref().unwrap().node(id).unwrap().code.clone();
    assert!(kept.ends_with("// thinner") && harness.state().proposal.is_none());
    assert_eq!(harness.state().shader_ask.asked, None);
}

/// Not a check: the Ask bar working, then with a rewrite waiting, to `FRAKTVLIZER_SHOT` with
/// `-working` / `-answer` before `.png`.
#[test]
#[ignore]
fn render_the_ask_bar() {
    let Ok(file) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let (mut harness, (at, id)) = ask_bar();
    harness.set_size(Vec2::new(1440.0, 900.0));
    let code = show(&harness).layers[at.0].clips[at.1].as_ref().unwrap().patch.as_ref().unwrap().node(id).unwrap().code.clone();
    asked(&mut harness, 5, &code);
    harness.state_mut().shader_ask.started = Some(std::time::Instant::now());
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(file.replace(".png", "-working.png")).unwrap();
    let new = code.replacen("let", "// thinner\n    let", 2);
    let reply = crate::agent::NodeReply {
        say: "The lines are half as wide and fade at their edges.".into(),
        code: new,
        suggestions: vec!["Subtler".into(), "Only the outer lines".into(), "Faster".into()],
    };
    harness.state().agent.node_answer.send(crate::agent::NodeAnswer::Reply(5, Ok(reply))).unwrap();
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(file.replace(".png", "-answer.png")).unwrap();
}

// Without Claude Code the first suggestions fail unsaid; a request sent fails in the bar with why.
#[test]
fn ask_agent_fails_quietly_until_asked() {
    let (mut harness, _) = ask_bar();
    let answer = &harness.state().agent.node_answer;
    answer.send(crate::agent::NodeAnswer::Ideas(1, Err("Claude Code is not installed".into()))).unwrap();
    harness.run_steps(2);
    assert!(harness.query_by_label("Claude Code is not installed").is_none() && harness.state().status().is_ok());
    asked(&mut harness, 2, "");
    harness.state().agent.node_answer.send(crate::agent::NodeAnswer::Reply(2, Err("Claude Code is not installed".into()))).unwrap();
    harness.run_steps(3);
    assert!(harness.query_by_label("Claude Code is not installed").is_some() && harness.query_by_label("Try again").is_some());
}

// Open as patch: the source becomes a shader node of its generator's code, opened in the editor, and the
// mapping on its value follows it
#[test]
fn open_as_patch_forks_the_source_into_a_shader_node() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().mappings.push(crate::controls::Mapping::new(
        Some(control::Source::Cc { channel: 1, number: 9 }),
        crate::controls::Target::ClipParam { layer: 0, column: 0, param: 1 },
    ));
    harness.run_steps(2);
    harness.get_by_label("Base, column 1: Gradient").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Open as patch").click();
    harness.run_steps(2);
    let forked = show(&harness).layers[0].clips[0].clone().unwrap();
    let patch = forked.patch.as_ref().unwrap();
    assert_eq!(patch.nodes[1].kind, engine::SHADER);
    assert!(patch.nodes[1].code.contains("Gradient, opened as a patch") && patch.nodes[1].ports.iter().all(|port| port.exposed));
    assert_eq!(harness.state().mappings.last().unwrap().target, crate::controls::Target::PatchParam { layer: 0, column: 0, index: 1 });
    assert_eq!((harness.state().workspace, harness.state().node), (crate::Workspace::Patch, Some(patch.nodes[1].id)));
}

// A memory effect past the rings a patch keeps reads only now: its inspector says so in orange (its border is
// orange too). `FRAKTVLIZER_SHOT=<file>.png` saves the tab.
#[test]
fn a_memory_node_past_the_rings_says_it_reads_only_now() {
    let mut harness = whole_app(crate::Workspace::Patch);
    let mut patch = engine::Patch { nodes: vec![engine::Node::new(1, engine::OUTPUT, [760.0, 60.0])], ..engine::Patch::default() };
    let mut last = None;
    for (at, kind) in ["Plasma", "Time clone", "Time clone", "Time clone", "Trails"].iter().enumerate() {
        let id = patch.add(kind, [40.0 + 150.0 * at as f32, 60.0]);
        if let Some(from) = last {
            patch.connect(from, id, 0);
        }
        last = Some(id);
    }
    patch.connect(last.unwrap(), 1, 0);
    assert_eq!(patch.forgetful(), [5], "the third Time clone");
    {
        let state = harness.state_mut();
        let mut shared = state.show.lock().unwrap();
        std::sync::Arc::make_mut(&mut shared).layers[0].clips[4] = Some(engine::Clip { patch: Some(patch), ..engine::Clip::new("Patch") });
        drop(shared);
        (state.patch_at, state.node) = ((0, 4), Some(5));
    }
    harness.run_steps(3);
    harness.get_by_label_contains("Reads only now");
    // the picked node's focus ring would hide its orange border in the picture
    harness.state_mut().node = Some(2);
    harness.run_steps(2);
    assert!(harness.query_by_label_contains("Reads only now").is_none(), "only on the node that reads only now");
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
}

#[test]
fn patch_snapshots_store_blend_and_jump_back() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(3);
    let set_first = |harness: &mut Harness<crate::App>, value: f32| {
        let shared = harness.state().show.clone();
        let mut show = shared.lock().unwrap();
        std::sync::Arc::make_mut(&mut show).layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap().nodes[1].ports[0].param.value =
            value;
    };
    let first = |harness: &Harness<crate::App>| patch(harness).nodes[1].ports[0].param.value;
    set_first(&mut harness, 0.2);
    harness.run_steps(2);
    harness.get_by_label("Store A").click();
    harness.run_steps(2);
    set_first(&mut harness, 0.6);
    harness.run_steps(2);
    harness.get_by_label("Store B").click();
    harness.run_steps(2);
    assert!(patch(&harness).snapshots.as_ref().is_some_and(|s| s.a.is_some() && s.b.is_some()));
    // Snapshot A jumps back to A's values; dragging Blend half way goes half way
    harness.get_by_label("Snapshot A").click();
    harness.run_steps(2);
    assert_eq!((first(&harness), patch(&harness).snapshots.unwrap().blend.param.value), (0.2, 0.0));
    let blend = harness.get_by_label("Blend").rect();
    drag(&mut harness, blend.center(), Vec2::new(blend.width() / 2.0, 0.0), Modifiers::NONE);
    let t = patch(&harness).snapshots.unwrap().blend.param.value;
    assert!((t - 0.5).abs() < 0.05, "{t}");
    assert!((first(&harness) - (0.2 + 0.4 * t)).abs() < 1e-4, "the node follows the blend");
    harness.get_by_label("Snapshot B").click();
    harness.run_steps(2);
    assert_eq!(first(&harness), 0.6);
}
