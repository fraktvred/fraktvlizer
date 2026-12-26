//! 3D sources: shapes, models, text and SVG, every preset, Post, the 3D view.

use super::*;

/// The depth camera's cloud draws lit white where something was measured, round the middle, with the
/// background showing round it; a cloud put in by hand, so no Kinect opens. A square 1.5 m away
/// (the cloud's middle) in front of nothing measured. With `FRAKTVLIZER_SHOT=<dir>` it writes
/// `3d-depth-camera.png`.
#[test]
fn the_depth_camera_draws_its_cloud() {
    let (width, height) = (64, 64);
    let depth: Vec<u16> =
        (0..width * height).map(|at| if (16..48).contains(&(at % width)) && (16..48).contains(&(at / width)) { 1500 } else { 0 }).collect();
    engine::put_test_cloud((width, height), &depth);
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let object = engine::Object::depth_camera();
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 640, height: 360, background: [0.6, 0.0, 0.0].into(), objects: vec![object], ..show(vec![layer]) };
    engine.render(&show, 1.0, &Signals::default());
    let pixels = engine.read_preview();
    let at = |x: u32, y: u32| {
        let i = ((y * PREVIEW_SIZE.0 + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let (middle, corner) = (at(PREVIEW_SIZE.0 / 2, PREVIEW_SIZE.1 / 2), at(4, 4));
    assert!(middle[1] > 60 && middle[0] == middle[1] && middle[1] == middle[2], "lit white in the middle: {middle:?}");
    assert!(corner[0] > 140 && corner[1] == 0, "the background shows round it: {corner:?}");
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(std::path::Path::new(&dir).join("3d-depth-camera.png"), &pixels);
    }
}

/// The depth camera takes the Surface presets that draw dots, Particles and Points: its cloud as a cloud of
/// points. With `FRAKTVLIZER_SHOT=<dir>` it writes `3d-depth-camera-<preset>.png`.
#[test]
fn the_depth_camera_draws_as_particles_and_points() {
    let (width, height) = (64, 64);
    let depth: Vec<u16> =
        (0..width * height).map(|at| if (16..48).contains(&(at % width)) && (16..48).contains(&(at / width)) { 1500 } else { 0 }).collect();
    engine::put_test_cloud((width, height), &depth);
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    for preset in ["Particles", "Points"] {
        let mut object = engine::Object::depth_camera();
        object.children.extend(engine::Child::new(preset));
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        // a few frames, so the preset's pipelines are built
        let mut lit = 0;
        for _ in 0..200 {
            engine.render(&show, 1.0, &Signals::default());
            lit = engine.read_preview().chunks(4).filter(|p| p[0] > 40).count();
            if lit > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(lit > 0, "{preset} draws the cloud");
        if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("3d-depth-camera-{}.png", preset.to_lowercase())), &engine.read_preview());
        }
    }
}

