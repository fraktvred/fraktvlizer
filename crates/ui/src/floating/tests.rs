//! The floating windows' sums: where the picture lands, which edge resizes, snapping, and where a
//! window lands when its display goes.
use super::*;

fn close(a: Rect, b: Rect) -> bool {
    (a.min - b.min).length() < 1e-3 && (a.max - b.max).length() < 1e-3
}

fn rect(left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height))
}

#[test]
fn fit_shows_the_whole_picture_with_bars() {
    let window = rect(0.0, 0.0, 800.0, 800.0);
    let (picture, uv) = placed(window, 16.0 / 9.0, Scale::Fit);
    assert!(close(picture, Rect::from_center_size(Pos2::new(400.0, 400.0), Vec2::new(800.0, 450.0))));
    assert!(close(uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
}

#[test]
fn fill_covers_the_window_and_cuts_the_sides() {
    let window = rect(0.0, 0.0, 900.0, 900.0);
    let (picture, uv) = placed(window, 16.0 / 9.0, Scale::Fill);
    assert!(close(picture, window));
    // a square window shows 9/16 of the picture's width, centred, all its height
    assert!(close(uv, Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(9.0 / 16.0, 1.0))));
    // a wide strip: the picture at the window's width is 900 tall, of which 400 show
    let (_, uv) = placed(rect(0.0, 0.0, 1600.0, 400.0), 16.0 / 9.0, Scale::Fill);
    assert!(close(uv, Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(1.0, 4.0 / 9.0))));
}

#[test]
fn the_edges_and_corners_resize() {
    let size = Vec2::new(400.0, 300.0);
    assert!(matches!(edge(Pos2::new(2.0, 2.0), size), Some(ResizeDirection::NorthWest)));
    assert!(matches!(edge(Pos2::new(398.0, 150.0), size), Some(ResizeDirection::East)));
    assert!(matches!(edge(Pos2::new(200.0, 298.0), size), Some(ResizeDirection::South)));
    assert!(edge(Pos2::new(200.0, 150.0), size).is_none());
}

#[test]
fn a_moved_window_snaps_whole_to_the_nearest_edge() {
    let display = rect(1440.0, 0.0, 1920.0, 1080.0);
    let was = rect(1600.0, 200.0, 640.0, 360.0);
    // dropped 10 from the display's left edge and 12 under its top: both pull it in
    let moved = rect(1450.0, 12.0, 640.0, 360.0);
    assert!(close(snapped(moved, was, display, &[], SNAP_REACH), rect(1440.0, 0.0, 640.0, 360.0)));
    // beside another window: its left edge meets the other's right, size kept
    let other = rect(1440.0, 0.0, 960.0, 540.0);
    let beside = rect(2408.0, 300.0, 640.0, 360.0);
    assert!(close(snapped(beside, was, display, &[other], SNAP_REACH), rect(2400.0, 300.0, 640.0, 360.0)));
    // nothing near: it stays
    let free = rect(1700.0, 300.0, 640.0, 360.0);
    assert!(close(snapped(free, was, display, &[], SNAP_REACH), free));
}

#[test]
fn a_resized_window_snaps_only_the_edges_that_moved() {
    let display = rect(0.0, 0.0, 1920.0, 1080.0);
    let was = rect(100.0, 100.0, 640.0, 360.0);
    // the right edge dragged to 950, near the display's middle at 960; the left stays at 100
    let resized = rect(100.0, 100.0, 850.0, 360.0);
    assert!(close(snapped(resized, was, display, &[], SNAP_REACH), Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(960.0, 460.0))));
}

#[test]
fn a_window_from_a_gone_display_lands_inside_the_control_windows() {
    let laptop = rect(0.0, 0.0, 1512.0, 982.0);
    // a 1920 × 1080 window from the projector shrinks to fit, keeping its shape
    let landed = refuge(Vec2::new(1920.0, 1080.0), laptop, 0);
    assert!(laptop.contains_rect(landed));
    assert!((landed.width() / landed.height() - 16.0 / 9.0).abs() < 1e-3);
    // the next one steps on, so it doesn't hide the first
    assert_ne!(refuge(Vec2::new(640.0, 360.0), laptop, 1).min, refuge(Vec2::new(640.0, 360.0), laptop, 0).min);
}

