//! What a whole show costs to play, without the app: its layers and passes on the GPU, the worst frames against
//! its frame budget, the render call's CPU time and the process's memory, over a stretch of music made up.
//!
//! ```sh
//! cargo show-perf show.json [--seconds 10] [--size 3840x2160] [--bpm 128] [--first] [--no-lowering]
//! ```
//!
//! The show plays what it was saved playing (`--first`: every layer with nothing playing plays its first clip),
//! at its own size and frame rate unless `--size` says another, to a made-up track: a kick on every beat, hats on
//! the eighths, a mid that swells over each bar. Frames are drawn back to back, each waited for, so the times are
//! the frame's own, not the display's pace. Over budget, layers draw smaller as in the app (Settings › Over budget,
//! on by default); `--no-lowering` measures the show as it asks. Build without `--release` for GPU times (the dev
//! profile draws the same passes), with it for the CPU's.
//!
//! The ignored `bench` test (`FRAKTVLIZER_BENCH_SHOW`) measures at fixed sizes with the passes' means; this one
//! is for "is this show too heavy for that machine, and which layer is it".

use engine::{Engine, Show, Signals, memory};
use std::collections::BTreeMap;
use std::time::Instant;

/// Frames drawn before measuring: pipelines are built by then, simulations and frames kept filled.
const WARM_UP: usize = 60;

struct Frame {
    at: f32,
    gpu: f32,
    cpu: f32,
    wall: f32,
}

