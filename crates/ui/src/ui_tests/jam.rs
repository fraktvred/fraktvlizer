//! Jam in Perform, and favourites.

use super::*;

/// ⌘A in Perform selects every layer, the selected one staying the anchor.
/// Jam: the column keys pick tiles, a pick lands beside the prepared clip, R only changes the
/// tiles, Back returns to the look before and Keep gives the clip its own name.
#[test]
fn jam_picks_with_the_column_keys_rerolls_goes_back_and_keeps() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len())
        .find(|layer| crate::jam::base(&before, *layer).is_some() && before.layers[*layer].clips.iter().any(Option::is_none))
        .expect("the demo plays a generator clip on a layer with an empty slot");
    let started = before.layers[layer].live().cloned().unwrap();
    (harness.state_mut().jam.on, harness.state_mut().selected) = (true, layer);
    // cool enough that the two Rerolls' Heat (`RUN_HEAT`) keeps each tile at one change
    harness.state_mut().jam.heat = 0.1;
    harness.run_steps(2);
    assert_eq!(harness.state().preview.lock().unwrap().wanted.clips.len(), 8);
    let seed = harness.state().jam.seed;
    harness.key_press(Key::R);
    harness.run_steps(2);
    assert_eq!((harness.state().jam.seed, show(&harness)), (seed + 1, before.clone()), "Reroll leaves the show alone");
    // a held tile stays the look it is through a Reroll
    let looks = |harness: &Harness<crate::App>| -> Vec<engine::Clip> {
        harness.state().jam_tiles(&show(harness)).into_iter().map(|tile| tile.clip).collect()
    };
    let held = harness.state().jam_tiles(&show(&harness))[5].clone();
    harness.state_mut().jam.held.push((5, held.clone()));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::R);
    harness.run_steps(2);
    assert_eq!(looks(&harness)[5], held.clip, "the held tile stays");
    assert_ne!(looks(&harness)[4], held.clip);
    harness.state_mut().jam.held.clear();
    let offered = looks(&harness);
    harness.key_press(Key::Num3);
    harness.run_steps(2);
    let picked = show(&harness);
    let live = picked.layers[layer].live().cloned().expect("the pick plays");
    assert_eq!((live.name.as_deref(), live.effects.len()), (Some(crate::jam::NAME), started.effects.len() + 1), "tile 3 adds an effect");
    assert_eq!(picked.layers[layer].clips.iter().flatten().count(), before.layers[layer].clips.iter().flatten().count() + 1);
    assert!(before.layers[layer].clips.iter().flatten().all(|clip| picked.layers[layer].clips.contains(&Some(clip.clone()))));
    harness.get_by_label("Back").click();
    harness.run_steps(2);
    let back = show(&harness).layers[layer].live().cloned().unwrap();
    assert_eq!(engine::Clip { name: None, ..back }, engine::Clip { name: None, ..started });
    // Back brings the eight tiles it had, so another of them can be taken; Forward is the look it left
    assert_eq!(looks(&harness), offered);
    harness.get_by_label("Forward").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[layer].live(), Some(&live));
    assert_ne!(looks(&harness), offered);
    harness.get_by_label("Back").click();
    harness.run_steps(2);
    assert_eq!(looks(&harness), offered);
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[layer].live().and_then(|clip| clip.name.clone()), None);
}

/// Jam: an effect dropped on a side tile changes that tile only; dropped on the middle tile it
/// goes live through the layer's transition.
#[test]
fn jam_drops_change_a_side_tile_and_fade_the_middle_one_in() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len())
        .find(|layer| crate::jam::base(&before, *layer).is_some() && before.layers[*layer].clips.iter().any(Option::is_none))
        .expect("the demo plays a generator clip on a layer with an empty slot");
    (harness.state_mut().jam.on, harness.state_mut().selected) = (true, layer);
    edit_show(&mut harness, |show| show.launch = crate::clips::Launch::Off);
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-drop-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    harness.state_mut().settings = Some(dir.clone());
    let mut faded = before.clone();
    faded.layers[layer].transition = engine::Transition { kind: engine::TransitionKind::Fade, length: 4.0, beats: true };
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(faded);
    harness.run_steps(2);
    let before = show(&harness);
    harness.run_steps(2);
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "Effects").click();
    harness.run_steps(2);
    let label = |harness: &Harness<crate::App>, tile: usize| {
        let app = harness.state();
        let variant = &app.jam_tiles(&show(harness))[tile];
        format!("{}, {}: {}", variant.vibe.name(), variant.kind.name(), variant.label)
    };
    let effect = harness.get_by_label("Invert").rect().center();
    let side = harness.get_by_label(&label(&harness, 0)).rect().center();
    drag(&mut harness, effect, side - effect, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(show(&harness), before, "a drop on a side tile leaves the live look alone");
    let tile = harness.state().jam_tiles(&show(&harness))[0].clone();
    // at its job's place, so not always last: a tile's own Colourise comes after it
    assert!(tile.clip.effects.iter().any(|effect| effect.kind == "Invert"), "the tile takes the effect");
    // the middle tile sits between tiles 4 and 5
    let middle = (harness.get_by_label(&label(&harness, 3)).rect().center().to_vec2()
        + harness.get_by_label(&label(&harness, 4)).rect().center().to_vec2())
        / 2.0;
    let effect = harness.get_by_label("Invert").rect().center();
    let middle = middle.to_pos2();
    drag(&mut harness, effect, middle - effect, Modifiers::NONE);
    harness.run_steps(1);
    let after = show(&harness);
    let live = after.layers[layer].live().expect("the drop plays");
    assert_eq!(live.effects.last().map(|effect| effect.kind.as_str()), Some("Invert"));
    let fade = after.layers[layer].fade.as_ref().expect("the drop runs the layer's transition");
    assert_eq!(fade.from.as_ref(), before.layers[layer].live(), "it fades from what played");
    // both drops are in the log as what was added by hand; the one on the middle tile is a pick too
    use crate::jam::log::Event as Logged;
    let added = |features: &[String]| features.contains(&"fx+:Invert".to_string());
    let events: Vec<Logged> =
        crate::jam::log::read(&dir).into_iter().map(|line| line.event).filter(|event| *event != Logged::Start).collect();
    assert!(matches!(&events[0], Logged::Drop { tile: 0, features, .. } if added(features)), "{:?}", events[0]);
    assert!(matches!(&events[1], Logged::Drop { tile: 8, features, .. } if added(features)));
    assert!(matches!(&events[2], Logged::Round { .. }) && matches!(&events[3], Logged::Pick { tile: 8, features, .. } if added(features)));
}