/// With a Kinect plugged in: the depth camera's cloud draws in its colour camera's colours, and a frame
/// with a new cloud each time stays quick (the upload included). `FRAKTVLIZER_SHOT=<dir>` writes
/// `3d-depth-camera-live.png` (after a second, so the colours have come).
/// Run alone, by name, with `--ignored --nocapture`.
#[test]
#[ignore = "needs an Azure Kinect on USB 3"]
fn a_kinect_cloud_draws_live() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 1280, 720);
    // in the colour camera's colours (the Camera source must be the Kinect's), turned a little so the depth shows
    let mut object = engine::Object::depth_camera();
    object.texture = Param::new(1.0);
    object.placement[4].value = 0.56;
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 1280, height: 720, objects: vec![object], ..show(vec![layer]) };
    let start = std::time::Instant::now();
    let mut lit = false;
    while !lit && start.elapsed() < std::time::Duration::from_secs(10) {
        engine.render(&show, 1.0, &Signals::default());
        // a room the camera sees little of makes a small cloud
        lit = engine.read_preview().chunks(4).filter(|p| p[0] > 30).count() > 10;
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert!(lit, "no cloud: {:?}", engine::depth_error(None));
    println!("first cloud after {:.1?}", start.elapsed());
    let mut slowest = std::time::Duration::ZERO;
    for _ in 0..60 {
        let frame = std::time::Instant::now();
        engine.render(&show, 1.0, &Signals::default());
        slowest = slowest.max(frame.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    println!("slowest of 60 frames on the CPU: {slowest:.1?}");
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(std::path::Path::new(&dir).join("3d-depth-camera-live.png"), &engine.read_preview());
    }
}

/// Each common shape draws lit white in the middle of the picture with the background showing round
/// it (a 3D clip is see-through around its object), as a clip's layer blends; with
/// `FRAKTVLIZER_SHOT=<dir>` it writes each as `3d-<shape>.png`, turned a little so its sides show.
#[test]
fn every_shape_draws_on_a_see_through_layer() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::var_os("FRAKTVLIZER_SHOT");
    for name in engine::SHAPES {
        let mut object = engine::Object::shape(name);
        // turned and tilted a little, as the shot shows it
        (object.placement[4].value, object.placement[5].value) = (0.58, 0.45);
        let clip = Clip::of_object(&object);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, background: [0.6, 0.0, 0.0].into(), objects: vec![object], ..show(vec![layer]) };
        engine.render(&show, 1.0, &Signals::default());
        let pixels = engine.read_preview();
        let at = |x: u32, y: u32| {
            let i = ((y * PREVIEW_SIZE.0 + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let (middle, corner) = (at(PREVIEW_SIZE.0 / 2, PREVIEW_SIZE.1 / 2), at(4, 4));
        assert!(middle[1] > 60 && middle[0] == middle[1] && middle[1] == middle[2], "{name} is lit white in the middle: {middle:?}");
        assert!(corner[0] > 140 && corner[1] == 0, "{name}: the background shows round it, {corner:?}");
        if let Some(dir) = &dir {
            save_shot(std::path::Path::new(dir).join(format!("3d-{}.png", name.to_lowercase())), &pixels);
        }
    }
    // halfway through a Difference from one 3D clip to another what is round them still shows
    let (cube, torus) = (engine::Object::shape("Cube"), engine::Object::shape("Torus"));
    let layer = Layer { clips: vec![Some(Clip::of_object(&torus))], playing: Some(0), ..Layer::new("3D", 1) };
    let mut show =
        Show { width: 640, height: 360, background: [0.6, 0.0, 0.0].into(), objects: vec![cube.clone(), torus], ..show(vec![layer]) };
    let difference = Transition { kind: TransitionKind::Difference, length: 4.0, beats: true };
    show.layers[0].fade = Some(Fade::new(Some(Clip::of_object(&cube)), difference, &Signals::default()));
    engine.render(&show, 1.0, &Signals { beat: 2.0, ..Signals::default() });
    let corner = &engine.read_preview()[(4 * PREVIEW_SIZE.0 + 4) as usize * 4..][..3];
    assert!(corner[0] > 140 && corner[1] == 0, "the background shows round a transition: {corner:?}");
    // halfway through a Fade from an opaque clip to a 3D one, the old picture round the object is at half, not a quarter
    show.background = [0.0; 3].into();
    show.layers[0].clips = vec![Some(Clip::new("Solid"))];
    show.layers[0].fade = None;
    engine.render(&show, 1.0, &Signals::default());
    let alone = engine.read_preview()[(4 * PREVIEW_SIZE.0 + 4) as usize * 4] as i32;
    show.layers[0].clips = vec![Some(Clip::of_object(&cube))];
    let fade = Transition { kind: TransitionKind::Fade, length: 4.0, beats: true };
    show.layers[0].fade = Some(Fade::new(Some(Clip::new("Solid")), fade, &Signals::default()));
    engine.render(&show, 1.0, &Signals { beat: 2.0, ..Signals::default() });
    let halfway = engine.read_preview()[(4 * PREVIEW_SIZE.0 + 4) as usize * 4] as i32;
    assert!(alone > 100 && (halfway - alone / 2).abs() <= 6, "Solid alone {alone}, halfway out {halfway}");
}

/// A model's own colours show by its Texture: at 0 it is lit white as before, at 1 the image its
/// material names (red), halfway between; a shape at Texture 1 stays white (nothing of its own to show).
/// `FRAKTVLIZER_SHOT=<dir>` writes each as `texture-<amount>.png`.
#[test]
fn texture_shows_a_models_own_colours() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::temp_dir().join(format!("fraktvlizer-texture-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("red.gltf");
    std::fs::write(&file, engine::test_painted_gltf([255, 0, 0])).unwrap();
    let shot = std::env::var_os("FRAKTVLIZER_SHOT");
    let mut draw = |object: engine::Object, name: &str| {
        let clip = Clip::of_object(&object);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        // the model is read on its own thread: draw until it is there
        let mut pixels = Vec::new();
        for _ in 0..200 {
            engine.render(&show, 1.0, &Signals::default());
            pixels = engine.read_preview();
            let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
            if pixels[i..i + 3].iter().any(|c| *c > 0) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if let Some(dir) = &shot {
            save_shot(std::path::Path::new(dir).join(format!("texture-{name}.png")), &pixels);
        }
        let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
        [pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32]
    };
    let model = |texture: f32| {
        let info = engine::model_info(&file.to_string_lossy()).unwrap();
        let mut object = engine::Object::file(&file.to_string_lossy(), &info);
        assert_eq!(object.texture.value, 1.0, "a new model starts showing its colours");
        object.texture.value = texture;
        object
    };
    let white = draw(model(0.0), "0");
    assert!(white[0] > 60 && white[0] == white[1] && white[1] == white[2], "Texture 0 is lit white: {white:?}");
    let red = draw(model(1.0), "1");
    assert!(red[0] > 60 && red[1] < 8 && red[2] < 8, "Texture 1 is the image's red: {red:?}");
    let half = draw(model(0.5), "0.5");
    assert!(half[0] > half[1] + 20 && half[1] > 20, "halfway is between: {half:?}");
    let mut cube = engine::Object::shape("Cube");
    cube.texture.value = 1.0;
    let cube = draw(cube, "cube");
    assert!(cube[0] == cube[1] && cube[1] == cube[2], "a shape has nothing of its own: {cube:?}");
    // on a see-through surface the paint colours the glow, and a Colour picked mixes in with it
    let glass = |colour: f32| {
        let mut object = model(1.0);
        let mut film = engine::Child::new("Iridescent").unwrap();
        film.params[1].value = 0.0;
        film.params[3].value = colour;
        object.children.push(film);
        object
    };
    let painted = draw(glass(0.0), "iridescent-0");
    assert!(painted[0] > painted[1] + 20 && painted[0] > painted[2] + 20, "Colour 0 shows the paint: {painted:?}");
    let coloured = draw(glass(0.55), "iridescent-0.55");
    assert!(coloured[2] > painted[2] + 10, "a picked Colour (a magenta here) mixes in: {coloured:?} {painted:?}");
    assert!(coloured[0] > coloured[2] + 10, "and the paint's red stays: {coloured:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every bundled object (`engine::BUNDLED`) loads from the bytes built into the app and draws
/// something in the middle of the picture. `FRAKTVLIZER_SHOT=<dir>` writes each as `object-<name>.png`.
#[test]
fn every_bundled_object_draws() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let shot = std::env::var_os("FRAKTVLIZER_SHOT");
    for model in &engine::BUNDLED {
        let mut object = engine::Object::model(model.name);
        (object.placement[4].value, object.placement[5].value) = (0.58, 0.47);
        let clip = Clip::of_object(&object);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        let mut lit = 0;
        let mut pixels = Vec::new();
        // read on its own thread: drawn once it is there
        for _ in 0..300 {
            engine.render(&show, 1.0, &Signals::default());
            pixels = engine.read_preview();
            lit = pixels.chunks(4).filter(|p| p[..3].iter().any(|c| *c > 16)).count();
            if lit > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if let Some(dir) = &shot {
            save_shot(std::path::Path::new(dir).join(format!("object-{}.png", model.name.to_lowercase().replace(' ', "-"))), &pixels);
        }
        assert!(lit > 100, "{} draws: {lit} pixels lit", model.name);
    }
}

/// Not a check: the model file `FRAKTVLIZER_MODEL` at Texture 1, at 0.5, and at 1 under Toon,
/// Particles, Voxels and Chrome, written to the directory `FRAKTVLIZER_SHOT` as `model-<look>.png`.
#[test]
#[ignore]
fn look_at_a_model() {
    let (Ok(path), Some(dir)) = (std::env::var("FRAKTVLIZER_MODEL"), std::env::var_os("FRAKTVLIZER_SHOT")) else { return };
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 1280, 720);
    let info = engine::model_info(&path).unwrap();
    for (look, texture, surface) in [
        ("plain", 1.0, None),
        ("half", 0.5, None),
        ("toon", 1.0, Some("Toon")),
        ("particles", 1.0, Some("Particles")),
        ("voxels", 1.0, Some("Voxels")),
        ("chrome", 1.0, Some("Chrome")),
    ] {
        let mut object = engine::Object::file(&path, &info);
        // large, so a preview shows the materials
        (object.placement[0].value, object.placement[4].value, object.placement[5].value) = (0.9, 0.58, 0.56);
        object.texture.value = texture;
        object.children.extend(surface.and_then(engine::Child::new));
        let clip = Clip::of_object(&object);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 1280, height: 720, objects: vec![object], ..show(vec![layer]) };
        for _ in 0..100 {
            engine.render(&show, 1.0, &Signals::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        save_shot(std::path::Path::new(&dir).join(format!("model-{look}.png")), &engine.read_preview());
    }
}

/// A 3D clip's picture (a thumbnail, the 3D tab's view) is drawn once its object is set, lit in the
/// middle of its cell and black round it; without the object it is not drawn.
#[test]
fn a_3d_clip_draws_as_a_picture() {
    let mut e = engine();
    let (device, queue) = gpu();
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let sphere = engine::Object::shape("Sphere");
    let clip = Clip::of_object(&sphere);
    let draw = |e: &mut Engine| e.render_pictures(&[(&clip, (0, 0), 0)], 0.0, &Signals::default(), &view, 2, (32, 18));
    assert_eq!(draw(&mut e), [false], "no object set");
    e.set_objects(std::slice::from_ref(&sphere));
    assert_eq!(draw(&mut e), [true]);
    let at = |x, y| texture_at(&device, &queue, &atlas, x, y);
    assert!(at(16, 9) > 80, "lit in the middle: {}", at(16, 9));
    near(at(1, 1), 0);
}

/// Not a check: the 3D tab's view as the pictures thread draws it (`output::VIEW_SIZE`, one cell
/// as large as its engine), a Torus turned a little, to the PNG FRAKTVLIZER_SHOT names.
#[test]
#[ignore]
fn render_the_3d_view() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let (size, (device, queue)) = ((1600, 900), gpu());
    let mut e = Engine::new(device.clone(), queue.clone(), size.0, size.1);
    let picture = engine::preview_texture(&device, size);
    let view = picture.create_view(&Default::default());
    // FRAKTVLIZER_SHAPE and FRAKTVLIZER_PRESETS ("Particles,Studio", "Voxels:0") draw another, as the app does: heavy ones at half
    e.heavy_at_half = true;
    e.pictures_keep_alpha = true;
    let mut torus = engine::Object::shape(&std::env::var("FRAKTVLIZER_SHAPE").unwrap_or_else(|_| "Torus".into()));
    (torus.placement[4].value, torus.placement[5].value) = (0.56, 0.42);
    let presets = std::env::var("FRAKTVLIZER_PRESETS").unwrap_or_default();
    // a preset may carry its values: "Voxels:0:0.2"
    torus.children = presets
        .split(',')
        .filter_map(|preset| {
            let mut parts = preset.split(':');
            let mut child = engine::Child::new(parts.next()?)?;
            for (param, value) in child.params.iter_mut().zip(parts) {
                param.value = value.parse().ok()?;
            }
            Some(child)
        })
        .collect();
    e.set_objects(std::slice::from_ref(&torus));
    let clip = Clip::of_object(&torus);
    assert_eq!(e.render_pictures(&[(&clip, (0, 0), 0)], 0.0, &Signals::default(), &view, 1, size), [true]);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (size.0 * size.1 * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: None };
    encoder.copy_texture_to_buffer(picture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, picture.size());
    engine::submit(&queue, [encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let pixels = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    println!("corner alpha {}", pixels[3]);
    engine::save_picture(std::path::Path::new(&path), size, &pixels).unwrap();
}

/// Not a check: one 3D source under presets at several moments, side by side in one PNG (each moment
/// a `PREVIEW_SIZE` frame of the real render, over a grey background so what is see-through shows), to
/// look at a preset. Frames are rendered every sixteenth of a beat at 120 BPM, so Trails and Spin's sum
/// run as on the output.
/// - `FRAKTVLIZER_SHOT`: the PNG to write.
/// - `FRAKTVLIZER_SHAPE`: a common or crazy shape's, a Generative source's or a bundled object's name; Cube.
/// - `FRAKTVLIZER_PRESETS`: rows top to bottom, each a preset or Post effect name with its values by
///   position after colons: "Spin:0:0.3,Twist,Chromatic aberration:0.5".
/// - `FRAKTVLIZER_BEATS`: the moments, "0.25,0.75,1.25,1.75" by default.
/// - `FRAKTVLIZER_BACKGROUND`: "r,g,b" 0..1, 0.25 grey by default.
/// - `FRAKTVLIZER_LOUD=1`: a kick on every beat in the bands and the spectrum (else silence).
/// - `FRAKTVLIZER_SIZE`: "w,h", each frame drawn and kept at that size (else `PREVIEW_SIZE` of a 640 × 360 render).
///
/// `FRAKTVLIZER_SHAPE=Fraktvred logo` draws the bundled logo extruded, as New › Write makes it.
#[test]
#[ignore]
fn render_a_3d_strip() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let (device, queue) = gpu();
    let size: Option<(u32, u32)> = std::env::var("FRAKTVLIZER_SIZE").ok().map(|size| {
        let (w, h) = size.split_once(',').expect("FRAKTVLIZER_SIZE is w,h");
        (w.trim().parse().unwrap(), h.trim().parse().unwrap())
    });
    let (render_w, render_h) = size.unwrap_or((640, 360));
    let mut engine = Engine::new(device.clone(), queue.clone(), render_w, render_h);
    // at a size of its own each frame is copied whole into a texture and read back
    let big = size.map(|size| (size, engine::preview_texture(&device, size)));
    let read = |engine: &mut Engine| -> Vec<u8> {
        let Some(((w, h), texture)) = &big else { return engine.read_preview() };
        engine.copy_to(&texture.create_view(&Default::default()));
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (w * h * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, texture.size());
        engine::submit(&queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        buffer.slice(..).get_mapped_range().unwrap().to_vec()
    };
    let name = std::env::var("FRAKTVLIZER_SHAPE").unwrap_or_else(|_| "Cube".into());
    let mut object = if name == engine::LOGO {
        engine::Object::svg(engine::LOGO)
    } else if engine::BUNDLED.iter().any(|model| model.name == name) {
        engine::Object::model(&name)
    } else if engine::CRAZY.iter().any(|def| def.name == name) {
        engine::Object::crazy(&name)
    } else if engine::GENERATIVE.iter().any(|def| def.name == name) {
        engine::Object::generative(&name)
    } else {
        engine::Object::shape(&name)
    };
    // turned a little so its sides show; the logo faces the view, as New makes it
    if name != engine::LOGO {
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
    }
    let presets = std::env::var("FRAKTVLIZER_PRESETS").unwrap_or_default();
    for preset in presets.split(',').filter(|preset| !preset.trim().is_empty()) {
        let mut parts = preset.split(':');
        let kind = parts.next().unwrap().trim();
        let mut child = engine::Child::new(kind).unwrap_or_else(|| panic!("no preset or Post effect {kind}"));
        for (param, value) in child.params.iter_mut().zip(parts) {
            param.value = value.trim().parse().unwrap_or_else(|_| panic!("{value} is no number"));
        }
        object.children.push(child);
    }
    let background = std::env::var("FRAKTVLIZER_BACKGROUND").map_or([0.25; 3], |rgb| {
        let rgb: Vec<f32> = rgb.split(',').map(|c| c.trim().parse().unwrap()).collect();
        [rgb[0], rgb[1], rgb[2]]
    });
    let beats: Vec<f32> = std::env::var("FRAKTVLIZER_BEATS")
        .unwrap_or_else(|_| "0.25,0.75,1.25,1.75".into())
        .split(',')
        .map(|beat| beat.trim().parse().unwrap())
        .collect();
    let loud = std::env::var("FRAKTVLIZER_LOUD").is_ok_and(|loud| !loud.is_empty() && loud != "0");
    let signals = |beat: f32| {
        let kick = if loud { (-beat.fract() * 4.0).exp() } else { 0.0 };
        let mut spectrum = [0.0; engine::SPECTRUM_BINS];
        for (bin, level) in spectrum.iter_mut().enumerate() {
            *level = kick * (1.0 - bin as f32 / engine::SPECTRUM_BINS as f32);
        }
        Signals { beat, seconds: beat * 0.5, bands: [kick, kick * 0.5, kick * 0.3], spectrum, bpm: 120.0, ..Signals::default() }
    };
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: render_w, height: render_h, background: background.into(), objects: vec![object], ..show(vec![layer]) };
    // meshes and pipelines are made on threads: wait until the first frame draws something
    let empty = {
        engine.render(&show, 1.0, &signals(0.0));
        read(&mut engine)
    };
    for _ in 0..300 {
        engine.render(&show, 1.0, &signals(0.0));
        if read(&mut engine) != empty {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (width, height) = size.map_or((PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize), |(w, h)| (w as usize, h as usize));
    let mut strip = vec![0u8; width * beats.len() * height * 4];
    let mut step = 0;
    for (n, beat) in beats.iter().enumerate() {
        while (step as f32) / 16.0 < *beat {
            engine.render(&show, 1.0, &signals(step as f32 / 16.0));
            step += 1;
        }
        engine.render(&show, 1.0, &signals(*beat));
        let pixels = read(&mut engine);
        for row in 0..height {
            let to = (row * width * beats.len() + n * width) * 4;
            strip[to..to + width * 4].copy_from_slice(&pixels[row * width * 4..(row + 1) * width * 4]);
        }
    }
    engine::save_picture(std::path::Path::new(&path), ((width * beats.len()) as u32, height as u32), &strip).unwrap();
}

/// Stutter holds the rows above it on its Step: a Spin above a Stutter of a beat has not moved off
/// its first pose by beat 0.9, where one without it has, and Amount 0 leaves it smooth; a Spin below it moves on.
#[test]
fn stutter_holds_the_rows_above_it() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 320, 180);
    let mut draw = |children: &[(&str, &[f32])]| {
        let mut object = engine::Object::shape("Cube");
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        for (kind, values) in children {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(*values) {
                param.value = *value;
            }
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 320, height: 180, objects: vec![object], ..show(vec![layer]) };
        for beat in [0.0, 0.3, 0.6, 0.9] {
            engine.render(&show, 1.0, &Signals { beat, ..Signals::default() });
        }
        engine.read_preview()
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let spin: (&str, &[f32]) = ("Spin", &[0.0, 0.5]);
    let bare = draw(&[]);
    assert!(differ(&bare, &draw(&[spin])) > 500, "a Spin turns the cube by beat 0.9");
    assert_eq!(differ(&bare, &draw(&[spin, ("Stutter", &[1.0, 1.0])])), 0, "held on its first pose for a beat");
    assert!(differ(&bare, &draw(&[spin, ("Stutter", &[1.0, 0.0])])) > 500, "Amount 0 leaves it smooth");
    assert!(differ(&bare, &draw(&[("Stutter", &[1.0, 1.0]), spin])) > 500, "a Spin below it moves on");
}

/// Each first-version preset on a Cube: it changes the picture; Amount 0 and a closed eye change
/// nothing; a Twist above a Ring twists each copy, below it the whole ring, so their order shows.
/// With `FRAKTVLIZER_SHOT=<dir>` each is written as `preset-<name>.png`.
#[test]
fn presets_change_the_picture_in_their_order() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::var_os("FRAKTVLIZER_SHOT");
    // FRAKTVLIZER_SHAPE draws the pictures on another shape, to look at; the checks are the Cube's
    let shape = std::env::var("FRAKTVLIZER_SHAPE").unwrap_or_else(|_| "Cube".into());
    let check = shape == "Cube";
    let mut draw = |children: &[(&str, &[f32], bool)], name: &str| {
        let mut object = engine::Object::shape(&shape);
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        for (kind, values, enabled) in children {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(*values) {
                param.value = *value;
            }
            child.enabled = *enabled;
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        // the beat moves on, so Spin has turned
        for beat in [0.0, 0.5, 1.0] {
            engine.render(&show, 1.0, &Signals { beat, ..Signals::default() });
        }
        let pixels = engine.read_preview();
        if let Some(dir) = &dir {
            save_shot(std::path::Path::new(dir).join(format!("preset-{name}.png")), &pixels);
        }
        pixels
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = draw(&[], "bare");
    // a quarter turn of a cube looks like none: Spin turns it 54° here
    let presets: [(&str, &[f32], &str); 12] = [
        ("Spin", &[0.4, 0.3], "spin"),
        ("Twist", &[], "twist"),
        ("Ring", &[], "ring"),
        ("Wireframe", &[], "wireframe"),
        ("Neon rim", &[], "neon-rim"),
        // at beat 1 a Pulse every beat is at its biggest and an Orbit every beat at its widest
        ("Pulse", &[], "pulse"),
        ("Orbit", &[0.0, 0.5, 0.0], "orbit"),
        // a beat of tumbling is about 85° round a slanted axis; at beat 1 a Shake every beat hits
        ("Tumble", &[0.8, 1.0], "tumble"),
        ("Shake", &[0.0, 1.0, 0.5], "shake"),
        ("Explode", &[], "explode"),
        ("Chrome", &[], "chrome"),
        ("Particles", &[], "particles"),
    ];
    for (kind, values, name) in presets {
        let with = draw(&[(kind, values, true)], name);
        assert!(!check || differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &draw(&[(kind, values, false)], "off")), 0, "{kind} with its eye closed changes nothing");
    }
    assert_eq!(differ(&bare, &draw(&[("Twist", &[0.0], true)], "twist-0")), 0, "Twist at Amount 0 changes nothing");
    let ring = [("Ring", &[0.3_f32, 0.5, 0.0, 0.0][..], true)];
    let twist = ("Twist", &[0.7_f32, 1.0][..], true);
    let above = draw(&[twist, ring[0]], "twist-then-ring");
    let below = draw(&[ring[0], twist], "ring-then-twist");
    assert!(!check || differ(&above, &below) > 1000, "order changes the picture: {}", differ(&above, &below));
    // Offset spreads a Spin round the ring: the copies are turned differently
    let together = draw(&[("Spin", &[0.4, 0.5, 1.0], true), ("Ring", &[0.3, 0.5, 0.0, 0.0], true)], "spin-ring");
    let spread = draw(&[("Spin", &[0.4, 0.5, 1.0], true), ("Ring", &[0.3, 0.5, 0.0, 1.0], true)], "spin-ring-offset");
    assert!(!check || differ(&together, &spread) > 200, "Offset spreads the spin: {}", differ(&together, &spread));
}

/// A Cube (or FRAKTVLIZER_SHAPE) under `children` (kind, values, eye open) at beat 1, after beats 0
/// and 0.5 so a Spin has turned; with `FRAKTVLIZER_SHOT=<dir>` written as `preset-<name>.png`.
fn preset_picture(engine: &mut Engine, children: &[(&str, &[f32], bool)], name: &str) -> Vec<u8> {
    preset_picture_hearing(engine, children, name, [0.0; engine::SPECTRUM_BINS])
}

/// `preset_picture` with the audio's `spectrum`.
fn preset_picture_hearing(
    engine: &mut Engine,
    children: &[(&str, &[f32], bool)],
    name: &str,
    spectrum: [f32; engine::SPECTRUM_BINS],
) -> Vec<u8> {
    let mut object = engine::Object::shape(&std::env::var("FRAKTVLIZER_SHAPE").unwrap_or_else(|_| "Cube".into()));
    (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
    for (kind, values, enabled) in children {
        let mut child = engine::Child::new(kind).unwrap();
        for (param, value) in child.params.iter_mut().zip(*values) {
            param.value = *value;
        }
        child.enabled = *enabled;
        object.children.push(child);
    }
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
    for beat in [0.0, 0.5, 1.0] {
        engine.render(&show, 1.0, &Signals { beat, spectrum, ..Signals::default() });
    }
    let pixels = engine.read_preview();
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(std::path::Path::new(&dir).join(format!("preset-{name}.png")), &pixels);
    }
    pixels
}

/// The presets after the first version, on a Cube: each changes the picture at its defaults (a Trail
/// under a Spin), and at Amount 0 (Orbit's Radius) or with its eye closed changes nothing.
#[test]
fn the_later_presets_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = preset_picture(&mut engine, &[], "bare");
    // (kind, its values at Amount 0)
    let presets: [(&str, &[f32]); 8] = [
        ("Orbit", &[0.6, 0.0]),
        ("Wobble", &[0.2, 0.0]),
        ("Breathe", &[0.6, 0.0]),
        ("Bend", &[0.0]),
        ("Noise", &[0.0]),
        ("Melt", &[0.0]),
        ("Squeeze", &[0.0]),
        ("Taper", &[0.0]),
    ];
    for (kind, none) in presets {
        let name = kind.to_lowercase();
        let with = preset_picture(&mut engine, &[(kind, &[], true)], &name);
        assert!(!check || differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, &[], false)], "off")), 0, "{kind} with its eye closed");
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, none, true)], "off")), 0, "{kind} at Amount 0");
    }
    for kind in ["Grid", "Scatter"] {
        let with = preset_picture(&mut engine, &[(kind, &[], true)], &kind.to_lowercase());
        assert!(!check || differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, &[], false)], "off")), 0, "{kind} with its eye closed");
    }
    // a Trail shows where an Animate row above had the object a moment ago, and nothing without one
    assert_eq!(differ(&bare, &preset_picture(&mut engine, &[("Trail", &[], true)], "trail-alone")), 0, "a Trail alone");
    let wire = ("Wireframe", &[][..], true);
    let lines = preset_picture(&mut engine, &[wire], "wire");
    let trailed = preset_picture(&mut engine, &[("Trail", &[], true), wire], "wire-trail-alone");
    assert_eq!(differ(&lines, &trailed), 0, "a Trail alone on Wireframe: the newest copy draws last");
    // an Orbit at full Radius carries the Cube out of the unit ball, where Melt at 0 still leaves it
    let hop = ("Orbit", &[0.2_f32, 1.0, 0.0][..], true);
    let hopped = preset_picture(&mut engine, &[hop], "hop");
    let melted = preset_picture(&mut engine, &[hop, ("Melt", &[0.0], true)], "hop-melt-0");
    assert_eq!(differ(&hopped, &melted), 0, "Melt at 0 out of the ball");
    let spin = ("Spin", &[0.4_f32, 0.3][..], true);
    let spun = preset_picture(&mut engine, &[spin], "spin");
    let trail = preset_picture(&mut engine, &[spin, ("Trail", &[], true)], "spin-trail");
    assert!(!check || differ(&spun, &trail) > 1000, "a Trail follows a Spin: {}", differ(&spun, &trail));
    let pulse_trail = ("Pulse", &[0.4_f32, 0.6, 0.3][..], true);
    preset_picture(&mut engine, &[pulse_trail, ("Trail", &[0.5, 0.15, 0.7], true)], "pulse-trail");
    preset_picture(
        &mut engine,
        &[("Orbit", &[0.4], true), ("Trail", &[0.5, 0.1, 0.7], true), ("Wireframe", &[], true)],
        "orbit-trail-wire",
    );
    preset_picture(
        &mut engine,
        &[("Orbit", &[0.4], true), ("Trail", &[0.5, 0.1, 0.7], true), ("Particles", &[], true)],
        "orbit-trail-dots",
    );
    // Offset runs a Pulse through the grid
    let pulse = ("Pulse", &[0.2_f32, 1.0, 0.3][..], true);
    let together = preset_picture(&mut engine, &[pulse, ("Grid", &[], true)], "pulse-grid");
    let spread = preset_picture(&mut engine, &[pulse, ("Grid", &[1.0 / 14.0, 0.3, 0.0, 1.0], true)], "pulse-grid-offset");
    assert!(!check || differ(&together, &spread) > 200, "Offset spreads the pulse: {}", differ(&together, &spread));
}

