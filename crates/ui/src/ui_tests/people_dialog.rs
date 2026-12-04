//! The people finder's download dialog (`people.rs`).
use super::*;

/// The dialog names the model and its size; Not now closes it and it does not come back by itself this run.
/// With `FRAKTVLIZER_SHOT=path` it also saves the question as a picture. Download is not clicked: it would fetch.
#[test]
fn the_people_dialog_asks_and_not_now_closes_it_for_the_run() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().people.open = true;
    harness.run_steps(3);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.get_by_label("People needs the people finder");
    harness.get_by_label("Not now").click();
    harness.run_steps(3);
    let asking = &harness.state().people;
    assert!(!asking.open && asking.declined);
}
