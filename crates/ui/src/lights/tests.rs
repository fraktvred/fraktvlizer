//! The Lights tab: live controls, the rig edits behind the canvas, and the tab driven whole.
use super::*;
use crate::controls::Target;
use crate::ui_tests::{press, whole_app};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use output::LightLine;

/// ⇧B darkens the lights and only them; a second press brings them back. Full white is held.
#[test]
fn lights_dark_flips_and_full_white_is_held() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    app.lights_control(LightsControl::Dark, 1.0);
    assert!(engine::lock(&app.lights).dark);
    app.lights_control(LightsControl::Dark, 0.0);
    assert!(engine::lock(&app.lights).dark, "letting go of the key changes nothing");
    app.lights_control(LightsControl::Dark, 1.0);
    assert!(!engine::lock(&app.lights).dark);
    app.lights_control(LightsControl::FullWhite, 1.0);
    assert!(engine::lock(&app.lights).full_white);
    app.lights_control(LightsControl::FullWhite, 0.0);
    assert!(!engine::lock(&app.lights).full_white);
    let mut show = engine::Show::demo();
    Target::Lights(LightsControl::Master).apply(0.4, &mut show, &mut control::Tempo::default(), 0.0);
    assert_eq!(show.master.lights, 0.4);
    assert!(crate::controls::BUILTINS.iter().any(|(_, key, target)| *key == "Shift+B" && *target == Target::Lights(LightsControl::Dark)));
}

/// A send the network refused turns the DMX lamp red and its hover text says what failed; the next
/// send that works clears it.
#[test]
fn a_send_error_turns_the_lamp_red() {
    let app = crate::test_app(crate::Workspace::Perform);
    let (show, setup) = (engine::Show::demo(), Setup { rig: rig(), ..Setup::default() });
    assert_eq!(app.lights_lamp(&show, &setup), Some(focus()));
    engine::lock(&app.rigging.dmx).error = Some("Art-Net to 2.0.0.1: Network is unreachable".into());
    assert_eq!(app.lights_lamp(&show, &setup), Some(RED));
    assert!(app.dmx_trouble().is_some_and(|t| t.contains("Network is unreachable")));
    engine::lock(&app.rigging.dmx).error = None;
    assert_eq!(app.lights_lamp(&show, &setup), Some(focus()));
}

/// Two moving heads from the library, the first picked.
fn movers() -> Rig {
    let mut rig = Rig::default();
    let head = output::library().into_iter().find(|d| d.kind == LightKind::Mover).expect("a built-in moving head");
    let mode = head.modes[0].name.clone();
    add::add_lights(&mut rig, &head, &mode, add::How::One, 2, 1, (1, 1), None);
    rig
}

/// A moving head's Features lay out at 1440 and 720; a mapped input holds a feature until its chip lets
/// go; Test limits lights a chip and ends when the tab is left; the driver dropdown's words set drivers.
#[test]
fn features_map_hold_and_test_limits_ends_off_the_tab() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = movers();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.picked = vec![0];
    }
    // tall enough at 1440 that the inspector's Hung and limits is on screen for the clicks
    for (width, height) in [(720.0, 1600.0), (1440.0, 900.0), (1440.0, 1800.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(3);
    }
    assert!(harness.query_by_label_contains("Pan, driven by").is_some(), "the Features list shows pan");
    assert!(harness.query_by_label("Pan, Fixed").is_some(), "the section under the list is headed by its feature");
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let pan = features::listed(rig.mode_of(&rig.fixtures[0]).unwrap().1).iter().position(|f| *f == Feature::Pan).unwrap();
    harness.state_mut().light_feature(0, pan, 0.8);
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().rigging.held).len(), 1);
    harness.get_by_label("LIGHTS HELD").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.held).is_empty(), "the chip lets go");
    harness.get_by_label("Test limits").click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU").save(std::path::Path::new(&dir).join("features.png")).unwrap();
    }
    assert_eq!(engine::lock(&harness.state().lights).test_limits, Some(0));
    assert!(harness.query_by_label("TEST LIMITS").is_some());
    harness.state_mut().workspace = crate::Workspace::Perform;
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().lights).test_limits, None, "leaving the tab ends it");
    let mut fixture = rig.fixtures[0].clone();
    features::set_driver(&mut fixture, &Feature::Gobo, "Fixed", 0.2);
    assert_eq!(fixture.drivers[0].driver, output::Driver::Fixed(0.2), "Fixed starts at home");
    features::set_driver(&mut fixture, &Feature::Gobo, "Modulator", 0.2);
    assert!(matches!(fixture.drivers[0].driver, output::Driver::Modulator(_)) && fixture.drivers.len() == 1);
    features::set_driver(&mut fixture, &Feature::Dimmer, "Fixed", 1.0);
    features::set_driver(&mut fixture, &Feature::Dimmer, "Picture", 1.0);
    assert!(fixture.drivers.iter().all(|d| d.feature != Feature::Dimmer), "Picture is a new light's: no driver of its own");
}

