//! A repeatable measure of the renderer, for comparing builds: GPU time per pass from timestamp
//! queries, wall time per frame (encode, submit and wait for the GPU), and of that the render call
//! alone (encode and submit: what the frame costs the render thread's CPU). Ignored by default:
//! run it in release with
//!   cargo test --release -p engine --test bench -- --ignored --nocapture
//! `FRAKTVLIZER_BENCH_SHOW=show.json` measures that show instead of the built-in heavy one.
use engine::{Clip, EFFECTS, Effect, Engine, GENERATORS, Layer, Node, OUTPUT, PREVIEW_SIZE, Patch, Show, Signals, preview_texture};
use std::time::Instant;

const WARM_UP: usize = 60;
const FRAMES: usize = 600;
/// The thumbnail size the render thread draws at (`output::THUMBNAIL_DRAWN`, which this crate cannot see).
const THUMBNAIL: (u32, u32) = (512, 288);

/// The demo show with every layer playing its first clip and one effect on each.
fn heavy() -> Show {
    let mut show = Show::demo();
    for (layer, effect) in show.layers.iter_mut().zip(["Kaleido", "Hue", "RGB split", "Mirror"]) {
        layer.playing = Some(0);
        layer.effects.push(Effect::new(effect).expect("a built-in effect"));
    }
    show
}

fn gpu() -> (wgpu::Device, wgpu::Queue) {
    let gpu = engine::Gpu::open();
    println!("GPU: {} ({:?})", gpu.adapter.get_info().name, gpu.adapter.get_info().backend);
    (gpu.device, gpu.queue)
}

fn wait(device: &wgpu::Device) {
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
}

/// Mean and 95th percentile of `values`.
fn stats(values: &mut [f32]) -> (f32, f32) {
    values.sort_by(f32::total_cmp);
    (values.iter().sum::<f32>() / values.len().max(1) as f32, values.get(values.len() * 95 / 100).copied().unwrap_or(0.0))
}