/// Burst, Slices, Tunnel, Mirrors and Dissolve (2026-11-20) on a Cube: each changes the picture at
/// its defaults, and with its eye closed or at Amount 0 changes nothing; a Trail under a Tumble now
/// shows its copies, and an Offset spreads a Tumble through a Grid.
#[test]
fn the_newest_presets_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = preset_picture(&mut engine, &[], "bare");
    // (kind, its values as drawn, its values at Amount 0, none for no Amount); Burst at Every 1 bar, a quarter in
    let presets: [(&str, &[f32], &[f32]); 5] = [
        ("Burst", &[0.4, 1.0], &[0.4, 0.0]),
        ("Slices", &[], &[0.0]),
        ("Tunnel", &[], &[]),
        ("Mirrors", &[], &[]),
        ("Dissolve", &[], &[0.0]),
    ];
    for (kind, values, none) in presets {
        let with = preset_picture(&mut engine, &[(kind, values, true)], &kind.to_lowercase());
        assert!(!check || differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, values, false)], "off")), 0, "{kind} with its eye closed");
        if !none.is_empty() {
            assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, none, true)], "off")), 0, "{kind} at Amount 0");
        }
    }
    let tumble = ("Tumble", &[0.0_f32, 1.0][..], true);
    let tumbled = preset_picture(&mut engine, &[tumble], "tumble");
    let trailed = preset_picture(&mut engine, &[tumble, ("Trail", &[0.5, 0.3, 0.5], true)], "tumble-trail");
    assert!(!check || differ(&tumbled, &trailed) > 1000, "a Trail follows a Tumble: {}", differ(&tumbled, &trailed));
    let together = preset_picture(&mut engine, &[tumble, ("Grid", &[], true)], "tumble-grid");
    let spread = preset_picture(&mut engine, &[tumble, ("Grid", &[1.0 / 14.0, 0.3, 0.0, 1.0], true)], "tumble-grid-offset");
    assert!(!check || differ(&together, &spread) > 200, "Offset spreads the tumble: {}", differ(&together, &spread));
    preset_picture(&mut engine, &[("Spin", &[0.4, 0.3], true), ("Tunnel", &[], true)], "spin-tunnel");
    preset_picture(&mut engine, &[("Mirrors", &[1.0, 0.5], true), ("Toon", &[], true)], "mirrors-8-toon");
}