fn percentile(sorted: &[f32], share: f32) -> f32 {
    sorted.get(((sorted.len() as f32 * share) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut seconds, mut size, mut bpm, mut first, mut lowering) = (10.0f32, None, 128.0f32, false, true);
    let mut file = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--seconds" => seconds = words.next().and_then(|s| s.parse().ok()).unwrap_or(seconds),
            "--size" => size = words.next().and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))),
            "--bpm" => bpm = words.next().and_then(|s| s.parse().ok()).unwrap_or(bpm),
            "--first" => first = true,
            "--no-lowering" => lowering = false,
            other if !other.starts_with("--") => file = Some(other.to_string()),
            _ => {
                eprintln!("usage: cargo show-perf <show.json> [--seconds N] [--size WxH] [--bpm N] [--first] [--no-lowering]");
                std::process::exit(2);
            }
        }
    }
    let Some(file) = file else {
        eprintln!("usage: cargo show-perf <show.json> [--seconds N] [--size WxH] [--bpm N] [--first] [--no-lowering]");
        std::process::exit(2);
    };
    let mut show = Show::load(file.as_ref()).unwrap_or_else(|e| {
        eprintln!("{file}: {e}");
        std::process::exit(1)
    });
    if first {
        for layer in show.layers.iter_mut().filter(|layer| layer.playing.is_none()) {
            layer.playing = layer.clips.first().and_then(|clip| clip.as_ref()).map(|_| 0);
        }
    }
    if let Some((width, height)) = size {
        (show.width, show.height) = (width, height);
    }
    let fps = show.fps.max(1) as f32;
    let budget = 1000.0 / fps;
    let playing: Vec<String> = show
        .layers
        .iter()
        .map(|layer| match layer.live() {
            Some(clip) => format!("{} plays {:?}", layer.name, clip.title()),
            None => format!("{} plays nothing", layer.name),
        })
        .collect();

    let gpu = engine::Gpu::open();
    let info = gpu.adapter.get_info();
    println!("{} ({:?}), {}×{} at {fps} fps: {budget:.2} ms a frame", info.name, info.backend, show.width, show.height);
    for line in &playing {
        println!("  {line}");
    }
    let mut engine = Engine::new(gpu.device.clone(), gpu.queue.clone(), show.width, show.height);
    let timed = engine.time_passes();
    if lowering {
        engine.budget_ms = Some(budget);
    }
    let beat_seconds = 60.0 / bpm;
    let signals = |t: f32| {
        let beat = t / beat_seconds;
        let since_kick = beat.fract() * beat_seconds;
        let kick = (-since_kick * 12.0).exp();
        let hats = (-(beat * 2.0).fract() * beat_seconds * 30.0).exp() * 0.7;
        let mid = 0.3 + 0.4 * ((beat / 4.0).fract());
        Signals { bpm, kick_ago: since_kick, clock: t, ..Signals::with_bands(beat, t, [kick, mid, hats]) }
    };

    let frames = (seconds * fps) as usize;
    let mut measured: Vec<Frame> = Vec::new();
    let mut layers: BTreeMap<Option<usize>, (f32, f32)> = BTreeMap::new();
    let mut passes: BTreeMap<String, (f32, f32, usize)> = BTreeMap::new();
    let mut memory_at_start = None;
    let started = Instant::now();
    for frame in 0..WARM_UP + frames {
        let t = frame as f32 / fps;
        let start = Instant::now();
        engine.render(&show, t, &signals(t));
        let cpu = start.elapsed().as_secs_f32() * 1000.0;
        let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        let wall = start.elapsed().as_secs_f32() * 1000.0;
        if frame < WARM_UP {
            continue;
        }
        if memory_at_start.is_none() {
            memory_at_start = memory::held();
        }
        // what was read back at this render: a frame or two before it
        // a name a frame has more than once (each layer's "Normal onto composition") counts as their sum
        let mut per_layer: BTreeMap<Option<usize>, f32> = BTreeMap::new();
        let mut per_pass: BTreeMap<&String, f32> = BTreeMap::new();
        for ((name, ms), layer) in engine.pass_times().iter().zip(engine.pass_layers()) {
            *per_layer.entry(*layer).or_default() += ms;
            *per_pass.entry(name).or_default() += ms;
        }
        for (name, ms) in per_pass {
            let pass = passes.entry(name.clone()).or_default();
            (pass.0, pass.1, pass.2) = (pass.0 + ms, pass.1.max(ms), pass.2 + 1);
        }
        for (layer, ms) in per_layer {
            let entry = layers.entry(layer).or_default();
            (entry.0, entry.1) = (entry.0 + ms, entry.1.max(ms));
        }
        measured.push(Frame { at: t, gpu: engine.gpu_time(), cpu, wall });
    }
    let took = started.elapsed().as_secs_f32();
    let n = measured.len().max(1) as f32;

    let report = |name: &str, values: Vec<f32>| {
        let mut sorted = values;
        sorted.sort_by(f32::total_cmp);
        let mean = sorted.iter().sum::<f32>() / n;
        println!(
            "  {name:<4} {mean:7.2} ms mean  {:7.2} p95  {:7.2} p99  {:7.2} worst",
            percentile(&sorted, 0.95),
            percentile(&sorted, 0.99),
            sorted.last().copied().unwrap_or(0.0)
        );
    };
    println!("\n{} frames of {seconds} s at {bpm} BPM, drawn in {took:.1} s", measured.len());
    if timed {
        report("GPU", measured.iter().map(|f| f.gpu).collect());
    } else {
        println!("  GPU  not measured: this GPU has no TIMESTAMP_QUERY");
    }
    report("CPU", measured.iter().map(|f| f.cpu).collect());
    report("wall", measured.iter().map(|f| f.wall).collect());
    let key = |f: &Frame| if timed { f.gpu } else { f.wall };
    let over = measured.iter().filter(|f| key(f) > budget).count();
    println!(
        "  {over} of {} frames over the {budget:.2} ms budget by {} ({:.0} %)",
        measured.len(),
        if timed { "GPU time" } else { "wall time" },
        over as f32 * 100.0 / n
    );
    let mut worst: Vec<&Frame> = measured.iter().collect();
    worst.sort_by(|a, b| key(b).total_cmp(&key(a)));
    let worst: Vec<String> = worst.iter().take(5).map(|f| format!("{:.2} ms at {:.2} s", key(f), f.at)).collect();
    println!("  worst: {}", worst.join(", "));

    if timed {
        println!("\nGPU by layer (mean, worst):");
        let mut rows: Vec<(String, f32, f32)> = layers
            .iter()
            .map(|(layer, (sum, most))| {
                let name = layer.map_or("composition".to_string(), |i| show.layers.get(i).map_or(format!("layer {i}"), |l| l.name.clone()));
                (name, sum / n, *most)
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, mean, most) in rows {
            println!("  {mean:7.2} {most:7.2}  {name}");
        }
        println!("\nCostliest passes (mean, worst):");
        let mut rows: Vec<(&String, f32, f32)> = passes.iter().map(|(name, (sum, most, _))| (name, sum / n, *most)).collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, mean, most) in rows.iter().take(12) {
            println!("  {mean:7.3} {most:7.3}  {name}");
        }
        if rows.len() > 12 {
            println!("  … {} more passes", rows.len() - 12);
        }
    }
    if !engine.lowered().is_empty() {
        let lowered: Vec<String> = engine
            .lowered()
            .iter()
            .map(|(i, scale)| format!("{} at {:.0} %", show.layers.get(*i).map_or("?", |l| l.name.as_str()), scale * 100.0))
            .collect();
        println!("\nDrawn smaller to keep the budget at the end: {}", lowered.join(", "));
    }
    match (memory_at_start, memory::held()) {
        (Some(start), Some(end)) => println!(
            "\nMemory: {} after warming up, {} at the end ({:+.0} MB)",
            memory::gb(start),
            memory::gb(end),
            (end as f64 - start as f64) / (1 << 20) as f64
        ),
        _ => println!("\nMemory: not read on this system"),
    }
}