#[test]
#[ignore]
fn bench() {
    let (device, queue) = gpu();
    let show = std::env::var("FRAKTVLIZER_BENCH_SHOW")
        .map_or_else(|_| heavy(), |path| Show::load(path.as_ref()).expect("could not load the show"));
    let signals = |frame: usize| Signals::with_bands(frame as f32 / 30.0, frame as f32 / 60.0, [0.5; 3]);
    for size in [(1920, 1080), (3840, 2160)] {
        let show = Show { width: size.0, height: size.1, ..show.clone() };
        let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
        let timed = engine.time_passes();
        let (mut wall, mut gpu, mut passes): (Vec<f32>, Vec<f32>, Vec<(String, f32)>) = Default::default();
        let mut cpu = Vec::new();
        for frame in 0..WARM_UP + FRAMES {
            let start = Instant::now();
            engine.render(&show, frame as f32 / 60.0, &signals(frame));
            let rendered = start.elapsed().as_secs_f32() * 1000.0;
            wait(&device);
            if frame < WARM_UP {
                continue;
            }
            cpu.push(rendered);
            wall.push(start.elapsed().as_secs_f32() * 1000.0);
            // the times read back so far: the frame before this one's, taken in at this render
            let times = engine.pass_times();
            gpu.push(engine.gpu_time());
            if passes.len() != times.len() {
                passes = times.iter().map(|(name, _)| (name.clone(), 0.0)).collect();
            }
            for (sum, (_, ms)) in passes.iter_mut().zip(times) {
                sum.1 += ms / FRAMES as f32;
            }
        }
        let (wall_mean, wall_95) = stats(&mut wall);
        println!("\n{}×{}, {} layers, {FRAMES} frames", size.0, size.1, show.layers.len());
        println!("  wall  {wall_mean:6.2} ms mean  {wall_95:6.2} ms p95  (encode + submit + wait)");
        let (cpu_mean, cpu_95) = stats(&mut cpu);
        println!("  CPU   {cpu_mean:6.3} ms mean  {cpu_95:6.3} ms p95  (encode + submit: the render call alone)");
        if timed {
            let (gpu_mean, gpu_95) = stats(&mut gpu);
            println!(
                "  GPU   {gpu_mean:6.2} ms mean  {gpu_95:6.2} ms p95  first start to last end, {} passes; each pass's own share:",
                passes.len()
            );
            for (name, ms) in &passes {
                println!("    {ms:6.3}  {name}");
            }
        } else {
            println!("  GPU   not measured: this GPU has no TIMESTAMP_QUERY");
        }
    }

    // a preview batch as the picture thread draws it: every filled slot alone, into one atlas
    let mut thumbnails = Engine::new(device.clone(), queue.clone(), THUMBNAIL.0, THUMBNAIL.1);
    let timed = thumbnails.time_passes();
    let slots: Vec<(usize, usize)> = show
        .layers
        .iter()
        .enumerate()
        .flat_map(|(layer, l)| {
            l.clips
                .iter()
                .enumerate()
                .filter(|(_, clip)| clip.as_ref().is_some_and(|clip| clip.video.is_none()))
                .map(move |(column, _)| (layer, column))
        })
        .collect();
    let atlas = preview_texture(&device, (256 * 8, 144 * 8)).create_view(&Default::default());
    let clips: Vec<(&Clip, (usize, usize), u32)> =
        slots.iter().enumerate().map(|(cell, slot)| (show.layers[slot.0].clips[slot.1].as_ref().unwrap(), *slot, cell as u32)).collect();
    let (mut wall, mut gpu, mut count) = (Vec::new(), Vec::new(), 0);
    for frame in 0..WARM_UP + FRAMES / 4 {
        let start = Instant::now();
        thumbnails.render_pictures(&clips, frame as f32 / 30.0, &signals(frame), &atlas, 8, (256, 144));
        wait(&device);
        if frame < WARM_UP {
            continue;
        }
        wall.push(start.elapsed().as_secs_f32() * 1000.0);
        gpu.push(thumbnails.gpu_time());
        count = thumbnails.pass_times().len();
    }
    let (wall_mean, wall_95) = stats(&mut wall);
    println!("\nThumbnail batch, {} clips, {} frames", slots.len(), FRAMES / 4);
    println!("  wall  {wall_mean:6.2} ms mean  {wall_95:6.2} ms p95");
    if timed {
        let (gpu_mean, gpu_95) = stats(&mut gpu);
        println!("  GPU   {gpu_mean:6.2} ms mean  {gpu_95:6.2} ms p95  over {count} passes");
    }
}

