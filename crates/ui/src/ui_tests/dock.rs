//! What sits under Perform's deck (`view/dock.rs`): the large Program, its seam, and the folding panels.
use super::*;
use crate::controls::{Mapping, Target};

fn laptop() -> Harness<'static, crate::App> {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(4);
    harness
}

fn seam(harness: &Harness<crate::App>) -> Option<egui::Rect> {
    harness.query_by_label("Program height").map(|seam| seam.rect())
}

/// Program starts large, drawn sharper than the small monitor; its icon puts it back beside Preview and
/// brings it down again, and in Jam it is always small.
#[test]
fn program_starts_large_and_its_icon_puts_it_back() {
    let mut harness = laptop();
    let sharp = |harness: &Harness<crate::App>| harness.state().preview.lock().unwrap().wanted.large;
    assert!(seam(&harness).is_some() && sharp(&harness));
    harness.get_by_label("Large Program").click();
    harness.run_steps(3);
    assert!(seam(&harness).is_none() && !sharp(&harness) && !harness.state().prefs.program_large);
    assert_eq!(harness.get_all_by_label("Open in a window").count(), 2, "both monitors, side by side");
    harness.get_by_label("Large Program").click();
    harness.run_steps(3);
    assert!(seam(&harness).is_some());
    harness.state_mut().jam.on = true;
    harness.run_steps(3);
    assert!(seam(&harness).is_none() && harness.query_by_label("Large Program").is_none(), "Classic only");
    assert!(harness.state().prefs.program_large, "and back in Classic it is large again");
}

/// The seam follows the pointer and stops where the deck would go; a double-click resets it, arrows step it.
#[test]
fn the_seam_sizes_the_large_program() {
    let mut harness = laptop();
    let top = |harness: &Harness<crate::App>| seam(harness).unwrap().top();
    assert_eq!(harness.state().prefs.program_height, None, "it goes by the window until dragged");
    let start = top(&harness);
    let at = seam(&harness).unwrap().center();
    drag(&mut harness, at, Vec2::new(0.0, 100.0), Modifiers::NONE);
    assert!((top(&harness) - (start + 100.0)).abs() < 1.0, "{} from {start}", top(&harness));
    assert!(harness.state().prefs.program_height.is_some());
    let at = seam(&harness).unwrap().center();
    drag(&mut harness, at, Vec2::new(0.0, -800.0), Modifiers::NONE);
    assert!(top(&harness) < start && top(&harness) > 200.0, "the deck keeps its room: {}", top(&harness));
    harness.run_steps(20);
    let at = seam(&harness).unwrap().center();
    double_click(&mut harness, at);
    harness.run_steps(2);
    assert_eq!((harness.state().prefs.program_height, top(&harness)), (None, start));
    harness.get_by_label("Program height").focus();
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert!((top(&harness) - (start + 8.0)).abs() < 0.1, "{} from {start}", top(&harness));
}

/// Folding hands the panels' room to Program and leaves the deck as it was; the line keeps Strobe and the
/// crossfader, and a click right after the fold still lands.
#[test]
fn the_panels_fold_to_a_line_and_program_takes_the_room() {
    let mut harness = laptop();
    let before = seam(&harness).unwrap();
    harness.get_by_label("Hide Audio and Composition").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Composition settings").is_none() && harness.query_by_label("Crossfader").is_none());
    assert_eq!(seam(&harness).unwrap(), before, "the deck's edge stays");
    let below = |harness: &Harness<crate::App>| {
        harness.get_all_by_label("Strobe").map(|strobe| strobe.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap()
    };
    let strobe = below(&harness);
    click(&mut harness, strobe);
    harness.run_steps(2);
    assert!(show(&harness).master.strobe);
    harness.get_by_label("Show Audio and Composition").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Composition settings").is_some());
}

/// Both are mapping targets (user, 2026-12-24), with no key of their own; a press flips, a release does not.
#[test]
fn a_mapped_key_flips_the_large_program_and_the_panels() {
    let mut harness = laptop();
    harness.state_mut().mappings.push(Mapping::new(Some(control::Source::Key("Q".into())), Target::LargeProgram));
    harness.state_mut().mappings.push(Mapping::new(Some(control::Source::Key("Y".into())), Target::Panels));
    for key in [Key::Q, Key::Y] {
        harness.key_press(key);
        harness.run_steps(3);
    }
    let prefs = &harness.state().prefs;
    assert!(!prefs.program_large && prefs.dock_folded);
    // Map mode offers both where they are
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run_steps(2);
    assert!(harness.query_by_label("Map Perform › large Program").is_some());
    assert!(harness.query_by_label("Map Perform › Audio and Composition panels").is_some());
}

/// `FRAKTVLIZER_SHOT=<folder>`: Perform with Program large, folded, small, folded at `NARROW`, stacked and in Jam.
#[test]
#[ignore]
fn render_the_large_program() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let states = [
        ("large", 1440.0, true, false, false),
        ("folded", 1440.0, true, true, false),
        ("small", 1440.0, false, false, false),
        ("narrow", 1000.0, true, false, false),
        ("narrow-folded", 1000.0, true, true, false),
        ("stacked", 720.0, true, true, false),
        ("jam", 1440.0, true, true, true),
    ];
    for (name, width, large, folded, jam) in states {
        let mut harness = laptop();
        harness.set_size(Vec2::new(width, 900.0));
        let app = harness.state_mut();
        (app.prefs.program_large, app.prefs.dock_folded, app.jam.on) = (large, folded, jam);
        harness.run_steps(6);
        harness.render().expect("a GPU to render with").save(format!("{dir}/{name}.png")).unwrap();
    }
}