/// Morph (each Shape) and Swarm (loose and synced) on a Cube: each changes the picture, and at Amount 0
/// or with its eye closed changes nothing.
#[test]
fn morph_and_swarm_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = preset_picture(&mut engine, &[], "bare");
    // (kind, its values as drawn, its values at Amount 0, the least pixels it changes); Morph held (Ease 0)
    // at Amount 1 to a Sphere, Cube (on a Cube a Cube again), Ring and Disc, Swarm loose and synced
    let presets: [(&str, &[f32], &[f32], usize); 6] = [
        ("Morph", &[1.0, 0.0, 0.0, 0.0], &[0.0, 0.0, 0.0, 0.0], 1000),
        ("Morph", &[1.0, 1.0 / 3.0, 0.0, 0.0], &[0.0, 1.0 / 3.0, 0.0, 0.0], 0),
        ("Morph", &[1.0, 2.0 / 3.0, 0.0, 0.0], &[0.0, 2.0 / 3.0, 0.0, 0.0], 1000),
        ("Morph", &[1.0, 1.0, 0.0, 0.0], &[0.0, 1.0, 0.0, 0.0], 1000),
        ("Swarm", &[0.6], &[0.0], 1000),
        ("Swarm", &[0.6, 1.0], &[0.0, 1.0], 1000),
    ];
    for (at, (kind, values, none, least)) in presets.into_iter().enumerate() {
        let name = format!("{}-{at}", kind.to_lowercase());
        let with = preset_picture(&mut engine, &[(kind, values, true)], &name);
        assert!(!check || differ(&bare, &with) >= least, "{name} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, values, false)], "off")), 0, "{name} with its eye closed");
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, none, true)], "off")), 0, "{name} at Amount 0");
    }
}

/// Magnet, Impact and Blow away (2026-11-20) on a Cube: each changes the picture, and with its eye
/// closed or at Amount 0 changes nothing. Impact at Every 1 bar, Decay 0, a quarter into the hit;
/// Blow away at Every 2 beats, halfway, the front past the middle.
#[test]
fn magnet_impact_and_blow_away_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = preset_picture(&mut engine, &[], "bare");
    // (kind, its values as drawn, its values at Amount 0)
    let presets: [(&str, &[f32], &[f32]); 3] =
        [("Magnet", &[], &[0.0]), ("Impact", &[1.0, 0.4, 0.4, 0.0], &[0.0, 0.4, 0.4, 0.0]), ("Blow away", &[0.5, 0.2], &[0.0, 0.2])];
    for (kind, values, none) in presets {
        let with = preset_picture(&mut engine, &[(kind, values, true)], &kind.to_lowercase().replace(' ', "-"));
        assert!(!check || differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, values, false)], "off")), 0, "{kind} with its eye closed");
        assert_eq!(differ(&bare, &preset_picture(&mut engine, &[(kind, none, true)], "off")), 0, "{kind} at Amount 0");
    }
    preset_picture(&mut engine, &[("Magnet", &[0.5, 0.4, 0.6, 0.0], true)], "magnet-push");
    preset_picture(&mut engine, &[("Blow away", &[0.5, 0.2], true), ("Trail", &[0.5, 0.3, 0.5], true)], "blow-away-trail");
}

/// The values the 2026-11-20 feature review added (Ring's Rise and Shrink, Trail's Shrink and Rise,
/// Pulse's Stretch, Orbit's Figure, Explode's and Burst's Gravity, Wireframe's Dash, Chrome's Sheen),
/// and the Surfaces review's (Wireframe's Depth, Particles' Shed, Toon's Ink, Hologram's Glitch, Voxels'
/// Build, Dissolve's Drift; X-ray against the solid), on a Cube: each changes the picture against the same row without it. With `FRAKTVLIZER_SHOT=<dir>`
/// each is written as `preset-review-<n>.png`.
#[test]
fn the_review_values_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let spin = ("Spin", &[0.4_f32, 0.3][..], true);
    // (rows above, the row, its values without the new one, with it); Orbit at Every 4 bars is a quarter round at beat 1
    type Rows<'a> = &'a [(&'a str, &'a [f32], bool)];
    let cases: [(Rows, &str, &[f32], &[f32]); 18] = [
        (&[], "Ring", &[0.3, 0.5, 0.0, 0.0], &[0.3, 0.5, 0.0, 0.0, 0.7, 0.0]),
        (&[], "Ring", &[0.3, 0.5, 0.0, 0.0], &[0.3, 0.5, 0.0, 0.0, 0.0, 0.7]),
        (&[spin], "Trail", &[0.5, 0.15, 0.3, 0.0], &[0.5, 0.15, 0.3, 0.0, 0.8, 0.5]),
        (&[spin], "Trail", &[0.5, 0.15, 0.3, 0.0], &[0.5, 0.15, 0.3, 0.0, 0.0, 1.0]),
        (&[], "Pulse", &[0.0, 1.0, 0.5], &[0.0, 1.0, 0.5, 1.0, 0.0]),
        (&[], "Orbit", &[0.4, 0.5, 0.0], &[0.4, 0.5, 0.0, 1.0]),
        (&[], "Explode", &[0.5, 0.5, 0.3], &[0.5, 0.5, 0.3, 1.0]),
        (&[], "Burst", &[0.4, 1.0], &[0.4, 1.0, 0.5, 0.3, 1.0]),
        (&[], "Wireframe", &[0.3], &[0.3, 0.0, 0.7, 0.0]),
        // the dashes run: at beat 1 a phase of 1 bar is a quarter on from 1 beat's
        (&[], "Wireframe", &[0.3, 0.0, 0.7, 0.0], &[0.3, 0.0, 0.7, 0.4]),
        (&[("Burst", &[0.4, 1.0], true)], "Trail", &[0.5, 0.15, 0.3, 0.0], &[0.5, 0.15, 0.3, 0.0, 0.8, 0.5]),
        (&[], "Chrome", &[0.2, 0.4], &[0.2, 0.4, 1.0]),
        // the Surfaces review's (2026-11-20): Depth, Shed, Ink, Glitch (beat 1 is in a beat's first quarter),
        // Build (2 bars: at beat 1 an eighth through, the cubes barely begun), Drift
        (&[], "Wireframe", &[0.3, 0.0, 0.0, 0.0], &[0.3, 0.0, 0.0, 0.0, 1.0]),
        (&[], "Particles", &[0.6, 0.3, 0.4, 0.0], &[0.6, 0.3, 0.4, 0.0, 1.0]),
        (&[], "Toon", &[0.25, 0.6, 0.0], &[0.25, 0.6, 0.0, 0.6]),
        (&[], "Hologram", &[0.4, 0.4, 0.0], &[0.4, 0.4, 0.0, 1.0]),
        (&[], "Voxels", &[0.3, 0.2, 0.0], &[0.3, 0.2, 0.0, 0.5]),
        (&[], "Dissolve", &[0.4, 0.4, 0.4, 0.0], &[0.4, 0.4, 0.4, 0.0, 1.0]),
    ];
    for (n, (above, kind, without, with)) in cases.into_iter().enumerate() {
        let mut rows = above.to_vec();
        rows.push((kind, without, true));
        let before = preset_picture(&mut engine, &rows, &format!("review-{n}-before"));
        *rows.last_mut().unwrap() = (kind, with, true);
        let after = preset_picture(&mut engine, &rows, &format!("review-{n}"));
        assert!(!check || differ(&before, &after) > 100, "{kind} {with:?} changes the picture: {}", differ(&before, &after));
    }
    // X-ray, a Surface of its own: see-through, so not the solid Cube, and not nothing
    let solid = preset_picture(&mut engine, &[], "review-solid");
    let xray = preset_picture(&mut engine, &[("X-ray", &[0.5, 0.1, 0.0], true)], "review-xray");
    assert!(!check || differ(&solid, &xray) > 100, "X-ray changes the picture");
    assert!(xray.iter().any(|&byte| byte > 60), "X-ray draws something");
    // Iridescent: see-through as X-ray, and its Mesh and Colour each change it
    let film = preset_picture(&mut engine, &[("Iridescent", &[0.5, 0.0, 0.5, 0.0], true)], "review-iridescent-plain");
    assert!(!check || differ(&solid, &film) > 100, "Iridescent changes the picture");
    assert!(film.iter().any(|&byte| byte > 60), "Iridescent draws something");
    let meshed = preset_picture(&mut engine, &[("Iridescent", &[0.5, 0.8, 0.5, 0.0], true)], "review-iridescent-mesh");
    assert!(!check || differ(&film, &meshed) > 100, "Iridescent's Mesh changes it");
    let coloured = preset_picture(&mut engine, &[("Iridescent", &[0.5, 0.4, 0.5, 0.55], true)], "review-iridescent");
    assert!(!check || differ(&film, &coloured) > 100, "Iridescent's Colour changes it");
}