/// Jam with a vibe picked and a tile held, for looking at: `FRAKTVLIZER_SHOT=jam.png cargo test -p
/// fraktvlizer render_the_jam_view -- --ignored`.
#[test]
#[ignore]
fn render_the_jam_view() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap_or(0);
    (harness.state_mut().jam.on, harness.state_mut().selected) = (true, layer);
    (harness.state_mut().jam.heat, harness.state_mut().jam.focus) = (0.8, Some(crate::jam::Vibe::Drop));
    harness.run_steps(2);
    let held = harness.state().jam_tiles(&show(&harness))[1].clone();
    harness.state_mut().jam.held.push((1, held));
    let seed = harness.state().jam.seed;
    harness.state_mut().jam.votes.extend([(seed, 2, 1), (seed, 4, -1)]);
    let starred = harness.state().jam_tiles(&show(&harness))[2].clip.clone();
    crate::favourites::toggle(&mut harness.state_mut().favourites, &starred, "Jam", "", None);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// Jam with a pick waiting for its bar on tile 4 (a press on it calls it off): `FRAKTVLIZER_SHOT=jam-waiting.png
/// cargo test -p fraktvlizer render_the_waiting_tile -- --ignored`.
#[test]
#[ignore]
fn render_the_waiting_tile() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut now = show(&harness);
    let layer = (0..now.layers.len()).find(|layer| crate::jam::base(&now, *layer).is_some()).unwrap_or(0);
    now.launch = engine::Launch::Bar;
    (harness.state_mut().jam.on, harness.state_mut().selected) = (true, layer);
    harness.state_mut().jam_pick(3, &mut now, false);
    *harness.state_mut().show.lock().unwrap() = std::sync::Arc::new(now);
    harness.run_steps(4);
    assert!(harness.state().jam.queued.is_some(), "the pick waits for its bar");
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// The whole app in Perform, `width` wide, with these favourites and the browser on the Yours tab,
/// the Favourites folder unfolded.
fn favourites_app(width: f32, favourites: Vec<crate::favourites::Favourite>) -> Harness<'static, crate::App> {
    folders_app(width, favourites, Vec::new())
}

fn folders_app(
    width: f32,
    favourites: Vec<crate::favourites::Favourite>,
    folders: Vec<crate::folders::Folder>,
) -> Harness<'static, crate::App> {
    let mut themed = false;
    let mut app = crate::test_app(crate::Workspace::Perform);
    app.favourites = favourites;
    app.folders = folders;
    app.browser_tab = 3;
    assert!(app.browser_folded.remove("Favourites"), "the Favourites folder starts folded");
    let mut harness = Harness::builder().with_size(Vec2::new(width, 1300.0)).with_step_dt(STEP).build_ui_state(
        move |ui, app: &mut crate::App| {
            if !themed {
                style::theme(ui.ctx());
                themed = true;
                return;
            }
            app.frame_ui(ui);
        },
        app,
    );
    harness.run_steps(3);
    harness
}

#[test]
fn the_favourites_folder_is_the_first_of_the_yours_tab_empty_with_one_and_with_many() {
    let all = crate::favourites::tests::fixture();
    for width in [1440.0, 720.0] {
        for favourites in [Vec::new(), all[..1].to_vec(), all.clone()] {
            let count = favourites.len();
            let mut harness = favourites_app(width, favourites);
            let folder = harness.get_by_label("Favourites").rect();
            assert!(folder.top() > harness.get_by_label("Yours").rect().top(), "below the tabs");
            let folders = harness.state_mut().favourite_folders();
            if count == 1 {
                // a folder of one is a plain row
                let title = harness.state().favourites[0].title(&[]);
                assert!(harness.get_by_label(&title).rect().top() > folder.top());
            }
            // unfolded, every look has a row; nothing is edited by showing them
            let before = show(&harness);
            let keys: Vec<u64> = folders.iter().map(|folder| folder.key).collect();
            harness.state_mut().favourites_open.extend(keys);
            harness.run_steps(2);
            assert_eq!(show(&harness), before);
            if let Some(big) = folders.iter().find(|folder| folder.count() > 1) {
                assert!(harness.get_by_label(&big.name()).rect().top() > folder.top());
            }
        }
    }
}

