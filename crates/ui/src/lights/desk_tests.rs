//! The lights desk's views (Rig groups, Build, Play live) driven whole: they lay out at 1440 and 720
//! with every kind of item picked, and the main interactions work. `render_the_lights_desk` (ignored)
//! draws each view for holding against its board.
use super::*;
use crate::ui_tests::whole_app;
use egui_kittest::kittest::Queryable;
use output::{Aim, Arrive, Chase, ChaseShape, Does, Hold, HoldAction, LightGroup, Look, Move, MovePoint, Pad, PadRow, Preset, WayRound};

/// Four pars (group Pars), a 16-pixel bar (Bar), three moving heads (Movers), a hazer (Fog); a colour,
/// position and beam preset, a chase on the bar, a move on the movers, and pads for them.
pub(super) fn desk_rig() -> Rig {
    let mut rig = Rig::default();
    let find = |key: &str| output::library().into_iter().find(|d| d.key == key).unwrap();
    let (par, bar, head, hazer) = (find("generic/rgb"), find("generic/pixel-bar-16"), find("generic/moving-head"), find("generic/hazer"));
    for (definition, count) in [(&par, 4), (&bar, 1), (&head, 3), (&hazer, 1)] {
        let mode = definition.modes[0].name.clone();
        let first = rig.fixtures.iter().map(|f| f.address + rig.footprint(f)).max().unwrap_or(1);
        add::add_lights(&mut rig, definition, &mode, add::How::One, count, 1, (1, first), None);
    }
    rig.mend();
    let ids: Vec<u32> = rig.fixtures.iter().map(|f| f.id).collect();
    // the kinds' own groups (`Rig::mend` would make them), named as a user would rename them
    use output::LightKind;
    rig.groups = vec![
        LightGroup { id: 9001, name: "Pars".into(), lights: ids[0..4].to_vec(), kind: Some(LightKind::Par) },
        LightGroup { id: 9002, name: "Bar".into(), lights: vec![ids[4]], kind: Some(LightKind::PixelBar) },
        LightGroup { id: 9003, name: "Movers".into(), lights: ids[5..8].to_vec(), kind: Some(LightKind::Mover) },
        LightGroup { id: 9004, name: "Fog".into(), lights: vec![ids[8]], kind: Some(LightKind::Fog) },
    ];
    let colour = Look::Colour { colour: engine::Colour::from([0.85, 0.08, 0.12]), more: vec![], extras: None, wheel: vec![] };
    let aims = ids[5..7].iter().enumerate().map(|(n, &light)| Aim { light, pan: 0.4 + 0.05 * n as f32, tilt: 0.7 }).collect();
    rig.presets = vec![
        Preset { id: 9010, name: "Deep red".into(), groups: vec![9001, 9002, 9003], arrive: Arrive::Fade(1.0), look: colour },
        Preset {
            id: 9011,
            name: "Crowd right".into(),
            groups: vec![9003],
            arrive: Arrive::Fade(2.0),
            look: Look::Position { aims, way_round: WayRound::Shortest },
        },
        Preset {
            id: 9012,
            name: "Tight".into(),
            groups: vec![9003],
            arrive: Arrive::Snap,
            look: Look::Beam { values: vec![(Feature::Zoom, 0.08), (Feature::Focus, 0.6), (Feature::Frost, 0.0)] },
        },
    ];
    rig.chases = vec![Chase { id: 9020, name: "Comet".into(), group: 9002, shape: ChaseShape::Comet, ..Chase::default() }];
    let point = |preset| MovePoint { preset, hold_beats: 1.0, glide_beats: 1.0, way_round: WayRound::Shortest };
    rig.moves = vec![Move {
        id: 9030,
        name: "Crowd sweep".into(),
        group: 9003,
        points: vec![point(9011)],
        spread_degrees: 90.0,
        ..Move::default()
    }];
    let pad = |id, row, slot, does| Pad { id, row, slot, does, name: String::new() };
    rig.pads = vec![
        pad(9040, PadRow::Colour, 0, Does::Stop),
        pad(9041, PadRow::Colour, 1, Does::Preset(9010)),
        pad(9042, PadRow::Position, 0, Does::Preset(9011)),
        pad(9043, PadRow::Beam, 0, Does::Preset(9012)),
        pad(9044, PadRow::Moves, 0, Does::Move(9030)),
        pad(9045, PadRow::Chases, 0, Does::Chase(9020)),
        Pad { name: "Fog".into(), ..pad(9046, PadRow::Hold, 0, Does::Hold(Hold { action: HoldAction::Fog, group: Some(9004) })) },
    ];
    rig.mend();
    rig
}