/// What each generator and effect costs on its own at 4K, and how long the first frame that uses
/// it takes: its pipeline is built then, on this thread (`Engine::new`). The app builds them on a
/// worker (`Pipelines::in_background`), so there it is no hitch on the output: the look only
/// appears that much later (`Pipelines::builds` in the status file).
#[test]
#[ignore]
fn bench_each() {
    let (device, queue) = gpu();
    let size = (3840, 2160);
    let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
    // `FRAKTVLIZER_FULL=1`: the heavy looks at full size too, to see what half size saves
    engine.heavy_at_half = std::env::var_os("FRAKTVLIZER_FULL").is_none();
    if !engine.time_passes() {
        println!("GPU not measured: this GPU has no TIMESTAMP_QUERY");
    }
    let signals = Signals::with_bands(1.3, 0.7, [0.5; 3]);
    let alone = |generator: &str, effect: Option<&str>| {
        let mut layer = Layer { clips: vec![Some(Clip::new(generator))], playing: Some(0), ..Layer::new("Bench", 1) };
        layer.effects.extend(effect.and_then(Effect::new));
        Show { width: size.0, height: size.1, layers: vec![layer], ..Show::new() }
    };
    // (first frame ms, steady frame ms, GPU ms) of a show
    // `FRAKTVLIZER_MOVING=1`: the clock runs at 60 frames a second, for looks that draw only when it moves
    // (particles' dots, Scope trace's pen); else every frame is at 1 s
    let moving = std::env::var_os("FRAKTVLIZER_MOVING").is_some();
    let mut frames = 0u32;
    let mut measure = |show: &Show| {
        let mut frame = |engine: &mut Engine| {
            let start = Instant::now();
            frames += 1;
            engine.render(show, if moving { 1.0 + frames as f32 / 60.0 } else { 1.0 }, &signals);
            wait(&device);
            start.elapsed().as_secs_f32() * 1000.0
        };
        let first = frame(&mut engine);
        let (mut wall, mut gpu) = (Vec::new(), Vec::new());
        for _ in 0..60 {
            wall.push(frame(&mut engine));
            gpu.push(engine.gpu_time());
        }
        // `FRAKTVLIZER_PASSES=1`: each pass's GPU ms too, to find the dear one inside a patch
        if std::env::var_os("FRAKTVLIZER_PASSES").is_some() {
            println!("{:?}", engine.pass_times());
        }
        (first, stats(&mut wall).0, stats(&mut gpu[2..].to_vec()).0)
    };
    println!("\n3840×2160, each alone: first frame (pipeline built) · steady frame · GPU");
    // `FRAKTVLIZER_ONLY="Dot grid,Neon"`: only those
    let only = std::env::var("FRAKTVLIZER_ONLY").ok();
    let wanted = |name: &str| only.as_ref().is_none_or(|only| only.split(',').any(|had| had == name));
    let mut rows = Vec::new();
    for def in GENERATORS.iter().filter(|def| wanted(def.name)) {
        rows.push((def.name.to_string(), measure(&alone(def.name, None))));
    }
    // an effect over Solid, the cheapest source; the GPU column is the frame's, Solid included. `FRAKTVLIZER_OVER=Rings`
    // puts them over another source, for an effect that does nothing to a flat picture (Scope trace)
    let under = std::env::var("FRAKTVLIZER_OVER").unwrap_or_else(|_| "Solid".into());
    for def in EFFECTS.iter().filter(|def| wanted(def.name)) {
        rows.push((format!("{} (over {under})", def.name), measure(&alone(&under, Some(def.name)))));
    }
    // a template as a patch clip, and as New patch's tile draws it (one picture, at the thumbnail size)
    let mut picture = Engine::new(device.clone(), queue.clone(), THUMBNAIL.0, THUMBNAIL.1);
    picture.time_passes();
    let atlas = preview_texture(&device, (256, 144)).create_view(&Default::default());
    for (name, _, patch) in engine::templates().iter().filter(|(name, _, _)| wanted(name)) {
        let clip = Clip { patch: Some(patch.clone()), ..Clip::new("Patch") };
        let mut show = alone("Patch", None);
        show.layers[0].clips[0] = Some(clip.clone());
        rows.push((format!("{name} (template)"), measure(&show)));
        let mut gpu = Vec::new();
        for frame in 0..30 {
            picture.render_pictures(&[(&clip, (0, 0), 0)], 1.0 + frame as f32 / 60.0, &signals, &atlas, 1, (256, 144));
            wait(&device);
            gpu.push(picture.gpu_time());
        }
        println!("  tile {:5.2} ms GPU  {name}", stats(&mut gpu[5..].to_vec()).0);
    }
    for (name, (first, steady, gpu)) in &rows {
        println!("  {first:7.1} ms  {steady:5.2} ms  {gpu:5.2} ms  {name}");
    }
}