#[test]
fn the_display_at_a_point_is_the_one_holding_it_else_the_nearest() {
    let place = |name: &str, left: f32| output::DisplayPlace { name: name.into(), min: [left, 0.0], size: [1000.0, 800.0], main: false };
    let displays = [place("Laptop", 0.0), place("Projector", 1000.0)];
    assert_eq!(display_at(&displays, Pos2::new(1500.0, 400.0)).map(|display| display.name.as_str()), Some("Projector"));
    // off every display (a window half off the desktop): the nearest
    assert_eq!(display_at(&displays, Pos2::new(-50.0, 400.0)).map(|display| display.name.as_str()), Some("Laptop"));
}

#[test]
fn a_caption_let_go_outside_the_control_window_opens_there() {
    let place = |name: &str, left: f32| output::DisplayPlace { name: name.into(), min: [left, 0.0], size: [1000.0, 800.0], main: false };
    let displays = [place("Laptop", 0.0), place("Projector", 1000.0)];
    // the control window fills the laptop, at 1 unit a point
    let inside = rect(0.0, 0.0, 1000.0, 800.0);
    assert!(dropped_home(Pos2::new(500.0, 400.0), inside, 1.0, &displays).is_none(), "let go inside it: nothing opens");
    // let go 500 points past its right edge: on the projector, the strip's middle under the pointer
    let home = dropped_home(Pos2::new(1500.0, 300.0), inside, 1.0, &displays).expect("outside");
    assert_eq!(home.display, "Projector");
    assert_eq!(home.at, [500.0 - NEW_SIZE.x / 2.0, 300.0 - STRIP / 2.0]);
    assert_eq!(home.size, [NEW_SIZE.x, NEW_SIZE.y]);
    // two units a point (Windows at 200 %): the point and the size scale, the display is found in units
    let home = dropped_home(Pos2::new(600.0, 100.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)), 2.0, &displays).unwrap();
    assert_eq!(home.display, "Projector");
    assert_eq!(home.size, [NEW_SIZE.x * 2.0, NEW_SIZE.y * 2.0]);
}

#[test]
fn a_window_held_over_its_own_monitor_docks() {
    let places = [(View::Program, rect(800.0, 100.0, 300.0, 170.0)), (View::Preview, rect(490.0, 100.0, 300.0, 170.0))];
    assert!(docks(Pos2::new(900.0, 150.0), View::Program, &places));
    // over the other monitor, or beside both: it stays a window
    assert!(!docks(Pos2::new(600.0, 150.0), View::Program, &places));
    assert!(!docks(Pos2::new(900.0, 400.0), View::Program, &places));
}

#[test]
fn the_safe_frame_is_nine_tenths_of_the_picture_centred() {
    let frame = safe_frame(rect(0.0, 0.0, 1000.0, 500.0));
    assert!(close(frame, rect(50.0, 25.0, 900.0, 450.0)));
}

#[test]
fn a_kept_window_reads_back_and_mends() {
    let kept = Kept {
        view: View::Preview,
        scale: Scale::Fill,
        on_top: false,
        full: true,
        safe: true,
        home: Some(Home { display: "DELL U2720Q".into(), at: [12.0, 40.0], size: [960.0, 540.0] }),
    };
    let text = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Kept>(&text).unwrap(), kept);
    // settings written before Safe area still load, with it off
    let older = r#"{"view":"Program","scale":"Fit","on_top":true,"full":false,"home":null}"#;
    assert!(!serde_json::from_str::<Kept>(older).unwrap().safe);
    let mut broken = Home { display: "x".into(), at: [f32::NAN, 3.0], size: [f32::INFINITY, 2.0] };
    broken.mend();
    assert!(broken.at.iter().chain(&broken.size).all(|value| value.is_finite()));
    assert!(broken.size.iter().all(|side| *side >= 160.0));
}