#[test]
fn a_favourite_is_dragged_onto_a_slot_whole_previews_on_hover_and_is_renamed_and_removed_from_its_menu() {
    let mut look = engine::Clip::new("Tunnel bend");
    look.effects = vec![engine::Effect::new("Thermal").unwrap(), engine::Effect::new("RGB split").unwrap()];
    look.params[0] = engine::Param {
        value: 0.9,
        modulation: Some(engine::Modulation {
            source: engine::Source::Kick,
            amount: 0.4,
            shape: engine::Shape::Decay,
            beats: 1.0,
            gate: 0.0,
            ..Default::default()
        }),
    };
    look.colours = vec![[1.0, 0.2, 0.1].into(); 4];
    let mut favourites = Vec::new();
    crate::favourites::toggle(&mut favourites, &look, "Jam", "", None);
    crate::favourites::toggle(&mut favourites, &engine::Clip::new("Plasma"), "Jam", "", None);
    let mut harness = favourites_app(1440.0, favourites);
    let row = "Tunnel bend → RGB split";
    harness.get_by_label(row).hover();
    harness.run_steps(2);
    let asked = harness.state().preview.lock().unwrap().wanted.clips.clone();
    assert_eq!(asked, [(crate::favourites::PREVIEW, look.clone())], "the hovered look asks for its live picture");
    let (from, to) = (harness.get_by_label(row).rect().center(), slot_centre(&harness, (1, 0)));
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].clips[0], Some(look.clone()), "values, modulation, effects and colours");

    harness.get_by_label(row).click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Red bend".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().favourites[0].name.as_deref(), Some("Red bend"));
    harness.get_by_label("Red bend").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Open in Jam").click();
    harness.run_steps(2);
    let live = show(&harness).layers[harness.state().selected].live().cloned().unwrap();
    assert!(harness.state().jam.on);
    assert_eq!(engine::Clip { name: None, ..live }, look, "Jam's tiles start from the favourite");
    harness.get_by_label("Red bend").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Unfavourite").click();
    harness.run_steps(2);
    assert_eq!(harness.state().favourites.iter().map(|favourite| favourite.clip.generator.as_str()).collect::<Vec<_>>(), ["Plasma"]);
}

#[test]
fn your_folders_nest_take_drops_play_their_looks_and_give_up_what_they_hold_when_deleted() {
    use crate::folders::{Folder, Item};
    let look = engine::Clip { name: Some("Kick rings".into()), ..engine::Clip::new("Tunnel") };
    let folders = vec![
        Folder { id: 1, name: "Techno nights".into(), parent: None, pinned: false, items: Vec::new() },
        Folder { id: 2, name: "Peak".into(), parent: Some(1), pinned: true, items: vec![Item::Look(Box::new(look.clone())).into()] },
    ];
    let mut favourites = Vec::new();
    crate::favourites::toggle(&mut favourites, &engine::Clip::new("Plasma"), "Jam", "", None);
    let mut harness = folders_app(1440.0, favourites, folders);
    assert!(harness.query_by_label("Kick rings").is_none(), "folders start folded");
    // the pin opens Peak and the folder it sits in
    harness.get_by_label("Peak").click();
    harness.run_steps(3);
    assert!(harness.state().folders_open.is_superset(&[1, 2].into()));
    // a filed look drags onto a slot whole, under the name it was filed with
    let (from, to) = (harness.get_by_label("Kick rings").rect().center(), slot_centre(&harness, (1, 0)));
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].clips[0], Some(look.clone()));
    // a favourite dropped on a folder is filed there and stays a favourite
    let (from, to) =
        (harness.get_by_label("Plasma").rect().center(), harness.query_all_by_label("Techno nights").last().unwrap().rect().center());
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(harness.state().folders[0].items, [Item::Look(Box::new(engine::Clip::new("Plasma"))).into()]);
    assert_eq!(harness.state().favourites.len(), 1);
    // New folder is named where it appears
    harness.get_by_label("New folder").click();
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Closing".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(harness.state().folders.iter().any(|folder| folder.name == "Closing" && folder.parent.is_none()));
    // an effect from the Effects tab, held over the Yours tab, opens it and is filed where it lands
    harness.state_mut().browser_tab = 1;
    harness.run_steps(2);
    let effect = crate::view::EFFECT_FOLDERS[0].2[0];
    let from = harness.get_by_label(effect).rect().center();
    let tab = harness.get_by_label("Yours").rect().center();
    harness.event(Event::PointerMoved(from));
    press(&harness, from, true, Modifiers::NONE);
    for step in 1..=8 {
        harness.event(Event::PointerMoved(from + (tab - from) * (step as f32 / 8.0)));
        harness.run_steps(1);
    }
    assert_eq!(harness.state().browser_tab, 3, "the Yours tab opens under the drag");
    let to = harness.query_all_by_label("Techno nights").last().unwrap().rect().center();
    harness.event(Event::PointerMoved(to));
    harness.run_steps(1);
    press(&harness, to, false, Modifiers::NONE);
    harness.run_steps(2);
    assert!(harness.state().folders[0].items.contains(&Item::Effect(effect.into()).into()), "{:?}", harness.state().folders[0].items);
    // a folder at the top holding things is not deleted: nothing would take them, and nothing undoes it
    harness.query_all_by_label("Techno nights").last().unwrap().click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete folder").click();
    harness.run_steps(2);
    assert!(harness.state().folders.iter().any(|folder| folder.id == 1));
    // deleting Peak (its row, after its pin) hands what it held up to Techno nights
    harness.query_all_by_label("Peak").last().unwrap().click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete folder").click();
    harness.run_steps(2);
    let folders = &harness.state().folders;
    assert!(folders.iter().all(|folder| folder.id != 2));
    assert!(folders[0].items.contains(&Item::Look(Box::new(look.clone())).into()), "{:?}", folders[0].items);
    // a filed thing is renamed in its row, and drags out under its new name
    harness.get_by_label("Kick rings").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Opener".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    let (from, to) = (harness.get_by_label("Opener").rect().center(), slot_centre(&harness, (1, 2)));
    drag(&mut harness, from, to - from, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(show(&harness).layers[1].clips[2].as_ref().and_then(|clip| clip.name.as_deref()), Some("Opener"));
}