/// The bridge row opens the Bridge view at 1440 and 720: Chase sets the Test and its chip, leaving the
/// tab ends it; Sync flash ends when a light is picked; Full white needs two clicks; Find nodes asks.
/// With FRAKTVLIZER_SHOT set it writes `bridge-<width>.png` there.
#[test]
fn the_bridge_view_tests_flashes_and_finds_nodes() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        setup.rig.bridges = vec![output::Bridge::default()];
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.picked = vec![4];
    }
    harness.set_size(Vec2::new(1440.0, 1400.0));
    harness.run_steps(3);
    harness.get_by_label("Art-Net, bridge").click();
    harness.run_steps(3);
    assert_eq!((harness.state().rigging.bridge, harness.state().rigging.picked.len()), (Some(0), 0));
    for (width, height) in [(720.0, 2200.0), (1440.0, 1400.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(3);
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            harness.render().expect("a GPU").save(std::path::Path::new(&dir).join(format!("bridge-{width}.png"))).unwrap();
        }
    }
    harness.get_by_label("Chase lights").click();
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().lights).test, Some(output::LightTest::Chase));
    assert!(harness.query_by_label("LIGHT TEST").is_some());
    harness.get_by_label("Full white").click();
    harness.run_steps(2);
    assert!(!engine::lock(&harness.state().lights).full_white, "one click only arms it");
    harness.get_by_label("Again: full white").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().lights).full_white);
    harness.get_by_label("Find nodes").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().rigging.dmx).find, "the next send polls");
    harness.get_by_label("Sync flash").click();
    harness.run_steps(2);
    assert!(output::SYNC_FLASH.load(std::sync::atomic::Ordering::Relaxed));
    harness.get_by_label("sACN").click();
    harness.run_steps(2);
    let bridge = engine::lock(&harness.state().setup).rig.bridges[0].clone();
    assert_eq!((bridge.protocol, bridge.universes[0].port), (output::Protocol::Sacn, 1), "sACN names universe 1 by its number");
    assert!(harness.query_by_label_contains("Priority").is_some());
    harness.get_by_label("USB").click();
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().setup).rig.bridges[0].protocol, output::Protocol::Usb);
    assert!(harness.query_by_label_contains("Interface").is_some(), "USB asks for its interface");
    harness.state_mut().rigging.picked = vec![0];
    harness.run_steps(2);
    assert!(!output::SYNC_FLASH.load(std::sync::atomic::Ordering::Relaxed), "picking a light leaves the bridge and ends it");
    harness.state_mut().workspace = crate::Workspace::Perform;
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().lights).test, None, "leaving the tab ends the Test");
}

/// Control with DMX in on lays out at 1440 and 720 with its row and the desk panel. With
/// FRAKTVLIZER_SHOT set it writes `dmx-in-<width>.png` there.
#[test]
fn control_shows_dmx_in() {
    let mut harness = whole_app(crate::Workspace::Control);
    harness.state_mut().dmx_in = Some(control::DeskPort::ArtNet(1));
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Nothing from a desk on Art-Net 0:0:1").is_some());
    {
        let app = harness.state_mut();
        let mut channels = [0u8; 512];
        channels[..7].copy_from_slice(&[255, 180, 0, 60, 40, 255, 200]);
        engine::lock(&app.rigging.dmx).desk = Some((channels, [2, 0, 0, 50]));
        app.mappings.push(crate::controls::Mapping::new(Some(control::Source::Dmx { channel: 2 }), Target::Crossfader));
    }
    for (width, height) in [(720.0, 1300.0), (1440.0, 900.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(3);
        assert!(harness.query_by_label_contains("Violet: mapped").is_some(), "the desk shows at {width}");
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            harness.render().expect("a GPU").save(std::path::Path::new(&dir).join(format!("dmx-in-{width}.png"))).unwrap();
        }
    }
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig.bridges = vec![output::Bridge { universes: vec![output::Universe { number: 1, port: 1 }], ..output::Bridge::default() }];
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Not listening: 0:0:1 is taken").is_some(), "a bridge's port is refused, however it was set");
    assert_eq!(harness.state().dmx_listening, None);
    // D1: an sACN desk shows its winning priority
    {
        let app = harness.state_mut();
        app.dmx_in = Some(control::DeskPort::Sacn { sacn: 9 });
        engine::lock(&app.rigging.dmx).desk_priority = Some(150);
    }
    harness.run_steps(3);
    // a readout beside the desk's address, said as "Priority: 150"
    assert!(harness.query_by_label_contains("Priority: 150").is_some(), "the winning priority shows");
}

/// The other way round (Decided 11): the Bridge view refuses an Art-Net universe on the port a desk
/// sends to, saying why and naming a free port; an sACN bridge never reaches that port.
#[test]
fn the_bridge_view_refuses_the_desks_port() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        app.dmx_in = Some(control::DeskPort::ArtNet(1));
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        setup.rig.bridges = vec![output::Bridge { universes: vec![output::Universe { number: 1, port: 1 }], ..output::Bridge::default() }];
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.bridge = Some(0);
    }
    harness.set_size(Vec2::new(1440.0, 1400.0));
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("0:0:1 is taken: a desk sends there").is_some(), "the desk's port is refused");
    assert!(harness.query_by_label_contains("0:0:0 is free").is_some(), "a free port is named");
    harness.get_by_label("sACN").click();
    harness.run_steps(3);
    assert_eq!(engine::lock(&harness.state().setup).rig.bridges[0].universes[0].port, 1, "sACN universe 1, the desk's Art-Net number");
    assert!(harness.query_by_label_contains("a desk sends there").is_none(), "sACN goes to UDP 5568, never the desk's port");
}

