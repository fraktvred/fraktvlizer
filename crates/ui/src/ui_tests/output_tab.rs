//! The Output workspace: corners, slices, polygons, points.

use super::*;

#[test]
fn output_corners_drag_and_snap_nudge_type_and_respect_locks_and_show_mode() {
    let mut harness = output_app();
    // drag the top right corner of Left near the screen's top edge: it snaps onto it
    let corner = harness.get_by_label("Corner 2").rect().center();
    let edge_y = harness.get_by_label("Corner 2").rect().center().y
        - (0.2 - 0.003) * (harness.get_by_label("Corner 3").rect().center().y - corner.y) / 0.4;
    drag(&mut harness, corner, Pos2::new(corner.x, edge_y) - corner, Modifiers::NONE);
    harness.run_steps(2);
    let top = setup(&harness).screens[0].slices[0].corners[1];
    assert!(top[1].abs() < 1e-6, "snapped to the top edge: {top:?}");
    // the arrows nudge the picked point by an output pixel, and the readout says so
    harness.key_press(Key::ArrowRight);
    harness.run_steps(2);
    let nudged = setup(&harness).screens[0].slices[0].corners[1];
    assert!((nudged[0] - top[0] - 1.0 / 1920.0).abs() < 1e-6);
    assert_eq!(harness.state().out.nudged.as_deref(), Some("1"));
    // ↵ opens the field for the exact position
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!(harness.state().out.typing_point.is_some());
    harness.key_press(Key::Escape);
    harness.run_steps(2);

    // a locked slice has no handles; Show mode stops every change
    std::sync::Arc::make_mut(&mut harness.state().setup.lock().unwrap()).screens[0].slices[0].locked = true;
    harness.run_steps(2);
    assert!(harness.query_by_label("Corner 2").is_none(), "no handles on a locked slice");
    std::sync::Arc::make_mut(&mut harness.state().setup.lock().unwrap()).screens[0].slices[0].locked = false;
    std::sync::Arc::make_mut(&mut harness.state().setup.lock().unwrap()).show_mode = true;
    harness.run_steps(2);
    let before = setup(&harness);
    harness.key_press(Key::ArrowLeft);
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens, before.screens, "Show mode: nothing moves");
}

/// A corner on the screen's corner, dragged slowly (a steady mouse: a pixel or two a frame, less
/// than the snap distance each time): it gets away from the edges it snaps to and stays under the
/// pointer. It moved by each frame's movement before, so every frame snapped it back (user, 2026-11-14).
#[test]
fn a_slow_drag_leaves_a_snap_and_keeps_the_point_under_the_pointer() {
    let mut harness = output_app();
    std::sync::Arc::make_mut(&mut harness.state_mut().setup.lock().unwrap()).screens[0].slices[0].corners[0] = [0.0, 0.0];
    harness.run_steps(2);
    let from = harness.get_by_label("Corner 1").rect().center();
    // grabbed 3 px off its centre, then moved 1.5 px a frame for 40 frames
    let grab = from + Vec2::new(3.0, 2.0);
    harness.event(Event::PointerMoved(grab));
    press(&harness, grab, true, Modifiers::NONE);
    let mut pointer = grab;
    for _ in 0..40 {
        pointer += Vec2::new(1.5, 1.5);
        harness.event(Event::PointerMoved(pointer));
        harness.run_steps(1);
    }
    // a handle is laid out where its point was before the frame moved it
    harness.run_steps(1);
    let held = harness.get_by_label("Corner 1").rect().center();
    press(&harness, pointer, false, Modifiers::NONE);
    harness.run_steps(2);
    let corner = setup(&harness).screens[0].slices[0].corners[0];
    assert!(corner[0] > 0.01 && corner[1] > 0.01, "left the screen's corner: {corner:?}");
    assert!((held - (pointer - Vec2::new(3.0, 2.0))).length() < 0.5, "the point stays under the pointer: {held:?} for {pointer:?}");
}