/// The Yours tab with nested folders, a pin and a folder's menu open, at `width`:
/// `FRAKTVLIZER_SHOT=yours.png FRAKTVLIZER_WIDTH=720 cargo test -p fraktvlizer render_your_folders -- --ignored`.
#[test]
#[ignore]
fn render_your_folders() {
    use crate::folders::{Folder, Item};
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let width = std::env::var("FRAKTVLIZER_WIDTH").ok().and_then(|width| width.parse().ok()).unwrap_or(1440.0);
    let folder = |id, name: &str, parent, items: Vec<Item>| Folder {
        id,
        name: name.into(),
        parent,
        pinned: false,
        items: items.into_iter().map(Into::into).collect(),
    };
    let look = |name: &str, generator| Item::Look(Box::new(engine::Clip { name: Some(name.into()), ..engine::Clip::new(generator) }));
    let mut folders = vec![
        folder(1, "Techno nights", None, Vec::new()),
        folder(2, "Warm-up", Some(1), vec![look("Slow tunnel, amber", "Tunnel"), Item::Media("/nowhere/fog_loop_04.mov".into())]),
        folder(3, "Peak", Some(1), vec![look("Kick rings", "Tunnel"), Item::Effect("Mirror".into()), Item::Source("Plasma".into())]),
        folder(4, "Closing", Some(1), Vec::new()),
        folder(5, "Kollekt 2026", None, Vec::new()),
    ];
    folders[2].pinned = true;
    folders[4].pinned = true;
    let mut harness = folders_app(width, crate::favourites::tests::fixture()[..12].to_vec(), folders);
    harness.state_mut().browser_folded.insert("Favourites");
    harness.state_mut().folders_open.extend([1, 2, 3]);
    harness.run_steps(2);
    harness.get_by_label("Closing").click_secondary();
    harness.run_steps(3);
    harness.render().expect("a GPU to render with").save(&path).unwrap();
    // beside it, `-drop`: a look held over a folder, and `-rename`: a folder being named
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    let from = harness.get_by_label("Kick rings").rect().center();
    let to = harness.query_all_by_label("Kollekt 2026").last().unwrap().rect().center();
    harness.event(Event::PointerMoved(from));
    press(&harness, from, true, Modifiers::NONE);
    for step in 1..=8 {
        harness.event(Event::PointerMoved(from + (to - from) * (step as f32 / 8.0)));
        harness.run_steps(1);
    }
    harness.render().unwrap().save(path.replace(".png", "-drop.png")).unwrap();
    press(&harness, to, false, Modifiers::NONE);
    harness.run_steps(2);
    harness.state_mut().renaming = Some((crate::view::Rename::Folder(4), "Closing".into()));
    harness.run_steps(3);
    harness.render().unwrap().save(path.replace(".png", "-rename.png")).unwrap();
}

#[test]
fn a_search_for_an_effect_lists_the_favourites_that_carry_it_after_the_effect() {
    let all = crate::favourites::tests::fixture();
    let carry = all.iter().filter(|favourite| favourite.clip.effects.iter().any(|effect| effect.kind == "Thermal")).count();
    let mut harness = favourites_app(1440.0, all);
    harness.state_mut().browser_find = "thermal".into();
    harness.run_steps(2);
    assert!(carry > 50 && harness.state().favourites_found("thermal").len() == carry);
    let effect = harness.get_by_label("Thermal").rect();
    let folder = harness.get_by_label("Favourites").rect();
    assert!(folder.top() > effect.top(), "the effect itself comes first");
    // rows are named without the finish (Thermal among it), so they are found by their titles
    let titles: std::collections::BTreeSet<String> =
        harness.state().favourites_found("thermal").iter().map(|index| harness.state().favourites[*index].title(&[])).collect();
    let rows = titles.iter().flat_map(|title| harness.query_all_by_label(title)).filter(|row| row.rect().top() > folder.top()).count();
    assert!(rows >= carry, "{rows} rows");
}