/// Post rows are effects on the drawn object: the first of each drawer category changes a spinning
/// Cube and changes nothing with its eye closed; Trails keeps its frames per slot, so the same source
/// on another layer starts without the first one's trail. With `FRAKTVLIZER_SHOT=<dir>` each is
/// written as `preset-post-<name>.png`.
#[test]
fn post_presets_work_on_the_drawn_object() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let check = std::env::var("FRAKTVLIZER_SHAPE").is_err();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let spin = ("Spin", &[0.0_f32, 0.3][..], true);
    let bare = preset_picture(&mut engine, &[spin], "post-bare");
    // Chromatic aberration at its defaults: on an object its lens sits on the Cube, though the Cube is
    // in the middle of the frame, where the lens fringe of a clip is none
    let values: [(&str, &[f32]); 4] = [("Bloom", &[]), ("Chromatic aberration", &[]), ("Threshold", &[]), ("Trails", &[])];
    for (kind, values) in values {
        let name = format!("post-{}", kind.to_lowercase().replace(' ', "-"));
        let with = preset_picture(&mut engine, &[spin, (kind, values, true)], &name);
        assert!(!check || differ(&bare, &with) > 100, "{kind} changes the picture: {}", differ(&bare, &with));
        let off = preset_picture(&mut engine, &[spin, (kind, values, false)], "off");
        assert_eq!(differ(&bare, &off), 0, "{kind} with its eye closed");
    }
    // the same Cube with Trails on layer 1, after it played with Trails on layer 0: no trail yet
    let mut object = engine::Object::shape("Cube");
    (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
    let mut spinning = engine::Child::new("Spin").unwrap();
    (spinning.params[0].value, spinning.params[1].value) = (0.0, 0.3);
    object.children = vec![spinning, engine::Child::new("Trails").unwrap()];
    let on = |layer: usize, object: &engine::Object| {
        let mut layers = vec![Layer::new("3D", 1), Layer::new("3D", 1)];
        (layers[layer].clips, layers[layer].playing) = (vec![Some(Clip::of_object(object))], Some(0));
        Show { width: 640, height: 360, objects: vec![object.clone()], ..show(layers) }
    };
    for beat in [0.0, 0.25, 0.5] {
        engine.render(&on(0, &object), 1.0, &Signals { beat, ..Signals::default() });
    }
    let trailed = engine.read_preview();
    engine.render(&on(1, &object), 1.0, &Signals { beat: 0.5, ..Signals::default() });
    let fresh = engine.read_preview();
    object.children[1].enabled = false;
    engine.render(&on(1, &object), 1.0, &Signals { beat: 0.5, ..Signals::default() });
    let without = engine.read_preview();
    assert!(differ(&trailed, &without) > 200, "layer 0 shows its trail: {}", differ(&trailed, &without));
    assert!(differ(&fresh, &without) < 50, "layer 1 starts its own trail: {}", differ(&fresh, &without));
}

/// A Post effect that moves the picture carries the object's outline with it (`OBJECT_EFFECT_FRAGMENT`):
/// RGB split's copies, Slice glitch's slices and Trails' ghosts of a Cube moving on an Orbit show where the
/// bare Cube leaves the background, and VHS draws no snow over the background.
#[test]
fn post_effects_carry_what_they_move_past_the_outline() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let picture = |engine: &mut Engine, post: Option<(&str, &[f32])>| {
        let mut object = engine::Object::shape("Cube");
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        object.children.push(engine::Child::new("Orbit").unwrap());
        if let Some((kind, values)) = post {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(values) {
                param.value = *value;
            }
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, background: [0.0, 0.0, 0.5].into(), objects: vec![object], ..show(vec![layer]) };
        for step in 0..=24 {
            engine.render(&show, 1.0, &Signals { beat: step as f32 / 16.0, seconds: step as f32 / 32.0, ..Signals::default() });
        }
        engine.read_preview()
    };
    let bare = picture(&mut engine, None);
    let background = |p: &[u8]| p[0] < 8 && p[1] < 8 && p[2].abs_diff(128) < 8;
    // pixels where the bare Cube leaves the background and the effect does not
    let outside = |with: &[u8]| bare.chunks(4).zip(with.chunks(4)).filter(|(b, w)| background(b) && !background(w)).count();
    for (kind, values) in [("RGB split", &[0.6][..]), ("Slice glitch", &[1.0, 1.0][..]), ("Trails", &[][..])] {
        let with = picture(&mut engine, Some((kind, values)));
        assert!(outside(&with) > 60, "{kind} shows past the outline: {}", outside(&with));
    }
    let vhs = picture(&mut engine, Some(("VHS", &[0.5, 0.5, 1.0])));
    let snowed = vhs.chunks(4).zip(bare.chunks(4)).filter(|(v, b)| background(b) && v[..3] != b[..3]).count();
    assert!(snowed < 400, "VHS leaves the background alone: {snowed} pixels changed");
}