/// With a rig the top bar counts the DMX lamp, so at 1440 nothing on its right covers the Launch picker
/// (2026-11-21: it read "Nov" under the "…" button); where there is no room it goes into "…" whole.
#[test]
fn the_dmx_lamp_leaves_launch_its_room() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    assert!(harness.query_by_label("DMX lights").is_some(), "the lamp shows with a rig");
    let Some(launch) = harness.query_by_label_contains("Launch:").map(|node| node.rect()) else { return };
    for rect in ["More", "DMX lights"].into_iter().filter_map(|label| harness.query_by_label(label).map(|node| node.rect())) {
        assert!(launch.right() <= rect.left(), "{launch:?} is under {rect:?}");
    }
}

/// A mover's pan at its home byte (128, the nearest to the middle) reads 0°, not +1°.
#[test]
fn pan_at_home_reads_zero_degrees() {
    let head = output::library().into_iter().find(|d| d.kind == LightKind::Mover).unwrap();
    let pan = head.modes[0].channels.iter().find(|c| c.feature == Feature::Pan).unwrap();
    assert_eq!(features::reading(&head, pan, 128.0 / 255.0), "0°");
    assert_eq!(features::reading(&head, pan, 1.0), format!("{:.0}°", head.pan_degrees.unwrap() / 2.0));
}

/// The grid shows the rows up to the last light and one more; a whole universe at most.
#[test]
fn the_grid_shows_the_rows_in_use() {
    let mut rig = rig();
    assert_eq!(grid::rows_shown(&rig, 1), 2, "12 channels: their row and one more");
    assert_eq!(grid::rows_shown(&rig, 2), 1, "an empty universe: one row");
    rig.fixtures[0].address = 510;
    assert_eq!(grid::rows_shown(&rig, 1), 16);
}

/// A line of four pars across the top, a lone par and one that clashes with the line's last.
fn rig() -> Rig {
    let mut rig = Rig::default();
    let rgb = output::library().into_iter().find(|d| d.key == "generic/rgb").unwrap();
    add::add_lights(&mut rig, &rgb, "3 ch", add::How::One, 5, 1, (1, 1), None);
    for fixture in &mut rig.fixtures[..4] {
        fixture.line = Some(1);
    }
    rig.lines.push(LightLine { id: 1, from: [0.1, 0.2], to: [0.9, 0.2] });
    rig.fixtures[4].sample = Sample::Point([0.5, 0.7]);
    rig.fixtures[4].address = 10; // the line's last is 10 to 12
    rig.mend();
    rig
}

#[test]
fn moving_part_of_a_line_takes_it_out_and_the_whole_line_moves_by_its_ends() {
    let mut rig = rig();
    shift_picked(&mut rig, &[0, 1, 2, 3], [0.0, 0.1]);
    assert_eq!(rig.lines[0].from, [0.1, 0.3]);
    assert_eq!(rig.fixtures[3].sample.centre(), [0.9, 0.3]);
    shift_picked(&mut rig, &[1], [0.0, 0.1]);
    assert_eq!((rig.fixtures[1].line, rig.fixtures[0].line), (None, Some(1)));
    rig.mend();
    assert_eq!(rig.on_line(1), [0, 2, 3], "the rest stay a line, spaced again");
}

#[test]
fn copies_land_beside_at_free_addresses_and_a_whole_line_copies_as_a_line() {
    let mut rig = rig();
    let copies = duplicate(&mut rig, &[0, 1, 2, 3]);
    assert_eq!(copies, [5, 6, 7, 8]);
    assert!(rig.clashes().iter().all(|c| !c.fixtures.iter().any(|i| copies.contains(i))), "{:?}", rig.clashes());
    assert_eq!(rig.lines.len(), 2);
    assert_eq!(rig.on_line(rig.lines[1].id), copies);
    let part = duplicate(&mut rig.clone(), &[0, 1]);
    let mut copied = rig.clone();
    duplicate(&mut copied, &[0, 1]);
    assert!(part.iter().all(|i| copied.fixtures[*i].line.is_none()), "part of a line copies as lights placed by hand");
    // the lone par at 10 clashes with the line's last (10 to 12): the nearest room after it
    assert_eq!(clash_fix(&rig, 4), Some(rig.fixtures.iter().map(|f| f.address + 2).max().unwrap() + 1));
    rig.fixtures.truncate(5);
    rig.fixtures[3].address = 20;
    assert_eq!(clash_fix(&rig, 4), Some(10), "free where it is once the other moved");
    rig.fixtures[4].address = 19;
    assert_eq!(clash_fix(&rig, 4), Some(23), "the nearest room after, not the first in the universe");
}

