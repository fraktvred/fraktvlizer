//! Video (ffmpeg and HAP), transport, text, camera and image clips.

use super::*;

/// Plays a real file through ffmpeg, so it is skipped on a machine without it.
#[test]
fn a_video_clip_plays_its_file() {
    if !engine::program::available(engine::program::Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let path = std::env::temp_dir().join("fraktvlizer-test-white.mp4");
    let made = engine::program::command(engine::program::Program::Ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=white:s=64x36:r=30:d=1", "-pix_fmt", "yuv420p"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let clip = Clip::video(&path);
    assert_eq!((clip.generator.as_str(), clip.video.is_some()), ("fraktvlizer-test-white.mp4", true));
    let mut e = engine();
    let mut playing = layer("Video", Blend::Normal, 0.5);
    playing.clips[0] = Some(clip);
    // black until the first frame arrives, then white at the layer's half opacity
    let mut seen = 0;
    for _ in 0..300 {
        seen = centre(&mut e, vec![playing.clone()]);
        if seen > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    near(seen, 128);
    near(centre(&mut e, vec![]), 0); // no clip plays it any more: the player stops
    // a file that is not there draws nothing and does not stall the frame
    playing.clips[0] = Some(Clip::video(std::path::Path::new("/no/such/file.mp4")));
    near(centre(&mut e, vec![playing]), 0);
}

/// Video frames arrive at the file's own size as 4:2:0 and the shader converts and fits them by the
/// file's matrix and range: a green-blue portrait file (chroma rows 9 wide, so they straddle the
/// texture's rows) on a landscape composition keeps its colour in the middle and is black at the
/// sides. Three files: untagged (BT.601 by its height, as ffmpeg wrote it), tagged BT.709 although
/// it is small, and full range.
#[test]
fn a_video_keeps_its_colours_and_its_shape() {
    if !engine::program::available(engine::program::Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let cases: [(&str, &[&str]); 3] = [
        ("601", &["-pix_fmt", "yuv420p"]),
        ("709", &["-vf", "scale=out_color_matrix=bt709", "-colorspace", "bt709", "-pix_fmt", "yuv420p"]),
        ("full", &["-pix_fmt", "yuvj420p"]),
    ];
    for (name, args) in cases {
        let path = std::env::temp_dir().join(format!("fraktvlizer-test-colour-{name}.mkv"));
        let made = engine::program::command(engine::program::Program::Ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x40c080:s=18x36:r=30:d=1,format=rgb24"])
            .args(args)
            .args(["-c:v", "libx264", "-qp", "0"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let mut e = engine();
        let mut playing = layer("Video", Blend::Normal, 1.0);
        playing.clips[0] = Some(Clip::video(&path));
        let s = show(vec![playing]);
        let at = |pixels: &[u8], x: u32| {
            let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + x) * 4) as usize;
            [pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32]
        };
        let mut pixels = Vec::new();
        for _ in 0..300 {
            e.render(&s, 0.0, &Signals::default());
            pixels = e.read_preview();
            if at(&pixels, PREVIEW_SIZE.0 / 2)[1] > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let [r, g, b] = at(&pixels, PREVIEW_SIZE.0 / 2);
        assert!((r - 0x40).abs() <= 3 && (g - 0xc0).abs() <= 3 && (b - 0x80).abs() <= 3, "{name}: {r} {g} {b}");
        assert_eq!(at(&pixels, PREVIEW_SIZE.0 / 8), [0, 0, 0], "{name}");
    }
}

/// The transport picks the frame: a 4 s file whose brightness grows with time (about 60 a second)
/// shows the time a clock and its transport ask for: a jump to 2 s, a cue at 3 s, reverse play
/// from the end stepping back.
#[test]
fn video_transport_seeks_jumps_and_plays_backwards() {
    use engine::{Clock, Direction, Transport};
    if !engine::program::available(engine::program::Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let path = std::env::temp_dir().join("fraktvlizer-test-ramp.mp4");
    let made = engine::program::command(engine::program::Program::Ffmpeg)
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x36:r=30:d=4,format=gray,geq=lum='T*60'",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    assert!(engine::probe(&path.to_string_lossy()).is_some_and(|d| (d - 4.0).abs() < 0.1));
    let mut e = engine();
    let at = |seconds| Signals { seconds, ..Signals::default() };
    // red at the centre once the frame for that time has come, within the codec's error
    let mut shows = |layer: &Layer, signals: Signals, want: i32| {
        let mut seen = 0;
        for _ in 0..300 {
            seen = centre_of(&mut e, &show(vec![layer.clone()]), &signals);
            if (seen - want).abs() <= 12 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("got {seen}, want about {want}");
    };
    let mut video = Layer { clips: vec![Some(Clip::video(&path))], playing: Some(0), ..Layer::new("Video", 1) };
    video.clock = Some(Clock::from(&at(0.0), 2.0));
    shows(&video, at(0.0), 120);
    video.clock = Some(Clock::from(&at(10.0), 3.0)); // a cue jump
    shows(&video, at(10.0), 180);
    video.clips[0].as_mut().unwrap().transport = Transport { direction: Direction::Reverse, ..Transport::default() };
    video.clock = Some(Clock::new(&at(20.0)));
    shows(&video, at(20.0), 238);
    shows(&video, at(21.0), 180); // a second later, a second earlier in the file
    shows(&video, at(22.5), 90);
}

/// A HAP file of `frames` frames of `size` at 10 a second, each all one colour, made here (no
/// ffmpeg): its textures from `textures(frame)`.
fn hap_file(name: &str, fourcc: &[u8; 4], size: (u32, u32), frames: u32, textures: impl Fn(u32) -> Vec<(Format, [u8; 4])>) -> String {
    let (width, height) = engine::hap::padded(size);
    let blocks = (width / 4 * height / 4) as usize;
    let frames: Vec<Vec<u8>> = (0..frames)
        .map(|frame| {
            let textures: Vec<(Format, Vec<u8>)> = textures(frame)
                .into_iter()
                .map(|(format, colour)| (format, engine::hap::solid_block(format, colour).repeat(blocks)))
                .collect();
            engine::hap::pack(&textures.iter().map(|(format, blocks)| (*format, blocks.as_slice())).collect::<Vec<_>>()).unwrap()
        })
        .collect();
    let path = std::env::temp_dir().join(format!("fraktvlizer-test-{name}.mov"));
    engine::hap::write(&path, size, 10, fourcc, &frames).unwrap();
    path.to_string_lossy().into_owned()
}

/// Waits up to 6 s (a video's first frame comes from its thread) for `layers` drawn to show about
/// `want` (red, green, blue) at `x` on the middle row.
fn shows_at(e: &mut Engine, layers: Vec<Layer>, x: u32, want: [i32; 3], what: &str) {
    let s = show(layers);
    let mut got = [0; 3];
    for _ in 0..300 {
        e.render(&s, 0.0, &Signals::default());
        let pixels = e.read_preview();
        let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + x) * 4) as usize;
        got = [pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32];
        if got.iter().zip(want).all(|(got, want)| (got - want).abs() <= 8) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("{what}: got {got:?}, want {want:?}");
}

fn video_layer(path: &str) -> Layer {
    Layer { clips: vec![Some(Clip::video(std::path::Path::new(path)))], ..layer("Video", Blend::Normal, 1.0) }
}

/// HAP files are read in-process, every kind: HAP R and HAP Q Alpha (which ffmpeg cannot write, nor
/// read HAP R) from files made here; HAP, HAP Alpha and HAP Q, whole and in chunks, from ffmpeg's
/// own when it is installed. A file with alpha shows the layer below through it, and through its
/// bars; an opaque one has black bars. A still of HAP R comes from the CPU.
#[test]
fn hap_files_play_in_process_in_every_kind() {
    let white = || layer("Solid", Blend::Normal, 1.0);
    let mut e = engine();
    // HAP R: its colour, then half see-through over white
    let hap_r = hap_file("hap-r", b"Hap7", (64, 36), 1, |_| vec![(Format::Bc7, [200, 100, 40, 254])]);
    shows_at(&mut e, vec![video_layer(&hap_r)], PREVIEW_SIZE.0 / 2, [200, 100, 40], "HAP R");
    let half = hap_file("hap-r-half", b"Hap7", (64, 36), 1, |_| vec![(Format::Bc7, [0, 0, 0, 128])]);
    shows_at(&mut e, vec![white(), video_layer(&half)], PREVIEW_SIZE.0 / 2, [127, 127, 127], "HAP R at half alpha");
    // HAP Q Alpha: YCoCg and a second texture's alpha
    let q_alpha = hap_file("hap-q-alpha", b"HapM", (64, 36), 1, |_| {
        vec![(Format::YCoCg, engine::hap::ycocg([200, 100, 40])), (Format::Bc4, [255, 0, 0, 0])]
    });
    shows_at(&mut e, vec![video_layer(&q_alpha)], PREVIEW_SIZE.0 / 2, [200, 100, 40], "HAP Q Alpha");
    // portrait files (18 wide, so their textures are padded to 20): alpha alone is white with see-through
    // bars over a dark layer; opaque HAP has black bars (each checked once its middle shows the file)
    let portrait = hap_file("hap-alpha-only", b"HapA", (18, 36), 1, |_| vec![(Format::Bc4, [128, 0, 0, 0])]);
    let grey = Layer { opacity: engine::Param::new(0.25), ..white() };
    shows_at(&mut e, vec![grey.clone(), video_layer(&portrait)], PREVIEW_SIZE.0 / 2, [159, 159, 159], "alpha alone");
    shows_at(&mut e, vec![grey, video_layer(&portrait)], PREVIEW_SIZE.0 / 8, [64, 64, 64], "see-through bars");
    let opaque = hap_file("hap-portrait", b"Hap1", (18, 36), 1, |_| vec![(Format::Bc1, [248, 252, 248, 255])]);
    shows_at(&mut e, vec![white(), video_layer(&opaque)], PREVIEW_SIZE.0 / 2, [248, 252, 248], "opaque");
    shows_at(&mut e, vec![white(), video_layer(&opaque)], PREVIEW_SIZE.0 / 8, [0, 0, 0], "black bars");
    // a still of HAP R, made on the CPU at another size, with its bars
    let still = engine::still(&hap_r, (32, 32)).unwrap();
    assert_eq!((&still[16 * 32 * 4 + 16 * 4..][..4], &still[..4]), (&[200, 100, 40, 254][..], &[0, 0, 0, 255][..]));

    if !engine::program::available(engine::program::Program::Ffmpeg) {
        return eprintln!("skipped ffmpeg's HAP files: ffmpeg is not installed");
    }
    // Homebrew's ffmpeg (macOS) and many Linux distributions' are built without snappy, so without HAP
    let encoders = engine::program::command(engine::program::Program::Ffmpeg).args(["-hide_banner", "-encoders"]).output().unwrap();
    if !String::from_utf8_lossy(&encoders.stdout).lines().any(|line| line.split_whitespace().nth(1) == Some("hap")) {
        return eprintln!("skipped ffmpeg's HAP files: this ffmpeg cannot write HAP");
    }
    for (format, chunks) in [("hap", "1"), ("hap_alpha", "1"), ("hap_q", "1"), ("hap", "4"), ("hap_q", "4")] {
        let path = std::env::temp_dir().join(format!("fraktvlizer-test-ffmpeg-{format}-{chunks}.mov"));
        let made = engine::program::command(engine::program::Program::Ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x40c080:s=64x36:r=30:d=1,format=rgba"])
            .args(["-c:v", "hap", "-format", format, "-chunks", chunks])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        assert!(engine::hap::Movie::open(&path.to_string_lossy()).is_some(), "{format} in {chunks} is read here");
        let mut e = engine();
        shows_at(&mut e, vec![video_layer(&path.to_string_lossy())], PREVIEW_SIZE.0 / 2, [0x40, 0xc0, 0x80], format);
    }
}

/// A HAP file shows its own frame for the time the transport asks: a 3 s file at 10 frames a
/// second, frame n red n × 8 (n × 255 / 31 once BC1 keeps it in 5 bits), jumped into, cued and
/// played backwards.
#[test]
fn hap_transport_picks_the_files_own_frames() {
    use engine::{Clock, Direction, Transport};
    let path = hap_file("hap-ramp", b"Hap1", (64, 36), 30, |frame| vec![(Format::Bc1, [frame as u8 * 8, 0, 0, 255])]);
    assert_eq!(engine::probe(&path), Some(3.0));
    let mut e = engine();
    let at = |seconds| Signals { seconds, ..Signals::default() };
    let mut shows = |layer: &Layer, signals: Signals, want: i32| {
        let mut seen = 0;
        for _ in 0..300 {
            seen = centre_of(&mut e, &show(vec![layer.clone()]), &signals);
            if (seen - want).abs() <= 2 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("got {seen}, want about {want}");
    };
    let mut video = Layer { clips: vec![Some(Clip::video(std::path::Path::new(&path)))], playing: Some(0), ..Layer::new("Video", 1) };
    video.clock = Some(Clock::from(&at(0.0), 2.05));
    shows(&video, at(0.0), 165);
    video.clock = Some(Clock::from(&at(10.0), 1.55)); // a cue jump, mid-frame as each of these
    shows(&video, at(10.0), 123);
    video.clips[0].as_mut().unwrap().transport = Transport { direction: Direction::Reverse, ..Transport::default() };
    video.clock = Some(Clock::new(&at(20.0)));
    shows(&video, at(20.0), 239);
    shows(&video, at(20.95), 165); // 0.95 s later, 0.95 s earlier in the file
    shows(&video, at(22.45), 41);
}

/// A patch's Video node plays its file as the clip it is in plays (G5a): from the clip's launch, again from the
/// start on a retrigger. A HAP file made here (red stepping up by frame, 10 a second), so no ffmpeg is needed.
#[test]
fn a_video_node_plays_as_its_clip_plays() {
    use engine::Clock;
    let path = hap_file("hap-node-ramp", b"Hap1", (64, 36), 30, |frame| vec![(Format::Bc1, [frame as u8 * 8, 0, 0, 255])]);
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let video = patch.add(engine::VIDEO_NODE, [0.0; 2]);
    patch.nodes.iter_mut().find(|n| n.id == video).unwrap().path = Some(path);
    patch.connect(video, 1, 0);
    let mut layer = patched(&patch);
    let mut e = engine();
    let at = |seconds| Signals { seconds, ..Signals::default() };
    let mut shows = |layer: &Layer, signals: Signals, want: i32| {
        let mut seen = 0;
        for _ in 0..300 {
            seen = centre_of(&mut e, &show(vec![layer.clone()]), &signals);
            if (seen - want).abs() <= 4 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("got {seen}, want about {want}");
    };
    layer.clock = Some(Clock::new(&at(0.0)));
    shows(&layer, at(1.05), 80); // a second after the launch: frame 10
    layer.clock = Some(Clock::new(&at(5.0))); // a retrigger
    shows(&layer, at(5.55), 40); // half a second after it: frame 5
}

/// A text clip draws its letters where its X and Y put them, at its size; a flash fades it between
/// beats; a scroll starts outside the picture; empty text draws nothing.
/// The text cache starts over between renders, never under one: a still text below one that
/// changes more often than the cache holds lost its entry mid-frame, and the render thread died.
#[test]
fn a_changing_text_never_drops_a_still_one_from_the_cache() {
    let mut e = engine();
    let text = |lines: String| {
        let mut clip = Clip::text();
        clip.text = Some(engine::Text { lines, ..engine::Text::default() });
        Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Text", 1) }
    };
    for step in 0..40 {
        centre(&mut e, vec![text("STILL".into()), text(format!("{step}"))]);
    }
}

/// Wherever the inspector says a slider of the text and logo effects does nothing (`idle`, `asleep`), moving it leaves
/// the picture as it was: held over a spread of values, with and without own colours.
#[test]
fn a_slider_said_to_do_nothing_does_nothing() {
    let mut e = engine();
    let mut clip = Clip::text();
    clip.text = Some(engine::Text { lines: "ANNA".into(), ..engine::Text::default() });
    let mut drawn = |effect: &Effect| {
        let clip = Clip { effects: vec![effect.clone()], ..clip.clone() };
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Text", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals { beat: 5.1, ..Signals::default() });
        e.read_preview()
    };
    for kind in ["Backdrop", "Copies", "Motion", "Surface"] {
        let def = EFFECTS.iter().find(|def| def.name == kind).unwrap();
        let mut said = 0;
        for case in 0..40_usize {
            let mut effect = Effect::new(kind).unwrap();
            if case % 2 == 1 {
                effect.colours = vec![[1.0, 0.2, 0.1].into(), [0.1, 0.4, 1.0].into()];
            }
            // each value off, part way or full, in another order for each case
            for (i, param) in effect.params.iter_mut().enumerate() {
                param.value = [0.0, 0.1, 0.6, 1.0][(case * (2 * i + 3) + case / 4 + i) % 4];
            }
            let values: Vec<f32> = effect.params.iter().map(|param| param.value).collect();
            let quiet = |i: &usize| def.idle(*i, &values) || def.asleep(*i, &values, case % 2 == 1).is_some();
            let before = drawn(&effect);
            for index in (0..values.len()).filter(quiet) {
                said += 1;
                for value in [0.05, 0.5, 0.95] {
                    let mut moved = effect.clone();
                    moved.params[index].value = value;
                    assert!(drawn(&moved) == before, "{kind} › {} at {value} shows, from {values:?}", def.params[index].0);
                }
            }
        }
        assert!(said > 5, "{kind}: {said}");
    }
}

#[test]
fn text_clips_draw_place_flash_and_scroll() {
    use engine::{Flash, Motion, Text};
    let mut e = engine();
    // a big block letter in the middle covers the centre pixel
    let mut clip = Clip::text();
    clip.text = Some(Text { lines: "█".into(), font: engine::Font::GeistMono, colour: [1.0; 3].into(), ..Text::default() });
    clip.params[0] = Param::new(1.0);
    let text = |clip: &Clip| Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Text", 1) };
    near(centre(&mut e, vec![text(&clip)]), 255);
    // moved to the left edge, the centre is dark
    clip.params[2] = Param::new(0.05);
    near(centre(&mut e, vec![text(&clip)]), 0);
    clip.params[2] = Param::new(0.5);
    let flashing = Clip { text: Some(Text { flash: Flash::Beat, ..clip.text.clone().unwrap() }), ..clip.clone() };
    near(centre_of(&mut e, &show(vec![text(&flashing)]), &Signals { beat: 2.5, ..Signals::default() }), 128);
    let scrolling = Clip { text: Some(Text { motion: Motion::ScrollLeft, ..clip.text.clone().unwrap() }), ..clip.clone() };
    near(centre_of(&mut e, &show(vec![text(&scrolling)]), &Signals { beat: 0.0, ..Signals::default() }), 0);
    let empty = Clip { text: Some(Text { lines: String::new(), ..clip.text.clone().unwrap() }), ..clip };
    near(centre(&mut e, vec![text(&empty)]), 0);
}

/// A camera clip and a patch's Camera node draw the camera's frame: Fill crops it to the
/// composition's shape, Fit leaves bars, Mirror flips it. The frame is put in by hand, so no
/// camera turns on.
#[test]
fn the_camera_fills_fits_and_mirrors() {
    let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    // twice as wide as high, a little wider than the 16:9 composition: left half red, right half blue
    engine::put_test_frame((4, 2), [red, red, blue, blue, red, red, blue, blue].concat(), None);
    let mut e = engine();
    // red channel at (x, y) of the preview, 0..1 across it
    let mut red_at = |clip: Clip, x: f32, y: f32| {
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Camera", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let (px, py) = ((x * (PREVIEW_SIZE.0 - 1) as f32) as u32, (y * (PREVIEW_SIZE.1 - 1) as f32) as u32);
        pixels[((py * PREVIEW_SIZE.0 + px) * 4) as usize] as i32
    };
    let camera = |fill: f32, mirror: f32| {
        let mut clip = Clip::camera();
        clip.params = vec![Param::new(fill), Param::new(mirror)];
        clip
    };
    near(red_at(camera(1.0, 0.0), 0.2, 0.5), 255);
    near(red_at(camera(1.0, 0.0), 0.8, 0.5), 0);
    near(red_at(camera(1.0, 1.0), 0.2, 0.5), 0);
    // fitted, the wider camera leaves a bar at the top
    near(red_at(camera(0.0, 0.0), 0.2, 0.0), 0);
    near(red_at(camera(0.0, 0.0), 0.2, 0.5), 255);
    // the Camera node, mirrored by default
    let mut patch = Patch::starter();
    patch.nodes.retain(|node| node.kind == OUTPUT);
    let node = patch.add(engine::CAMERA_NODE, [0.0; 2]);
    let output = patch.nodes[0].id;
    patch.connect(node, output, 0);
    check_patch(&patch).expect("a Camera node compiles");
    let patched = Clip { patch: Some(patch), ..Clip::patch() };
    near(red_at(patched.clone(), 0.2, 0.5), 0);
    near(red_at(patched, 0.8, 0.5), 255);
}

/// A depth clip draws its frame grey from Near (white) to Far (black), and black where nothing was
/// measured. The frame is put in by hand, so no Kinect opens.
#[test]
fn depth_is_grey_from_near_to_far() {
    put_half_at_one_metre();
    let mut e = engine();
    let mut grey_at = |near: f32, far: f32, x: f32| {
        let mut clip = Clip::depth();
        let metres = |m: f32| Param::new(m / engine::DEPTH_RANGE_M);
        clip.params = vec![Param::new(1.0), Param::new(0.0), metres(near), metres(far)];
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Depth", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let px = (x * (PREVIEW_SIZE.0 - 1) as f32) as u32;
        pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + px) * 4) as usize] as i32
    };
    // 1 m halfway between 0.5 and 1.5 m is mid grey, as sRGB-encoded values are drawn
    near(grey_at(0.5, 1.5, 0.2), 128);
    near(grey_at(1.0, 1.5, 0.2), 255);
    near(grey_at(0.25, 1.0, 0.2), 0);
    near(grey_at(0.5, 1.5, 0.8), 0);
}

/// Above Colour 0 a depth clip draws its depth in colours, and still black where nothing was measured.
#[test]
fn depth_colour_runs_through_hues() {
    put_half_at_one_metre();
    let mut e = engine();
    let mut rgb_at = |colour: f32, x: f32| {
        let mut clip = Clip::depth();
        let metres = |m: f32| Param::new(m / engine::DEPTH_RANGE_M);
        clip.params = vec![Param::new(1.0), Param::new(0.0), metres(0.5), metres(1.5), Param::new(colour), Param::new(0.0)];
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Depth", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let at = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + (x * (PREVIEW_SIZE.0 - 1) as f32) as u32) * 4) as usize;
        [pixels[at] as i32, pixels[at + 1] as i32, pixels[at + 2] as i32]
    };
    let [r, g, b] = rgb_at(0.0, 0.2);
    assert!(r == g && g == b, "Colour 0 is grey: {r} {g} {b}");
    let [r, g, b] = rgb_at(0.3, 0.2);
    assert!(r.max(g).max(b) - r.min(g).min(b) > 60, "Colour 0.3 is a colour: {r} {g} {b}");
    assert_eq!(rgb_at(0.3, 0.8), [0, 0, 0]);
}

/// An infrared clip draws the square root of the infrared against Gain's white level: 2048 is white
/// at the default Gain (white at 2048), a little over a third at Gain 0 (white at 16384).
#[test]
fn infrared_is_brighter_with_gain() {
    engine::put_test_infrared((2, 1), &[2048, 2048], None);
    let mut e = engine();
    let mut red_at = |gain: f32| {
        let mut clip = Clip::infrared();
        clip.params[2] = Param::new(gain);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Infrared", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        e.read_preview()[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize] as i32
    };
    near(red_at(0.5), 255);
    near(red_at(0.0), 90);
}

/// The depth frame both depth tests draw, the same in each, since the newest depth frame is the
/// process's: the left half 1 m away, the right half no reading.
fn put_half_at_one_metre() {
    engine::put_test_depth((4, 2), &[1000, 1000, 0, 0, 1000, 1000, 0, 0], None);
}

/// Clips naming two cameras, and two Kinects, each draw their own's picture, side by side with the
/// default's. Made-up names, so no real device answers.
#[test]
fn clips_draw_the_camera_and_kinect_they_name() {
    let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    engine::put_test_frame((2, 1), [red, red].concat(), Some("test camera red"));
    engine::put_test_frame((2, 1), [blue, blue].concat(), Some("test camera blue"));
    engine::put_test_infrared((2, 1), &[2048, 2048], Some("test kinect bright"));
    engine::put_test_infrared((2, 1), &[0, 0], Some("test kinect dark"));
    let mut e = engine();
    let mut red_at_centre = |clip: Clip| {
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Live", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        e.read_preview()[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize] as i32
    };
    let on = |clip: Clip, device: &str| Clip { device: Some(device.into()), ..clip };
    near(red_at_centre(on(Clip::camera(), "test camera red")), 255);
    near(red_at_centre(on(Clip::camera(), "test camera blue")), 0);
    near(red_at_centre(on(Clip::infrared(), "test kinect bright")), 255);
    near(red_at_centre(on(Clip::infrared(), "test kinect dark")), 0);
    // a Kinect named but not plugged in: the first stands in (the infrared every test puts in is bright)
    engine::put_test_infrared((2, 1), &[2048, 2048], None);
    assert!(engine::kinect_stands_in(Some("test kinect from another gig")));
    assert!(!engine::kinect_stands_in(Some("test kinect dark")));
    near(red_at_centre(on(Clip::infrared(), "test kinect from another gig")), 255);
    // a patch's Camera node, by the camera it names
    let camera_patch = |device: &str| {
        let mut patch = Patch::starter();
        patch.nodes.retain(|node| node.kind == OUTPUT);
        let node = patch.add(engine::CAMERA_NODE, [0.0; 2]);
        patch.nodes.iter_mut().find(|n| n.id == node).unwrap().device = Some(device.into());
        let output = patch.nodes[0].id;
        patch.connect(node, output, 0);
        Clip { patch: Some(patch), ..Clip::patch() }
    };
    near(red_at_centre(camera_patch("test camera red")), 255);
    near(red_at_centre(camera_patch("test camera blue")), 0);
}

/// A Depth mask reads the Kinect it names: over white, a black layer stays where that Kinect sees something
/// between Near and Far, and the white shows where another sees nothing.
#[test]
fn a_depth_mask_reads_the_kinect_it_names() {
    engine::put_test_depth((2, 1), &[1000, 1000], Some("test kinect at one metre"));
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing"));
    let mut e = engine();
    let mut red_at_centre = |device: &str| {
        let mut mask = Effect::new("Depth mask").unwrap();
        let metres = |m: f32| Param::new(m / engine::DEPTH_RANGE_M);
        mask.params = vec![metres(0.5), metres(1.5), Param::new(0.0), Param::new(1.0), Param::new(0.0)];
        mask.device = Some(device.into());
        let solid = |level: f32, effects: Vec<Effect>| {
            let mut clip = Clip::new("Solid");
            clip.params = vec![Param::new(0.0), Param::new(0.0), Param::new(level)];
            clip.effects = effects;
            Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) }
        };
        e.render(&show(vec![solid(1.0, vec![]), solid(0.0, vec![mask])]), 0.0, &Signals::default());
        e.read_preview()[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize] as i32
    };
    near(red_at_centre("test kinect at one metre"), 0);
    near(red_at_centre("test kinect seeing nothing"), 255);
}

/// Depth lines over white: a floor sloping away from 0.6 to 1.4 m shows lines and gaps between them; a Kinect seeing
/// nothing leaves it black.
#[test]
fn depth_lines_draw_contours_where_the_kinect_sees_something() {
    engine::put_test_depth((4, 1), &[600, 870, 1130, 1400], Some("test kinect sloping floor"));
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing for lines"));
    let mut e = engine();
    let mut row = |device: &str| {
        let mut lines = Effect::new("Depth lines").unwrap();
        // Near 0.5 m, Far 1.5 m, Spacing, Width, no Scroll, no Kick, Fill on, Mirror off
        let values = [0.5 / 6.0, 1.5 / 6.0, 0.3, 0.2, 0.0, 0.0, 1.0, 0.0];
        lines.params = values.iter().map(|value| Param::new(*value)).collect();
        lines.device = Some(device.into());
        let mut clip = Clip::new("Solid");
        clip.params = vec![Param::new(0.0), Param::new(0.0), Param::new(1.0)];
        clip.effects = vec![lines];
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) };
        e.render(&show(vec![layer]), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        (0..w).map(|x| pixels[((h / 2) * w + x) * 4]).collect::<Vec<u8>>()
    };
    let sloping = row("test kinect sloping floor");
    let (lit, dark) = (sloping.iter().filter(|r| **r > 200).count(), sloping.iter().filter(|r| **r < 30).count());
    assert!(lit > 4 && dark > sloping.len() / 4, "lines and gaps across the floor: {lit} lit, {dark} dark");
    assert!(row("test kinect seeing nothing for lines").iter().all(|r| *r < 5), "black without a reading");
}

/// The inspector's Near / Far preview: a Depth clip of the whole reach with a band past its own values tints what lies
/// in the band (a person at 1 m, the left half) and dims the rest (a wall at 3 m) without cutting it away.
#[test]
fn a_depth_band_tints_what_is_in_it_and_dims_the_rest() {
    engine::put_test_depth((2, 1), &[1000, 3000], Some("test kinect for the band"));
    let mut e = engine();
    let mut clip = Clip::depth();
    // Fill, Mirror off, Near 0, Far all, Colour, View, People, then the band 0.5 to 1.5 m
    let values = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.5 / 6.0, 1.5 / 6.0];
    clip.params = values.iter().map(|value| Param::new(*value)).collect();
    clip.colours = vec![engine::Colour::from([1.0, 0.0, 0.0])];
    clip.device = Some("test kinect for the band".into());
    e.render(&show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Band", 1) }]), 0.0, &Signals::default());
    let pixels = e.read_preview();
    let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
    let at = |x: usize| &pixels[((h / 2) * w + x) * 4..][..3];
    let (person, wall) = (at(w / 4), at(w * 3 / 4));
    assert!(person[0] > person[1] + 60, "the person tinted: {person:?}");
    assert!(wall[0] > 5 && wall[0] == wall[1] && wall[0] < 120, "the wall dimmed grey, not cut: {wall:?}");
}

/// Depth coral grows a pattern out of a body in range and stays black where the Kinect sees nothing.
#[test]
fn depth_coral_grows_out_of_a_body() {
    // a dome on the left half, 0.9 m in its middle to 1.3 m at its rim, so the light has a slope to follow
    let body = |near: u16| {
        let dome: Vec<u16> = (0..32)
            .map(|at| {
                let (x, y) = ((at % 8) as f32, (at / 8) as f32);
                let off = ((x - 1.5).powi(2) + (y - 1.5).powi(2)).sqrt() / 2.2;
                if x < 4.0 && near > 0 { near + (400.0 * off.min(1.0)) as u16 } else { 0 }
            })
            .collect();
        engine::put_test_depth((8, 4), &dome, Some("test kinect for coral"))
    };
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing for coral"));
    // the lit pixels of a Depth coral on `device` after running from `from` to `to` seconds on `e`
    let lit = |e: &mut engine::Engine, device: &str, (from, to): (f32, f32), name: &str| {
        let mut clip = Clip::new("Depth coral");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        // Mirror off; Kick 0, since the test's beat stands still at its start, where a kick drops a burst every step
        clip.params[10] = Param::new(0.0);
        clip.params[7] = Param::new(0.0);
        clip.device = Some(device.into());
        let coral = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Coral", 1) }]);
        for frame in (from * 30.0) as usize..(to * 30.0) as usize {
            let seconds = frame as f32 / 30.0;
            e.render(&coral, seconds, &Signals { seconds, ..Signals::default() });
        }
        let pixels = e.read_preview();
        // with `FRAKTVLIZER_SHOT`, the pictures to look at
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("coral {name}.png")), &pixels);
        }
        pixels.chunks(4).filter(|pixel| pixel[0] > 100).count()
    };
    body(900);
    let mut e = engine();
    let early = lit(&mut e, "test kinect for coral", (0.0, 0.4), "at 0.4 s");
    let later = lit(&mut e, "test kinect for coral", (0.4, 8.0), "at 8 s");
    body(0);
    let gone = lit(&mut e, "test kinect for coral", (8.0, 30.0), "22 s after");
    let none = lit(&mut engine(), "test kinect seeing nothing for coral", (0.0, 2.0), "seeing nothing");
    println!("coral: {early} lit at 0.4 s, {later} at 8 s, {gone} 22 s after the body left, {none} seeing nothing");
    assert!(early > 100 && none == 0, "lit pixels with a body {early}, without {none}");
    assert!(later as f32 > early as f32 * 1.3, "it grows: {early} then {later}");
    assert!((gone as f32) < later as f32 * 0.5, "and dies back once the body has gone: {later} then {gone}");
}

/// Depth dust: dots cover what stands between Near and Far (the left half) and nothing else; once it has gone, the
/// dots it left stay a while and drift, then fade away over Life.
#[test]
fn depth_dust_covers_a_body_and_drifts_off_after_it() {
    let kinect = "test kinect for depth dust";
    let half = |depth: u16| engine::put_test_depth((4, 2), &[depth, depth, 0, 0, depth, depth, 0, 0], Some(kinect));
    half(1000);
    let mut e = engine();
    let mut clip = Clip::new("Depth dust");
    let metres = |m: f32| Param::new(m / engine::DEPTH_RANGE_M);
    // Near, Far, Density, Size, Variety, Perspective, Shrink, Life 0 (half a second), Drift, no Fall, Shed 0, Kick 0,
    // Colour, Fill on, Mirror off, People off
    let values = [0.5, 1.5, 0.5, 0.3, 0.0, 0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    clip.params = values.iter().map(|value| Param::new(*value)).collect();
    (clip.params[0], clip.params[1]) = (metres(0.5), metres(1.5));
    clip.device = Some(kinect.into());
    let dust = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]);
    // the mean red of the columns from `from` to `to` (shares of the width)
    let mut lit = |seconds: f32, from: f32, to: f32| {
        e.render(&dust, seconds, &Signals::default());
        let pixels = e.read_preview();
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let columns = (from * w as f32) as usize..(to * w as f32) as usize;
        let sum: usize = (0..h).flat_map(|y| columns.clone().map(move |x| (y * w + x) * 4)).map(|at| pixels[at] as usize).sum();
        (sum as f32 / (h * columns.len()) as f32, pixels)
    };
    lit(0.0, 0.0, 0.5);
    let (body, on_body) = lit(0.1, 0.05, 0.45);
    let (beside, _) = lit(0.15, 0.55, 0.95);
    assert!(body > 20.0 && beside < 1.0, "dots on the body {body}, beside it {beside}");
    half(0);
    let (left, drifted) = lit(0.3, 0.05, 0.45);
    assert!(left > 5.0, "the dust stays a while: {left}");
    assert_ne!(drifted, on_body, "and drifts");
    let (gone, _) = lit(1.5, 0.0, 1.0);
    assert!(gone < 0.5, "and is gone after its Life: {gone}");
}