/// A corner dragged past the canvas's edge: the drag goes on, the point stays in sight at the
/// edge while the view scrolls under it, and it follows the pointer back in (it used to stick there
/// until the button was let go; user, 2026-11-14). Letting go undoes the scrolling.
#[test]
fn a_point_dragged_past_the_canvas_edge_scrolls_the_view_and_keeps_its_drag() {
    let mut harness = output_app();
    let from = harness.get_by_label("Corner 2").rect().center();
    let pan = harness.state().out.view.pan;
    press(&harness, from, true, Modifiers::NONE);
    let mut pointer = from;
    for _ in 0..20 {
        pointer.x += 60.0;
        harness.event(Event::PointerMoved(pointer));
        harness.run_steps(1);
    }
    // held out there: the view scrolls until the point is as far as it can go
    harness.run_steps(30);
    let further = setup(&harness).screens[0].slices[0].corners[1];
    assert!(further[0] > 1.4, "carried out to the reach limit: {further:?}");
    assert_ne!(harness.state().out.view.pan, pan, "the view scrolled");
    // back inside: still dragged, under the pointer again
    let back = from + Vec2::new(-40.0, 30.0);
    harness.event(Event::PointerMoved(back));
    harness.run_steps(2);
    assert!((harness.get_by_label("Corner 2").rect().center() - back).length() < 0.5, "still dragged after leaving the canvas");
    press(&harness, back, false, Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(harness.state().out.view.pan, pan, "the scrolling is undone when the drag ends");
    assert!(further[0] <= 1.0 + 0.5 + 1e-6, "within reach");
}

/// Delete in the list's row menus, on the first row: the rows after it are what the loop went on
/// to read, past the end of the list, which aborted the app.
#[test]
fn output_deletes_a_slice_and_a_screen_from_their_row_menus() {
    let mut harness = output_app();
    std::sync::Arc::make_mut(&mut harness.state_mut().setup.lock().unwrap()).screens.push(output::Screen::new("Second"));
    harness.run_steps(2);
    harness.get_by_label("Left, slice").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].slices.iter().map(|slice| slice.name.clone()).collect::<Vec<_>>(), ["Right"]);
    harness.get_by_label("Screen Screen 1").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete screen").click();
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens.iter().map(|screen| screen.name.clone()).collect::<Vec<_>>(), ["Second"]);
}

/// V0: a screen's row menu › Send to › NDI makes it a Send screen at the default size, its
/// properties show that size, and a reason it can't send stands under them and in the status bar.
#[test]
fn a_screen_sent_to_ndi_shows_its_size_and_why_it_isnt_sending() {
    let mut harness = output_app();
    harness.get_by_label("Screen Screen 1").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Send to").hover();
    harness.run_steps(2);
    harness.get_by_label("NDI").click();
    harness.run_steps(2);
    let send = setup(&harness).screens[0].send.clone();
    assert_eq!(send, Some(output::SendTo::new("NDI", (1920, 1080))));
    assert!(!setup(&harness).screens[0].off && setup(&harness).screens[0].display.is_none());
    // as the render thread says it (the app copies it each frame)
    engine::lock(&harness.state().preview).send_problems = vec![Some("NDI isn't built yet".into())];
    harness.run_steps(2);
    // its Width beside the composition's
    assert!(harness.get_all_by_label("Width").count() >= 2);
    let _ = harness.get_by_label("NDI isn't built yet");
    // Window takes it back to a window
    harness.get_by_label("Screen Screen 1").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Send to").hover();
    harness.run_steps(2);
    harness.get_by_label("Window").click();
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].send, None);
}

#[test]
fn output_box_selects_aligns_groups_and_edits_on_output() {
    let mut harness = output_app();
    // a box from empty space across both slices
    let canvas_corner = harness.get_by_label("Corner 1").rect().center();
    let start = Pos2::new(canvas_corner.x - 30.0, canvas_corner.y - 30.0);
    let end = harness.get_by_label("Corner 1").rect().center() + Vec2::new(500.0, 260.0);
    drag(&mut harness, start, end - start, Modifiers::NONE);
    assert_eq!(harness.state().out.slices_picked.len(), 2, "both slices in the box");
    harness.get_by_label("top").click();
    harness.run_steps(2);
    let aligned = setup(&harness);
    assert!((aligned.screens[0].slices[0].corners[0][1] - aligned.screens[0].slices[1].corners[0][1]).abs() < 1e-6, "tops lined up");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run_steps(2);
    assert!(setup(&harness).screens[0].slices.iter().all(|s| s.group.as_deref() == Some("Group 1")));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::E);
    harness.run_steps(2);
    assert!(harness.state().out.editing.lock().unwrap().all);
    assert!(harness.query_by_label("EDITING ON OUTPUT").is_some(), "the top bar says the audience sees it");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().out.editing.lock().unwrap().all, "Esc hides it");
}

