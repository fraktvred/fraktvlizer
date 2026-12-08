use super::status_bar::{Problem, worst_first};
use super::top_bar::counter;
use crate::messages::Open;
use crate::style::{ORANGE, RED};

/// The bar shows one problem and folds the rest: errors come first, each kind in the order found, and one
/// crash.log explains leads to the settings folder with the log named in its Info View card, not in the bar.
#[test]
fn problems_fold_worst_first_and_logged_ones_lead_to_the_log() {
    let mut problems = vec![
        Problem::logged("Thumbnails have stopped", false),
        Problem::logged("The output has stopped", true),
        Problem::logged("The pictures thread has stopped", false),
        Problem::logged("The app holds 8 GB", true),
    ];
    worst_first(&mut problems);
    let order: Vec<_> = problems.iter().map(|problem| (problem.text.as_str(), problem.colour)).collect();
    assert_eq!(
        order,
        [
            ("The output has stopped", RED),
            ("The app holds 8 GB", RED),
            ("Thumbnails have stopped", ORANGE),
            ("The pictures thread has stopped", ORANGE)
        ]
    );
    assert_eq!(problems[0].open, Some(Open::SettingsFolder));
    assert!(!problems[0].text.contains("crash.log") && problems[0].info.body.contains("crash.log"));
}

#[test]
fn the_counter_reads_bar_beat_and_step_from_one() {
    assert_eq!(
        (counter(0.0, 4), counter(3.99, 4), counter(4.0, 4), counter(65.5, 4)),
        ("1.1.1".into(), "1.4.4".into(), "2.1.1".into(), "17.2.3".into())
    );
    // bars of three: beat 4 is the second bar's first
    assert_eq!((counter(2.5, 3), counter(3.0, 3), counter(65.5, 3)), ("1.3.3".into(), "2.1.1".into(), "22.3.3".into()));
}