/// Depth dust's Density: a body covered at Density 1 lights more of the picture than at 0; moved while it plays, the
/// dots stay (no fresh start, which would leave a frame dark); Variety and Shrink at their ends still draw.
#[test]
fn depth_dust_density_sets_how_many_dots_and_can_be_played() {
    let kinect = "test kinect for density";
    engine::put_test_depth((2, 1), &[1000, 1000], Some(kinect));
    let (mut e, mut seconds) = (engine(), 0.0);
    let mut lit = |density: f32, variety: f32, frames: usize| {
        let mut clip = Clip::new("Depth dust");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        // Mirror off, Shed 0, Kick 0; Density, Variety, Shrink
        clip.params[14] = Param::new(0.0);
        clip.params[10] = Param::new(0.0);
        clip.params[11] = Param::new(0.0);
        (clip.params[2], clip.params[4], clip.params[6]) = (Param::new(density), Param::new(variety), Param::new(1.0));
        clip.device = Some(kinect.into());
        let dust = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]);
        for _ in 0..frames {
            seconds += 1.0 / 30.0;
            e.render(&dust, seconds, &Signals { seconds, ..Signals::default() });
        }
        e.read_preview().chunks(4).filter(|pixel| pixel[0] > 40).count()
    };
    let sparse = lit(0.0, 0.0, 4);
    // one frame after each move: no dark frame of a fresh start
    let (dense, back, varied) = (lit(1.0, 0.0, 1), lit(0.5, 0.0, 1), lit(0.5, 1.0, 1));
    assert!(dense > sparse * 2, "lit at Density 0 {sparse}, at 1 {dense}");
    assert!(back > sparse && back < dense, "at 0.5, a frame after 1: {back}");
    assert!(varied > 0, "with Variety and Shrink: {varied}");
}