fn with_desk(harness: &mut egui_kittest::Harness<'_, crate::App>) {
    with_rig(harness, desk_rig());
}

fn with_rig(harness: &mut egui_kittest::Harness<'_, crate::App>, rig: Rig) {
    let app = harness.state_mut();
    let mut setup = (**engine::lock(&app.setup)).clone();
    setup.rig = rig;
    *engine::lock(&app.setup) = std::sync::Arc::new(setup);
}

/// The Move board's state: four movers, four points (DJ, Crowd left, Crowd right, Mirror ball), the fourth
/// mover with no aim for Crowd right, and a glide into Crowd right too fast for the heads.
pub(super) fn board_move_rig() -> Rig {
    let mut rig = desk_rig();
    let head = output::library().into_iter().find(|d| d.key == "generic/moving-head").unwrap();
    let first = rig.fixtures.iter().map(|f| f.address + rig.footprint(f)).max().unwrap_or(1);
    add::add_lights(&mut rig, &head, &head.modes[0].name.clone(), add::How::One, 1, 1, (1, first), None);
    rig.mend();
    let fourth = rig.fixtures.last().unwrap().id;
    rig.groups[2].lights.push(fourth);
    let movers = rig.groups[2].lights.clone();
    let aim = |pan: f32, tilt: f32| [0.5 + pan / 540.0, 0.5 + tilt / 270.0];
    let points =
        [("DJ", aim(0.0, 40.0)), ("Crowd left", aim(-45.0, 70.0)), ("Crowd right", aim(45.0, 70.0)), ("Mirror ball", aim(70.0, 25.0))];
    for (n, (name, [pan, tilt])) in points.iter().enumerate() {
        let aims = movers
            .iter()
            .enumerate()
            .filter(|(m, _)| !(n == 2 && *m == 3))
            .map(|(m, &light)| Aim { light, pan: pan - m as f32 * 12.0 / 540.0, tilt: tilt - m as f32 * 3.0 / 270.0 })
            .collect();
        let look = Look::Position { aims, way_round: WayRound::Shortest };
        rig.presets.push(Preset { id: 9100 + n as u32, name: (*name).into(), groups: vec![9003], arrive: Arrive::Snap, look });
    }
    let point = |preset, glide| MovePoint { preset, hold_beats: 1.0, glide_beats: glide, way_round: WayRound::Shortest };
    rig.moves[0].shape = output::MoveShape::Own;
    rig.moves[0].points = vec![point(9100, 1.0), point(9101, 0.25), point(9102, 1.0), point(9103, 1.0)];
    rig.mend();
    rig
}

const ITEMS: [Option<build::Item>; 6] = [
    None,
    Some(build::Item::Preset(9010)),
    Some(build::Item::Preset(9011)),
    Some(build::Item::Preset(9012)),
    Some(build::Item::Chase(9020)),
    Some(build::Item::Move(9030)),
];

/// Every view, with each kind of item picked in Build, lays out at 1440 and 720 (a hover text's typo
/// or a layout that panics fails here).
#[test]
fn the_desk_views_lay_out_wide_and_narrow() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    for width in [1440.0, 720.0] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.state_mut().rigging.desk = Desk::Rig;
        harness.run_steps(3);
        assert!(harness.query_by_label("Pars, group").is_some(), "the tree lists the groups");
        harness.state_mut().rigging.desk = Desk::Aim;
        harness.run_steps(3);
        for item in ITEMS {
            harness.state_mut().rigging.desk = Desk::Build;
            harness.state_mut().rigging.building.picked = item;
            harness.run_steps(3);
        }
        harness.state_mut().rigging.desk = Desk::Play;
        harness.run_steps(3);
    }
}

