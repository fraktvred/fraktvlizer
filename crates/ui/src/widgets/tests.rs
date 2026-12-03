use super::*;

#[test]
fn a_label_gives_way_to_a_value_that_would_run_over_it() {
    assert!(room_for_label(30.0, 30.0, 200.0));
    assert!(!room_for_label(30.0, 100.0, 140.0), "the Mirror node's Axis and Left onto right");
    assert!(room_for_label(30.0, 100.0, 156.0), "exactly fits");
}

#[test]
fn a_value_box_fills_from_its_default_inside_the_range_else_from_the_start() {
    let mut value = 0.7;
    assert_eq!(Value::new("X", &mut value, 0.0..=1.0).default(0.5).fill_origin(), 0.5, "a default inside the range");
    assert_eq!(Value::new("Opacity", &mut value, 0.0..=1.0).default(1.0).fill_origin(), 0.0, "a default at the end");
    assert_eq!(Value::new("Size", &mut value, 0.0..=1.0).fill_origin(), 0.0, "no default: the range's start");
    let mut tilt = 0.3;
    assert_eq!(Value::new("Tilt", &mut tilt, -1.0..=1.0).signed().default(0.5).fill_origin(), 0.0, "signed: from 0");
}

#[test]
fn a_strips_title_wins_and_its_right_text_shortens_or_goes() {
    assert_eq!(strip_fit(400.0, 80.0, 100.0), (80.0, Some(100.0)), "room for both");
    assert_eq!(strip_fit(200.0, 80.0, 200.0), (80.0, Some(104.0)), "shortened to what is left after the gap");
    assert_eq!(strip_fit(120.0, 80.0, 200.0), (80.0, None), "under 40 px left: gone");
    assert_eq!(strip_fit(110.0, 80.0, 12.0), (80.0, Some(12.0)), "a short count fits in less");
    assert_eq!(strip_fit(60.0, 80.0, 20.0), (60.0, None), "the title itself shortens");
    assert_eq!(strip_fit(100.0, 0.0, 100.0), (0.0, Some(100.0)), "no title, no gap");
}

#[test]
fn typed_values_are_read_in_shown_units_and_kept_in_range() {
    let mut value = 0.5;
    let percent = Value::new("Opacity", &mut value, 0.0..=1.0).percent();
    assert_eq!(
        (percent.parse("60"), percent.parse("60 %"), percent.parse("140"), percent.parse("x")),
        (Some(0.6), Some(0.6), Some(1.0), None)
    );
    assert_eq!((percent.parse("nan"), percent.parse("inf")), (None, None), "not numbers a show can save");
    assert_eq!(percent.shown(0.604), "60%");
    let mut bpm = 120.0;
    let tempo = Value::new("BPM", &mut bpm, 20.0..=400.0).number();
    assert_eq!((tempo.parse("128,5"), tempo.shown(128.0)), (Some(128.5), "128.00".to_string()));
    let mut count = 2.0;
    assert_eq!(Value::new("Grid", &mut count, 1.0..=8.0).integer().parse("3.6"), Some(4.0));
}
