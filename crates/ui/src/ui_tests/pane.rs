//! The patch under Perform's deck (`patch/pane.rs`) and the node search's tabs.
use super::*;

/// The test show's patch clip: Plasma (2) into Output (1).
const PATCH: (usize, usize) = (0, 4);

/// Perform with the patch picked and shown under the deck, the panels folded, every layer's names in view.
fn pane() -> Harness<'static, crate::App> {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1680.0, 975.0));
    let app = harness.state_mut();
    (app.prefs.patch_under, app.prefs.dock_folded, app.clip_picked, app.patch_at) = (true, true, Some(PATCH), PATCH);
    harness.run_steps(4);
    harness
}

/// A clip that is no patch and can become one.
fn plain(harness: &Harness<crate::App>) -> (usize, usize) {
    let show = show(harness);
    let clips = show.layers.iter().enumerate().flat_map(|(at, layer)| layer.clips.iter().enumerate().map(move |(c, clip)| ((at, c), clip)));
    let mut plain = clips.filter(|(at, clip)| {
        clip.as_ref()
            .is_some_and(|clip| clip.patch.is_none() && clip.video.is_none() && engine::GENERATORS.iter().any(|g| g.name == clip.generator))
            && harness.state().slot_rects.iter().any(|(slot, _)| slot == at)
    });
    plain.next().expect("a generator clip").0
}

fn click_name(harness: &mut Harness<'static, crate::App>, at: (usize, usize)) {
    let slot = harness.state().slot_rects.iter().find(|(slot, _)| *slot == at).unwrap().1;
    click(harness, Pos2::new(slot.center().x, slot.bottom() - 5.0));
    harness.run_steps(3);
}

/// An empty spot of the pane's canvas.
fn canvas(harness: &Harness<crate::App>) -> Pos2 {
    harness.state().patch_view.area.left_bottom() + Vec2::new(12.0, -12.0)
}

#[test]
fn a_name_brings_its_patch_and_a_picture_only_plays() {
    let mut harness = pane();
    let other = plain(&harness);
    let picture = slot_centre(&harness, other) - Vec2::new(0.0, 12.0);
    click(&mut harness, picture);
    harness.run_steps(3);
    assert_eq!((harness.state().patch_at, harness.state().clip_picked), (PATCH, Some(other)), "played, the patch stays");
    harness.run_steps(20);
    click_name(&mut harness, other);
    assert_eq!(harness.state().patch_at, other);
    let title = show(&harness).layers[other.0].clips[other.1].as_ref().unwrap().title().to_string();
    // ↵ is the deck's until the pane is clicked
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(crate::patch::patch_in(&show(&harness), other).is_none());
    harness.get_by_label_contains(&format!("Convert {title}")).click();
    harness.run_steps(3);
    assert!(crate::patch::patch_in(&show(&harness), other).is_some(), "converted in place");
    let app = harness.state();
    assert!(app.workspace == crate::Workspace::Perform && app.pane_has_keys());
}

#[test]
fn the_half_clicked_last_has_the_keys() {
    let mut harness = pane();
    assert!(!harness.state().pane_has_keys(), "the deck first");
    let spot = canvas(&harness);
    click(&mut harness, spot);
    harness.run_steps(3);
    assert!(harness.state().pane_has_keys());
    // with no node picked these must not reach the clip or layer behind
    let before = show(&harness);
    harness.key_press(Key::Backspace);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::D);
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    let after = show(&harness);
    assert_eq!(after.layers.len(), before.layers.len());
    assert!(after.layers[0].clips[4].is_some(), "⌫ left the clip");
    assert_eq!(harness.state().clip_picked, Some(PATCH), "Esc left the pick");
    // a node goes with ⌫, and one ⌘Z brings it back
    harness.state_mut().node = Some(2);
    harness.run_steps(2);
    harness.key_press(Key::Backspace);
    harness.run_steps(3);
    assert!(patch(&harness).node(2).is_none());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert!(patch(&harness).node(2).is_some());
    // the deck takes the keys back
    harness.run_steps(20);
    click_name(&mut harness, PATCH);
    assert!(!harness.state().pane_has_keys());
    harness.key_press(Key::Backspace);
    harness.run_steps(3);
    assert!(show(&harness).layers[0].clips[4].is_none(), "now ⌫ is the clip's");
}