/// Snap to nearest lands the first picked light on the nearest slice corner or other light, however
/// far, and a whole line moves with it.
#[test]
fn snap_to_nearest_lands_on_the_closest_target() {
    let mut rig = rig();
    let mut setup = Setup { screens: Vec::new(), ..Setup::default() };
    rig.fixtures[4].sample = Sample::Point([0.62, 0.3]);
    canvas::snap_to_nearest(&setup, &mut rig, &[4]);
    let ([x, y], [a, b]) = (rig.fixtures[4].sample.centre(), rig.fixtures[2].sample.centre());
    assert!((x - a).hypot(y - b) < 1e-5, "with no slices, the nearest other light: {x},{y} against {a},{b}");
    setup.screens = vec![output::Screen::new("Screen")];
    setup.screens[0].slices[0].input = [0.5, 0.5, 0.25, 0.25];
    rig.fixtures[4].sample = Sample::Point([0.52, 0.71]);
    canvas::snap_to_nearest(&setup, &mut rig, &[4]);
    assert_eq!(rig.fixtures[4].sample.centre(), [0.5, 0.75], "a slice input's corner");
    canvas::snap_to_nearest(&setup, &mut rig, &[0, 1, 2, 3]);
    assert_eq!(rig.on_line(1).len(), 4, "a whole line snaps whole");
    let before = rig.fixtures[0].sample.centre();
    canvas::snap_to_nearest(&setup, &mut rig, &[0]);
    assert_ne!(rig.fixtures[0].sample.centre(), before, "a line's end light is not held by its own line's end");
}

/// The tree's rows have right-click menus: a line duplicates as a whole, a light is removed alone.
#[test]
fn tree_rows_have_a_right_click_menu() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Line, line of lights").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Duplicate").click();
    harness.run_steps(2);
    assert_eq!(engine::lock(&harness.state().setup).rig.fixtures.len(), 9, "the line's four were copied");
    let lone = engine::lock(&harness.state().setup).rig.fixtures[4].name.clone();
    harness.get_by_label(&format!("{lone}, light")).click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Remove from rig").click();
    harness.run_steps(2);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    assert!(rig.fixtures.len() == 8 && rig.fixtures.iter().all(|f| f.name != lone), "only the lone light went");
}

/// Tab reaches each light on the canvas: focusing one picks that light alone and the arrows nudge it.
/// A slice group gets its own row in the tree, whose click picks its lights.
#[test]
fn single_lights_are_reached_by_keyboard_and_groups_show_in_the_tree() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        setup.rig.fixtures[4].group = Some("Left wall".into());
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    for width in [720.0, 1440.0] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(3);
    }
    let rig = engine::lock(&harness.state().setup).rig.clone();
    let label = format!("{}, {}", rig.fixtures[1].name, address(1, rig.fixtures[1].address));
    harness.get_by_label(&label).focus();
    harness.run_steps(2);
    assert_eq!(harness.state().rigging.picked, [1], "focus picks the one light, not its line");
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    let moved = engine::lock(&harness.state().setup).rig.clone();
    assert!(moved.fixtures[1].sample.centre()[1] > 0.2 && moved.fixtures[1].line.is_none(), "the arrow nudged it out of its line");
    assert!(harness.query_by_label(&label).is_some_and(|n| n.is_focused()), "the arrow kept the focus on the light");
    harness.get_by_label("Left wall, group").click();
    harness.run_steps(2);
    assert_eq!(harness.state().rigging.picked, [4]);
}

/// Add lights: a line of 8 bars of 72 channels starts at the first free address, runs one after
/// another, never splits a light across universes, lands on one line, and the dialog says so.
#[test]
fn added_lights_run_on_and_spill_into_the_next_universe_whole() {
    let mut rig = rig();
    let bar = output::library().into_iter().find(|d| d.key == "generic/pixel-bar-16").or_else(|| Some(output::pixel_bar(16))).unwrap();
    let mode = bar.modes[0].name.clone();
    // something already in universe 2, which the spill must start after
    let rgb = output::library().into_iter().find(|d| d.key == "generic/rgb").unwrap();
    add::add_lights(&mut rig, &rgb, "3 ch", add::How::One, 1, 1, (2, 1), None);
    let first = add::after_the_last(&rig, 1);
    let added = add::add_lights(&mut rig, &bar, &mode, add::How::Line, 12, 1, (1, first), None);
    assert_eq!(added.len(), 12);
    let places: Vec<(u16, u16)> = added.iter().map(|i| (rig.fixtures[*i].universe, rig.fixtures[*i].address)).collect();
    assert_eq!(places[0], (1, first));
    assert!(places.iter().all(|(_, a)| a + 48 - 1 <= 512), "no light runs past 512: {places:?}");
    assert!(places.iter().any(|(u, _)| *u == 2), "the rest start universe 2: {places:?}");
    let line = rig.fixtures[added[0]].line.expect("a Line is a line of lights");
    assert_eq!(rig.on_line(line), added);
    assert!(rig.clashes().iter().all(|c| !c.fixtures.iter().any(|i| added.contains(i))), "{:?}", rig.clashes());
    assert!(places.contains(&(2, 4)), "the spill starts after universe 2's light: {places:?}");
    // with lights at 1.001 and 1.010 four more go after the last, not into the gap
    let mut gaps = Rig::default();
    add::add_lights(&mut gaps, &rgb, "3 ch", add::How::One, 1, 1, (1, 1), None);
    add::add_lights(&mut gaps, &rgb, "3 ch", add::How::One, 1, 1, (1, 10), None);
    let after = add::after_the_last(&gaps, 1);
    let four = add::add_lights(&mut gaps, &rgb, "3 ch", add::How::One, 4, 1, (1, after), None);
    assert_eq!(four.iter().map(|i| gaps.fixtures[*i].address).collect::<Vec<_>>(), [13, 16, 19, 22]);
    assert!(gaps.clashes().is_empty());
    // a grid of 6 in 2 rows is two lines of 3
    let grid = add::add_lights(&mut rig, &bar, &mode, add::How::Grid, 6, 2, (3, 1), None);
    let lines: Vec<Option<u32>> = grid.iter().map(|i| rig.fixtures[*i].line).collect();
    assert_eq!((lines[0], lines[2] == lines[0], lines[3] != lines[0]), (lines[0], true, true));
}

