//! Opens an Azure Kinect's microphone array (seven channels) as the audio input and prints the bands
//! for two seconds. With a Kinect plugged in and a little noise in the room, run
//! `a_kinect_microphone_is_heard` with `--ignored --nocapture` (this file's test target in `control`).

use std::time::Duration;

#[test]
#[ignore = "needs an Azure Kinect"]
fn a_kinect_microphone_is_heard() {
    let name = control::audio_inputs().into_iter().find(|name| name.contains("Azure Kinect")).expect("a Kinect's microphone is listed");
    let levels = control::Levels::default();
    let _stream = control::listen(levels.clone(), Some(&name)).expect("the Kinect's microphone opens");
    let mut loudest = 0.0f32;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(100));
        let bands = levels.bands();
        loudest = bands.iter().fold(loudest, |a, b| a.max(*b));
        println!("bands {bands:?}");
    }
    assert!(levels.take_problem().is_none());
    println!("{name}: loudest {loudest}");
    assert!(loudest > 0.0, "the bands never moved");
}