/// Everything done in Jam is a line of the log: the round first, then what was done with it.
#[test]
fn jam_logs_its_rounds_picks_rerolls_back_keep_ratings_and_favourites() {
    use crate::jam::log::{Event as Logged, read};
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-log-ui-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len())
        .find(|layer| crate::jam::base(&before, *layer).is_some() && before.layers[*layer].clips.iter().any(Option::is_none))
        .unwrap();
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
    harness.run_steps(3);
    assert!(read(&dir).is_empty(), "looking at the tiles writes nothing");
    let seed = harness.state().jam.seed;
    harness.key_press_modifiers(Modifiers::COMMAND, Key::R);
    harness.run_steps(2);
    harness.key_press(Key::Num3);
    harness.run_steps(2);
    harness.get_by_label("Favourite").click();
    harness.run_steps(2);
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    harness.run_steps(2);
    harness.get_by_label("Back").click();
    harness.run_steps(2);
    let events: Vec<Logged> = read(&dir).into_iter().map(|line| line.event).collect();
    let names: Vec<&str> = events
        .iter()
        .map(|event| match event {
            Logged::Start => "start",
            Logged::Round { .. } => "round",
            Logged::Pick { .. } => "pick",
            Logged::Keep { .. } => "keep",
            Logged::Back { .. } => "back",
            Logged::Forward { .. } => "forward",
            Logged::Reroll { .. } => "reroll",
            Logged::Drop { .. } => "drop",
            Logged::Vote { .. } => "vote",
            Logged::Retag { .. } => "retag",
            Logged::Favourite { .. } => "favourite",
            Logged::Learning { .. } => "learning",
            Logged::House { .. } => "house",
            Logged::Forget => "forget",
            Logged::Unlearn { .. } => "unlearn",
            Logged::Auto { .. } => "auto",
            Logged::Skip { .. } => "skip",
            Logged::Autopilot { .. } => "autopilot",
            Logged::AutoReroll { .. } => "autoreroll",
            Logged::Steal { .. } => "steal",
            Logged::Rate { .. } => "rate",
            Logged::Misfit { .. } => "misfit",
            Logged::Edit { .. } => "edit",
            Logged::Launch { .. } => "launch",
            Logged::Live { .. } => "live",
            Logged::Section { .. } => "section",
            Logged::Quit => "quit",
        })
        .collect();
    assert_eq!(
        names,
        ["start", "round", "reroll", "round", "pick", "favourite", "keep", "rate", "misfit", "back"],
        "a run starts the log with a Start"
    );
    let events = &events[1..];
    let Logged::Round { seed: first, tiles, .. } = &events[0] else { panic!() };
    assert_eq!((*first, tiles.len()), (seed, 8));
    let (Logged::Round { tiles, .. }, Logged::Pick { seed: from, tile, features, .. }) = (&events[2], &events[3]) else { panic!() };
    assert_eq!((*from, *tile), (seed + 1, 2));
    assert_eq!(features, &tiles[2].features, "the pick is the round's third tile");
    assert!(features.iter().any(|feature| feature.starts_with("fx+:")) && features.contains(&"kind:Effects".to_string()));
    let Logged::Favourite { on, from, change, look, .. } = &events[4] else { panic!() };
    let plain: Vec<String> = features.iter().filter(|f| !f.starts_with("kind:") && !f.starts_with("vibe:")).cloned().collect();
    assert_eq!((*on, from.as_str(), change.as_ref()), (true, "Jam", Some(&plain)), "the favourite carries the pick's change");
    assert!(look.iter().any(|feature| feature.starts_with("fx+:")));
    let Logged::Rate { vote: 1, clip: Some(_), .. } = &events[6] else { panic!("↑ rates the pick good: {:?}", events[6]) };
    let Logged::Misfit { vibe: Some(_), .. } = &events[7] else { panic!("⇧↓ calls it the wrong vibe: {:?}", events[7]) };
    assert_eq!(events[8], Logged::Back { seed: seed + 2, to: seed + 1 });
}

