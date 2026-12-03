//! Settings › Benchmark: its two rows in Output and the dialog's states.
use super::*;
use crate::benchmark::{Computer, Dialog, Results};

/// Steps after a click: more than egui's double-click time, so the next click is a click of its own.
const WAIT: usize = 8;

/// At the demo show's 1920 × 1080 and 60 fps a pick may cost 13.3 ms: only Mandelbox is too heavy.
fn results(computer: Computer) -> Results {
    let costs = [("Mandelbox", 40.0), ("Oil paint", 12.0), ("Rings", 3.0), ("Plasma", 2.0), ("Hue", 0.5), ("Solid", 0.1)];
    Results {
        computer,
        size: (1920, 1080),
        date: "2026-11-21".into(),
        costs: costs.iter().map(|(name, ms)| (name.to_string(), *ms)).collect(),
    }
}

fn output_settings() -> Harness<'static, crate::App> {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().settings_open = true;
    harness.state_mut().settings_category = crate::settings::Category::Output;
    harness.run_steps(3);
    harness
}

#[test]
fn the_settings_rows_follow_the_results() {
    let mut harness = output_settings();
    // never measured: What fits can't be picked, and Jam offers everything
    harness.get_by_label("Not measured");
    harness.get_by_label("What fits").click();
    harness.run_steps(WAIT);
    harness.get_by_label("Everything").click();
    harness.run_steps(WAIT);
    assert!(harness.state().prefs.jam_fits, "a greyed-out What fits is no click, and Everything shows as picked until a run");

    // measured here: 1 of 6 is too heavy at 1920×1080 · 60 fps, and its status' hover is the chart
    let here = harness.state().computer();
    harness.state_mut().benchmark.results = Some(results(here.clone()));
    harness.run_steps(WAIT);
    harness.get_by_label("Run again…");
    harness.get_by_label("1 too heavy").hover();
    harness.run_steps(WAIT);
    let shown = info::current(&harness.ctx);
    let chart = shown.chart.expect("the results' chart, not the row's text");
    assert!(shown.title.starts_with("Benchmark"), "{}", shown.title);
    assert_eq!(chart.rows.len(), 5, "the four dearest and the others");
    assert_eq!(chart.rows[4].label, "2 others");
    assert_eq!(chart.mark, Some(crate::benchmark::ROOM * chart.limit));
    assert!(harness.query_by_label("Paused until the next run").is_none());

    // another GPU: out of date, What fits stays chosen but paused, said under the row
    harness.state_mut().benchmark.results = Some(results(Computer { gpu: "Another GPU".into(), ..here }));
    harness.run_steps(WAIT);
    harness.get_by_label("Out of date");
    harness.get_by_label("Paused until the next run");
    harness.get_by_label("Everything").click();
    harness.run_steps(WAIT);
    assert!(!harness.state().prefs.jam_fits);
    assert!(harness.query_by_label("Paused until the next run").is_none());

    // Run again… opens the dialog at its offer
    harness.get_by_label("Run again…").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, Some(Dialog::Offer));
}

/// `FRAKTVLIZER_SHOT=<dir>`: Settings › Output with stale results and the chart hovered, then the
/// dialog's offer, a run under way and its end, each a PNG there.
#[test]
#[ignore]
fn render_the_benchmark() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let dir = std::path::Path::new(&dir);
    let mut harness = output_settings();
    let here = harness.state().computer();
    harness.state_mut().benchmark.results = Some(results(Computer { driver: "older".into(), ..here.clone() }));
    harness.run_steps(WAIT);
    harness.get_by_label("Out of date").hover();
    harness.run_steps(WAIT);
    harness.render().expect("a GPU to render with").save(dir.join("benchmark-settings.png")).unwrap();
    harness.state_mut().settings_open = false;
    harness.state_mut().benchmark.results = None;
    for (name, dialog) in [
        ("offer", Dialog::Offer),
        ("measuring", Dialog::Measuring { at: 66, of: 160, name: "Mandelbox".into() }),
        ("stopped", Dialog::Stopped { lifted: true }),
    ] {
        harness.state_mut().benchmark.dialog = Some(dialog);
        harness.run_steps(WAIT);
        harness.render().unwrap().save(dir.join(format!("benchmark-{name}.png"))).unwrap();
    }
    harness.state_mut().benchmark.results = Some(results(here));
    harness.state_mut().benchmark.dialog = Some(Dialog::Done);
    harness.run_steps(WAIT);
    harness.render().unwrap().save(dir.join("benchmark-done.png")).unwrap();
}

#[test]
fn the_dialog_needs_blackout_and_only_cancel_ends_a_run() {
    let mut harness = output_settings();
    harness.state_mut().settings_open = false;
    harness.state_mut().benchmark.dialog = Some(Dialog::Offer);
    harness.run_steps(WAIT);
    harness.get_by_label("Measure this computer?");
    harness.get_by_label("Needs Blackout");
    harness.get_by_label("Measure").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, Some(Dialog::Offer), "Measure waits for Blackout");
    // the dialog's Blackout (the top bar's is behind it) is the live state: no unsaved mark
    harness.get_all_by_label("Blackout").last().expect("the dialog's Blackout").click();
    harness.run_steps(WAIT);
    assert!(show(&harness).master.blackout && !harness.state().edits.dirty);
    assert!(harness.query_by_label("Needs Blackout").is_none());

    // measuring: Escape does nothing, Cancel stops
    harness.state_mut().benchmark.dialog = Some(Dialog::Measuring { at: 66, of: 160, name: "Mandelbox".into() });
    harness.run_steps(WAIT);
    harness.get_by_label("66 of 160");
    harness.key_press(Key::Escape);
    harness.run_steps(WAIT);
    assert!(matches!(harness.state().benchmark.dialog, Some(Dialog::Measuring { .. })));
    harness.get_by_label("Cancel").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, Some(Dialog::Stopped { lifted: false }));
    harness.get_by_label("Close").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, None);

    // done, then stopped by Blackout lifted
    let here = harness.state().computer();
    harness.state_mut().benchmark.results = Some(results(here.clone()));
    harness.state_mut().benchmark.dialog = Some(Dialog::Done);
    harness.run_steps(WAIT);
    harness.get_by_label("1 of 6");
    harness.get_by_label("Blackout is still on.");
    harness.get_by_label("Done").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, None);
    harness.state_mut().benchmark.dialog = Some(Dialog::Stopped { lifted: true });
    harness.run_steps(WAIT);
    harness.get_by_label("Blackout was lifted. Nothing kept.");

    // stale: the offer says what changed; Not now asks no more for this computer
    harness.state_mut().benchmark.results = Some(results(Computer { gpu: "Another GPU".into(), ..here.clone() }));
    harness.state_mut().benchmark.dialog = Some(Dialog::Offer);
    harness.run_steps(WAIT);
    harness.get_by_label("Measure again?");
    harness.get_by_label("The GPU changed. Jam offers everything until then.");
    harness.get_by_label("Not now").click();
    harness.run_steps(WAIT);
    assert_eq!(harness.state().benchmark.dialog, None);
    assert_eq!(harness.state().prefs.benchmark_asked, Some(here));
}