/// Tunnel wrap at 4K in the settings that make it work hardest: a polygon (Sides), a bend, a twist
/// and blocks. GPU ms per frame, as an effect over Solid (Solid included) and as a patch node over
/// Chladni (the user, 2026-11-17: dragging Sides there froze the app). With
/// `FRAKTVLIZER_BENCH_PICTURES=dir` it also draws each patch case at preview size, keeps the first
/// run's pixels there and compares later runs to them, so a cheaper shader can be held to the old picture.
#[test]
#[ignore]
fn bench_tunnel_wrap() {
    let (device, queue) = gpu();
    let size = (3840, 2160);
    let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
    if !engine.time_passes() {
        return println!("GPU not measured: this GPU has no TIMESTAMP_QUERY");
    }
    // time moves on, or the effect's Sides would never glide off Round
    let signals = |frame: usize| Signals::with_bands(1.3 + frame as f32 / 120.0, 1.0 + frame as f32 / 60.0, [0.5; 3]);
    // (name, [(param index, value)]): Twist 1, Sides 3 (1/9 is 3 sides), Bend 4, Lift 5, Blocks 8
    let cases: &[(&str, &[(usize, f32)])] = &[
        ("round, straight", &[]),
        ("round, bent", &[(4, 0.2), (5, 0.35)]),
        ("3 sides, straight", &[(3, 1.0 / 9.0)]),
        ("3 sides, twisted", &[(3, 1.0 / 9.0), (1, 0.3)]),
        ("3 sides, bent", &[(3, 1.0 / 9.0), (4, 0.2), (5, 0.35)]),
        ("3 sides, bent, twisted", &[(3, 1.0 / 9.0), (4, 0.2), (5, 0.35), (1, 0.3)]),
        ("6 sides, bent, twisted, blocks", &[(3, 4.0 / 9.0), (4, 0.2), (5, 0.35), (1, 0.3), (8, 0.6)]),
        ("11 sides, bent", &[(3, 1.0), (4, 0.1), (5, 0.8)]),
        ("half way from 3 to 4 sides, bent, twisted", &[(3, 1.5 / 9.0), (4, 0.2), (5, 0.35), (1, 0.3)]),
        ("half way from round to 3, bent", &[(3, 0.5 / 9.0), (4, 0.2), (5, 0.35)]),
        ("everything at its end", &[(0, 1.0), (1, 1.0), (2, 1.0), (3, 1.0), (4, 0.0), (5, 1.0), (6, 1.0), (7, 1.0), (8, 1.0)]),
        (
            "everything at its end, 3 sides",
            &[(0, 1.0), (1, 1.0), (2, 1.0), (3, 1.0 / 9.0), (4, 0.0), (5, 1.0), (6, 1.0), (7, 1.0), (8, 1.0)],
        ),
        ("round, everything at its end", &[(0, 1.0), (1, 1.0), (2, 1.0), (4, 0.0), (5, 1.0), (6, 1.0), (7, 1.0), (8, 1.0)]),
    ];
    let effect = |values: &[(usize, f32)]| {
        let mut wrap = Effect::new("Tunnel wrap").unwrap();
        for &(at, value) in values {
            wrap.params[at].value = value;
        }
        Layer { clips: vec![Some(Clip::new("Solid"))], playing: Some(0), effects: vec![wrap], ..Layer::new("Bench", 1) }
    };
    let patched = |values: &[(usize, f32)]| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let chladni = patch.add("Chladni", [0.0; 2]);
        let wrap = patch.add("Tunnel wrap", [0.0; 2]);
        patch.connect(chladni, wrap, 0);
        patch.connect(wrap, 1, 0);
        for &(at, value) in values {
            patch.nodes.iter_mut().find(|node| node.id == wrap).unwrap().ports[at].param.value = value;
        }
        Layer { clips: vec![Some(Clip { patch: Some(patch), ..Clip::new("Patch") })], playing: Some(0), ..Layer::new("Bench", 1) }
    };
    for (way, in_patch) in [("as an effect over Solid", false), ("as a patch node over Chladni", true)] {
        let layer = |values: &[(usize, f32)]| if in_patch { patched(values) } else { effect(values) };
        println!("\n3840×2160, Tunnel wrap {way}: GPU ms");
        // the first case once more first, so its row does not carry the pipeline's build
        for (name, values) in cases.iter().take(1).chain(cases) {
            let show = Show { width: size.0, height: size.1, layers: vec![layer(values)], ..Show::new() };
            let mut gpu = Vec::new();
            for frame in 0..80 {
                engine.render(&show, 1.0 + frame as f32 / 60.0, &signals(frame));
                wait(&device);
                if frame >= 20 {
                    gpu.push(engine.gpu_time());
                }
            }
            let (mean, p95) = stats(&mut gpu);
            println!("  {mean:6.2} ms mean  {p95:6.2} ms p95  {name}");
        }
    }

    let Some(dir) = std::env::var_os("FRAKTVLIZER_BENCH_PICTURES") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    // drawn at preview size, so the preview is the composition pixel for pixel
    let mut small = Engine::new(device.clone(), queue.clone(), PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    println!("\nPictures at {}×{} against {}", PREVIEW_SIZE.0, PREVIEW_SIZE.1, dir.display());
    for (case, (name, values)) in cases.iter().enumerate() {
        let show = Show { width: PREVIEW_SIZE.0, height: PREVIEW_SIZE.1, layers: vec![patched(values)], ..Show::new() };
        small.render(&show, 1.0, &signals(30));
        let pixels = small.read_preview();
        let kept = dir.join(format!("{case}.rgba"));
        match std::fs::read(&kept) {
            Ok(old) => {
                let off: Vec<u32> = old.iter().zip(&pixels).map(|(a, b)| a.abs_diff(*b) as u32).collect();
                let most = off.iter().max().copied().unwrap_or(0);
                let over = off.chunks(4).filter(|pixel| pixel.iter().any(|d| *d > 8)).count();
                println!("  most {most:3} off, {over:5} pixels more than 8 off  {name}");
                engine::save_picture(&dir.join(format!("{case}-new.png")), PREVIEW_SIZE, &pixels).unwrap();
            }
            Err(_) => {
                std::fs::write(&kept, &pixels).unwrap();
                engine::save_picture(&dir.join(format!("{case}.png")), PREVIEW_SIZE, &pixels).unwrap();
                println!("  kept  {name}");
            }
        }
    }
}