/// What the hand does beside the tiles is logged once it settles (`night.rs`); frames that only
/// play write nothing.
#[test]
fn hand_launches_and_live_switches_are_logged_and_playing_writes_nothing() {
    use crate::jam::log::{Event as Logged, read};
    let dir = std::env::temp_dir().join(format!("fraktvlizer-night-ui-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().settings = Some(dir.clone());
    harness.run_steps(3);
    harness.key_press(Key::Num1);
    // past `SETTLE` of egui's time, however long a step is
    let settle = |harness: &mut Harness<'_, crate::App>| {
        let from = harness.ctx.input(|input| input.time);
        while harness.ctx.input(|input| input.time) - from < 2.0 {
            harness.step();
        }
    };
    settle(&mut harness);
    let launched: Vec<Logged> = read(&dir).into_iter().map(|line| line.event).collect();
    assert!(
        matches!(&launched[..], [Logged::Start, Logged::Launch { column: Some(0), clip: Some(_), autopilot: false, .. }, ..]),
        "{launched:?}"
    );
    let launches = launched.len();
    settle(&mut harness);
    assert_eq!(read(&dir).len(), launches, "playing on writes nothing");
    harness.key_press(Key::B);
    settle(&mut harness);
    let events: Vec<Logged> = read(&dir).into_iter().map(|line| line.event).collect();
    assert!(matches!(events.last(), Some(Logged::Live { control, value, .. }) if control == "Blackout" && *value == 1.0), "{events:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A tile's vibe tag opens the four vibes; another one retags the tile: logged, and shown on its tag.
#[test]
fn a_tiles_vibe_tag_retags_it() {
    use crate::jam::log::{Event as Logged, read};
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-retag-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
    harness.run_steps(4); // the Jam bar settles its wrapped rows over a few frames
    let made = harness.state().jam_tiles(&before)[0].vibe;
    let other = crate::jam::Vibe::ALL.into_iter().find(|vibe| *vibe != made).unwrap();
    harness.get_by_label("Vibe of tile 1").click();
    harness.run_steps(2);
    // the bar's vibe buttons have the same names: the menu's come first
    harness.query_all_by_label(other.name()).next().unwrap().click();
    harness.run_steps(2);
    assert_eq!((harness.state().jam.retagged(0), harness.state().jam.focus), (Some(other), None));
    let last = read(&dir).pop().map(|line| line.event);
    assert!(matches!(&last, Some(Logged::Retag { tile: 0, to, names, .. }) if to == other.name() && !names.is_empty()), "{last:?}");
}

/// In Jam, Undo takes back a Reroll (all eight tiles at once) and a vote down (the tile and its
/// vote) without touching the output, and Redo does them again.
#[test]
fn jam_undo_takes_back_a_reroll_and_a_vote_down() {
    use crate::jam::log::Event as Logged;
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-undo-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = favourites_app(1440.0, Vec::new());
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
    harness.run_steps(4); // the Jam bar settles its wrapped rows over a few frames
    let first = harness.state().jam_tiles(&before).into_iter().map(|tile| tile.clip).collect::<Vec<_>>();
    let seed = harness.state().jam.seed;
    harness.get_by_label("Reroll").click();
    harness.run_steps(2);
    assert_ne!(harness.state().jam.seed, seed);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    let tiles =
        |harness: &Harness<'_, crate::App>| harness.state().jam_tiles(&before).into_iter().map(|tile| tile.clip).collect::<Vec<_>>();
    assert_eq!((harness.state().jam.seed, tiles(&harness)), (seed, first.clone()), "one Undo brings all eight back");
    assert_eq!(show(&harness), before, "the output is as it was");
    // a vote down redraws the tile; Undo brings it back with its vote taken back, Redo votes it down again
    harness.state_mut().jam_vote(2, -1, &before);
    harness.run_steps(2);
    let redrawn = tiles(&harness);
    assert_ne!(redrawn[2], first[2]);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!((tiles(&harness), harness.state().jam.vote(2)), (first.clone(), 0));
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run_steps(2);
    assert_eq!(tiles(&harness), redrawn);
    assert_eq!(show(&harness), before);
    let votes: Vec<i8> = (crate::jam::log::read(&dir).into_iter())
        .filter_map(|line| if let Logged::Vote { vote, .. } = line.event { Some(vote) } else { None })
        .collect();
    assert_eq!(votes, [-1, 0, -1]);
}

/// Every Reroll makes a hotter round that leaves out what the round turned down brought; quick
/// ones are a run, hotter with each up to a limit and leaving out what all its rounds brought; Back
/// still shows each round as it was, and a pick ends the run.
#[test]
fn quick_rerolls_stray_from_what_was_turned_down() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
    (harness.state_mut().jam.on, harness.state_mut().selected) = (true, layer);
    harness.run_steps(2);
    let tiles = |harness: &Harness<'_, crate::App>, show: &engine::Show| harness.state().jam_tiles(show);
    let base = harness.state().jam_base(&before);
    let bump = |harness: &Harness<'_, crate::App>| harness.state().jam.strays.last().map(|stray| stray.1);
    harness.state_mut().jam_reroll(&before);
    assert!((bump(&harness).expect("the first Reroll strays too") - 0.15).abs() < 1e-6);
    let turned_down = tiles(&harness, &before);
    harness.state_mut().jam_reroll(&before);
    let (seed, bump_now, avoid) = harness.state().jam.strays.last().cloned().unwrap();
    assert_eq!(seed, harness.state().jam.seed);
    assert!((bump_now - 0.3).abs() < 1e-6, "the run goes hotter");
    let brought = crate::jam::brought(&base, &turned_down);
    assert!(!brought.is_empty() && brought.iter().all(|name| avoid.contains(name)), "{brought:?} left out: {avoid:?}");
    let offered = tiles(&harness, &before);
    let again: Vec<&str> = crate::jam::brought(&base, &offered).into_iter().filter(|name| brought.contains(name)).collect();
    assert!(again.len() * 2 < brought.len(), "most of what was turned down stays out, but {again:?} came back");
    for _ in 0..2 {
        harness.state_mut().jam_reroll(&before);
    }
    assert!((bump(&harness).unwrap() - 0.45).abs() < 1e-6, "up to a limit");
    for _ in 0..2 {
        harness.state_mut().jam_back(&mut before);
    }
    assert_eq!(
        tiles(&harness, &before).into_iter().map(|tile| tile.clip).collect::<Vec<_>>(),
        offered.into_iter().map(|tile| tile.clip).collect::<Vec<_>>(),
        "Back shows the round as it was"
    );
    edit_show(&mut harness, |show| show.launch = crate::clips::Launch::Off);
    harness.key_press(Key::Num1);
    harness.run_steps(2);
    assert!(harness.state().jam.rerolled.is_none(), "a pick ends the run");
}

/// A layer that plays nothing Jam can vary starts the tiles from the last look Jam played on it,
/// else the newest favourite, else the armed source, but never Solid or Gradient.
#[test]
fn jam_starts_from_something_it_can_vary() {
    let harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let mut app = harness.into_state();
    app.favourites.clear();
    app.armed = engine::GENERATORS.iter().position(|def| def.name == "Solid").unwrap();
    assert_eq!(app.jam_start(&before).0.generator, crate::jam::START);
    let armed = engine::GENERATORS.iter().position(|def| !["Solid", "Gradient"].contains(&def.name)).unwrap();
    app.armed = armed;
    assert_eq!(app.jam_start(&before).0.generator, engine::GENERATORS[armed].name);
    let liked = engine::Clip::new("Plasma");
    app.favourites.push(crate::favourites::Favourite {
        clip: liked.clone(),
        when: 0,
        from: "Jam".into(),
        show: String::new(),
        pick: None,
        name: None,
    });
    assert_eq!(app.jam_start(&before).0, liked);
    let played = engine::Clip::new("Tunnel lines");
    app.jam.played.push((before.layers[app.selected].id, played.clone()));
    assert_eq!(app.jam_start(&before), (played, "the last look Jam played on it"));
}

/// ⇧1 to ⇧8 vote a tile down in Jam, which redraws it, and do nothing outside Jam.
#[test]
fn shift_and_a_number_votes_a_jam_tile_down() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
    harness.state_mut().selected = layer;
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Num3);
    harness.run_steps(2);
    assert!(!harness.state().status().is_ok_and(|said| said.starts_with("Less like this")), "Jam is off");
    harness.state_mut().jam.on = true;
    harness.run_steps(2);
    let was = harness.state().jam_tiles(&before)[2].clip.clone();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Num3);
    harness.run_steps(2);
    assert!(harness.state().status().is_ok_and(|said| said.starts_with("Less like this")), "{:?}", harness.state().status());
    assert_ne!(harness.state().jam_tiles(&before)[2].clip, was, "the tile is drawn again");
    assert_eq!(show(&harness), before, "the output stays");
}