#[test]
fn output_draws_a_polygon_slice_curves_its_point_and_takes_a_shape_and_a_warp_preset() {
    let mut harness = output_app();
    // canvas positions from screen fractions, by the corners of Left (0.1, 0.2) and (0.4, 0.6)
    let (c1, c3) = (harness.get_by_label("Corner 1").rect().center(), harness.get_by_label("Corner 3").rect().center());
    let at = move |x: f32, y: f32| Pos2::new(c1.x + (x - 0.1) * (c3.x - c1.x) / 0.3, c1.y + (y - 0.2) * (c3.y - c1.y) / 0.4);
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Polygon…").click();
    harness.run_steps(2);
    for (x, y) in [(0.5, 0.75), (0.8, 0.75), (0.65, 0.95)] {
        click(&mut harness, at(x, y));
        harness.run_steps(2);
    }
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let drawn = setup(&harness).screens[0].slices[2].clone();
    assert!((drawn.corners[0][0] - 0.5).abs() < 0.01 && (drawn.corners[2][1] - 0.95).abs() < 0.01, "{:?}", drawn.corners);
    assert_eq!(drawn.shape.name(), "Triangle");
    // its first point: right-click › Make curve
    let point = harness.get_by_label("Shape point 1").rect().center();
    harness.event(Event::PointerMoved(point));
    harness.event(Event::PointerButton { pos: point, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    harness.event(Event::PointerButton { pos: point, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    harness.get_by_label("Make curve").click();
    harness.run_steps(2);
    assert!(matches!(&setup(&harness).screens[0].slices[2].shape, output::Shape::Polygon { curved, .. } if *curved == [0]));
    // the Shape picker makes it an ellipse; the Preset picker bends it like a cylinder
    harness.get_by_label("Shape: Polygon").click();
    harness.run_steps(2);
    harness.get_by_label("Ellipse").click();
    harness.run_steps(2);
    harness.get_by_label("Preset: Flat").click();
    harness.run_steps(2);
    harness.get_by_label("Cylinder, bulging").click();
    harness.run_steps(2);
    let shaped = &setup(&harness).screens[0].slices[2];
    assert_eq!((shaped.shape.clone(), shaped.mesh.columns), (output::Shape::Ellipse, 4));
}

/// Deleting a deck with clips on the output asks first; Cancel keeps it, Delete deck removes it.
/// With `FRAKTVLIZER_SHOT=path` it also saves the question as a picture.
#[test]
fn deleting_a_deck_on_the_output_asks_first() {
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let mut shared = harness.state_mut().show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        for (at, layer) in show.layers.iter_mut().enumerate() {
            layer.playing = layer.clips.iter().position(Option::is_some).filter(|_| at != 2);
        }
        crate::structure::add_deck(show); // deck 1's clips are now held
    }
    harness.state_mut().deleting_deck = Some(0);
    harness.run_steps(3);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.get_by_label("Cancel").click();
    harness.run_steps(3);
    assert_eq!(harness.state().show.lock().unwrap().decks.len(), 2, "Cancel keeps the deck");
    harness.state_mut().deleting_deck = Some(0);
    harness.run_steps(3);
    harness.get_by_label("Delete deck").click();
    harness.run_steps(3);
    let show = harness.state().show.lock().unwrap().clone();
    assert_eq!(show.decks.len(), 1);
    assert!(show.layers.iter().all(|layer| layer.live().is_none()), "its clips stopped");
}

/// ⇧-click picks more points of a slice and they move together with the one dragged or nudged;
/// an ⌥-drag box picks the points inside it.
#[test]
fn output_points_picked_together_move_together() {
    let mut harness = output_app();
    let corner = |harness: &Harness<crate::App>, n: usize| harness.get_by_label(&format!("Corner {n}")).rect().center();
    let corners = |harness: &Harness<crate::App>| setup(harness).screens[0].slices[0].corners;
    let start = corners(&harness);
    let two = corner(&harness, 2);
    click(&mut harness, two);
    harness.run_steps(2);
    let one = corner(&harness, 1);
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.event(Event::PointerMoved(one));
    press(&harness, one, true, Modifiers::SHIFT);
    press(&harness, one, false, Modifiers::SHIFT);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
    assert_eq!(harness.state().out.points_also.len(), 1, "two points picked");
    // dragging corner 2 takes corner 1 along by as much; the bottom corners stay
    drag(&mut harness, two, Vec2::new(-30.0, 20.0), Modifiers::NONE);
    let moved = corners(&harness);
    let by = [moved[1][0] - start[1][0], moved[1][1] - start[1][1]];
    assert!(by[0] < -0.005 && by[1] > 0.005, "corner 2 moved: {by:?}");
    for k in 0..2 {
        assert!((moved[0][k] - start[0][k] - by[k]).abs() < 1e-5, "corner 1 followed: {:?} from {:?}", moved[0], start[0]);
    }
    assert_eq!((moved[2], moved[3]), (start[2], start[3]));
    // an ⌥-drag box around the bottom edge picks corners 3 and 4; the arrows nudge both
    let (three, four) = (corner(&harness, 3), corner(&harness, 4));
    drag(&mut harness, four + Vec2::new(-25.0, -12.0), three + Vec2::new(25.0, 12.0) - (four + Vec2::new(-25.0, -12.0)), Modifiers::ALT);
    let picked: Vec<_> = harness.state().out.point.into_iter().chain(harness.state().out.points_also.iter().copied()).collect();
    assert_eq!(picked.len(), 2, "{picked:?}");
    harness.key_press(Key::ArrowRight);
    harness.run_steps(2);
    let nudged = corners(&harness);
    for k in [2, 3] {
        assert!((nudged[k][0] - moved[k][0] - 1.0 / 1920.0).abs() < 1e-6, "corner {} nudged", k + 1);
    }
    assert_eq!((nudged[0], nudged[1]), (moved[0], moved[1]));
}

/// On the default slice (the whole screen, so empty canvas is only its margin): a plain box from
/// the margin picks the corner it holds, a ⇧-click with frames between press and release adds
/// another, and both move together.
#[test]
fn a_plain_box_picks_points_and_shift_click_adds_on_the_default_slice() {
    let mut harness = whole_app(crate::Workspace::Output);
    harness.run_steps(3);
    let corner = |harness: &Harness<crate::App>, n: usize| harness.get_by_label(&format!("Corner {n}")).rect().center();
    let picked = |harness: &Harness<crate::App>| {
        let out = &harness.state().out;
        out.point.into_iter().chain(out.points_also.iter().copied()).map(|(_, _, point)| point).collect::<Vec<_>>()
    };
    let one = corner(&harness, 1);
    drag(&mut harness, one - Vec2::new(14.0, 14.0), Vec2::new(28.0, 28.0), Modifiers::NONE);
    assert_eq!(picked(&harness), vec![crate::mapping::Point::Corner(0)]);
    let two = corner(&harness, 2);
    harness.event(Event::PointerMoved(two));
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.run_steps(2);
    press(&harness, two, true, Modifiers::SHIFT);
    harness.run_steps(3);
    press(&harness, two, false, Modifiers::SHIFT);
    harness.run_steps(2);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
    assert_eq!(picked(&harness), vec![crate::mapping::Point::Corner(1), crate::mapping::Point::Corner(0)]);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    let corners = setup(&harness).screens[0].slices[0].corners;
    assert!((corners[0][1] - 1.0 / 1080.0).abs() < 1e-6 && (corners[1][1] - 1.0 / 1080.0).abs() < 1e-6, "{corners:?}");
    assert_eq!(corners[2], [1.0, 1.0]);
}

/// The output canvas with three points picked, one of them leading (ringed); for a look at how
/// picked points show. `FRAKTVLIZER_SHOT=out.png`.
#[test]
#[ignore]
fn render_picked_points() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = output_app();
    {
        use crate::mapping::{Picked, Point};
        let state = harness.state_mut();
        let mut shared = state.setup.lock().unwrap();
        std::sync::Arc::make_mut(&mut shared).screens[0].slices[0].mesh.resize(2, 2);
        drop(shared);
        state.out.picked = Picked::Slice(0);
        state.out.point = Some((0, Picked::Slice(0), Point::Corner(1)));
        state.out.points_also = vec![(0, Picked::Slice(0), Point::Corner(0)), (0, Picked::Slice(0), Point::Mesh(1, 0))];
    }
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// Add › Mask puts the default square on the picked screen; its point dragged on the canvas moves
/// in the setup, and Invert in the properties and in the row's menu flips it.
#[test]
fn a_mask_added_moves_its_point_and_inverts() {
    let mut harness = output_app();
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Mask").click();
    harness.run_steps(2);
    let masks = setup(&harness).screens[0].masks.clone();
    assert_eq!(masks.len(), 1);
    assert_eq!((masks[0].name.as_str(), &masks[0].points, masks[0].invert), ("Mask 1", &output::Mask::default().points, false));
    // canvas pixels per screen fraction, from points 1 (0.4, 0.4) and 3 (0.6, 0.6)
    let (one, three) = (harness.get_by_label("Mask point 1").rect().center(), harness.get_by_label("Mask point 3").rect().center());
    let scale = (three - one) / 0.2;
    drag(&mut harness, one, Vec2::new(-0.1 * scale.x, 0.05 * scale.y), Modifiers::NONE);
    let points = setup(&harness).screens[0].masks[0].points.clone();
    assert!((points[0][0] - 0.3).abs() < 0.01 && (points[0][1] - 0.45).abs() < 0.01, "point 1 moved: {points:?}");
    assert_eq!(points[1..], output::Mask::default().points[1..], "the other points stay");
    harness.get_by_label("Invert").click();
    harness.run_steps(2);
    assert!(setup(&harness).screens[0].masks[0].invert, "Invert in the properties");
    harness.get_by_label("Mask Mask 1").click_secondary();
    harness.run_steps(2);
    harness.get_all_by_label("Invert").last().unwrap().click();
    harness.run_steps(2);
    assert!(!setup(&harness).screens[0].masks[0].invert, "Invert in the row's menu flips it back");
}

/// Delete mask in the mask row's menu takes it off the screen; one ⌘Z brings it back as it was.
#[test]
fn a_mask_deleted_from_its_row_menu_comes_back_with_undo() {
    let mut harness = output_app();
    harness.get_by_label("Add").click();
    harness.run_steps(2);
    harness.get_by_label("Mask").click();
    harness.run_steps(2);
    let mask = setup(&harness).screens[0].masks[0].clone();
    harness.get_by_label("Mask Mask 1").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Delete mask").click();
    harness.run_steps(2);
    assert!(setup(&harness).screens[0].masks.is_empty());
    assert_eq!(harness.state().out.picked, crate::mapping::Picked::Slice(0), "the pick leaves the deleted mask");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].masks, vec![mask]);
}

/// Type into a value box: click, wait past the double-click time, select all, type, ↵.
fn type_value(harness: &mut Harness<crate::App>, at: Pos2, text: &str) {
    click(harness, at);
    harness.run_steps(10);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text(text.into()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
}

/// The picked slice's Edge blend section (folded at first) edits its blend widths and gamma, and
/// the Colour section its brightness: each typed value reaches the setup, on that slice only.
#[test]
fn edge_blend_and_colour_typed_in_the_properties_reach_the_setup() {
    let mut harness = output_app();
    for section in ["Edge blend", "Colour"] {
        harness.get_by_label(section).click();
        harness.run_steps(2);
    }
    // Right, Bottom and Gamma name only the blend's boxes; the list's rows read "Right, slice"
    let right = harness.get_by_label("Right").rect().center();
    type_value(&mut harness, right, "0.2");
    let bottom = harness.get_by_label("Bottom").rect().center();
    type_value(&mut harness, bottom, "0.1");
    let gamma = harness.get_by_label("Gamma").rect().center();
    type_value(&mut harness, gamma, "2.2");
    let brightness = harness.get_by_label("Brightness").rect().center();
    type_value(&mut harness, brightness, "0.8");
    let slices = setup(&harness).screens[0].slices.clone();
    assert_eq!(slices[0].blend, [0.0, 0.0, 0.2, 0.1]);
    assert!((slices[0].gamma - 2.2).abs() < 1e-6, "gamma {}", slices[0].gamma);
    assert!((slices[0].brightness - 0.8).abs() < 1e-6, "brightness {}", slices[0].brightness);
    assert_eq!(
        (slices[1].blend, slices[1].gamma, slices[1].brightness),
        (output::Slice::default().blend, output::Slice::default().gamma, 1.0)
    );
}

/// Rename in a slice's row menu and in a screen's: the typed name reaches the setup when ↵ ends
/// it, and one ⌘Z takes each back. (The list has no reordering of slices or masks to test.)
#[test]
fn renaming_a_slice_and_a_screen_is_one_undo_step_each() {
    let mut harness = output_app();
    harness.get_by_label("Left, slice").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Stage left".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(setup(&harness).screens[0].slices[0].name, "Stage left");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].slices[0].name, "Left", "one ⌘Z takes the whole rename back");

    harness.get_by_label("Screen Screen 1").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    harness.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(Event::Text("Main wall".into()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(setup(&harness).screens[0].name, "Main wall");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(setup(&harness).screens[0].name, "Screen 1", "one ⌘Z takes the whole rename back");
    assert_eq!(setup(&harness).screens[0].slices[0].name, "Left");
}

/// A narrow toolbar leaves out its last controls first (`toolbar::Toolbar`): with the middle column
/// at its least (1100 wide) Output's keeps Show mode, the only way to lock the setup, and Identify.
#[test]
fn the_output_toolbar_keeps_show_mode_where_it_narrows() {
    let mut harness = whole_app(crate::Workspace::Output);
    harness.set_size(Vec2::new(1100.0, 800.0));
    harness.run_steps(4);
    for name in ["Show mode", "Identify", "Fit"] {
        assert!(harness.query_by_label(name).is_some_and(|node| node.rect().right() <= 1100.0), "{name} left the toolbar");
    }
}
