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

/// With the model's file in the models folder, a source asking for people opens no dialog, before the model loads
/// as after a download.
#[test]
fn the_people_dialog_stays_shut_when_the_model_is_there() {
    let folder = std::env::temp_dir().join("fraktvlizer-test-models");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(engine::people::MODEL_FILE), b"a model").unwrap();
    engine::people::set_folder(folder);
    engine::people::ask();
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.run_steps(3);
    assert!(!harness.state().people.open);
}

/// The status bar while the model downloads: its share as a bar and in numbers. Saved as a picture with
/// `FRAKTVLIZER_SHOT=path`.
#[test]
#[ignore = "a picture to look at"]
fn render_the_people_download() {
    engine::people::put_test_state(engine::people::PeopleState::Downloading(0.45));
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.run_steps(3);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    engine::people::put_test_state(engine::people::PeopleState::NoModel);
}