/// Depth dust's Shed and Fall: a body standing still in the top half sheds dust that falls into the bottom half; with
/// Shed 0 the bottom half stays dark.
#[test]
fn depth_dust_sheds_off_a_still_body_and_lets_it_fall() {
    let kinect = "test kinect for shedding";
    engine::put_test_depth((4, 2), &[1000, 1000, 1000, 1000, 0, 0, 0, 0], Some(kinect));
    let mut e = engine();
    let mut bottom = |shed: f32| {
        let mut clip = Clip::new("Depth dust");
        // Near 0.5 m, Far 1.5 m, Density, Size, Variety, Perspective, Shrink, Life, Drift, Fall all the way, Shed,
        // Colour, Fill on, Mirror off, People off
        let values = [0.5 / 6.0, 1.5 / 6.0, 0.5, 0.3, 0.0, 0.5, 0.0, 0.5, 0.3, 1.0, shed, 0.0, 0.0, 1.0, 0.0, 0.0];
        clip.params = values.iter().map(|value| Param::new(*value)).collect();
        clip.device = Some(kinect.into());
        let dust = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]);
        for frame in 0..90 {
            let seconds = shed * 100.0 + frame as f32 / 30.0;
            e.render(&dust, seconds, &Signals { seconds, ..Signals::default() });
        }
        let pixels = &e.read_preview();
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let sum: usize = (h * 6 / 10..h).flat_map(|y| (0..w).map(move |x| pixels[(y * w + x) * 4] as usize)).sum();
        sum as f32 / (w * (h - h * 6 / 10)) as f32
    };
    let (still, shed) = (bottom(0.0), bottom(1.0));
    assert!(still < 0.5 && shed > 2.0, "below the body: Shed 0 {still}, Shed 1 {shed}");
}