/// Add lights, opened from the tree strip's Add menu: RGB, Line and Add put eight lights on one line,
/// picked together, in one undo step. With FRAKTVLIZER_SHOT set, the open menu and the open dialog are
/// written to `add-menu.png` and `add-lights.png` there.
#[test]
fn add_lights_puts_a_line_of_eight_on_the_picture_picked() {
    let mut harness = whole_app(crate::Workspace::Lights);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(std::path::Path::new(&dir).join("add-menu.png")).unwrap();
    }
    harness.get_by_label("Lights…").click();
    harness.run_steps(2);
    harness.get_by_label("RGB").click();
    harness.run_steps(2);
    harness.get_by_label("Line").click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(std::path::Path::new(&dir).join("add-lights.png")).unwrap();
    }
    harness.get_by_label("Add 8 lights").click();
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    assert_eq!(rig.fixtures.len(), 8);
    assert_eq!(harness.state().rigging.picked.len(), 8, "the new lights arrive picked together");
    assert_eq!(rig.on_line(rig.fixtures[0].line.unwrap()).len(), 8);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().setup).rig.fixtures.is_empty(), "one ⌘Z takes them all back");
}

/// Going back to another maker lets go of the fixture picked: its modes leave the Mode column and it
/// can't be added unseen (user, 2026-11-24: Lightboks' modes stayed under Generic).
#[test]
fn another_maker_lets_go_of_the_fixture_picked() {
    let mut harness = whole_app(crate::Workspace::Lights);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Lights…").click();
    harness.run_steps(2);
    harness.get_by_label("Boks Remote").click();
    harness.run_steps(2);
    harness.get_by_label("Lightboks").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Simple · 5 ch").is_some(), "the Lightboks' modes are listed");
    harness.get_by_label("Generic").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Simple · 5 ch").is_none(), "no modes of a fixture no longer listed");
    harness.get_by_label("Add 1 light").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().setup).rig.fixtures.is_empty(), "nothing picked to add");
}

/// The Own fixture editor refuses what the sender couldn't use, and Done writes the definition into
/// the rig: in place of its key, lights following a renamed mode, a deleted mode's lights on the first.
#[test]
fn an_own_fixture_is_checked_and_kept_in_the_rig() {
    let mut rig = rig();
    let mut own = own::Own::new(&rig);
    assert_eq!(own::problem(&own.definition).as_deref(), Some("Mode 1 has no channels yet."));
    let channel = |feature, fine, home| output::Channel { feature, cell: 0, fine, home, slots: Vec::new() };
    let problem_with = |own: &mut own::Own, added: output::Channel| {
        own.definition.modes[0].channels.push(added);
        own::problem(&own.definition)
    };
    assert!(problem_with(&mut own, channel(Feature::Dimmer, true, 0)).unwrap().contains("no channel is Dimmer itself"));
    assert_eq!(problem_with(&mut own, channel(Feature::Dimmer, false, 0)), None);
    assert!(problem_with(&mut own, channel(Feature::Dimmer, false, 0)).unwrap().contains("twice"));
    own.definition.modes[0].channels.pop();
    let flashing = output::Slot { from: 10, to: 255, name: "Strobe".into(), colour: None, hz: Some([1.0, 20.0]) };
    problem_with(&mut own, output::Channel { slots: vec![flashing], ..channel(Feature::Strobe, false, 20) });
    assert!(own::problem(&own.definition).unwrap().contains("flash at rest"));
    own.definition.modes[0].channels[2].home = 0;
    assert_eq!(own::problem(&own.definition), None);
    own.definition.modes[0].channels[2].slots[0].hz = Some([0.0, 0.0]);
    assert!(own::problem(&own.definition).unwrap().contains("how fast"), "0 Hz would never be capped");
    own.definition.modes[0].channels[2].slots[0].hz = Some([1.0, 20.0]);
    own::keep(&mut rig, &own);
    let key = own.definition.key.clone();
    assert!(rig.definitions.iter().any(|d| d.key == key), "kept without a light");
    assert_ne!(own::Own::new(&rig).definition.key, key, "the next one gets a key of its own");
    let rgb = output::library().into_iter().find(|d| d.key == "generic/rgb").unwrap();
    let kept = rig.definitions.iter().find(|d| d.key == key).unwrap().clone();
    add::add_lights(&mut rig, &kept, "Mode 1", add::How::One, 2, 1, (4, 1), None);
    add::add_lights(&mut rig, &rgb, "3 ch", add::How::One, 1, 1, (4, 20), None);
    let mut edit = own::Own::edit(&kept);
    edit.definition.modes[0].name = "Basic".into();
    own::keep(&mut rig, &edit);
    let modes: Vec<&str> = rig.fixtures.iter().filter(|f| f.definition == key).map(|f| f.mode.as_str()).collect();
    assert_eq!(modes, ["Basic", "Basic"]);
    assert_eq!(rig.definitions.iter().filter(|d| d.key == key).count(), 1, "replaced, not added");
    assert!(rig.fixtures.iter().any(|f| f.definition == "generic/rgb" && f.mode == "3 ch"), "other lights stay");
}

