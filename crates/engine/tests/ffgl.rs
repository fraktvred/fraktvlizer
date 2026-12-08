//! An FFGL plugin in its helper process on wgpu's frames (macOS, Windows, Linux): the picture comes
//! back drawn by the plugin, upright and of the frame it was sent with; the render side never waits;
//! a slow or crashing plugin is stopped while the app goes on. The test binary is its own helper
//! (`serve_if_asked`), as the app is.
//!
//! Needs a built plugin, so it passes without one: `FRAKTVLIZER_FFGL=<path>/AddSubtract.bundle cargo
//! test --release -p engine --test ffgl`, the bundle built from the FFGL SDK's examples
//! (github.com/resolume/ffgl, `build/osx`); on Windows `AddSubtract.dll`, built from `build/windows`
//! (each `.vcxproj` with MSBuild, `/p:Configuration=Release /p:Platform=x64`); on Linux
//! `AddSubtract.so`, built with g++ from the SDK's `source/lib` and the plugin's file, linked to GLEW,
//! with `InitGLExts` in `FFGL.cpp` calling `glewInit` on Linux too (the SDK calls it on Windows
//! alone, so its GL calls stay null) and taking its answer 4 (no GLX display, under EGL) as done.
//! The SDK's Gradients source beside it (`Gradients.bundle`, or `Gradient.dll` as Windows names it)
//! is tested too. `FRAKTVLIZER_FFGL_SIZE=3840x2160` sets the timed size.