/// Depth dust with Shed on: a body that comes back where its own dust is still falling (an arm moved down the way
/// it went up) is covered again at once, not only once that dust has died a Life later (user, 2026-12-04).
#[test]
fn depth_dust_covers_a_body_that_comes_back_over_its_own_trail() {
    let kinect = "test kinect for coming back";
    let top = |depth: u16| engine::put_test_depth((4, 2), &[depth, depth, depth, depth, 0, 0, 0, 0], Some(kinect));
    let mut e = engine();
    let mut clip = Clip::new("Depth dust");
    // Near 0.5 m, Far 1.5 m, Density, Size, Variety, Perspective, Shrink, Life 0.5 (about 5 s), Drift, Fall all the
    // way, a little Shed, Colour, Fill on, Mirror off, People off
    let values = [0.5 / 6.0, 1.5 / 6.0, 0.5, 0.3, 0.0, 0.5, 0.0, 0.5, 0.3, 1.0, 0.01, 0.0, 0.0, 1.0, 0.0, 0.0];
    clip.params = values.iter().map(|value| Param::new(*value)).collect();
    clip.device = Some(kinect.into());
    let dust = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]);
    let mut top_lit = |from: f32, to: f32| {
        let mut seconds = from;
        while seconds < to {
            e.render(&dust, seconds, &Signals { seconds, ..Signals::default() });
            seconds += 1.0 / 30.0;
        }
        let pixels = &e.read_preview();
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let sum: usize = (0..h * 4 / 10).flat_map(|y| (0..w).map(move |x| pixels[(y * w + x) * 4] as usize)).sum();
        sum as f32 / (w * (h * 4 / 10)) as f32
    };
    top(1000);
    let covered = top_lit(0.0, 0.5);
    // gone for a second: its dust falls a third of the way down, still alive
    top(0);
    let left = top_lit(0.5, 1.5);
    top(1000);
    let back = top_lit(1.5, 1.6);
    assert!(left < covered * 0.5, "the dust fell away: {covered} then {left}");
    assert!(back > covered * 0.7, "covered again at once: {covered}, back {back}");
}