/// In Jam the strip's "Jam on" names the layer and opens a menu of the layers.
#[test]
fn the_jam_strip_chooses_the_layer() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    assert!(before.layers.len() > 1);
    harness.state_mut().jam.on = true;
    harness.run_steps(2);
    let other = (harness.state().selected + 1) % before.layers.len();
    harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Jam on layer").click();
    harness.run_steps(2);
    harness.get_all_by_label(&before.layers[other].name).last().unwrap().click();
    harness.run_steps(2);
    assert_eq!(harness.state().selected, other);
}

/// A pick waiting for its bar is logged with the round it was picked from, though Heat moved
/// before the bar; a look taken at once while one waits goes before it, so the waiting one never lands.
#[test]
fn a_waiting_jam_pick_keeps_its_round_and_a_pick_at_once_cancels_it() {
    use crate::jam::log::{Event as Logged, read};
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-queued-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len())
        .find(|layer| crate::jam::base(&before, *layer).is_some() && before.layers[*layer].clips.iter().any(Option::is_none))
        .unwrap();
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
    edit_show(&mut harness, |show| show.launch = crate::clips::Launch::Bar);
    harness.run_steps(2);
    let offered = harness.state().jam_tiles(&before);
    harness.key_press(Key::Num1);
    harness.run_steps(2);
    assert!(harness.state().jam.queued.is_some(), "the pick waits for its bar");
    // Heat moves before the bar: other tiles, but the pick is still the one made
    harness.state_mut().jam.heat = 0.95;
    harness.state_mut().jam.queued.as_mut().unwrap().0 = -1e9;
    harness.run_steps(2);
    let events: Vec<Logged> = read(&dir).into_iter().map(|line| line.event).filter(|event| *event != Logged::Start).collect();
    let (Logged::Round { heat, tiles, .. }, Logged::Pick { tile: 0, features, .. }) = (&events[0], &events[1]) else {
        panic!("{events:?}")
    };
    assert_eq!((*heat, &tiles[0].clip), (0.35, &Some(offered[0].clip.clone())), "the round as picked from");
    assert!(features.contains(&format!("kind:{}", offered[0].kind.name())), "{features:?}");
    // waiting for the bar, then another tile at once: the waiting pick is dropped
    harness.key_press(Key::Num2);
    harness.run_steps(2);
    assert!(harness.state().jam.queued.is_some());
    let mut now = show(&harness);
    let tile = harness.state().jam_tiles(&now)[3].clone();
    harness.state_mut().jam_take(3, tile.clip.clone(), tile.label, &mut now, true);
    assert!(harness.state().jam.queued.is_none(), "nothing waits to land over the look taken at once");
}