/// An own bar or panel writes its Per pixel channels out for every pixel, where the first stands,
/// pixel by pixel or channel by channel, and reading it back gives the one pixel the editor showed.
#[test]
fn an_own_panel_writes_out_its_pixels_and_reads_back_as_one() {
    let rig = rig();
    let mut own = own::Own::new(&rig);
    own.definition.kind = LightKind::Panel;
    own.definition.grid = Some(output::Grid { snake: true, ..output::Grid::plain(3, 2) });
    let channel = |feature, cell| output::Channel { feature, cell, fine: false, home: 0, slots: Vec::new() };
    own.definition.modes[0].channels = vec![channel(Feature::Dimmer, 0), channel(Feature::Red, 1), channel(Feature::Green, 1)];
    assert_eq!(own.problem(), None);
    let kept = own.kept();
    let laid: Vec<(Feature, u16)> = kept.modes[0].channels.iter().map(|c| (c.feature.clone(), c.cell)).collect();
    assert_eq!(laid.len(), 13);
    assert_eq!(&laid[..5], [(Feature::Dimmer, 0), (Feature::Red, 0), (Feature::Green, 0), (Feature::Red, 1), (Feature::Green, 1)]);
    own.per_channel = true;
    let reds: Vec<u16> = own.kept().modes[0].channels.iter().skip(1).take(6).map(|c| c.cell).collect();
    assert_eq!(reds, [0, 1, 2, 3, 4, 5]);
    let back = own::Own::edit(&own.kept());
    assert_eq!((back.definition.modes[0].channels.clone(), back.per_channel), (own.definition.modes[0].channels.clone(), true));
    assert_eq!(back.kept(), own.kept());
    // the sampler places the wired pixels: the snake's fourth pixel is the second row's last
    let mut placed = Rig { definitions: vec![own.kept()], ..Rig::default() };
    placed.fixtures.push(output::Fixture {
        definition: own.definition.key.clone(),
        mode: "Mode 1".into(),
        sample: output::Sample::Area([0.0, 0.0, 0.3, 0.2]),
        ..output::Fixture::default()
    });
    let fourth = output::cells(&placed)[3].rect;
    assert!((fourth[0] - 0.2).abs() < 1e-5 && (fourth[1] - 0.1).abs() < 1e-5, "{fourth:?}");
    // a channel both each pixel's and the whole light's is refused, as is a panel with no pixel channels
    own.definition.modes[0].channels.insert(2, channel(Feature::Strobe, 0));
    assert!(own.problem().unwrap().contains("Strobe sits among the Per pixel channels"), "it would move");
    own.definition.modes[0].channels.remove(2);
    own.definition.modes[0].channels.push(channel(Feature::Red, 0));
    assert!(own.problem().unwrap().contains("both per pixel"));
    own.definition.modes[0].channels = vec![channel(Feature::Dimmer, 0)];
    assert!(own.problem().unwrap().contains("Per pixel"));
    // a par keeps no pixels
    own.definition.kind = LightKind::Par;
    assert_eq!(own.kept().grid, None);
}