/// With a Kinect plugged in and the people finder's model in `FRAKTVLIZER_MODELS`: Depth dust with People on for 60 s
/// (the first load on a Mac compiles the model for CoreML, 30 to 50 s)
/// at 1280×720, as the output draws it, printing the frames a second (the model shares the GPU) and what the finder
/// says, and writing the last frame as `people.png` to `FRAKTVLIZER_SHOT`. Run alone, by name, with `--ignored
/// --nocapture`.
#[test]
#[ignore = "needs an Azure Kinect on USB 3 and the people finder's model"]
fn depth_dust_finds_people_on_a_real_kinect() {
    engine::people::set_folder(std::env::var("FRAKTVLIZER_MODELS").expect("FRAKTVLIZER_MODELS").into());
    let mut e = engine();
    let mut clip = Clip::new("Depth dust");
    // Near 0.5 m, Far 4 m, the rest as it starts, Narrow's reach, People on
    let values = [0.5 / 6.0, 4.0 / 6.0, 0.5, 0.3, 0.0, 0.5, 0.0, 0.5, 0.4, 0.5, 0.3, 0.0, 0.0, 1.0, 1.0, 1.0];
    clip.params = values.iter().map(|value| Param::new(*value)).collect();
    let dust =
        Show { width: 1280, height: 720, ..show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]) };
    let start = std::time::Instant::now();
    let (mut frames, mut last_state) = (0, None);
    while start.elapsed().as_secs_f32() < 60.0 {
        let seconds = start.elapsed().as_secs_f32();
        e.render(&dust, seconds, &Signals { seconds, ..Signals::default() });
        e.read_preview();
        frames += 1;
        let state = engine::people::state();
        if last_state.as_ref() != Some(&state) {
            println!("{seconds:.1} s: {state:?}");
            last_state = Some(state);
        }
        if frames % 60 == 0 {
            println!("{seconds:.1} s: {:.1} fps so far", frames as f32 / seconds);
        }
    }
    println!("{frames} frames in 60 s: {:.1} fps; {:?}", frames as f32 / 60.0, engine::depth_error(None));
    let dir = std::path::PathBuf::from(std::env::var("FRAKTVLIZER_SHOT").expect("FRAKTVLIZER_SHOT"));
    save_shot(dir.join("people.png"), &e.read_preview());
}