/// A tile's star makes its look a favourite without picking it, with the tile's change as its pick,
/// and a second press takes it out again.
#[test]
fn a_jam_tile_is_made_a_favourite_by_its_star_without_picking_it() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-star-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = favourites_app(1440.0, Vec::new());
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
    harness.run_steps(2);
    let tile = harness.state().jam_tiles(&before)[4].clone();
    harness.get_by_label(&format!("{}, {}: {}", tile.vibe.name(), tile.kind.name(), tile.label)).hover();
    harness.run_steps(2);
    harness.get_by_label("Favourite tile 5").click();
    harness.run_steps(2);
    let favourites = &harness.state().favourites;
    assert_eq!(favourites.len(), 1);
    assert_eq!(favourites[0].clip, engine::Clip { name: None, ..tile.clip.clone() });
    assert_eq!(favourites[0].pick.as_ref().map(|pick| pick.change.as_str()), Some(tile.label.as_str()));
    assert_eq!(show(&harness), before, "a star picks nothing");
    harness.state().writer.flush();
    assert!(dir.join(crate::favourites::FILE).exists());
    // lit with the pointer elsewhere; the same again takes it out
    harness.get_by_label("Reroll").hover();
    harness.run_steps(2);
    harness.get_by_label("Favourite tile 5").click();
    harness.run_steps(2);
    assert!(harness.state().favourites.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The vote buttons show on a hovered tile, vote without picking, stay lit, and a second press takes
/// the vote back; a vote down puts a new tile of the same kind and vibe in its place.
#[test]
fn jam_tiles_are_voted_up_and_down_without_picking_them() {
    use crate::jam::log::Event as Logged;
    for width in [1440.0, 720.0] {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-vote-test-{width}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut harness = favourites_app(width, Vec::new());
        let before = show(&harness);
        let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).unwrap();
        let state = harness.state_mut();
        (state.jam.on, state.selected, state.settings) = (true, layer, Some(dir.clone()));
        harness.run_steps(2);
        assert!(harness.query_by_label("More like tile 3").is_none(), "no vote buttons until a tile is hovered");
        let tile = harness.state().jam_tiles(&before)[2].clone();
        let label = format!("{}, {}: {}", tile.vibe.name(), tile.kind.name(), tile.label);
        let seed = harness.state().jam.seed;
        harness.get_by_label(&label).hover();
        harness.run_steps(2);
        harness.get_by_label("More like tile 3").click();
        harness.run_steps(2);
        assert_eq!(harness.state().jam.votes, [(seed, 2, 1)]);
        assert_eq!((show(&harness), harness.state().jam.seed), (before.clone(), seed), "a vote picks nothing and keeps the tiles");
        // lit while voted, also with the pointer elsewhere; the same again takes it back
        harness.get_by_label("Reroll").hover();
        harness.run_steps(2);
        harness.get_by_label("More like tile 3").click();
        harness.run_steps(2);
        assert!(harness.state().jam.votes.is_empty());
        // a vote down: a new tile of the same kind and vibe, unvoted, in the same round
        harness.get_by_label(&label).hover();
        harness.run_steps(2);
        harness.get_by_label("Less like tile 3").click();
        harness.run_steps(2);
        let fresh = harness.state().jam_tiles(&before)[2].clone();
        assert!(harness.state().jam.votes.is_empty());
        assert_ne!(fresh.clip, tile.clip);
        assert_eq!((fresh.kind, fresh.vibe, harness.state().jam.seed), (tile.kind, tile.vibe, seed));
        // a voted round can still be picked from, the new tile too
        let label = format!("{}, {}: {}", fresh.vibe.name(), fresh.kind.name(), fresh.label);
        harness.get_by_label(&label).hover();
        harness.run_steps(2);
        harness.get_by_label("More like tile 3").click();
        harness.run_steps(2);
        harness.key_press(Key::Num3);
        harness.run_steps(2);
        assert_ne!(show(&harness), before);
        let events: Vec<Logged> =
            crate::jam::log::read(&dir).into_iter().map(|line| line.event).filter(|event| *event != Logged::Start).collect();
        let votes: Vec<i8> =
            events.iter().filter_map(|event| if let Logged::Vote { vote, .. } = event { Some(*vote) } else { None }).collect();
        assert_eq!(votes, [1, 0, -1, 1]);
        assert!(matches!(&events[0], Logged::Round { .. }), "the round is written before its first vote");
        let (Logged::Round { tiles, .. }, Logged::Vote { seed: round, tile: voted, features, .. }) = (&events[0], &events[1]) else {
            panic!()
        };
        assert_eq!((*round, *voted, features), (seed, 2, &tiles[2].features));
        assert!(matches!(events.last(), Some(Logged::Pick { tile: 2, .. })));
    }
}

/// The switch to Jam says what it jams on (user, 2026-11-23): the picked generator clip; under a
/// picked effect clip, which plays on; with nothing picked the newest Jam clip, else a new one.
#[test]
fn the_switch_to_jam_plays_on_the_picked_clip_or_the_newest_jam() {
    use crate::controls::JamControl;
    let harness = whole_app(crate::Workspace::Perform);
    let mut start = show(&harness);
    start.launch = crate::clips::Launch::Off;
    let under = (0..start.layers.len()).find(|layer| crate::jam::base(&start, *layer).is_some()).unwrap();
    let above = under + 1;
    let column = start.layers[above].clips.iter().position(Option::is_none).unwrap();
    start.layers[above].clips[column] = engine::Clip::effect("Invert");
    start.layers[above].playing = Some(column);
    let switch = |picked: Option<crate::clips::Slot>, selected: usize, show: &mut engine::Show| {
        let mut harness = whole_app(crate::Workspace::Perform);
        let app = harness.state_mut();
        (app.clip_picked, app.selected) = (picked, selected);
        app.jam_control(JamControl::Toggle, 1.0, show);
        assert!(app.jam.on);
        app.selected
    };
    // an effect clip picked: Jam goes to the layer under it, and the effect plays on
    let mut show = start.clone();
    assert_eq!(switch(Some((above, column)), above, &mut show), under);
    assert_eq!(show, start, "nothing changed");
    // nothing picked on a layer playing a generator: that generator, nothing changed
    let mut show = start.clone();
    assert_eq!(switch(None, under, &mut show), under);
    assert_eq!(show, start);
    // nothing picked on a layer playing nothing Jam can vary, no Jam clip yet: a new one in its first gap, playing
    assert_eq!(switch(None, above, &mut show), above);
    let new = show.layers[above].playing.unwrap();
    assert!(start.layers[above].clips[..new].iter().all(Option::is_some), "the first gap");
    assert_eq!(show.layers[above].live().and_then(|jam| jam.name.as_deref()), Some("Jam"));
    // again with the effect clip playing: back to that Jam clip
    show.layers[above].playing = Some(column);
    assert_eq!(switch(None, above, &mut show), above);
    assert_eq!(show.layers[above].playing, Some(new));
    // a generator clip picked: that one
    let mut show = start.clone();
    assert_eq!(switch(Some((under, start.layers[under].playing.unwrap())), above, &mut show), under);
    assert_eq!(show, start, "it already plays");
}