/// The later surfaces and lights on a Cube and a Torus: each changes the picture at its defaults and
/// changes nothing with its eye closed. With `FRAKTVLIZER_SHOT=<dir>` each is written as
/// `look-<shape>-<name>.png`.
#[test]
fn later_surfaces_and_lights_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::var_os("FRAKTVLIZER_SHOT");
    let mut draw = |shape: &str, children: &[(&str, bool)], beat: f32| {
        let mut object = engine::Object::shape(shape);
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        for (kind, enabled) in children {
            let mut child = engine::Child::new(kind).unwrap();
            child.enabled = *enabled;
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        // a grey below, so an outline and what is seen through show
        let show = Show { width: 640, height: 360, background: [0.2, 0.2, 0.25].into(), objects: vec![object], ..show(vec![layer]) };
        // a few frames up to the beat, so a Spin has turned and a Trail has somewhere to have been
        for beat in [beat - 1.0, beat - 0.5, beat] {
            engine.render(&show, 1.0, &Signals { beat, seconds: beat * 0.5, ..Signals::default() });
        }
        engine.read_preview()
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    // each look and a beat to show it at (a flash's start, a beam over the middle)
    let looks: &[(&str, f32)] = &[
        ("Points", 0.0),
        ("Toon", 0.0),
        ("Hologram", 0.0),
        ("Strobe", 0.0),
        ("Backlit", 0.0),
        ("Beam", 2.0),
        ("Beads", 0.0),
        ("Voxels", 0.0),
        ("Duo", 0.0),
    ];
    for shape in ["Cube", "Torus"] {
        let bare = draw(shape, &[], 0.0);
        for (kind, beat) in looks {
            let with = draw(shape, &[(kind, true)], *beat);
            if let Some(dir) = &dir {
                let name = format!("look-{}-{}.png", shape.to_lowercase(), kind.to_lowercase().replace(' ', "-"));
                save_shot(std::path::Path::new(dir).join(name), &with);
            }
            assert!(differ(&bare, &with) > 2000, "{kind} on a {shape} changes the picture: {}", differ(&bare, &with));
            assert_eq!(differ(&bare, &draw(shape, &[(kind, false)], *beat)), 0, "{kind} with its eye closed changes nothing");
        }
    }
    // under a Ring each copy draws its own beads, cubes and outline; Chrome reflects the flash and the beam
    let ring = draw("Cube", &[("Ring", true)], 0.0);
    for (name, children, beat) in [
        ("ring-toon", &[("Ring", true), ("Toon", true)][..], 0.0),
        ("ring-beads", &[("Ring", true), ("Beads", true)], 0.0),
        ("ring-voxels", &[("Ring", true), ("Voxels", true)], 0.0),
        ("chrome-strobe", &[("Chrome", true), ("Strobe", true)], 0.0),
        ("chrome-beam", &[("Chrome", true), ("Beam", true)], 2.0),
        ("spin-trail-toon", &[("Spin", true), ("Trail", true), ("Toon", true)], 4.0),
        ("spin-trail-beads", &[("Spin", true), ("Trail", true), ("Beads", true)], 4.0),
    ] {
        let with = draw("Cube", children, beat);
        if let Some(dir) = &dir {
            save_shot(std::path::Path::new(dir).join(format!("look-{name}.png")), &with);
        }
        if name.starts_with("ring") {
            assert!(differ(&ring, &with) > 2000, "{name}: {}", differ(&ring, &with));
        }
    }
}

/// The values added after the user tried the surfaces and lights (2026-11-19), on a Cube: Voxels'
/// finer cells, Beads' Spacing and Solid, Points' Density and bigger Size, each light's Colour and
/// full Strength, and Duo, whose two lights trade sides halfway round and are back after one Every.
/// With `FRAKTVLIZER_SHOT=<dir>` each is written as `more-<name>.png`.
#[test]
fn surfaces_and_lights_take_their_new_values() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::var_os("FRAKTVLIZER_SHOT");
    let mut draw = |children: &[(&str, &[f32])], beat: f32, name: &str| {
        let mut object = engine::Object::shape("Cube");
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        for (kind, values) in children {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(*values) {
                param.value = *value;
            }
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        for beat in [beat - 0.5, beat] {
            engine.render(&show, 1.0, &Signals { beat, seconds: beat, ..Signals::default() });
        }
        let pixels = engine.read_preview();
        if let Some(dir) = &dir {
            save_shot(std::path::Path::new(dir).join(format!("more-{name}.png")), &pixels);
        }
        pixels
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0].max(p[1]).max(p[2]) > 40).count();
    // how coloured: the pixels whose channels differ by more than a third of white
    let coloured = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 85).count();
    let bare = draw(&[], 1.0, "bare");

    let voxels = draw(&[("Voxels", &[])], 1.0, "voxels");
    let fine = draw(&[("Voxels", &[0.0])], 1.0, "voxels-size-0");
    assert!(differ(&voxels, &fine) > 2000, "Voxels at Size 0 are finer: {}", differ(&voxels, &fine));
    draw(&[("Voxels", &[1.0])], 1.0, "voxels-size-100");
    // Build over 1 bar, at beat 2 halfway: the lower part stands, the top is still to come
    let half = draw(&[("Voxels", &[0.15, 0.2, 0.0, 0.25])], 2.0, "voxels-build-half");
    assert!(lit(&half) > 500 && lit(&half) + 1000 < lit(&voxels), "Build stands part of it: {} of {}", lit(&half), lit(&voxels));

    let beads = draw(&[("Beads", &[])], 1.0, "beads");
    let alone = draw(&[("Beads", &[0.35, 0.3, 0.5, 0.0, 0.15, 0.0])], 1.0, "beads-solid-0");
    // the patch covers most of the side in view: what goes is the solid round it and between the beads
    assert!(lit(&alone) + 1000 < lit(&beads), "Solid 0 leaves the beads alone: {} of {}", lit(&alone), lit(&beads));
    let apart = draw(&[("Beads", &[0.35, 0.3, 0.5, 0.0, 1.0])], 1.0, "beads-spacing-100");
    assert!(differ(&beads, &apart) > 2000, "Spacing moves them apart: {}", differ(&beads, &apart));
    draw(&[("Beads", &[1.0, 0.1, 0.5, 0.0, 0.0, 0.0])], 1.0, "beads-packed-alone");

    let corners = draw(&[("Points", &[0.4, 0.0, 0.0])], 1.0, "points-density-0");
    let points = draw(&[("Points", &[])], 1.0, "points");
    assert!(lit(&points) > lit(&corners) * 3 / 2, "Density's dots are denser than the corners: {} against {}", lit(&points), lit(&corners));
    let big = draw(&[("Points", &[1.0, 0.0, 0.2])], 1.0, "points-size-100");
    assert!(lit(&big) > lit(&draw(&[("Points", &[0.4, 0.0, 0.2])], 1.0, "points-sparse")) * 2, "Size 100 is far bigger");

    // each light's Colour colours it; at Strength 1 it is brighter than at its default (by less in the picture than in
    // the light: a lit face is near white already, and the picture clips at white)
    for (kind, colour, strength, beat) in
        [("Studio", 2, 0, 1.0), ("Neon rim", 2, 0, 1.0), ("Strobe", 3, 2, 1.0), ("Backlit", 2, 0, 1.0), ("Beam", 3, 2, 2.0)]
    {
        let name = kind.to_lowercase().replace(' ', "-");
        let default = draw(&[(kind, &[])], beat, &name);
        let mut values = engine::preset(kind).unwrap().params.iter().map(|(_, value)| *value).collect::<Vec<_>>();
        values[colour] = 0.3;
        let tinted = draw(&[(kind, &values)], beat, &format!("{name}-colour"));
        assert!(coloured(&tinted) > coloured(&default) + 500, "{kind}'s Colour: {} against {}", coloured(&tinted), coloured(&default));
        values[colour] = 0.0;
        values[strength] = 1.0;
        let full = draw(&[(kind, &values)], beat, &format!("{name}-strength-100"));
        let sum = |pixels: &[u8]| pixels.chunks(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).sum::<u32>();
        assert!(sum(&full) as f32 > sum(&default) as f32 * 1.03, "{kind} at Strength 1: {} against {}", sum(&full), sum(&default));
    }

    // Duo: colourful at its defaults; Every 2 bars is 8 beats, so the lights trade sides at 4 and are back at 8
    let duo = draw(&[("Duo", &[])], 8.0, "duo");
    assert!(differ(&bare, &duo) > 2000 && coloured(&duo) > 2000, "Duo: {} changed, {} coloured", differ(&bare, &duo), coloured(&duo));
    let swapped = draw(&[("Duo", &[])], 4.0, "duo-halfway");
    assert!(differ(&duo, &swapped) > 2000, "Duo trades sides: {}", differ(&duo, &swapped));
    assert_eq!(differ(&duo, &draw(&[("Duo", &[])], 16.0, "duo-again")), 0, "Duo is back after each Every");
    draw(&[("Duo", &[]), ("Chrome", &[])], 8.0, "chrome-duo");
    draw(&[("Duo", &[]), ("Particles", &[])], 8.0, "particles-duo");
}

/// An imported glTF draws once its thread has read it (nothing before), and its Clip child moves
/// it: the slide puts it elsewhere halfway through the loop. A missing file draws nothing.
#[test]
fn an_imported_model_draws_and_its_clip_moves_it() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 320, 180);
    let dir = std::env::temp_dir().join(format!("fraktvlizer-import-render-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("slide.gltf");
    std::fs::write(&path, engine::test_gltf(true, false)).unwrap();
    let path = path.to_string_lossy().into_owned();
    let info = engine::model_info(&path).unwrap();
    let object = engine::Object::file(&path, &info);
    assert_eq!(object.children.iter().map(|child| child.kind.as_str()).collect::<Vec<_>>(), ["Clip"]);
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 320, height: 180, objects: vec![object], ..show(vec![layer]) };
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] > 60).count();
    // read on a thread: a few frames until it draws
    let mut drawn = 0;
    for _ in 0..200 {
        engine.render(&show, 1.0, &Signals::default());
        drawn = lit(&engine.read_preview());
        if drawn > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(drawn > 500, "the model draws: {drawn} lit pixels");
    let start = engine.read_preview();
    // Loop's default is 2 bars: 4 beats in, it is halfway through its slide
    engine.render(&show, 1.0, &Signals { beat: 4.0, ..Signals::default() });
    let halfway = engine.read_preview();
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(std::path::Path::new(&dir).join("import-start.png"), &start);
        save_shot(std::path::Path::new(&dir).join("import-halfway.png"), &halfway);
    }
    let moved = start.iter().zip(&halfway).filter(|(a, b)| a.abs_diff(**b) > 40).count();
    assert!(moved > 500, "the clip moved it: {moved}");
    let mut gone = show.clone();
    gone.objects[0].body = engine::Body::File(dir.join("gone.glb").to_string_lossy().into_owned());
    for _ in 0..20 {
        engine.render(&gone, 1.0, &Signals::default());
    }
    assert_eq!(lit(&engine.read_preview()), 0, "a missing file draws nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 3D text and an extruded SVG draw once built on their thread: a word in two fonts at Bevel 0 and
/// 0.3 differs, and an SVG ring keeps its hole (the middle is see-through). With
/// `FRAKTVLIZER_SHOT=<dir>` each is written as `text-<font>-<bevel>.png` and `svg-ring.png`.
#[test]
fn words_and_an_svg_draw_as_solids() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let dir = std::env::var_os("FRAKTVLIZER_SHOT");
    let mut draw = |object: engine::Object, name: &str| {
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        let mut pixels = Vec::new();
        for _ in 0..400 {
            engine.render(&show, 1.0, &Signals::default());
            pixels = engine.read_preview();
            if pixels.chunks(4).any(|p| p[0] > 60) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if let Some(dir) = &dir {
            save_shot(std::path::Path::new(dir).join(format!("{name}.png")), &pixels);
        }
        pixels
    };
    let word = |font: &str, bevel: f32| {
        let mut object = engine::Object::text("Fraktvred");
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.44);
        if let engine::Body::Text { font: f, bevel: b, .. } = &mut object.body {
            (*f, *b) = (font.into(), bevel);
        }
        object
    };
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] > 60).count();
    let flat = draw(word("Russo One", 0.0), "text-russo-0");
    let bevelled = draw(word("Russo One", 0.3), "text-russo-0.3");
    let other = draw(word("UnifrakturCook", 0.3), "text-unifrakturcook-0.3");
    draw(word("Anton", 0.0), "text-anton-0");
    assert!(lit(&flat) > 500, "the word draws: {}", lit(&flat));
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    assert!(
        differ(&flat, &bevelled) > 100 && differ(&bevelled, &other) > 500,
        "{} {}",
        differ(&flat, &bevelled),
        differ(&bevelled, &other)
    );
    let svg_dir = std::env::temp_dir().join(format!("fraktvlizer-svg-render-{}", std::process::id()));
    std::fs::create_dir_all(&svg_dir).unwrap();
    let ring = svg_dir.join("ring.svg");
    std::fs::write(&ring, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill-rule="evenodd" d="M10 10H90V90H10Z M35 35H65V65H35Z"/></svg>"#).unwrap();
    let mut object = engine::Object::svg(&ring.to_string_lossy());
    if let engine::Body::Svg { bevel, .. } = &mut object.body {
        *bevel = 0.4;
    }
    let pixels = draw(object, "svg-ring");
    let at = |x: u32, y: u32| pixels[((y * PREVIEW_SIZE.0 + x) * 4) as usize];
    assert!(lit(&pixels) > 1000 && at(PREVIEW_SIZE.0 / 2, PREVIEW_SIZE.1 / 2) < 20, "a ring with its hole");
    let _ = std::fs::remove_dir_all(&svg_dir);
    // FRAKTVLIZER_SVG=<file>: that SVG at full Bevel and Depth 0.4, turned to show its bevel, as `svg-file.png`
    if let Some(path) = std::env::var_os("FRAKTVLIZER_SVG") {
        let mut object = engine::Object::svg(&path.to_string_lossy());
        if let engine::Body::Svg { bevel, depth, .. } = &mut object.body {
            (*bevel, depth.value) = (1.0, 0.3);
        }
        (object.placement[0].value, object.placement[4].value, object.placement[5].value) = (1.0, 0.6, 0.42);
        draw(object, "svg-file");
    }
}