/// The view segment switches views; New › Chase in the Library makes a chase on a group and picks it.
#[test]
fn the_views_switch_and_new_makes_a_chase() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Build").click();
    harness.run_steps(3);
    assert_eq!(harness.state().rigging.desk, Desk::Build);
    harness.get_by_label("New").click();
    harness.run_steps(2);
    harness.get_by_label("Chase").click();
    harness.run_steps(3);
    let setup = engine::lock(&harness.state().setup).clone();
    assert_eq!(setup.rig.chases.len(), 2);
    let made = setup.rig.chases[1].clone();
    assert_eq!(harness.state().rigging.building.picked, Some(build::Item::Chase(made.id)));
    assert_ne!(made.group, 0, "on a group");
}

/// The view segment sits in the same place in Rig, Build and Play live (user, 2026-11-30: Rig's strip
/// said "Composition" and pushed it right).
#[test]
fn the_view_segment_stays_put_across_views() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    let mut places = Vec::new();
    for desk in Desk::ALL {
        harness.state_mut().rigging.desk = desk;
        harness.run_steps(3);
        // "Play live": Build's sheet has a chase tile called Build
        places.push(harness.get_by_label("Play live").rect());
    }
    assert!(places.windows(2).all(|p| p[0] == p[1]), "{places:?}");
}

/// Build's sheet: a tile clicked plays its look on the lights and changes nothing in the rig; ↵ keeps it
/// in the Library on its row's next free pad; Esc stops trying (board EasyBuild).
#[test]
fn a_look_from_the_sheet_is_tried_then_kept_on_a_pad() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().rigging.desk = Desk::Build;
    harness.run_steps(3);
    let before = engine::lock(&harness.state().setup).rig.clone();
    harness.get_all_by_label("Odd/even").next().expect("a tile").click();
    harness.run_steps(2);
    let trial = engine::lock(&harness.state().rigging.pads).trial.clone();
    assert!(matches!(&trial, Some(output::Trial::Chase(c)) if c.name == "Odd/even on Pars"), "{trial:?}");
    assert_eq!(engine::lock(&harness.state().setup).rig, before, "trying is no rig edit");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let kept = rig.chases.iter().find(|c| c.name == "Odd/even on Pars").expect("kept");
    assert!(rig.pads.iter().any(|p| p.does == Does::Chase(kept.id) && p.row == PadRow::Chases && p.slot == 1), "the next free pad");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().setup).rig.chases.len(), rig.chases.len(), "kept once");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.pads).trial.is_none());
}

/// Aim lights the first head without an aim alone; Same as the last, mirrored then ⇥ stores it in the
/// spot, pan turned round; leaving Aim gives the heads' light back.
#[test]
fn aim_lights_one_head_alone_and_tab_stores_it() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().rigging.desk = Desk::Aim;
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let movers = rig.group_lights(9003);
    let third = rig.fixtures[movers[2]].id;
    assert_eq!(harness.state().rigging.building.spot, Some(9011), "Crowd right, the one spot");
    assert_eq!(harness.state().rigging.building.aim_light, Some(third), "the head without an aim");
    let dimmer = |harness: &egui_kittest::Harness<'_, crate::App>, place: usize| {
        engine::lock(&harness.state().rigging.held).iter().find(|h| h.light == place && h.feature == Feature::Dimmer).map(|h| h.value)
    };
    assert_eq!((dimmer(&harness, movers[0]), dimmer(&harness, movers[2])), (Some(0.0), Some(1.0)), "lit alone");
    harness.get_by_label("Same as Moving head 2, mirrored").click();
    harness.run_steps(2);
    let focused = harness.ctx.memory(|m| m.focused());
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert_eq!(harness.ctx.memory(|m| m.focused()), focused, "⇥ stores; it moves no focus");
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let Some(output::Look::Position { aims, .. }) = rig.preset(9011).map(|p| p.look.clone()) else { panic!() };
    let stored = aims.iter().find(|a| a.light == third).expect("stored");
    assert!((stored.pan - (1.0 - 0.45)).abs() < 1e-4 && (stored.tilt - 0.7).abs() < 1e-4, "{stored:?}");
    harness.state_mut().rigging.desk = Desk::Play;
    harness.run_steps(2);
    assert_eq!(dimmer(&harness, movers[2]), None, "let go off Aim");
}

