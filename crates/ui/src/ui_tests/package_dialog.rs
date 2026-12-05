//! File › Package show…: the dialog's rows, its toggles and the line for files outside the media folder.
use super::*;

/// A show beside a media folder of two files, playing one of them and a file from elsewhere.
fn packing(name: &str) -> (Harness<'static, crate::App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-package-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("media/model")).unwrap();
    std::fs::write(dir.join("media/Opening loop.mov"), vec![0u8; 3 << 20]).unwrap();
    std::fs::write(dir.join("media/model/car.gltf"), b"gltf").unwrap();
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().path = dir.join("club.json");
    let inside = dir.join("media/Opening loop.mov");
    edit_show(&mut harness, |show| {
        show.layers[0].clips[0] = Some(engine::Clip::video(&inside));
        show.layers[1].clips[0] = Some(engine::Clip::video(std::path::Path::new("/far/away/intro.mov")));
    });
    harness.state_mut().open_package();
    harness.run_steps(3);
    (harness, dir)
}

#[test]
fn the_dialog_lists_the_media_folder_and_what_stays_out() {
    let (mut harness, dir) = packing("rows");
    for width in [1440.0, 720.0] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(3);
        harness.get_by_label("Show file");
        harness.get_by_label("1 file the show uses is outside the media folder and won't go in.");
    }
    let names: Vec<String> = harness.state().package.as_ref().unwrap().files.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(names, ["Opening loop.mov", "model/car.gltf"]);
    harness.get_by_label("Media folder").click();
    harness.run_steps(8);
    assert!(!harness.state().package.as_ref().unwrap().media);
    harness.get_by_label("Cancel").click();
    harness.run_steps(3);
    assert!(harness.state().package.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// `FRAKTVLIZER_SHOT=<dir>`: the dialog at 1440 and 720, as package-<width>.png there.
#[test]
#[ignore]
fn render_the_package_dialog() {
    let Ok(out) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let (mut harness, dir) = packing("shot");
    for width in [1440.0, 720.0] {
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(std::path::Path::new(&out).join(format!("package-{width}.png"))).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