/// Add lights › New own fixture…: three channels (Dimmer, Red, Green), Done picks it in Add lights,
/// one light is added, and the patch sheet lists it and saves as a PDF.
#[test]
fn an_own_fixture_made_in_the_editor_is_patched_and_on_the_sheet() {
    let mut harness = whole_app(crate::Workspace::Lights);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Lights…").click();
    harness.run_steps(2);
    harness.get_by_label("New own fixture…").click();
    // its first frame is egui's sizing pass, drawn unseen
    harness.run_steps(4);
    for n in 1..=3 {
        harness.get_by_label("+ Channel").click();
        harness.run_steps(2);
        assert_eq!(harness.get_all_by_label("Remove channel").count(), n);
    }
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    harness.get_by_label("Add 1 light").click();
    harness.run_steps(3);
    let rig = engine::lock(&harness.state().setup).rig.clone();
    assert_eq!(rig.fixtures.len(), 1);
    let (definition, mode) = rig.mode_of(&rig.fixtures[0]).expect("its definition is in the rig");
    assert_eq!((definition.name.as_str(), definition.maker.as_str()), ("Own fixture", ""));
    assert_eq!(mode.channels.iter().map(|c| c.feature.clone()).collect::<Vec<_>>(), [Feature::Dimmer, Feature::Red, Feature::Green]);
    let rows = sheet::rows(&rig);
    assert_eq!((rows[0].fixture.as_str(), rows[0].mode.as_str()), ("Own fixture", "Mode 1"));
    assert!(sheet::pdf(&rows, "own").starts_with(b"%PDF"));
}

/// Not a check: the Own fixture editor with a strobe that flashes, at 1440 and 720, written to
/// `own-fixture-<width>.png` in the folder FRAKTVLIZER_SHOT names.
#[test]
#[ignore]
fn render_the_own_fixture_editor() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Lights);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Lights…").click();
    harness.run_steps(2);
    harness.get_by_label("New own fixture…").click();
    harness.run_steps(4);
    for _ in 0..4 {
        harness.get_by_label("+ Channel").click();
        harness.run_steps(2);
    }
    harness.get_by_label("Feature: Blue").click();
    harness.run_steps(3);
    // the kind's Strobe comes first, the menu's last
    harness.get_all_by_label("Strobe").last().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("Flashes").click();
    harness.run_steps(2);
    for (width, height) in [(1440.0, 900.0), (720.0, 900.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(4);
        let path = std::path::Path::new(&dir).join(format!("own-fixture-{width}.png"));
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    // the same channels on a panel: its pixel rows and each channel's Per pixel
    harness.get_by_label("Panel").click();
    harness.run_steps(3);
    for (width, height) in [(1440.0, 900.0), (720.0, 900.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(4);
        let path = std::path::Path::new(&dir).join(format!("own-panel-{width}.png"));
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
}

/// Perform's dock gets a Lights row only with a rig, and it fits under Blackout at 1440 and 720; Dark
/// shows a LIGHTS DARK chip in the top bar, whose click turns it off; the DMX lamp opens the tab.
#[test]
fn the_lights_row_fits_the_dock_and_dark_shows_a_chip() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(2);
    assert!(harness.query_by_label("Dark").is_none() && harness.query_by_label("DMX lights").is_none(), "no rig, no row");
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    for (width, height) in [(1440.0, 900.0), (720.0, 1300.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(3);
        let dark = harness.get_by_label("Dark").rect();
        let blackout = harness.get_all_by_label("Blackout").map(|b| b.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        assert!(dark.top() >= blackout.bottom() && dark.bottom() <= height - 24.0, "{dark:?} under {blackout:?} at {width}");
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    harness.get_by_label("Dark").click();
    harness.run_steps(2);
    assert!(engine::lock(&harness.state().lights).dark);
    assert_eq!(harness.get_all_by_label("LIGHTS DARK").count(), 2, "the dock's button and the top bar's chip");
    let chip = harness.get_all_by_label("LIGHTS DARK").min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    chip.click();
    harness.run_steps(2);
    assert!(!engine::lock(&harness.state().lights).dark, "the chip turns Dark off");
    // a chip coming or going leaves the ids of the top bar's right side alone: egui finds what a click
    // hit by last frame's ids, so a click in the frame a chip came or went was lost (this test failed now
    // and then on that, 2026-11-22), Blackout's too
    use egui_kittest::kittest::NodeT;
    let ids = |harness: &Harness<crate::App>| {
        ["DMX lights", "Blackout"].map(|label| harness.get_all_by_label(label).map(|node| node.accesskit_node().id()).min())
    };
    let without = ids(&harness);
    engine::lock(&harness.state().lights).dark = true;
    harness.run_steps(2);
    assert_eq!(harness.get_all_by_label("LIGHTS DARK").count(), 2);
    assert_eq!(ids(&harness), without, "the LIGHTS DARK chip moved the ids after it");
    engine::lock(&harness.state().lights).dark = false;
    harness.run_steps(2);
    harness.get_by_label("DMX lights").click();
    harness.run_steps(2);
    assert_eq!(harness.state().workspace, crate::Workspace::Lights);
}

/// The idle page's words keep off the lights: the middle while it is clear, else another place on the
/// picture, else the middle again, said to be covered (it then gets a plate).
#[test]
fn the_idle_words_keep_off_the_lights() {
    let picture = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 675.0));
    let (words, free) = canvas::idle_spot(picture, &[]);
    assert!(free && (words.center() - picture.center()).length() < 10.0, "clear: the middle");
    let light = Rect::from_center_size(picture.center(), Vec2::splat(40.0));
    let (words, free) = canvas::idle_spot(picture, &[light]);
    assert!(free && !words.intersects(light) && picture.contains_rect(words), "a light in the middle moves them");
    let (_, free) = canvas::idle_spot(picture, &[picture]);
    assert!(!free, "a picture full of lights has no clear place");
}

/// The empty canvas (review card 5): with no lights it offers + Light, which opens Add lights; with
/// lights and nothing playing it says why they are dark and offers nothing to make. With
/// FRAKTVLIZER_SHOT set to a folder it writes both as `lights-empty.png` and `lights-idle.png`.
#[test]
fn the_empty_canvas_offers_a_light_and_the_idle_one_says_why() {
    let mut harness = whole_app(crate::Workspace::Lights);
    let shot = |harness: &mut Harness<'_, crate::App>, name: &str| {
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            harness.render().expect("a GPU to render with").save(std::path::Path::new(&dir).join(name)).unwrap();
        }
    };
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Nothing playing").is_none());
    shot(&mut harness, "lights-empty.png");
    harness.get_by_label_contains("+ Light").click();
    harness.run_steps(3);
    assert!(harness.state().rigging.adding.is_some(), "+ Light opens Add lights");
    {
        let app = harness.state_mut();
        app.rigging.adding = None;
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        // one light where the words would have gone
        setup.rig.fixtures[4].sample = Sample::Point([0.5, 0.45]);
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        let mut shared = app.show.lock().unwrap();
        for layer in &mut std::sync::Arc::make_mut(&mut shared).layers {
            layer.playing = None;
        }
    }
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Nothing playing").is_some(), "lights with nothing playing say so");
    assert!(harness.query_by_label_contains("+ Light").is_none(), "an idle canvas offers nothing to make");
    shot(&mut harness, "lights-idle.png");
}

/// Not a check: the tab with a rig and a light picked at 1440 × 900 and 720 × 1500 (stacked), written to
/// `lights-<width>.png` in the folder FRAKTVLIZER_SHOT names, to hold against the boards.
#[test]
#[ignore]
fn render_the_lights_tab() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        setup.rig.fixtures[2].sample = Sample::Line { from: [0.2, 0.6], to: [0.8, 0.6] };
        setup.rig.fixtures[2].line = None;
        setup.rig.fixtures[4].group = Some("Left wall".into());
        // a panel as an area and as a line, to see its pixels drawn where they sample
        let panel = output::from_ofl(include_str!("../../../output/tests/ofl/panel.json"), "Test").unwrap();
        for (n, sample) in
            [Sample::Area([0.6, 0.35, 0.24, 0.16]), Sample::Line { from: [0.15, 0.85], to: [0.45, 0.85] }].into_iter().enumerate()
        {
            add::add_lights(&mut setup.rig, &panel, "Rows", add::How::One, 1, 1, (2, 1 + 20 * n as u16), None);
            setup.rig.fixtures.last_mut().unwrap().sample = sample;
        }
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
        app.rigging.picked = vec![4];
    }
    for (width, height) in [(1440.0, 900.0), (720.0, 1500.0)] {
        harness.set_size(Vec2::new(width, height));
        harness.run_steps(4);
        let path = std::path::Path::new(&dir).join(format!("lights-{width}.png"));
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(2);
    harness.get_by_label("Patch sheet").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Save CSV").is_some(), "the sheet opens");
    harness.render().expect("a GPU to render with").save(std::path::Path::new(&dir).join("patch-sheet.png")).unwrap();
}