/// Show mode locks Aim: no head is lit alone or darkened mid-show.
#[test]
fn show_mode_locks_aim() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.show_mode = true;
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.desk = Desk::Aim;
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    assert!(engine::lock(&harness.state().rigging.held).is_empty());
    assert!(harness.query_by_label("Show mode is on").is_some());
}

/// Lights arrive grouped: a rig whose groups were never made has each kind's group once mended (as a
/// file is on load), and a new chase plays on the first of them.
#[test]
fn a_rig_without_groups_gets_its_kinds_and_a_new_chase_plays_on_one() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = Rig { groups: Vec::new(), chases: Vec::new(), moves: Vec::new(), presets: Vec::new(), pads: Vec::new(), ..desk_rig() };
        setup.rig.mend();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().rigging.desk = Desk::Build;
    harness.run_steps(3);
    harness.get_by_label("New").click();
    harness.run_steps(2);
    harness.get_by_label("Chase").click();
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let names: Vec<&str> = rig.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["All pars", "All bars", "All movers", "All fog"]);
    assert_eq!(rig.chases[0].group, rig.groups[0].id);
}

/// Draw group: a line drawn right to left across three pars picks them right to left; G makes them a
/// group in that order, which the chip under them offered (board EasyRig).
#[test]
fn a_line_drawn_right_to_left_groups_right_to_left() {
    let mut harness = whole_app(crate::Workspace::Lights);
    let mut rig = Rig::default();
    let par = output::library().into_iter().find(|d| d.key == "generic/rgb").unwrap();
    add::add_lights(&mut rig, &par, &par.modes[0].name.clone(), add::How::One, 3, 1, (1, 1), None);
    for (fixture, x) in rig.fixtures.iter_mut().zip([0.2, 0.5, 0.8]) {
        fixture.sample = Sample::Point([x, 0.5]);
    }
    rig.mend();
    let ids: Vec<u32> = rig.fixtures.iter().map(|f| f.id).collect();
    with_rig(&mut harness, rig);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().rigging.drawing = true;
    harness.run_steps(3);
    let area = harness.state().rigging.drawn;
    let at = |x: f32, y: f32| area.min + Vec2::new(x * area.width(), y * area.height());
    let (from, to) = (at(0.95, 0.5), at(0.05, 0.5));
    harness.event(egui::Event::PointerMoved(from));
    crate::ui_tests::press(&harness, from, true, Modifiers::NONE);
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(egui::Event::PointerMoved(from + (to - from) * (step as f32 / 6.0)));
        harness.run_steps(1);
    }
    crate::ui_tests::press(&harness, to, false, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(harness.state().rigging.picked, vec![2, 1, 0], "crossed right to left");
    assert!(harness.query_by_label("Group these").is_some(), "the chip offers it");
    harness.key_press(Key::G);
    harness.run_steps(2);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let made = rig.groups.iter().find(|g| g.kind.is_none()).expect("a new group");
    assert_eq!(made.lights, vec![ids[2], ids[1], ids[0]]);
}

/// Put on a pad is a menu of the row's pads: a free one takes the item; the inspector's list then
/// names that pad.
#[test]
fn put_on_a_pad_picks_the_pad() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    {
        let rigging = &mut harness.state_mut().rigging;
        (rigging.desk, rigging.building.picked) = (Desk::Build, Some(build::Item::Preset(9010)));
    }
    harness.run_steps(3);
    harness.get_by_label("Put on a pad").click();
    harness.run_steps(2);
    harness.get_by_label("Pad 4").click();
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    assert!(rig.pads.iter().any(|p| p.row == PadRow::Colour && p.slot == 3 && p.does == Does::Preset(9010)), "{:?}", rig.pads);
    assert!(harness.query_by_label("Colour, pad 4").is_some(), "the list names it");
}