fn main() {
    engine::ffgl::serve_if_asked();
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    with_a_plugin::run();
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod with_a_plugin {
    use engine::ffgl::{Health, Helper, ParamKind};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// A plugin file's extension here.
    const EXTENSION: &str = if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "linux") {
        "so"
    } else {
        "bundle"
    };

    pub fn run() {
        let Some(bundle) = std::env::var_os("FRAKTVLIZER_FFGL").map(PathBuf::from) else {
            println!("ffgl: skipped, FRAKTVLIZER_FFGL names no plugin");
            return;
        };
        let gpu = engine::Gpu::open();
        a_missing_plugin_is_refused_with_why();
        // the SDK's Gradients example beside the effect, first: the timing checks below are the ones a busy machine trips
        let sources = ["Gradients", "Gradient"].map(|name| bundle.with_file_name(format!("{name}.{EXTENSION}")));
        if let Some(source) = sources.iter().find(|source| source.exists()) {
            let source = source.as_path();
            a_source_draws_without_input(&gpu, source);
            a_clip_plays_a_source(&gpu, source);
        }
        the_plugin_draws_each_picture_upright(&gpu, &bundle);
        the_render_side_never_waits(&gpu, &bundle);
        if gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            // Mesa's lavapipe and llvmpipe (a Linux container): a 1080p round trip on the processor is
            // longer than a frame, so a measure says the plugin never keeps up
            println!("ffgl: not measured on a software GPU");
        } else {
            a_plugin_is_measured(&gpu, &bundle);
        }
        a_slow_plugin_is_stopped(&gpu, &bundle);
        a_crashing_plugin_is_stopped(&gpu, &bundle);
        a_picture_shows_the_plugin_once_it_answered(&gpu, &bundle);
        a_clip_plays_the_plugin_and_a_missing_one_says_so(gpu, &bundle);
        println!("ffgl: all passed");
    }

    /// The red channel of the preview's centre after a render of `show`.
    fn red_in_middle(engine: &mut engine::Engine, show: &engine::Show) -> i32 {
        engine.render(show, 0.0, &engine::Signals::default());
        let pixels = engine.read_preview();
        let (width, height) = engine::PREVIEW_SIZE;
        pixels[((height / 2 * width + width / 2) * 4) as usize] as i32
    }

    /// A scan finds the plugin; a show naming it by file plays it on a clip in the engine (AddSubtract's
    /// Brightness at 0.75 lifts red by half); a show naming a file no folder has draws the clip as it
    /// is and says why.
    fn a_clip_plays_the_plugin_and_a_missing_one_says_so(gpu: engine::Gpu, bundle: &Path) {
        use engine::{Clip, Effect, Layer, Param, Show, ffgl};
        let found = ffgl::scan(&[bundle.parent().unwrap().to_path_buf()], &[]);
        let plugin = found.iter().find(|found| found.path == bundle).expect("the scan finds the plugin");
        let info = plugin.info.clone().expect("the plugin loads in the scan");
        ffgl::set_found(found.clone());
        let effect = |file: &str| Effect {
            kind: ffgl::kind(&info.name, file),
            params: vec![Param::new(0.75), Param::new(0.5), Param::new(0.5)],
            enabled: true,
            colours: Vec::new(),
            device: None,
        };
        let show = |effects: Vec<Effect>| {
            let mut clip = Clip::new("Solid");
            clip.params[2] = Param::new(0.2);
            clip.effects = effects;
            let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Solid", 1) };
            Show { width: 64, height: 36, layers: vec![layer], ..Show::new() }
        };
        let mut engine = engine::Engine::new(gpu.device, gpu.queue, 64, 36);
        let plain = red_in_middle(&mut engine, &show(Vec::new()));
        let with = show(vec![effect(&plugin.file())]);
        let start = Instant::now();
        let mut red = plain;
        while red < plain + 100 && start.elapsed() < Duration::from_secs(5) {
            red = red_in_middle(&mut engine, &with);
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(red >= plain + 100, "the clip's red stayed {red} (plain {plain}): the plugin never drew");
        assert!(ffgl::problems().is_empty(), "{:?}", ffgl::problems());
        println!("ffgl: a clip plays the plugin: red {plain} → {red}");

        let missing = show(vec![effect("Nope.bundle")]);
        assert_eq!(red_in_middle(&mut engine, &missing), plain, "a missing plugin leaves the clip as it is");
        let problems = ffgl::problems();
        assert!(problems.len() == 1 && problems[0].file == "Nope.bundle" && problems[0].why.contains("no plugin folder"), "{problems:?}");
        // the plugin that played is dropped with its helper once no clip draws it
        println!("ffgl: a missing plugin says so: {}", problems[0].why);
    }

    /// A thumbnails engine (`plugins_in_pictures`) draws a picture through its plugin beside one
    /// without, in one batch, over Gradient (red and blue follow x, green y): not drawn until the
    /// plugin first answered, then lifted in red as on the output, upright and in its own cell (its
    /// green and blue are the plain picture's, quarter by quarter); an edit keeps it drawn but
    /// behind until the answer is the new clip's. An engine leaving plugins out draws it as it is.
    fn a_picture_shows_the_plugin_once_it_answered(gpu: &engine::Gpu, bundle: &Path) {
        use engine::{Clip, Effect, Param, ffgl};
        type Quarters = [[[i32; 3]; 4]; 2];
        let found = ffgl::scan(&[bundle.parent().unwrap().to_path_buf()], &[]);
        let plugin = found.iter().find(|found| found.path == bundle).expect("the scan finds the plugin");
        let info = plugin.info.clone().expect("the plugin loads in the scan");
        ffgl::set_found(found.clone());
        let plain = Clip::new("Gradient");
        let with = |brightness: f32| Clip {
            effects: vec![Effect {
                params: vec![Param::new(brightness), Param::new(0.5), Param::new(0.5)],
                ..ffgl::effect(&plugin.file(), &info)
            }],
            ..plain.clone()
        };
        let atlas = engine::preview_texture(&gpu.device, (128, 72));
        let view = atlas.create_view(&Default::default());
        // a batch of `clip` in cell 0 and the plain clip in cell 1: whether `clip` was drawn, and each cell's
        // quarters' middles as [r, g, b]
        let batch = |engine: &mut engine::Engine, clip: &Clip| -> (bool, Quarters) {
            let pictures = [(clip, (0, 0), 0), (&plain, (0, 1), 1)];
            let drawn = engine.render_pictures(&pictures, 1.0, &engine::Signals::default(), &view, 2, (64, 36));
            assert!(drawn[1], "the plain picture is drawn");
            let pixels = bytes(gpu, &atlas, 4);
            let at = |cell: usize, quarter: usize| {
                let (x, y) = (cell * 64 + 16 + 32 * (quarter % 2), 9 + 18 * (quarter / 2));
                let i = (y * 128 + x) * 4;
                [pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32]
            };
            (drawn[0], [0, 1].map(|cell| [0, 1, 2, 3].map(|quarter| at(cell, quarter))))
        };
        let alike = |a: [i32; 3], b: [i32; 3], channels: &[usize]| channels.iter().all(|c| (a[*c] - b[*c]).abs() <= 3);

        let mut without = engine::Engine::new(gpu.device.clone(), gpu.queue.clone(), 64, 36);
        let (drawn, cells) = batch(&mut without, &with(0.75));
        assert!(drawn);
        assert!(
            (0..4).all(|q| alike(cells[0][q], cells[1][q], &[0, 1, 2])),
            "an engine leaving plugins out draws the clip as it is: {cells:?}"
        );
        let plain_cell = cells[1];
        assert!((plain_cell[0][1] - plain_cell[2][1]).abs() > 10, "green changes top to bottom: {plain_cell:?}");
        assert!((plain_cell[0][2] - plain_cell[1][2]).abs() > 10, "blue changes left to right: {plain_cell:?}");

        let mut thumbnails = engine::Engine::new(gpu.device.clone(), gpu.queue.clone(), 64, 36);
        thumbnails.plugins_in_pictures = true;
        let start = Instant::now();
        let (mut drawn, mut cells, mut batches) = (false, cells, 0);
        while !drawn && start.elapsed() < Duration::from_secs(5) {
            (drawn, cells) = batch(&mut thumbnails, &with(0.75));
            batches += 1;
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(drawn, "the picture was never reported drawn");
        for q in 0..4 {
            assert!(alike(cells[0][q], cells[1][q], &[1, 2]), "quarter {q}: green and blue moved, {cells:?}");
            assert!(cells[0][q][0] >= (cells[1][q][0] + 100).min(250), "quarter {q}: red not lifted, {cells:?}");
        }
        println!("ffgl: a picture shows the plugin, upright in its cell, after {batches} batches");

        // an edit: drawn every batch, behind until the plugin's answer is the new clip's (red as the plain picture's)
        let (mut behind_for, start) = (0, Instant::now());
        loop {
            let (drawn, cells) = batch(&mut thumbnails, &with(0.5));
            assert!(drawn, "an edited picture keeps its cell");
            if !thumbnails.picture_behind((0, 0)) {
                assert!((0..4).all(|q| alike(cells[0][q], cells[1][q], &[0, 1, 2])), "no longer behind, yet {cells:?}");
                break;
            }
            behind_for += 1;
            assert!(start.elapsed() < Duration::from_secs(5), "the edited picture stayed behind");
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(behind_for > 0, "the first batch after an edit shows the answer of the clip before it");
        println!("ffgl: an edited picture stays drawn, behind for {behind_for} batches");
    }

    /// The SDK's Gradients example, beside the effect: a source, given no picture, draws one.
    fn a_source_draws_without_input(gpu: &engine::Gpu, bundle: &Path) {
        let mut helper = Helper::start(bundle).expect("the source starts");
        assert_eq!(helper.info.kind, engine::ffgl::PluginKind::Source);
        let black = picture(gpu, 640, 360, [[0.0, 0.0, 0.0, 1.0]; 2]);
        let values: Vec<f32> = helper.info.params.iter().map(|param| param.default).collect();
        let start = Instant::now();
        while helper.output().is_none() && start.elapsed() < Duration::from_secs(3) {
            frame(gpu, &mut helper, &black, &values);
            std::thread::sleep(Duration::from_millis(4));
        }
        let pixels = read(gpu, helper.output().expect("the source drew"));
        assert!(pixels.iter().any(|p| p[0] + p[1] + p[2] > 0.1), "the source drew only black");
        let alpha = pixels.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[3]), high.max(p[3])));
        println!("ffgl: source {:?} drew a picture, alpha {:.2}..{:.2}", helper.info.name, alpha.0, alpha.1);
    }

    /// A clip playing the source: transparent until it answers, then its picture; going out of a
    /// transition it keeps its helper and picture, where a new one would leave it blank while it
    /// starts; a thumbnails engine draws it in its own cell once it answered and an engine leaving
    /// plugins out does not draw it; a missing source draws nothing and says why.
    fn a_clip_plays_a_source(gpu: &engine::Gpu, bundle: &Path) {
        use engine::{Clip, Fade, Layer, Show, Signals, Transition, TransitionKind, ffgl};
        let found = ffgl::scan(&[bundle.parent().unwrap().to_path_buf()], &[]);
        let plugin = found.iter().find(|found| found.path == bundle).expect("the scan finds the source");
        let info = plugin.info.clone().expect("the source loads in the scan");
        ffgl::set_found(found.clone());
        let source = Clip::new(&ffgl::kind(&info.name, &plugin.file()));
        assert_eq!(source.params.len(), info.params.len(), "a new clip has the source's values");
        assert_eq!(source.title(), info.name);
        let show = |layer: Layer| Show { width: 64, height: 36, layers: vec![layer], ..Show::new() };
        let playing = |clip: &Clip| show(Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("L", 1) });
        let middle = |engine: &mut engine::Engine, show: &Show| {
            engine.render(show, 0.0, &Signals::default());
            let pixels = engine.read_preview();
            let (width, height) = engine::PREVIEW_SIZE;
            let at = ((height / 2 * width + width / 2) * 4) as usize;
            pixels[at..at + 3].iter().map(|c| i32::from(*c)).sum::<i32>()
        };
        let mut engine = engine::Engine::new(gpu.device.clone(), gpu.queue.clone(), 64, 36);
        assert_eq!(middle(&mut engine, &playing(&source)), 0, "nothing shows before the source answers");
        let start = Instant::now();
        let mut lit = 0;
        while lit == 0 && start.elapsed() < Duration::from_secs(5) {
            lit = middle(&mut engine, &playing(&source));
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(lit > 0, "the source never drew");
        assert!(ffgl::problems().is_empty(), "{:?}", ffgl::problems());

        // Merge keeps the lighter picture whole at first: the source going out over black
        let mut layer = Layer { clips: vec![Some(Clip::new("Solid"))], playing: Some(0), ..Layer::new("L", 1) };
        if let Some(Some(black)) = layer.clips.first_mut() {
            black.params[2] = engine::Param::new(0.0);
        }
        let merge = Transition { kind: TransitionKind::Merge, length: 4.0, beats: true };
        layer.fade = Some(Fade::new(Some(source.clone()), merge, &Signals::default()));
        let going_out = middle(&mut engine, &show(layer));
        assert!(going_out > 0, "the source went blank as its clip went out");
        println!("ffgl: a clip plays the source ({lit}), and keeps it going out ({going_out})");

        let plain = Clip::new("Gradient");
        let atlas = engine::preview_texture(&gpu.device, (128, 72));
        let view = atlas.create_view(&Default::default());
        let batch = |engine: &mut engine::Engine| {
            let pictures = [(&source, (0, 0), 0), (&plain, (0, 1), 1)];
            let drawn = engine.render_pictures(&pictures, 1.0, &Signals::default(), &view, 2, (64, 36));
            let pixels = bytes(gpu, &atlas, 4);
            // the middle of cell 0, the atlas's top-left quarter
            let at = (18 * 128 + 32) * 4;
            (drawn[0], pixels[at..at + 3].iter().map(|c| i32::from(*c)).sum::<i32>())
        };
        let mut without = engine::Engine::new(gpu.device.clone(), gpu.queue.clone(), 64, 36);
        assert!(!batch(&mut without).0, "an engine leaving plugins out draws no source");
        let mut thumbnails = engine::Engine::new(gpu.device.clone(), gpu.queue.clone(), 64, 36);
        thumbnails.plugins_in_pictures = true;
        let (start, mut cell) = (Instant::now(), (false, 0));
        while !cell.0 && start.elapsed() < Duration::from_secs(5) {
            cell = batch(&mut thumbnails);
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(cell.0 && cell.1 > 0, "the source's picture was never drawn: {cell:?}");
        println!("ffgl: a picture shows the source");

        let missing = Clip::new(&ffgl::kind(&info.name, "Nope.bundle"));
        assert_eq!(middle(&mut engine, &playing(&missing)), 0, "a missing source draws nothing");
        let problems = ffgl::problems();
        assert!(problems.iter().any(|problem| problem.file == "Nope.bundle" && problem.why.contains("no plugin folder")), "{problems:?}");
    }

    fn a_missing_plugin_is_refused_with_why() {
        let Err(why) = Helper::start(Path::new("/nowhere/Nothing.bundle")) else { panic!("a missing bundle loaded") };
        assert!(why.contains("could not load"), "{why}");
        println!("ffgl: missing plugin refused: {why}");
    }

    /// AddSubtract with Brightness at 0.75 adds 0.5 to red.
    fn values_for(helper: &Helper) -> Vec<f32> {
        let mut values: Vec<f32> = helper.info.params.iter().map(|param| param.default).collect();
        assert!(matches!(helper.info.params[0].kind, ParamKind::Number { .. }), "{:?}", helper.info);
        values[0] = 0.75;
        values
    }

    /// The test picture `k`: the top half and the bottom half differ, and blue changes with `k`.
    fn colours(k: usize) -> [[f32; 4]; 2] {
        let blue = [0.2, 0.4, 0.6, 0.8][k];
        [[0.1, 0.3, blue, 1.0], [0.4, 0.6, 1.0 - blue, 1.0]]
    }

    fn expected(k: usize) -> [[f32; 4]; 2] {
        colours(k).map(|[r, g, b, a]| [(r + 0.5).min(1.0), g, b, a])
    }

    /// One frame on the render side: what a layer's FFGL step does. Returns how long it took.
    fn frame(gpu: &engine::Gpu, helper: &mut Helper, source: &wgpu::Texture, values: &[f32]) -> Duration {
        let start = Instant::now();
        helper.poll(&gpu.device);
        if let Some(input) = helper.input(&gpu.device, source.width(), source.height()) {
            let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ffgl test copy") });
            encoder.copy_texture_to_texture(source.as_image_copy(), input.as_image_copy(), source.size());
            engine::submit(&gpu.queue, [encoder.finish()]);
            helper.copied(&gpu.queue, values.to_vec(), 0.0, 120.0, 0.0);
        }
        let took = start.elapsed();
        // the render thread polls the device each frame
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        took
    }

    fn the_plugin_draws_each_picture_upright(gpu: &engine::Gpu, bundle: &Path) {
        let (width, height) = (1280, 720);
        let mut helper = Helper::start(bundle).expect("the plugin starts");
        println!("ffgl: loaded {:?}", helper.info);
        let values = values_for(&helper);
        for k in [0, 1, 2, 3, 0] {
            let source = picture(gpu, width, height, colours(k));
            let start = Instant::now();
            let reached = loop {
                frame(gpu, &mut helper, &source, &values);
                if let Some(output) = helper.output()
                    && matches(&read(gpu, output), width, height, expected(k))
                {
                    break true;
                }
                if start.elapsed() > Duration::from_secs(3) {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(4));
            };
            assert_eq!(helper.health(), &Health::Running);
            assert!(reached, "picture {k} never came back drawn by the plugin");
        }
        println!("ffgl: each picture came back drawn, upright");
    }

    fn the_render_side_never_waits(gpu: &engine::Gpu, bundle: &Path) {
        let size = std::env::var("FRAKTVLIZER_FFGL_SIZE").unwrap_or_else(|_| "1920x1080".into());
        let (width, height) = size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).expect("a size as 1280x720");
        let mut helper = Helper::start(bundle).expect("the plugin starts");
        let values = values_for(&helper);
        let sources: Vec<_> = (0..4).map(|k| picture(gpu, width, height, colours(k))).collect();
        let mut worst = Duration::ZERO;
        let start = Instant::now();
        let mut frames = 0;
        // 60 fps for three seconds
        while start.elapsed() < Duration::from_secs(3) {
            worst = worst.max(frame(gpu, &mut helper, &sources[frames % 4], &values));
            frames += 1;
            std::thread::sleep(Duration::from_micros(16_600));
        }
        assert_eq!(helper.health(), &Health::Running, "a plugin at {width}×{height} was stopped");
        println!(
            "ffgl: {frames} render frames at {width}×{height}, {} drawn by the plugin; the worst took {:.2} ms on the render side",
            helper.finished,
            worst.as_secs_f64() * 1e3
        );
        assert!(helper.finished as f64 > frames as f64 * 0.9, "the plugin kept up with {} of {frames} frames", helper.finished);
        assert!(worst < Duration::from_millis(4), "the render side waited {worst:?}");
    }

    fn a_plugin_is_measured(gpu: &engine::Gpu, bundle: &Path) {
        let ms = engine::ffgl::measure(&gpu.device, &gpu.queue, bundle, (1920, 1080)).expect("the plugin is measured");
        println!("ffgl: measured at {ms:.2} ms a frame at 1920×1080");
        assert!(ms > 0.0 && ms < 17.0, "{ms} ms");
        let Err(why) = engine::ffgl::measure(&gpu.device, &gpu.queue, Path::new("/nowhere/Nothing.bundle"), (64, 64)) else {
            panic!("a missing plugin was measured")
        };
        println!("ffgl: a missing one is not: {why}");
    }

    /// Starts a helper with `knob` set in its environment.
    fn start_with(bundle: &Path, knob: &str, value: &str) -> Helper {
        // SAFETY: the test's one thread sets it, and only children read it
        unsafe { std::env::set_var(knob, value) };
        let helper = Helper::start(bundle).expect("the plugin starts");
        // SAFETY: as above
        unsafe { std::env::remove_var(knob) };
        helper
    }

    fn runs_until_stopped(gpu: &engine::Gpu, helper: &mut Helper) -> String {
        let source = picture(gpu, 640, 360, colours(0));
        let values = values_for(helper);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            frame(gpu, helper, &source, &values);
            if let Health::Stopped(why) = helper.health() {
                assert!(helper.output().is_none(), "a stopped plugin still gives pictures");
                return why.clone();
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        panic!("the plugin was never stopped");
    }

    fn a_slow_plugin_is_stopped(gpu: &engine::Gpu, bundle: &Path) {
        let mut helper = start_with(bundle, "FRAKTVLIZER_FFGL_SLOW_MS", "40");
        let why = runs_until_stopped(gpu, &mut helper);
        assert!(why.contains("longer than a frame"), "{why}");
        println!("ffgl: slow plugin stopped: {why}");
    }

    fn a_crashing_plugin_is_stopped(gpu: &engine::Gpu, bundle: &Path) {
        let mut helper = start_with(bundle, "FRAKTVLIZER_FFGL_CRASH_AT", "5");
        let why = runs_until_stopped(gpu, &mut helper);
        assert!(why.contains("stopped"), "{why}");
        println!("ffgl: crashing plugin stopped: {why}");
    }

    fn picture(gpu: &engine::Gpu, width: u32, height: u32, [top, bottom]: [[f32; 4]; 2]) -> wgpu::Texture {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ffgl test picture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let [top, bottom] = [top, bottom].map(|colour| colour.map(half));
        let rows: Vec<u8> = (0..height)
            .flat_map(|y| {
                let colour = if y < height / 2 { top } else { bottom };
                (0..width).flat_map(move |_| colour.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
            })
            .collect();
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &rows,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
            texture.size(),
        );
        texture
    }

    /// f32 to half-float bits, for values in 0..1 (normal or zero): enough for the test pictures.
    fn half(value: f32) -> u16 {
        if value == 0.0 {
            return 0;
        }
        let bits = value.to_bits();
        let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
        (exponent as u16) << 10 | ((bits >> 13) & 0x3ff) as u16
    }

    fn from_half(bits: u16) -> f32 {
        let exponent = (bits >> 10) & 0x1f;
        let mantissa = (bits & 0x3ff) as f32 / 1024.0;
        match exponent {
            0 => mantissa / 16384.0,
            _ => (1.0 + mantissa) * 2f32.powi(exponent as i32 - 15),
        }
    }

    fn read(gpu: &engine::Gpu, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
        let bytes = bytes(gpu, texture, 8);
        bytes.as_chunks::<8>().0.iter().map(|p| std::array::from_fn(|c| from_half(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]])))).collect()
    }

    /// The bytes of `texture`, `per_pixel` a pixel, row after row.
    fn bytes(gpu: &engine::Gpu, texture: &wgpu::Texture, per_pixel: u32) -> Vec<u8> {
        let size = texture.size();
        let bytes_per_row = size.width * per_pixel;
        assert_eq!(bytes_per_row % 256, 0, "rows must be whole 256-byte steps");
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ffgl test read"),
            size: (bytes_per_row * size.height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ffgl test read") });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
            },
            size,
        );
        engine::submit(&gpu.queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU");
        buffer.slice(..).get_mapped_range().expect("mapped").to_vec()
    }

    /// Whether `pixels` show `want`'s top and bottom halves where they should.
    fn matches(pixels: &[[f32; 4]], width: u32, height: u32, [top, bottom]: [[f32; 4]; 2]) -> bool {
        let at = |x: u32, y: u32| pixels[(y * width + x) as usize];
        [(width / 2, height / 4, top), (7, 3, top), (width / 2, height * 3 / 4, bottom), (width - 9, height - 2, bottom)]
            .into_iter()
            .all(|(x, y, want)| at(x, y).iter().zip(want).all(|(g, w)| (g - w).abs() < 0.01))
    }
}