/// Depth dust with People on: of a wall at 1 m across the whole picture only the person the people finder found
/// (the left half) turns to dots; a mask whose middle depth the depth no longer has (a wall the person just left)
/// counts for nobody; and without a mask People falls back to Near / Far.
#[test]
fn depth_dust_with_people_keeps_only_the_people() {
    let kinect = "test kinect for people";
    let wall = || engine::put_test_depth((4, 2), &[1000; 8], Some(kinect));
    let mut e = engine();
    let mut clip = Clip::new("Depth dust");
    // Near 0.5 m, Far 1.5 m, Density, Size, Variety, Perspective, Shrink, Life 0, Drift, Fall, Shed, Colour, Fill on,
    // Mirror off, People on
    let values = [0.5 / 6.0, 1.5 / 6.0, 0.5, 0.3, 0.0, 0.5, 0.0, 0.0, 0.5, 0.5, 0.3, 0.0, 0.0, 1.0, 0.0, 1.0];
    clip.params = values.iter().map(|value| Param::new(*value)).collect();
    clip.device = Some(kinect.into());
    let dust = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Dust", 1) }]);
    // the mean red of the left and the right half, after a few frames from `start`
    let mut halves = |start: f32| {
        for frame in 0..4 {
            e.render(&dust, start + frame as f32 * 0.05, &Signals::default());
        }
        let pixels = e.read_preview();
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let pixels = &pixels;
        let mean = |from: usize, to: usize| {
            let sum: usize = (0..h).flat_map(|y| (from..to).map(move |x| pixels[(y * w + x) * 4] as usize)).sum();
            sum as f32 / (h * (to - from)) as f32
        };
        (mean(w / 20, w * 9 / 20), mean(w * 11 / 20, w * 19 / 20))
    };
    wall();
    let (left, right) = halves(0.0);
    assert!(left > 20.0 && right > 20.0, "no mask: the whole wall {left} {right}");
    engine::put_test_people((4, 2), &[1000, 1000, 0, 0, 1000, 1000, 0, 0], Some(kinect));
    wall();
    let (left, right) = halves(10.0);
    assert!(left > 20.0 && right < 1.0, "the person {left}, the rest {right}");
    engine::put_test_people((4, 2), &[2000; 8], Some(kinect));
    wall();
    let (left, right) = halves(20.0);
    assert!(left < 1.0 && right < 1.0, "a mask 1 m off the depth counts for nobody: {left} {right}");
}

/// The Depth clip and the Depth mask with People on, over a wall at 1 m with a person on its left half: the clip
/// draws only the person; a black layer masked over white stays black only on the person, white shows round them.
#[test]
fn the_depth_clip_and_mask_with_people_keep_only_the_people() {
    let kinect = "test kinect for people in clips";
    engine::put_test_people((4, 2), &[1000, 1000, 0, 0, 1000, 1000, 0, 0], Some(kinect));
    engine::put_test_depth((4, 2), &[1000; 8], Some(kinect));
    let mut e = engine();
    let mut red_at = |layers: Vec<Layer>, x: f32| {
        e.render(&show(layers), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let px = (x * (PREVIEW_SIZE.0 - 1) as f32) as u32;
        pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + px) * 4) as usize] as i32
    };
    // Fill on, Mirror off, Near 0.5 m, Far 2 m, grey, Wide, People on
    let mut depth = Clip::depth();
    let values = [1.0, 0.0, 0.5 / 6.0, 2.0 / 6.0, 0.0, 0.0, 1.0];
    depth.params = values.iter().map(|value| Param::new(*value)).collect();
    depth.device = Some(kinect.into());
    let clip_layer = || Layer { clips: vec![Some(depth.clone())], playing: Some(0), ..Layer::new("Depth", 1) };
    assert!(red_at(vec![clip_layer()], 0.2) > 50, "the clip draws the person");
    near(red_at(vec![clip_layer()], 0.8), 0);
    let mut mask = Effect::new("Depth mask").unwrap();
    // Near 0.5 m, Far 1.5 m, Softness 0, Fill on, Mirror off, People on
    let values = [0.5 / 6.0, 1.5 / 6.0, 0.0, 1.0, 0.0, 1.0];
    mask.params = values.iter().map(|value| Param::new(*value)).collect();
    mask.device = Some(kinect.into());
    let solid = |level: f32, effects: Vec<Effect>| {
        let mut clip = Clip::new("Solid");
        clip.params = vec![Param::new(0.0), Param::new(0.0), Param::new(level)];
        clip.effects = effects;
        Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) }
    };
    near(red_at(vec![solid(1.0, vec![]), solid(0.0, vec![mask.clone()])], 0.2), 0);
    near(red_at(vec![solid(1.0, vec![]), solid(0.0, vec![mask])], 0.8), 255);
}