/// A move's point aimed on its field is a draft until Update writes it into the point's position preset.
#[test]
fn update_keeps_a_move_point_s_aim() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_rig(&mut harness, board_move_rig());
    harness.set_size(Vec2::new(1440.0, 900.0));
    {
        let rigging = &mut harness.state_mut().rigging;
        (rigging.desk, rigging.building.picked, rigging.building.point) = (Desk::Build, Some(build::Item::Move(9030)), 1);
    }
    harness.run_steps(3);
    let light = engine::lock(&harness.state().setup).rig.group(9003).unwrap().lights[0];
    harness.state_mut().rigging.building.draft = vec![Aim { light, pan: 0.3, tilt: 0.6 }];
    harness.run_steps(2);
    harness.get_by_label("Update Crowd left").click();
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let Some(Look::Position { aims, .. }) = rig.preset(9101).map(|p| &p.look) else { panic!("Crowd left") };
    assert!(aims.iter().any(|a| a.light == light && a.pan == 0.3), "{aims:?}");
    assert!(harness.state().rigging.building.draft.is_empty());
}

/// An aim moved in a position preset is held on the head until Store writes it into the preset (one
/// undo step); aims never stored let go of the heads once Build is left.
#[test]
fn store_keeps_the_aims_and_leaving_lets_go() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    let third = engine::lock(&harness.state().setup).rig.fixtures[7].id;
    {
        let rigging = &mut harness.state_mut().rigging;
        (rigging.desk, rigging.building.picked) = (Desk::Build, Some(build::Item::Preset(9011)));
    }
    harness.run_steps(3);
    harness.state_mut().rigging.building.draft = vec![Aim { light: third, pan: 0.2, tilt: 0.3 }];
    harness.run_steps(2);
    assert!(harness.query_by_label("Mover 3 has no aim here yet. Aim it, then store.").is_none(), "its draft counts as aimed");
    harness.get_by_label("Store").click();
    harness.run_steps(3);
    let setup = engine::lock(&harness.state().setup).clone();
    let Some(Look::Position { aims, .. }) = setup.rig.preset(9011).map(|p| &p.look) else { panic!("the preset") };
    assert!(aims.iter().any(|a| a.light == third && a.pan == 0.2), "{aims:?}");
    assert!(harness.state().rigging.building.draft.is_empty());
    // a draft left unstored goes with Build
    harness.state_mut().rigging.building.draft = vec![Aim { light: third, pan: 0.9, tilt: 0.3 }];
    engine::lock(&harness.state().rigging.held).push(output::Held { light: 7, feature: Feature::Pan, value: 0.9 });
    harness.state_mut().rigging.desk = Desk::Rig;
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.held).is_empty(), "the head is let go");
}

/// A pad clicked in Play live goes on (waiting for its bar), changes no setup (no undo step), a second
/// click stops it; with nothing in the reach a colour pad does nothing and says why.
#[test]
fn pads_play_without_an_undo_step_and_the_reach_can_refuse() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().rigging.desk = Desk::Play;
    harness.run_steps(3);
    let before = engine::lock(&harness.state().setup).clone();
    harness.get_by_label("Deep red, pad").click();
    harness.run_steps(2);
    let ids = engine::lock(&harness.state().rigging.pads).ids();
    assert_eq!(ids, [9041]);
    assert!(std::sync::Arc::ptr_eq(&before, &engine::lock(&harness.state().setup)), "a press is no edit");
    harness.get_by_label("Deep red, pad").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.pads).ids().is_empty());
    engine::lock(&harness.state().rigging.pads).reach = output::Reach::Groups(vec![]);
    harness.get_by_label("Deep red, pad").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.pads).ids().is_empty(), "nowhere to go");
    // the show's live state mirrors the pads, for the autosave
    engine::lock(&harness.state().rigging.pads).reach = output::Reach::All;
    harness.get_by_label("Crowd sweep, pad").click();
    harness.run_steps(3);
    assert_eq!(engine::lock(&harness.state().show).lights_on, [engine::LightsOn { pad: 9044, lights: Vec::new() }]);
}