#[test]
fn add_node_goes_after_the_picked_one() {
    let mut harness = pane();
    harness.state_mut().node = Some(2);
    harness.run_steps(2);
    harness.get_by_label("+ Node").click();
    harness.run_steps(3);
    harness.get_by_label("Quick add Hue").click();
    harness.run_steps(3);
    let patch = patch(&harness);
    let hue = patch.nodes.iter().find(|node| node.kind == "Hue").expect("added").id;
    assert_eq!((patch.source(hue, 0).map(|n| n.id), patch.source(1, 0).map(|n| n.id)), (Some(2), Some(hue)));
}

#[test]
fn the_node_search_lists_a_tab_and_searches_them_all() {
    let mut harness = pane();
    let spot = canvas(&harness);
    double_click(&mut harness, spot);
    harness.run_steps(3);
    let lists = |harness: &Harness<crate::App>, kind: &str| harness.query_by_label(&format!("Quick add {kind}")).is_some();
    assert!(lists(&harness, "Plasma") && !lists(&harness, "Hue"), "Sources first");
    let tools = harness.get_all_by_label("Tools").last().unwrap().rect().center();
    click(&mut harness, tools);
    harness.run_steps(3);
    assert!(lists(&harness, "Mix") && !lists(&harness, "Plasma"));
    harness.state_mut().quick.as_mut().unwrap().filter = "hue".into();
    harness.run_steps(3);
    assert!(lists(&harness, "Hue"), "typing looks in every tab");
}

#[test]
fn the_tabs_swap_program_and_patch_and_expand_opens_the_tab() {
    let mut harness = pane();
    assert!(harness.query_by_label("Patch height").is_some() && harness.query_by_label("Program height").is_none());
    harness.get_by_label("Large Program").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Program height").is_some() && !harness.state().prefs.patch_under);
    harness.state_mut().prefs.patch_under = true;
    harness.run_steps(3);
    harness.get_by_label("Open in the Patch tab").click();
    harness.run_steps(3);
    assert!(harness.state().workspace == crate::Workspace::Patch && harness.state().patch_at == PATCH);
}

/// `FRAKTVLIZER_SHOT=<folder>`: the pane's states, which also draws every hint in them.
#[test]
#[ignore]
fn render_the_patch_under_the_deck() {
    let dir = std::env::var("FRAKTVLIZER_SHOT").ok();
    for (name, width, height) in [("wide", 1680.0, 975.0), ("laptop", 1440.0, 900.0), ("narrow", 1030.0, 900.0)] {
        for state in ["deck", "node", "search", "code", "convert", "blank"] {
            let mut harness = pane();
            harness.set_size(Vec2::new(width, height));
            harness.run_steps(3);
            let other = plain(&harness);
            let app = harness.state_mut();
            app.pane_clicked = state != "deck";
            match state {
                "node" => (app.node, app.solo_node) = (Some(2), Some(2)),
                "search" => app.open_quick_after_picked(app.patch_view.area.left_top() + Vec2::new(120.0, 4.0)),
                "convert" => app.open_patch(other),
                "blank" => {
                    let mut show = (**app.show.lock().unwrap()).clone();
                    app.new_patch_clip(&mut show);
                    *app.show.lock().unwrap() = std::sync::Arc::new(show);
                }
                "code" => {
                    let mut shared = app.show.lock().unwrap();
                    let show = std::sync::Arc::make_mut(&mut shared);
                    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
                    app.node = Some(crate::patch::add_after(patch, Some(2), engine::SHADER));
                }
                _ => {}
            }
            harness.run_steps(6);
            if let Some(dir) = &dir {
                harness.render().expect("a GPU to render with").save(format!("{dir}/{name}-{state}.png")).unwrap();
            }
        }
    }
}