/// The tab with a rig at 1440 and 720: it lays out, a click on a line picks the line, a drag moves it
/// as one undo step, and ⌘Z puts it back.
#[test]
fn a_drag_on_the_canvas_is_one_undo_step() {
    let mut harness = whole_app(crate::Workspace::Lights);
    {
        let app = harness.state_mut();
        let mut setup = (**engine::lock(&app.setup)).clone();
        setup.rig = rig();
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    for width in [720.0, 1440.0] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(3);
    }
    let setup = |harness: &Harness<crate::App>| (**engine::lock(&harness.state().setup)).clone();
    let area = harness.state().rigging.drawn;
    let at = |p: [f32; 2]| area.min + Vec2::new(p[0] * area.width(), p[1] * area.height());
    let start = at(setup(&harness).rig.fixtures[1].sample.centre());
    harness.event(egui::Event::PointerMoved(start));
    press(&harness, start, true, Modifiers::NONE);
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(egui::Event::PointerMoved(start + Vec2::new(0.0, 15.0 * step as f32)));
        harness.run_steps(1);
    }
    press(&harness, start + Vec2::new(0.0, 90.0), false, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(harness.state().rigging.picked, [1, 0, 2, 3], "the line, the light grabbed first");
    let moved = setup(&harness).rig;
    assert!(moved.lines[0].from[1] > 0.25, "the line moved down: {:?}", moved.lines[0]);
    assert_eq!(moved.on_line(1).len(), 4, "a whole line stays a line");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(setup(&harness).rig.lines[0].from, [0.1, 0.2], "one ⌘Z takes the whole drag back");
}