/// Desk controls round-trip through their number; a mapped pad presses once per press (a held input
/// doesn't repeat), lights its controller pad while on, and a fader sets a group's level and the Speed.
#[test]
fn a_controller_plays_pads_and_masters() {
    use crate::controls::DeskControl;
    for control in [
        DeskControl::Pad { row: 0, slot: 0 },
        DeskControl::Pad { row: 5, slot: 79 },
        DeskControl::Reach(None),
        DeskControl::Reach(Some(3)),
        DeskControl::Level(2),
        DeskControl::Speed,
        DeskControl::Size,
        DeskControl::ReleaseAll,
    ] {
        assert_eq!(DeskControl::of(control.code()), Some(control));
    }
    let mut app = crate::test_app(crate::Workspace::Perform);
    {
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = desk_rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    let moves = DeskControl::Pad { row: 3, slot: 0 }.code();
    app.desk_control(moves, 1.0);
    app.desk_control(moves, 1.0);
    assert_eq!(engine::lock(&app.rigging.pads).ids(), [9044], "a held input presses once");
    assert_eq!(app.desk_shown(moves), Some(1.0));
    app.desk_control(moves, 0.0);
    app.desk_control(moves, 1.0);
    assert!(engine::lock(&app.rigging.pads).ids().is_empty(), "a second press stops it");
    assert_eq!(app.desk_shown(moves), Some(0.0));
    assert_eq!(app.desk_shown(DeskControl::Pad { row: 3, slot: 7 }.code()), None, "nothing there");
    app.desk_control(DeskControl::Level(0).code(), 0.25);
    assert_eq!(engine::lock(&app.rigging.pads).level(9001), 0.25);
    app.desk_control(DeskControl::Speed.code(), 0.75);
    assert!((engine::lock(&app.rigging.pads).speed - 2.0).abs() < 1e-4);
    // the target names itself for Control's list
    let target = crate::controls::Target::Lights(LightsControl::Desk(moves));
    assert_eq!(target.label(&engine::Show::demo()), "Lights › pad moves 1");
}

/// A Launchpad plugged in with pads in the rig asks once; Lay it on maps its grid to the pads, and it is
/// never asked again.
#[test]
fn a_known_controller_asks_once_and_lays_on() {
    let mut harness = whole_app(crate::Workspace::Perform);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().midi_inputs = vec!["LPX MIDI".into()];
    // a dialog's first frame is egui's sizing pass
    harness.run_steps(4);
    assert!(harness.state().layout_offer.is_some(), "the question is asked");
    harness.get_by_label("Lay it on").click();
    harness.run_steps(3);
    let app = harness.state();
    let desk = app.mappings.iter().filter(|m| matches!(m.target, crate::controls::Target::Lights(LightsControl::Desk(_)))).count();
    assert_eq!(desk, crate::controls::layouts::Layout::Launchpad.mappings().len());
    assert!(app.prefs.layouts_asked.is_empty(), "Lay it on is kept by the mappings, not as an answer");
    assert!(app.layout_offer.is_none());
    harness.run_steps(2);
    assert!(harness.state().layout_offer.is_none(), "not asked again while its mappings are there");
    // its mappings lost unsaved (a quit before Save): the question comes back
    harness.state_mut().mappings.retain(|m| !matches!(m.target, crate::controls::Target::Lights(LightsControl::Desk(_))));
    harness.run_steps(4);
    assert!(harness.state().layout_offer.is_some(), "offered again");
    harness.get_by_label("Not now").click();
    harness.run_steps(3);
    assert_eq!(harness.state().prefs.layouts_asked, ["LPX MIDI"]);
    harness.run_steps(2);
    assert!(harness.state().layout_offer.is_none(), "Not now is never asked again");
}

/// A setup opened with lights but no desk is offered the last venue's: Bring them takes its chases,
/// moves and pads by group name, positions left to focus again.
#[test]
fn a_new_venue_brings_the_last_venues_desk() {
    let mut harness = whole_app(crate::Workspace::Lights);
    harness.set_size(Vec2::new(1440.0, 900.0));
    {
        let app = harness.state_mut();
        let old = desk_rig();
        let mut venue = desk_rig();
        (venue.chases, venue.moves, venue.pads) = (Vec::new(), Vec::new(), Vec::new());
        venue.presets.clear();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = venue;
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.venue_offer = Some((old, "club-west.json".into()));
    }
    harness.run_steps(4);
    harness.get_by_label("Bring them").click();
    harness.run_steps(3);
    let setup = engine::lock(&harness.state().setup).clone();
    assert_eq!((setup.rig.chases.len(), setup.rig.moves.len(), setup.rig.pads.len()), (1, 1, 7));
    assert!(setup.rig.presets.iter().all(|p| !matches!(&p.look, Look::Position { aims, .. } if !aims.is_empty())), "focus again");
    assert!(harness.state().venue_offer.is_none());
}

/// Show mode locks Build (its edits are refused) while Play live still plays.
#[test]
fn show_mode_locks_build_and_play_live_plays() {
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    harness.set_size(Vec2::new(1440.0, 900.0));
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.show_mode = true;
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.desk = Desk::Play;
    }
    harness.run_steps(3);
    harness.get_by_label("Crowd sweep, pad").click();
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().rigging.pads).ids(), [9044], "playing is not editing");
    // Build is dimmed, but its views' segment still leads out of it
    harness.state_mut().rigging.desk = Desk::Build;
    harness.run_steps(3);
    harness.get_by_label("Play live").click();
    harness.run_steps(2);
    assert_eq!(harness.state().rigging.desk, Desk::Play);
}