/// A black layer with a Depth mask over white: black stays where something is between Near and
/// Far, the white below shows where it is nearer, farther or not measured.
#[test]
fn a_depth_mask_keeps_what_lies_between_near_and_far() {
    put_half_at_one_metre();
    let mut e = engine();
    let mut red_at = |near: f32, far: f32, x: f32| {
        let mut mask = Effect::new("Depth mask").unwrap();
        let metres = |m: f32| Param::new(m / engine::DEPTH_RANGE_M);
        // Softness 0, Fill on, Mirror off
        mask.params = vec![metres(near), metres(far), Param::new(0.0), Param::new(1.0), Param::new(0.0)];
        let solid = |level: f32, effects: Vec<Effect>| {
            let mut clip = Clip::new("Solid");
            clip.params = vec![Param::new(0.0), Param::new(0.0), Param::new(level)];
            clip.effects = effects;
            Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) }
        };
        e.render(&show(vec![solid(1.0, vec![]), solid(0.0, vec![mask])]), 0.0, &Signals::default());
        let pixels = e.read_preview();
        let px = (x * (PREVIEW_SIZE.0 - 1) as f32) as u32;
        pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + px) * 4) as usize] as i32
    };
    near(red_at(0.5, 1.5, 0.2), 0);
    near(red_at(0.5, 1.5, 0.8), 255);
    near(red_at(1.2, 2.0, 0.2), 255);
    near(red_at(0.25, 0.8, 0.2), 255);
}