/// A 3D clip is measured (Jam's tiles) with the objects set: lit, not the black of a show without them.
#[test]
fn a_3d_clip_is_measured() {
    let mut e = engine();
    let sphere = engine::Object::shape("Sphere");
    e.set_objects(std::slice::from_ref(&sphere));
    let look = e.measure_unpaced(&Clip::of_object(&sphere)).expect("drawn");
    assert!(look.light > 0.05 && look.lit > 0.05, "{look:?}");
}

/// Draws `object` alone as a 3D clip, rendering until its mesh is built on its thread (or 2 s), and
/// writes it as `<name>.png` with `FRAKTVLIZER_SHOT=<dir>`.
fn draw_built(engine: &mut Engine, object: engine::Object, name: &str) -> Vec<u8> {
    let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
    let mut pixels = Vec::new();
    for _ in 0..400 {
        engine.render(&show, 1.0, &Signals::default());
        pixels = engine.read_preview();
        if pixels.chunks(4).any(|p| p[0] > 60) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(std::path::Path::new(&dir).join(format!("{name}.png")), &pixels);
    }
    pixels
}

/// A file name of a source's name: lower case, ASCII letters and numbers, dashes between.
fn slug(name: &str) -> String {
    name.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

/// Every crazy shape draws white at Shape 0 and 1 and Shape changes it; a modulated Shape keeps
/// drawing (its last mesh plays while the next step builds). With `FRAKTVLIZER_SHOT=<dir>` each is
/// written as `crazy-<name>-<shape>.png`.
#[test]
fn every_crazy_shape_draws_and_shape_reshapes_it() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] > 60).count();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    for def in engine::CRAZY {
        let at = |shape: f32| {
            let mut object = engine::Object::crazy(def.name);
            (object.placement[4].value, object.placement[5].value) = (0.56, 0.44);
            if let engine::Body::Crazy { shape: value, .. } = &mut object.body {
                value.value = shape;
            }
            object
        };
        let low = draw_built(&mut engine, at(0.0), &format!("crazy-{}-0", slug(def.name)));
        let high = draw_built(&mut engine, at(1.0), &format!("crazy-{}-1", slug(def.name)));
        assert!(lit(&low) > 500 && lit(&high) > 500, "{} draws: {} {}", def.name, lit(&low), lit(&high));
        assert!(low.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{} is white", def.name);
        assert!(differ(&low, &high) > 300, "{}: Shape reshapes it, {}", def.name, differ(&low, &high));
    }
    // a Shape swept by an LFO: built step by step, never a blank frame once drawn
    let mut ball = engine::Object::crazy("Spike ball");
    if let engine::Body::Crazy { shape, .. } = &mut ball.body {
        shape.modulation =
            Some(Modulation { source: Source::Lfo, amount: 1.0, shape: Shape::Sine, beats: 4.0, gate: 0.0, ..Default::default() });
    }
    draw_built(&mut engine, ball.clone(), "crazy-modulated");
    let layer = Layer { clips: vec![Some(Clip::of_object(&ball))], playing: Some(0), ..Layer::new("3D", 1) };
    let show = Show { width: 640, height: 360, objects: vec![ball], ..show(vec![layer]) };
    let mut first = None;
    let mut changed = 0;
    for frame in 0..60 {
        engine.render(&show, 1.0, &Signals { beat: frame as f32 * 0.1, ..Signals::default() });
        let pixels = engine.read_preview();
        assert!(lit(&pixels) > 500, "frame {frame} draws the last mesh while the next builds");
        let first = first.get_or_insert_with(|| pixels.clone());
        changed = changed.max(differ(first, &pixels));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(changed > 300, "the modulated Shape reshapes it: {changed}");
}

/// Every Generative source draws white, the same Seed the same picture and another Seed another;
/// at Drift 0 it holds still over time, above 0 it moves. With `FRAKTVLIZER_SHOT=<dir>` each is
/// written at two Seeds as `generative-<name>-<seed>.png`.
#[test]
fn every_generative_source_draws_its_seed_and_drifts() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] > 60).count();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    for def in engine::GENERATIVE {
        // a new object for each: one drawn before would play its last mesh while the next builds
        let at = |seed: f32, drift: f32| {
            let mut object = engine::Object::generative(def.name);
            if let engine::Body::Generative { seed: s, drift: d, .. } = &mut object.body {
                (*s, d.value) = (seed, drift);
            }
            object
        };
        let first = draw_built(&mut engine, at(0.5, 0.0), &format!("generative-{}-0.5", slug(def.name)));
        let again = draw_built(&mut engine, at(0.5, 0.0), "generative-again");
        let other = draw_built(&mut engine, at(0.21, 0.0), &format!("generative-{}-0.21", slug(def.name)));
        assert!(lit(&first) > 500, "{} draws: {}", def.name, lit(&first));
        assert!(first.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{} is white", def.name);
        assert_eq!(differ(&first, &again), 0, "{}: the same Seed, the same sculpture", def.name);
        assert!(differ(&first, &other) > 300, "{}: another Seed, another, {}", def.name, differ(&first, &other));
        // Drift: the same frame times, still at 0, moving at 1
        let still = at(0.5, 0.0);
        let moving = at(0.5, 1.0);
        let (still_id, moving_id) = (still.id, moving.id);
        for (object, moves) in [(still, false), (moving, true)] {
            draw_built(&mut engine, object.clone(), "generative-drift");
            let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
            let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
            let mut frame = |seconds: f32| {
                engine.render(&show, 1.0, &Signals { seconds, ..Signals::default() });
                engine.read_preview()
            };
            let (early, late) = (frame(1.0), frame(5.0));
            if moves && let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
                let name = slug(def.name);
                save_shot(std::path::Path::new(&dir).join(format!("generative-{name}-drift-1s.png")), &early);
                save_shot(std::path::Path::new(&dir).join(format!("generative-{name}-drift-5s.png")), &late);
            }
            assert_eq!(differ(&early, &late) > 100, moves, "{}: Drift {moves}, {}", def.name, differ(&early, &late));
        }
        let triangles = engine.triangles(moving_id).unwrap_or(0);
        println!("{}: {triangles} triangles at Density 0.5", def.name);
        assert_eq!(engine.triangles(still_id), Some(triangles));
    }
}

/// Wave, Turbulence, Ripple and Roll (and Bloom round a Sphere): each changes the picture at its defaults (Roll mid-turn: a landed Roll
/// leaves a Cube as it was, being square), changes nothing with its eye closed, Wave and Turbulence
/// nothing at Amount 0. Roll on a Cone is the same just before and just after a step (no jump where
/// the next turn starts) and differs mid-turn. With `FRAKTVLIZER_SHOT=<dir>` each is written as
/// `wave-<name>.png`.
#[test]
fn wave_turbulence_and_roll_change_the_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    // `shape` under `children` (kind, values, eye open) at `beat`, after the frames half a beat and a beat before
    let mut draw = |shape: &str, children: &[(&str, &[f32], bool)], beat: f32, name: &str| {
        let mut object = engine::Object::shape(shape);
        (object.placement[4].value, object.placement[5].value) = (0.56, 0.45);
        for (kind, values, enabled) in children {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(*values) {
                param.value = *value;
            }
            child.enabled = *enabled;
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, objects: vec![object], ..show(vec![layer]) };
        for beat in [beat - 1.0, beat - 0.5, beat] {
            engine.render(&show, 1.0, &Signals { beat, seconds: beat * 0.5, ..Signals::default() });
        }
        let pixels = engine.read_preview();
        if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("wave-{name}.png")), &pixels);
        }
        pixels
    };
    let bare = draw("Cube", &[], 1.0, "bare");
    // Roll's turn at its defaults (Every 2 beats, Glide 30) is under way from beat 1.4 to 2
    for (kind, none, beat) in [("Wave", &[0.0][..], 1.0), ("Turbulence", &[0.0], 1.0), ("Ripple", &[0.0], 1.0), ("Roll", &[], 1.85)] {
        let name = kind.to_lowercase();
        let with = draw("Cube", &[(kind, &[], true)], beat, &name);
        assert!(differ(&bare, &with) > 2000, "{kind} changes the picture: {}", differ(&bare, &with));
        assert_eq!(differ(&bare, &draw("Cube", &[(kind, &[], false)], beat, "off")), 0, "{kind} with its eye closed");
        if kind != "Roll" {
            assert_eq!(differ(&bare, &draw("Cube", &[(kind, none, true)], beat, "off")), 0, "{kind} at Amount 0");
        }
    }
    let roll = ("Roll", &[][..], true);
    for beat in [2.0, 4.0, 6.0] {
        let landed = draw("Cube", &[roll], beat, &format!("roll-cube-{beat}"));
        assert!(differ(&bare, &landed) < 50, "a Cube lands square at beat {beat}: {}", differ(&bare, &landed));
    }
    for beat in [3.5, 3.7, 3.85, 4.5, 5.85] {
        draw("Cube", &[roll, ("Wireframe", &[], true)], beat, &format!("roll-wire-{beat}"));
    }
    let before = draw("Cone", &[roll], 3.999, "roll-cone-before");
    let after = draw("Cone", &[roll], 4.001, "roll-cone-after");
    let turning = draw("Cone", &[roll], 3.85, "roll-cone-turning");
    assert!(differ(&before, &after) < 50, "no jump at the step: {}", differ(&before, &after));
    assert!(differ(&before, &turning) > 1000, "the Cone turns: {}", differ(&before, &turning));
    // a bent Cone has no turn that looks like none: the CPU's landed pose and the shader's turn agree at
    // every step, across the blocks of three turns too
    let bent = [("Bend", &[0.6_f32][..], true), roll];
    for beat in [2.0_f32, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0] {
        let before = draw("Cone", &bent, beat - 0.001, "off");
        let after = draw("Cone", &bent, beat + 0.001, "off");
        assert!(differ(&before, &after) < 50, "no jump at beat {beat}: {}", differ(&before, &after));
    }
    // a Trail behind a Roll shows the turns before; an Offset round a Ring puts each copy elsewhere in them
    draw("Cone", &[("Roll", &[0.0, 0.6], true), ("Trail", &[0.5, 0.25, 0.7], true)], 5.9, "roll-trail");
    draw("Cone", &[roll, ("Ring", &[0.3, 0.5, 0.0, 1.0], true)], 3.85, "roll-ring-offset");
    for (kind, beat) in [("Wave", 0.5), ("Wave", 1.0), ("Wave", 1.5), ("Turbulence", 1.0), ("Turbulence", 3.0)] {
        draw("Sphere", &[(kind, &[], true), ("Particles", &[], true)], beat, &format!("{}-dots-{beat}", kind.to_lowercase()));
    }
    draw("Torus", &[("Wave", &[], true)], 1.0, "wave-torus");
    draw("Torus", &[("Turbulence", &[], true)], 1.0, "turbulence-torus");
    // the look the user asked for (2026-11-20): a rippled Sphere as a coloured film; the frequency changes the shape
    let film: (&str, &[f32], bool) = ("Iridescent", &[0.5, 0.4, 0.5, 0.55], true);
    let low = draw("Sphere", &[("Ripple", &[0.4, 0.2, 0.5], true), film], 1.0, "ripple-film-low");
    let high = draw("Sphere", &[("Ripple", &[0.4, 0.7, 0.5], true), film], 1.0, "ripple-film-high");
    assert!(differ(&low, &high) > 1000, "Frequency reshapes it: {}", differ(&low, &high));
    // Bloom's halo shows round a 3D object, on its transparent background (it was dropped with alpha 0)
    let plain = draw("Sphere", &[], 1.0, "sphere");
    let bloomed = draw("Sphere", &[("Bloom", &[0.8, 0.3, 0.6], true)], 1.0, "sphere-bloom");
    assert!(differ(&plain, &bloomed) > 2000, "Bloom glows round the Sphere: {}", differ(&plain, &bloomed));
}