/// The count going back (Tap without Auto starts it at 0) takes the pads with it: a chase that played
/// for 20 beats still plays, rather than waiting for a start 20 beats ahead.
#[test]
fn a_beat_that_goes_back_keeps_the_pads_playing() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    {
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = desk_rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    let mut show = engine::Show::demo();
    app.lights_tend(&mut show, 20.0);
    let setup = engine::lock(&app.setup).clone();
    engine::lock(&app.rigging.pads).press(&setup.rig, 9045, 4.0);
    app.lights_tend(&mut show, 20.5);
    app.lights_tend(&mut show, 0.5);
    let start = engine::lock(&app.rigging.pads).on[0].start;
    assert!((start - -16.0).abs() < 1e-4, "{start}");
    // a hold pad the pointer held goes when Play live is not shown
    engine::lock(&app.rigging.pads).press(&setup.rig, 9046, 0.5);
    app.rigging.building.held.push(9046);
    app.lights_tend(&mut show, 0.6);
    assert!(!engine::lock(&app.rigging.pads).ids().contains(&9046));
}

/// Each view of the desk, wide and narrow, for holding against the boards.
#[test]
#[ignore = "writes pictures; FRAKTVLIZER_SHOT=<dir>"]
fn render_the_lights_desk() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Lights);
    with_desk(&mut harness);
    let shoot = |harness: &mut egui_kittest::Harness<'_, crate::App>, name: &str| {
        harness.run_steps(4);
        harness.render().expect("a GPU").save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    };
    harness.set_size(Vec2::new(1440.0, 900.0));
    shoot(&mut harness, "desk-rig");
    harness.state_mut().rigging.desk = Desk::Aim;
    shoot(&mut harness, "desk-aim");
    let names = ["none", "colour", "position", "beam", "chase", "move"];
    for (item, name) in ITEMS.into_iter().zip(names) {
        harness.state_mut().rigging.desk = Desk::Build;
        harness.state_mut().rigging.building.picked = item;
        shoot(&mut harness, &format!("desk-build-{name}"));
    }
    harness.state_mut().rigging.desk = Desk::Play;
    shoot(&mut harness, "desk-play");
    // the Move board's state, its second point picked, and a shape with no points on All lights
    with_rig(&mut harness, board_move_rig());
    {
        let rigging = &mut harness.state_mut().rigging;
        (rigging.desk, rigging.building.picked, rigging.building.point) = (Desk::Build, Some(build::Item::Move(9030)), 1);
    }
    let first = engine::lock(&harness.state().setup).rig.group(9003).map(|g| g.lights[0]);
    harness.state_mut().rigging.building.aim_light = first;
    shoot(&mut harness, "desk-build-move-board");
    let mut shape = desk_rig();
    shape.moves[0] = Move { shape: output::MoveShape::Ballyhoo, points: Vec::new(), ..shape.moves[0].clone() };
    with_rig(&mut harness, shape);
    shoot(&mut harness, "desk-build-move-shape");
    with_desk(&mut harness);
    harness.set_size(Vec2::new(720.0, 1500.0));
    for (item, name) in ITEMS.into_iter().zip(names) {
        harness.state_mut().rigging.desk = Desk::Build;
        harness.state_mut().rigging.building.picked = item;
        shoot(&mut harness, &format!("desk-build-{name}-720"));
    }
    harness.state_mut().rigging.desk = Desk::Play;
    shoot(&mut harness, "desk-play-720");
}
