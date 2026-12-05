//! Times the creature model as the app would run it: `creatures.onnx` from the creature probe's `export.py`
//! (outline picture and a prompt's embeddings in, the creature picture out) through ONNX Runtime with CoreML on a
//! Mac, and writes its picture so it can be checked against the probe's. Says how much of the graph CoreML took:
//! the people model ran slower than the CPU when its graph split into many parts.
//!
//! cargo run --release --bin creatures -- <creatures.onnx> <name.embeds> <outline.png> <out.png> [gpu | all | ane | cpu] [runs]

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ort::session::Session;
use ort::value::TensorRef;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: creatures <creatures.onnx> <name.embeds> <outline.png> <out.png> [gpu | all | ane | cpu] [runs]";
    let [model, embeds, outline, out] = [0, 1, 2, 3].map(|i| args.get(i).unwrap_or_else(|| panic!("{usage}")).clone());
    let units = args.get(4).map_or("gpu", String::as_str).to_string();
    let runs: usize = args.get(5).map_or(20, |s| s.parse().expect("runs is a number"));

    let environment = ort::init().with_name("creatures").build().expect("starting ONNX Runtime");
    let started = Instant::now();
    let mut session = session(&environment, Path::new(&model), &units).unwrap_or_else(|e| panic!("loading {model}: {e}"));
    println!("model ready in {:.1} s ({units})", started.elapsed().as_secs_f32());

    let bytes = std::fs::read(&embeds).expect("reading the embeddings");
    let embeds: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    assert_eq!(embeds.len(), 77 * 768, "77 × 768 floats");
    let picture = image::open(&outline).expect("reading the outline").to_rgb8();
    let size = picture.width() as usize;
    assert_eq!(picture.height() as usize, size, "a square outline");
    // planar 0..1, as the probe's pipeline hands the ControlNet its picture
    let mut control = vec![0.0f32; 3 * size * size];
    for (at, pixel) in picture.pixels().enumerate() {
        for c in 0..3 {
            control[c * size * size + at] = pixel[c] as f32 / 255.0;
        }
    }

    let mut times = Vec::new();
    let mut last = Vec::new();
    for _ in 0..runs + 1 {
        let start = Instant::now();
        let outputs = session
            .run(ort::inputs![
                "control" => TensorRef::from_array_view(([1usize, 3, size, size], &*control)).unwrap(),
                "embeds" => TensorRef::from_array_view(([1usize, 77, 768], &*embeds)).unwrap(),
            ])
            .expect("running the model");
        times.push(start.elapsed().as_secs_f32() * 1000.0);
        last = outputs["picture"].try_extract_tensor::<f32>().unwrap().1.to_vec();
    }
    // the first run warms up
    let mut warm = times[1..].to_vec();
    warm.sort_by(f32::total_cmp);
    println!(
        "first {:.0} ms; then median {:.0} ms, worst {:.0} ms over {runs} runs",
        times[0],
        warm[warm.len() / 2],
        warm[warm.len() - 1]
    );

    let side = (last.len() / 3).isqrt();
    let rgb: Vec<u8> = (0..side * side)
        .flat_map(|at| (0..3).map(move |c| (c, at)))
        .map(|(c, at)| (last[c * side * side + at].clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    image::RgbImage::from_raw(side as u32, side as u32, rgb).unwrap().save(&out).expect("writing the picture");
}

fn session(environment: &ort::environment::Environment, model: &Path, units: &str) -> ort::Result<Session> {
    #[allow(unused_mut)]
    let mut builder = Session::builder(environment)?
        .with_log_level(ort::logging::LogLevel::Verbose)?
        // only the lines that say how the graph was split
        .with_logger(Arc::new(|_, _, _, _, message: &str| {
            if message.contains("number of partitions") || message.contains("nodes in the graph") {
                println!("ort: {message}");
            }
        }))?;
    #[cfg(target_os = "macos")]
    if units != "cpu" {
        use ort::ep::coreml::{ComputeUnits, ModelFormat};
        let cache = model.with_extension(format!("coreml-cache-{units}"));
        std::fs::create_dir_all(&cache).ok();
        let compute = match units {
            "all" => ComputeUnits::All,
            "ane" => ComputeUnits::CPUAndNeuralEngine,
            _ => ComputeUnits::CPUAndGPU,
        };
        let coreml = ort::ep::CoreML::default()
            .with_model_format(ModelFormat::MLProgram)
            .with_compute_units(compute)
            .with_model_cache_dir(cache.display());
        builder = builder.with_execution_providers([coreml.build()])?;
    }
    builder.commit_from_file(model)
}