/// Equalizer (2026-11-20): in silence the object stays as it was; with loud lows and silent highs the
/// bottom of the Cube is pushed out more than its top.
#[test]
fn equalizer_plays_the_spectrum_up_the_object() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 640, 360);
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 24).count();
    let bare = preset_picture(&mut engine, &[], "bare");
    let still = preset_picture(&mut engine, &[("Equalizer", &[], true)], "equalizer-silent");
    assert_eq!(differ(&bare, &still), 0, "a flat, silent spectrum leaves the object as it was");
    // the lower half of the spectrum loud, the upper silent
    let lows = std::array::from_fn(|i| if i < engine::SPECTRUM_BINS / 2 { 1.0 } else { 0.0 });
    let heard = preset_picture_hearing(&mut engine, &[("Equalizer", &[], true)], "equalizer-lows", lows);
    let half = bare.len() / 2;
    let (top, bottom) = (differ(&bare[..half], &heard[..half]), differ(&bare[half..], &heard[half..]));
    assert!(bottom > 2 * top && bottom > 1000, "the bottom moves more than the top: {bottom} against {top}");
    let off = preset_picture_hearing(&mut engine, &[("Equalizer", &[0.0], true)], "off", lows);
    assert_eq!(differ(&bare, &off), 0, "Amount 0 leaves it as it was");
}

/// Kaleido and Mirror as Post work about the object's own centre on screen (user, 2026-11-20; `centre.rs`): a
/// Cube placed right of the middle and moved by an Orbit keeps its lit pixels where the bare Cube has them.
/// About the frame's middle Mirror (left onto right) showed the empty left half there and the Cube was gone.
/// The same in a 3D picture at half size (`objects_at_half`), whose chain draws into a quarter of its cell.
#[test]
fn kaleido_and_mirror_keep_an_object_moved_off_the_middle() {
    let (device, queue) = gpu();
    let object_with = |post: Option<&str>| {
        let mut object = engine::Object::shape("Cube");
        object.placement[1].value = 0.8;
        object.children.push(engine::Child::new("Orbit").unwrap());
        object.children.extend(post.map(|kind| engine::Child::new(kind).unwrap()));
        object
    };
    let mut engine = Engine::new(device.clone(), queue.clone(), 640, 360);
    let rendered = |engine: &mut Engine, object: engine::Object| {
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: 640, height: 360, background: [0.0, 0.0, 0.5].into(), objects: vec![object], ..show(vec![layer]) };
        for step in 0..=24 {
            engine.render(&show, 1.0, &Signals { beat: step as f32 / 16.0, seconds: step as f32 / 32.0, ..Signals::default() });
        }
        engine.read_preview()
    };
    let lit = |p: &[u8]| !(p[0] < 8 && p[1] < 8 && p[2].abs_diff(128) < 8);
    let bare = rendered(&mut engine, object_with(None));
    assert!(middle_x(&bare, PREVIEW_SIZE.0 as usize, lit) > 0.6, "the Cube is right of the middle");
    for kind in ["Mirror", "Kaleido"] {
        let kept = kept_lit(&bare, &rendered(&mut engine, object_with(Some(kind))), lit);
        assert!(kept > 0.8, "{kind} keeps the Cube where it is: {kept}");
    }
    // a picture: the cell is black round the object
    let mut pictures = Engine::new(device.clone(), queue.clone(), 640, 360);
    pictures.objects_at_half = true;
    let atlas = engine::preview_texture(&device, (256, 144));
    let view = atlas.create_view(&Default::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256 * 4 * 144,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let picture = |engine: &mut Engine, object: engine::Object| {
        engine.set_objects(std::slice::from_ref(&object));
        let clip = Clip::of_object(&object);
        let signals = Signals { beat: 1.5, seconds: 0.75, ..Signals::default() };
        let drawn = (0..400).any(|_| {
            let drawn = engine.render_pictures(&[(&clip, (0, 0), 0)], 1.0, &signals, &view, 1, (256, 144)) == [true];
            if !drawn {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            drawn
        });
        assert!(drawn, "the picture draws");
        let mut encoder = device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256 * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
        engine::submit(&queue, [encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let pixels = readback.slice(..).get_mapped_range().unwrap().to_vec();
        readback.unmap();
        pixels
    };
    let shown = |p: &[u8]| p[0] > 24 || p[1] > 24 || p[2] > 24;
    let bare = picture(&mut pictures, object_with(None));
    assert!(middle_x(&bare, 256, shown) > 0.6, "the pictured Cube is right of the middle");
    for kind in ["Mirror", "Kaleido"] {
        let kept = kept_lit(&bare, &picture(&mut pictures, object_with(Some(kind))), shown);
        assert!(kept > 0.8, "{kind} keeps the pictured Cube where it is: {kept}");
    }
}

/// The share of `bare`'s lit pixels (RGBA) still lit in `with`.
fn kept_lit(bare: &[u8], with: &[u8], lit: impl Fn(&[u8]) -> bool) -> f32 {
    let on: Vec<bool> = bare.chunks(4).map(&lit).collect();
    let still = with.chunks(4).zip(&on).filter(|(w, on)| **on && lit(w)).count();
    still as f32 / on.iter().filter(|on| **on).count().max(1) as f32
}

/// How far right the middle of the lit pixels (RGBA, `width` a row) is, 0..1.
fn middle_x(pixels: &[u8], width: usize, lit: impl Fn(&[u8]) -> bool) -> f32 {
    let xs: Vec<f32> = pixels.chunks(4).enumerate().filter(|(_, p)| lit(p)).map(|(i, _)| (i % width) as f32 / width as f32).collect();
    assert!(xs.len() > 100, "the bare Cube draws: {} pixels", xs.len());
    xs.iter().sum::<f32>() / xs.len() as f32
}

/// A patch's 3D object node draws its source as a 3D clip of it does (3D object → Output looks like the clip),
/// and through a patch's effects: 3D object → Kaleido → Output is lit and folded. Not against a clip with a Kaleido
/// on it, which centres on the object (`centre::centred`), where a node's centres on the frame. A node whose
/// object is gone draws black.
#[test]
fn a_3d_object_node_draws_its_source_through_patch_effects() {
    let mut e = engine();
    let torus = engine::Object::shape("Torus");
    let draw = |e: &mut Engine, clip: Clip| {
        let mut show = show(vec![Layer { clips: vec![Some(clip)], ..layer("3D", Blend::Normal, 1.0) }]);
        show.objects = vec![torus.clone()];
        // the first frame makes the mesh
        for _ in 0..2 {
            e.render(&show, 1.0, &Signals { beat: 2.0, seconds: 1.0, ..Signals::default() });
        }
        e.read_preview()
    };
    let alone = draw(&mut e, Clip::of_object(&torus));
    let node = |object: Option<u32>, effect: Option<&str>| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add(engine::OBJECT_NODE, [0.0; 2]);
        patch.nodes.iter_mut().find(|node| node.id == id).unwrap().object = object;
        let last = effect.map_or(id, |effect| {
            let effect = patch.add(effect, [0.0; 2]);
            patch.connect(id, effect, 0);
            effect
        });
        patch.connect(last, 1, 0);
        Clip { patch: Some(patch), ..Clip::new("Patch") }
    };
    let patched = draw(&mut e, node(Some(torus.id), None));
    let folded = draw(&mut e, node(Some(torus.id), Some("Kaleido")));
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        for (name, pixels) in [("clip", &alone), ("node", &patched), ("node-kaleido", &folded)] {
            save_shot(std::path::Path::new(&dir).join(format!("object-{name}.png")), pixels);
        }
    }
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|p| p[0] > 60).count();
    let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 24).count();
    assert!(lit(&alone) > 500, "the clip draws the torus: {}", lit(&alone));
    let differ = apart(&alone, &patched);
    assert!(differ * 200 < alone.len(), "the node draws what the clip does: {differ} of {} bytes apart", alone.len());
    assert!(lit(&folded) > 500 && apart(&folded, &patched) * 20 > alone.len(), "Kaleido folds the node's picture");
    // an effect that doesn't centre on the object looks the same either way
    let mut pixelated = Clip::of_object(&torus);
    let mut coarse = Effect::new("Pixelate").unwrap();
    coarse.params[0].value = 1.0;
    pixelated.effects.push(coarse);
    let pixelated = draw(&mut e, pixelated);
    let mut through = node(Some(torus.id), Some("Pixelate"));
    let patch = through.patch.as_mut().unwrap();
    patch.nodes.iter_mut().find(|node| node.kind == "Pixelate").unwrap().ports[0].param.value = 1.0;
    let through = draw(&mut e, through);
    let differ = apart(&pixelated, &through);
    assert!(apart(&pixelated, &alone) * 200 > alone.len(), "Pixelate changes the picture");
    assert!(differ * 200 < alone.len(), "the node through Pixelate is the clip with it: {differ} bytes apart");
    assert_eq!(lit(&draw(&mut e, node(Some(torus.id + 1), None))), 0, "an object that is gone draws black");
}