/// With a Kinect plugged in: a depth clip starts the stream and draws a picture, the stream stops
/// once nothing draws it, and starts again. Run alone, by name, with `--ignored --nocapture`.
#[test]
#[ignore = "needs an Azure Kinect on USB 3"]
fn a_kinect_streams_stops_when_idle_and_starts_again() {
    let mut e = engine();
    let layer = Layer { clips: vec![Some(Clip::depth())], playing: Some(0), ..Layer::new("Depth", 1) };
    let depth = show(vec![layer]);
    let mut lit_within = |seconds: u64| {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(seconds) {
            e.render(&depth, 0.0, &Signals::default());
            if e.read_preview().chunks(4).any(|p| p[0] > 0) {
                return Some(start.elapsed());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        None
    };
    let first = lit_within(10).unwrap_or_else(|| panic!("no depth picture: {:?}", engine::depth_error(None)));
    println!("first picture after {first:?}");
    // nothing draws it for longer than the idle time: the stream ends, then a draw starts it again
    std::thread::sleep(std::time::Duration::from_secs(4));
    let again = lit_within(10).unwrap_or_else(|| panic!("no picture after the restart: {:?}", engine::depth_error(None)));
    println!("picture again after {again:?}");
    assert_eq!(engine::depth_error(None), None);
}

/// With a Kinect plugged in: a Narrow depth clip switches the stream to the narrow mode and draws, and
/// an Infrared clip beside it draws from the same stream. Run alone, by name, with `--ignored --nocapture`.
#[test]
#[ignore = "needs an Azure Kinect on USB 3"]
fn a_kinect_streams_narrow_and_infrared() {
    let mut e = engine();
    let mut depth = Clip::depth();
    depth.params[5] = Param::new(1.0);
    let lit_within = |e: &mut Engine, show: &Show, seconds: u64| {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(seconds) {
            e.render(show, 0.0, &Signals::default());
            if e.read_preview().chunks(4).filter(|p| p[0] > 0).count() > 50 {
                return Some(start.elapsed());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        None
    };
    let narrow = show(vec![Layer { clips: vec![Some(depth)], playing: Some(0), ..Layer::new("Depth", 1) }]);
    let first = lit_within(&mut e, &narrow, 10).unwrap_or_else(|| panic!("no narrow depth picture: {:?}", engine::depth_error(None)));
    println!("narrow depth after {first:?}");
    // a Wide clip shown meanwhile gets the narrow picture, and the inspector says so
    let wide: Vec<f32> = engine::DEPTH_PARAMS.iter().map(|(_, default)| *default).collect();
    assert_eq!(engine::depth_view_elsewhere(engine::Feed::Depth, &wide, None), Some("Narrow"));
    let infrared = show(vec![Layer { clips: vec![Some(Clip::infrared())], playing: Some(0), ..Layer::new("Infrared", 1) }]);
    let lit = lit_within(&mut e, &infrared, 10).unwrap_or_else(|| panic!("no infrared picture: {:?}", engine::depth_error(None)));
    println!("infrared after {lit:?}");
    assert_eq!(engine::depth_error(None), None);
}

/// The depth decode's shaders build on this GPU and run: a frame of zeros with a zero uniform (an image
/// of no pixels) decodes to no readings.
#[test]
fn the_depth_decode_builds_and_runs() {
    let (device, queue) = gpu();
    let mode = kinect::Mode::WfovBinned;
    let pixels = mode.size().0 * mode.size().1;
    let tables = kinect::gpu::Tables { mode, per_pixel: vec![[0.0; 4]; pixels], lookup: vec![0.0; 1024 + 384] };
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut decode = engine::GpuDecode::new(&device, &queue, &tables);
    let params = kinect::gpu::FrameParams {
        uniform: [0; kinect::gpu::UNIFORM_BYTES],
        rotate: std::sync::Arc::new(vec![0.0; pixels * 6]),
        rotation_built: 0,
    };
    decode.decode(&device, &queue, &vec![0; mode.frame_bytes()], &params);
    let (depth, ir) = decode.read(&device, &queue).unwrap();
    assert!(pollster::block_on(scope.pop()).is_none());
    assert!(depth.iter().chain(&ir).all(|&v| v == 0));
}

/// The GPU decode against the CPU decode on a capture (`kinect`'s `matches_dk_link` says how to make one;
/// kept out of the repository, it shows a room). With `FRAKTVLIZER_SHOT=<dir>` it also writes the last
/// frame's GPU depth as `depth.png`, 0.25 m white to 3 m black.
///
/// `KINECT_GOLD=<dir> KINECT_MODE=wfov_2x2binned cargo test -p engine --test render the_gpu_decode_matches_the_cpu_decode -- --ignored --nocapture`
#[test]
#[ignore = "needs a capture in KINECT_GOLD"]
fn the_gpu_decode_matches_the_cpu_decode() {
    let dir = std::path::PathBuf::from(std::env::var("KINECT_GOLD").expect("KINECT_GOLD"));
    let mode = match std::env::var("KINECT_MODE").as_deref() {
        Ok("nfov_unbinned") => kinect::Mode::NfovUnbinned,
        _ => kinect::Mode::WfovBinned,
    };
    let block = std::fs::read(dir.join("calibration_block.bin")).unwrap();
    let json = std::fs::read_to_string(dir.join("calibration.json")).unwrap();
    let (mut cpu, mut gpu_side) = (kinect::Decoder::new(mode, &block, &json).unwrap(), kinect::Decoder::new(mode, &block, &json).unwrap());
    let (device, queue) = gpu();
    let mut decode = engine::GpuDecode::new(&device, &queue, &gpu_side.gpu_tables().expect("a mode the shader decodes"));
    let (width, height) = mode.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    let mut frame = 0;
    let mut last = Vec::new();
    while let Ok(raw) = std::fs::read(dir.join(format!("raw_{frame}.bin"))) {
        cpu.decode(&raw, &mut depth, &mut ir).unwrap();
        let params = gpu_side.follow(&raw).unwrap();
        let started = std::time::Instant::now();
        decode.decode(&device, &queue, &raw, &params);
        let (gpu_depth, gpu_ir) = decode.read(&device, &queue).unwrap();
        let took = started.elapsed();
        let both = depth.iter().zip(&gpu_depth).filter(|&(&a, &b)| a != 0 && b != 0).count();
        let either = depth.iter().zip(&gpu_depth).filter(|&(&a, &b)| a != 0 || b != 0).count();
        let close = depth.iter().zip(&gpu_depth).filter(|&(&a, &b)| a != 0 && b != 0 && a.abs_diff(b) <= 1).count();
        let exact = depth.iter().zip(&gpu_depth).filter(|&(&a, &b)| a == b).count();
        let farthest = depth.iter().zip(&gpu_depth).filter(|&(&a, &b)| a != 0 && b != 0).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
        let ir_close = ir.iter().zip(&gpu_ir).filter(|&(&a, &b)| a.abs_diff(b) <= 1).count();
        let share = |n: usize, of: usize| 100.0 * n as f64 / of.max(1) as f64;
        println!(
            "frame {frame}: {took:.1?} with readback, exact {:.3}%, valid in both {both} of {either} ({:.3}%), within 1 mm {:.3}% \
             (farthest {farthest} mm), IR within 1 {:.3}%",
            share(exact, depth.len()),
            share(both, either),
            share(close, both),
            share(ir_close, ir.len()),
        );
        // a pixel on a gate's edge may fall either side of it, and one on the de-alias table's edge into the next wrap
        assert!(share(both, either) >= 99.5 && share(close, both) >= 99.9 && share(ir_close, ir.len()) >= 99.9);
        last = gpu_depth;
        frame += 1;
    }
    assert!(frame > 0, "no raw_0.bin in {}", dir.display());
    if let Some(shot) = std::env::var_os("FRAKTVLIZER_SHOT") {
        let grey = |mm: u16| if mm == 0 { 0 } else { (255.0 * (3000.0 - mm as f32) / 2750.0).clamp(0.0, 255.0) as u8 };
        let rgba: Vec<u8> = last.iter().flat_map(|&mm| [grey(mm), grey(mm), grey(mm), 255]).collect();
        engine::save_picture(&std::path::Path::new(&shot).join("depth.png"), (width as u32, height as u32), &rgba).unwrap();
        // and as the depth camera's cloud, turned a little so its depth shows (seen through a pinhole, not the lens)
        engine::put_test_cloud((width, height), &last);
        let mut object = engine::Object::depth_camera();
        object.placement[4].value = 0.6;
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let mut e = Engine::new(device.clone(), queue.clone(), 1280, 720);
        e.render(&Show { width: 1280, height: 720, objects: vec![object], ..show(vec![layer]) }, 1.0, &Signals::default());
        save_shot(std::path::Path::new(&shot).join("cloud.png"), &e.read_preview());
    }
}

/// Key effects make their layer see-through where they key, so the layer below shows; effects
/// after a key pass its see-through parts on. The other camera effects on a flat picture.
#[test]
fn keys_let_the_layer_below_show_and_camera_effects_draw() {
    let mut e = engine();
    let effect = |kind: &str, values: &[f32]| {
        let mut effect = Effect::new(kind).unwrap();
        for (param, value) in effect.params.iter_mut().zip(values) {
            *param = Param::new(*value);
        }
        effect
    };
    // a Solid of `hue`, `saturation`, `level` with clip effects
    let solid = |values: [f32; 3], effects: Vec<Effect>| {
        let mut clip = Clip::new("Solid");
        clip.params = values.iter().map(|value| Param::new(*value)).collect();
        clip.effects = effects;
        Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) }
    };
    let white = || solid([0.0, 0.0, 1.0], vec![]);
    let green = [0.3333, 1.0, 1.0];
    // green over white: red is a quarter without the key, the white below with it
    near(centre(&mut e, vec![white(), solid(green, vec![])]), 64);
    near(centre(&mut e, vec![white(), solid(green, vec![effect("Chroma key", &[])])]), 255);
    // an effect after the key keeps the hole
    near(centre(&mut e, vec![white(), solid(green, vec![effect("Chroma key", &[]), effect("Invert", &[])])]), 255);
    // grey is never keyed
    near(centre(&mut e, vec![white(), solid([0.3333, 0.0, 0.5], vec![effect("Chroma key", &[])])]), 128);
    // a dark layer keyed by brightness, and a bright one with Invert
    near(centre(&mut e, vec![white(), solid([0.0, 0.0, 0.0], vec![effect("Brightness key", &[])])]), 255);
    near(centre(&mut e, vec![solid([0.0, 0.0, 1.0], vec![effect("Brightness key", &[0.15, 0.2, 1.0])])]), 0);
    // half the layer's opacity and a key both count
    let mut half = solid(green, vec![effect("Chroma key", &[])]);
    half.opacity = Param::new(0.5);
    near(centre(&mut e, vec![white(), half]), 255);
    // the others on a flat picture: no edges, no movement, a level either side of the threshold, the thermal top
    near(centre(&mut e, vec![solid([0.0, 0.0, 1.0], vec![effect("Edges", &[])])]), 0);
    near(centre(&mut e, vec![solid([0.0, 0.0, 1.0], vec![effect("Movement", &[])])]), 0);
    near(centre(&mut e, vec![solid([0.0, 0.0, 0.7], vec![effect("Threshold", &[])])]), 255);
    near(centre(&mut e, vec![solid([0.0, 0.0, 0.3], vec![effect("Threshold", &[])])]), 0);
    near(centre(&mut e, vec![solid([0.0, 0.0, 1.0], vec![effect("Thermal", &[])])]), 255);
}

/// An image clip draws its picture fitted into the composition, see-through parts and bars showing the layer below, once its
/// file has decoded; Size scales it about X and Y; a folder shows its pictures by name, the next
/// one every Every beats.
#[test]
fn image_clips_fit_their_picture_and_folders_step_on_the_beat() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-image-clip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 4 × 2, a little wider than the 16:9 composition: it fills the width. Left half red, right half see-through red.
    let mut picture = image::RgbaImage::new(4, 2);
    for (x, _, pixel) in picture.enumerate_pixels_mut() {
        *pixel = image::Rgba([255, 0, 0, if x < 2 { 255 } else { 0 }]);
    }
    picture.save(dir.join("a.png")).unwrap();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 255, 255, 255])).save(dir.join("b.png")).unwrap();
    let red_at = |e: &mut Engine, clip: &Clip, beat: f32, x: f32| {
        let layers = vec![Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Image", 1) }];
        let signals = Signals { beat, ..Signals::default() };
        // the file decodes on a thread of its own: nothing is drawn until it is in
        for _ in 0..200 {
            e.render(&show(layers.clone()), 0.0, &signals);
            let pixels = e.read_preview();
            let at = |x: f32| pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + (x * PREVIEW_SIZE.0 as f32) as u32) * 4) as usize] as i32;
            if at(0.25) > 0 {
                return at(x);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the picture never decoded");
    };
    let mut e = engine();
    let file = Clip::video(&dir.join("a.png"));
    assert_eq!(file.params.len(), engine::IMAGE_PARAMS.len());
    near(red_at(&mut e, &file, 0.0, 0.25), 255);
    near(red_at(&mut e, &file, 0.0, 0.75), 0);
    let mut small = file.clone();
    small.params[0].value = 0.25; // half the fitted size, about the centre
    near(red_at(&mut e, &small, 0.0, 0.1), 0);
    near(red_at(&mut e, &small, 0.0, 0.4), 255);
    // see-through parts and the bars show the layer below (white), whose green the red picture has none of;
    // Background Black fills them black again
    let green_over_white = |e: &mut Engine, clip: &Clip| {
        let over_white =
            show(vec![layer("Solid", Blend::Normal, 1.0), Layer { clips: vec![Some(clip.clone())], ..layer("Solid", Blend::Normal, 1.0) }]);
        e.render(&over_white, 0.0, &Signals::default());
        let pixels = e.read_preview();
        let green_at =
            |x: f32| pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + (x * PREVIEW_SIZE.0 as f32) as u32) * 4 + 1) as usize] as i32;
        [green_at(0.1), green_at(0.4), green_at(0.6)]
    };
    // bar, picture, see-through part
    for (got, want) in green_over_white(&mut e, &small).into_iter().zip([255, 0, 255]) {
        near(got, want);
    }
    let mut black = small.clone();
    black.params[5].value = 1.0;
    for got in green_over_white(&mut e, &black) {
        near(got, 0);
    }
    let folder = Clip::video(&dir);
    near(red_at(&mut e, &folder, 0.0, 0.25), 255);
    // the second picture, white all over, from beat 4
    near(red_at(&mut e, &folder, 4.0, 0.75), 255);
    near(red_at(&mut e, &folder, 8.0, 0.75), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}
