//! Opens the system audio loopback and prints the bands for two seconds.
//! Play some music, then: `cargo test -p control --test system_audio -- --ignored --nocapture`

use std::time::Duration;

#[test]
#[ignore]
fn system_audio_hears_what_plays() {
    if !control::has_system_audio(&cpal::default_host()) {
        return;
    }
    assert!(control::audio_inputs().first().map(String::as_str) == Some(control::SYSTEM_AUDIO));
    let levels = control::Levels::default();
    let _stream = control::listen(levels.clone(), Some(control::SYSTEM_AUDIO)).expect("system audio opens");
    let mut loudest = 0.0f32;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(100));
        let bands = levels.bands();
        loudest = bands.iter().fold(loudest, |a, b| a.max(*b));
        println!("bands {bands:?}");
    }
    assert!(levels.take_problem().is_none());
    println!("loudest {loudest}");
}