/// A 1080p60 H.264 file played for 10 s at real time on a 1080p composition: what one video costs.
/// The render call's wall time includes the frame's upload; the decoding is ffmpeg's and the
/// player thread's, so measure the CPU around the whole run:
///   /usr/bin/time -l cargo test --release -p engine --test bench bench_video -- --ignored --nocapture
/// (`time` counts ffmpeg too: every decoder is waited for when the clip stops.)
/// `FRAKTVLIZER_BENCH_VIDEO=file` plays that file instead.
#[test]
#[ignore]
fn bench_video() {
    use engine::program::{Program, available, command};
    if !available(Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let path = std::env::var_os("FRAKTVLIZER_BENCH_VIDEO")
        .map_or_else(|| std::env::temp_dir().join("fraktvlizer-bench-1080p60.mp4"), std::path::PathBuf::from);
    if !path.exists() {
        let made = command(Program::Ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=60:d=12"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
    }
    let (device, queue) = gpu();
    let mut layer = Layer::new("Video", 1);
    layer.clips[0] = Some(Clip::video(&path));
    layer.playing = Some(0);
    let show = Show { layers: vec![layer], ..Show::demo() };
    let mut engine = Engine::new(device.clone(), queue.clone(), show.width, show.height);
    let timed = engine.time_passes();
    let begun = Instant::now();
    let (mut wall, mut video_pass) = (Vec::new(), Vec::new());
    while begun.elapsed().as_secs_f32() < 10.0 {
        let seconds = begun.elapsed().as_secs_f32();
        let start = Instant::now();
        engine.render(&show, seconds, &Signals { seconds, ..Signals::default() });
        wait(&device);
        wall.push(start.elapsed().as_secs_f32() * 1000.0);
        video_pass.extend(engine.pass_times().iter().filter(|(name, _)| name.starts_with("Video")).map(|(_, ms)| *ms));
        std::thread::sleep(std::time::Duration::from_secs_f32(1.0 / 60.0).saturating_sub(start.elapsed()));
    }
    let picture = engine.read_preview();
    assert!(picture.iter().any(|byte| *byte > 0), "the video never gave a frame");
    drop(engine);
    // the player's thread kills and waits for its ffmpeg after the engine is gone; without the
    // wait the process ends first and `time` never counts ffmpeg
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (wall_mean, wall_95) = stats(&mut wall);
    println!("\nVideo {} on {}×{}, {} frames in 10 s", path.display(), show.width, show.height, wall.len());
    println!("  wall  {wall_mean:6.2} ms mean  {wall_95:6.2} ms p95  (encode + upload + submit + wait)");
    if timed {
        let (pass_mean, pass_95) = stats(&mut video_pass);
        println!("  GPU   {pass_mean:6.3} ms mean  {pass_95:6.3} ms p95  the video's own pass");
    }
}

/// What the heavy 3D presets cost at 4K on a Sphere: Particles at full Count with Glow, Explode,
/// both under a Ring of 16, the cloners, and the bundled DJ deck (about 30k triangles) under them as
/// the user played it. `cargo test --release -p engine --test bench bench_3d -- --ignored --nocapture`;
/// `FRAKTVLIZER_ONLY=<text>` measures only the looks whose name holds it. Close the app first: it
/// shares the GPU and moved the numbers by 15 % between runs.
#[test]
#[ignore]
fn bench_3d() {
    let (device, queue) = gpu();
    let size = (3840, 2160);
    let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
    if !engine.time_passes() {
        println!("GPU not measured: this GPU has no TIMESTAMP_QUERY");
    }
    // each look: its name and its children (a preset and its values)
    type Children<'a> = &'a [(&'a str, &'a [f32])];
    let looks: &[(&str, Children)] = &[
        ("solid", &[]),
        ("Particles, Count 100, Glow 100", &[("Particles", &[1.0, 0.3, 1.0, 0.0])]),
        ("Explode", &[("Explode", &[0.5, 0.5, 0.5])]),
        ("Particles under a Ring of 16", &[("Ring", &[1.0, 0.5, 0.0, 0.0]), ("Particles", &[1.0, 0.3, 1.0, 0.0])]),
        ("Explode under a Ring of 16", &[("Explode", &[0.5, 0.5, 0.5]), ("Ring", &[1.0, 0.5, 0.0, 0.0])]),
        ("Beads, Cover 100, Size 0", &[("Beads", &[1.0, 0.0, 0.5, 0.0])]),
        ("Beads at its defaults", &[("Beads", &[])]),
        ("Beads under a Ring of 16", &[("Ring", &[1.0, 0.5, 0.0, 0.0]), ("Beads", &[1.0, 0.3, 0.5, 0.0])]),
        ("Voxels, Size 0", &[("Voxels", &[0.0, 0.2, 0.0])]),
        ("Voxels at its defaults", &[("Voxels", &[])]),
        ("Voxels under a Ring of 16", &[("Ring", &[1.0, 0.5, 0.0, 0.0]), ("Voxels", &[0.0, 0.2, 0.0])]),
        ("Beads, Cover 100, Spacing 0", &[("Beads", &[1.0, 0.3, 0.5, 0.0, 0.0, 1.0])]),
        ("Points, Density 100", &[("Points", &[0.4, 0.0, 1.0])]),
        ("Points at Size 100, Density 100", &[("Points", &[1.0, 0.0, 1.0])]),
        ("Spin under a Trail at its defaults", &[("Spin", &[]), ("Trail", &[])]),
        ("Spin under a Trail of 16", &[("Spin", &[]), ("Trail", &[1.0])]),
        ("Spin, Wobble, Noise under a Trail of 16", &[("Spin", &[]), ("Wobble", &[]), ("Noise", &[]), ("Trail", &[1.0])]),
        ("Ring of 16", &[("Ring", &[1.0])]),
        ("Grid at its defaults", &[("Grid", &[])]),
        ("Tunnel of 16", &[("Tunnel", &[1.0])]),
        // a bundled model of about 30k triangles, as the user played it (2026-11-20)
        ("DJ deck: Spin, Pulse, X-ray", &[("Spin", &[0.4]), ("X-ray", &[]), ("Pulse", &[0.0, 0.17])]),
        ("DJ deck: Spin, Trail, Pulse, X-ray", &[("Spin", &[0.4]), ("X-ray", &[]), ("Trail", &[]), ("Pulse", &[0.0, 0.17])]),
        ("DJ deck: Spin, Trail, Pulse", &[("Spin", &[0.4]), ("Trail", &[]), ("Pulse", &[0.0, 0.17])]),
        ("DJ deck: Spin, Tunnel of 12, Pulse", &[("Spin", &[0.4]), ("Tunnel", &[0.71]), ("Pulse", &[0.0, 0.17])]),
        ("DJ deck: Spin, Wobble under a Trail of 16", &[("Spin", &[]), ("Wobble", &[]), ("Trail", &[1.0])]),
    ];
    let only = std::env::var("FRAKTVLIZER_ONLY").unwrap_or_default();
    println!("\n3840×2160, a Sphere: steady frame · GPU ms");
    for &(name, children) in looks.iter().filter(|(name, _)| name.contains(only.as_str())) {
        let model = name.strip_prefix("DJ deck").is_some();
        let mut object = if model { engine::Object::model("DJ deck") } else { engine::Object::shape("Sphere") };
        for (kind, values) in children {
            let mut child = engine::Child::new(kind).unwrap();
            for (param, value) in child.params.iter_mut().zip(*values) {
                param.value = *value;
            }
            object.children.push(child);
        }
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width: size.0, height: size.1, layers: vec![layer], objects: vec![object], ..Show::new() };
        let measure = |engine: &mut Engine| {
            let (mut wall, mut gpu_ms) = (Vec::new(), Vec::new());
            for frame in 0..62 {
                let start = Instant::now();
                engine.render(&show, 1.0 + frame as f32 / 60.0, &Signals { beat: frame as f32 / 30.0, ..Signals::default() });
                wait(&device);
                if frame >= 2 {
                    wall.push(start.elapsed().as_secs_f32() * 1000.0);
                    gpu_ms.push(engine.gpu_time());
                }
            }
            (stats(&mut wall).0, stats(&mut gpu_ms).0)
        };
        // a model is read on a thread of its own the first time it is drawn
        let start = Instant::now();
        while model && start.elapsed().as_secs_f32() < 3.0 {
            engine.render(&show, 1.0, &Signals::default());
            wait(&device);
        }
        let (wall, gpu_ms) = measure(&mut engine);
        println!("{name:40} {wall:6.2} ms · {gpu_ms:6.2} ms");
        // Over budget: a budget no frame meets steps the layer down to the ladder's last step
        let lowest = engine::LADDER[engine::LADDER.len() - 1];
        engine.budget_ms = Some(0.0001);
        let start = Instant::now();
        while engine.lowered() != [(0, lowest)] && start.elapsed().as_secs_f32() < 10.0 {
            engine.render(&show, 1.0, &Signals::default());
            wait(&device);
        }
        let (wall, gpu_ms) = measure(&mut engine);
        println!("{:40} {wall:6.2} ms · {gpu_ms:6.2} ms", format!("  lowered {:?}", engine.lowered()));
        engine.budget_ms = None;
        engine.render(&show, 1.0, &Signals::default());
        wait(&device);
    }
}

/// What the first frame of a 3D look costs the render thread when its mesh is new: the mesh is made
/// and uploaded there (a common shape), and a dot look's samples with it. Pipelines are built first, on
/// another shape, so only the mesh's own work is counted.
/// `cargo test --release -p engine --test bench bench_3d_first_frame -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_3d_first_frame() {
    let (device, queue) = gpu();
    let size = (3840, 2160);
    let looks: &[(&str, &[f32])] =
        &[("", &[]), ("Particles", &[]), ("Points", &[0.4, 0.0, 1.0]), ("Points", &[0.4, 0.0, 0.0]), ("Beads", &[]), ("Voxels", &[])];
    println!("\n3840×2160: first frame of a new shape · render call · wall");
    for &(kind, values) in looks {
        let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
        let mut first = |shape: &str| {
            let mut object = engine::Object::shape(shape);
            if !kind.is_empty() {
                let mut child = engine::Child::new(kind).unwrap();
                for (param, value) in child.params.iter_mut().zip(values) {
                    param.value = *value;
                }
                object.children.push(child);
            }
            let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
            let show = Show { width: size.0, height: size.1, layers: vec![layer], objects: vec![object], ..Show::new() };
            let start = Instant::now();
            engine.render(&show, 1.0, &Signals::default());
            let call = start.elapsed().as_secs_f32() * 1000.0;
            wait(&device);
            (call, start.elapsed().as_secs_f32() * 1000.0)
        };
        first("Sphere");
        first("Sphere");
        let (call, wall) = first("Torus");
        println!("{:30} {call:7.2} ms · {wall:7.2} ms", if kind.is_empty() { "solid" } else { kind });
    }
}
