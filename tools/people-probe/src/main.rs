//! Tries RF-DETR-Seg Nano (Roboflow, Apache-2.0) as a people mask before it goes into the app: on pictures (colour
//! JPEG / PNG, or the Kinect's 16-bit infrared `ir_N.pgm` that `cargo run -p kinect --example grab` writes, with its
//! `depth_N.pgm` when it lies beside it) or live on the Kinect's infrared. Each picture comes out as a PNG: left the
//! picture with the people the model found tinted, right the mask snapped to the depth (white), when there is depth.
//! The model's mask is 78 × 78 over the whole picture, too coarse for a silhouette; the depth gives the edge: a pixel
//! is kept where the model says person and its depth lies near that person's middle depth. How to run it: README.md.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ort::session::Session;
use ort::value::TensorRef;

/// The model's input, a square the picture is squashed into (as RF-DETR's own preprocessing does, no letterbox).
const SIZE: usize = 312;
/// COCO's id for a person, which RF-DETR's 91 class slots keep in place.
const PERSON: usize = 1;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];
/// A query counts as a person above this score (the sigmoid of its person logit). A guess.
const SCORE: f32 = 0.5;
/// How far from a person's middle depth a pixel of its mask may lie and still be that person, in millimetres. A guess.
const BODY_DEPTH_MM: f32 = 400.0;

/// A picture as 8-bit RGB, and its depth in millimetres (0 = none) where it has one.
struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<[u8; 3]>,
    depth: Option<Vec<u16>>,
}

/// What the model found in a picture: each person's score, and per pixel the probability of each.
struct People {
    scores: Vec<f32>,
    /// One map a person, at the picture's size.
    maps: Vec<Vec<f32>>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: people-probe <model.onnx> <out-dir> (<picture>... | --live [seconds] [wide | narrow] [every])";
    let (Some(model), Some(out)) = (args.first(), args.get(1)) else { panic!("{usage}") };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).expect("making the out folder");
    let environment = ort::init().with_name("people-probe").build().expect("starting ONNX Runtime");
    let started = Instant::now();
    let mut session = session(&environment, Path::new(model)).unwrap_or_else(|e| panic!("loading {model}: {e}"));
    println!(
        "model ready in {:.1} s (the first run on a Mac compiles it for CoreML; later runs use the cache)",
        started.elapsed().as_secs_f32()
    );
    match args.get(2).map(String::as_str) {
        Some("--live") => {
            let seconds = args.get(3).map_or(20, |s| s.parse().expect("seconds is a number"));
            // Narrow is no fisheye, nearer the photos the model learnt on, and reaches farther (0.5 to 3.9 m)
            let mode = match args.get(4).map(String::as_str) {
                None | Some("wide") => kinect::Mode::WfovBinned,
                Some("narrow") => kinect::Mode::NfovUnbinned,
                Some(other) => panic!("{other}: wide or narrow"),
            };
            // every frame (1) gives a sequence the creature probe (branch `depth-dream`) can play
            let every = args.get(5).map_or(15, |s| s.parse().expect("every is a number"));
            live(&mut session, &out, seconds, mode, every)
        }
        Some(_) => {
            for path in &args[2..] {
                let picture = read(Path::new(path));
                let start = Instant::now();
                let people = find(&mut session, &picture).expect("running the model");
                let ms = start.elapsed().as_secs_f32() * 1000.0;
                let name = Path::new(path).file_stem().unwrap().to_string_lossy();
                save(&out.join(format!("{name}_people.png")), &picture, &people);
                println!("{path}: {} people {:?}, {ms:.0} ms", people.scores.len(), rounded(&people.scores));
            }
        }
        None => panic!("{usage}"),
    }
}

/// The model on the GPU where `ort` has a way there: CoreML's ML Program on a Mac (30 ms against 120 on the CPU, M3 Pro,
/// 2026-12-04; its older format split the graph into 108 parts and ran slower than the CPU), DirectML on Windows.
/// shortcut: CPU on Linux, add CUDA there if the prototype goes on.
fn session(environment: &ort::environment::Environment, model: &Path) -> ort::Result<Session> {
    #[allow(unused_mut)]
    let mut builder = Session::builder(environment)?;
    #[cfg(target_os = "macos")]
    {
        use ort::ep::coreml::{ComputeUnits, ModelFormat};
        // the compile takes about 50 s; cached beside the model
        let cache = model.with_extension("coreml-cache");
        std::fs::create_dir_all(&cache).ok();
        let coreml = ort::ep::CoreML::default()
            .with_model_format(ModelFormat::MLProgram)
            .with_compute_units(ComputeUnits::CPUAndGPU)
            .with_model_cache_dir(cache.display());
        builder = builder.with_execution_providers([coreml.build()])?;
    }
    #[cfg(windows)]
    {
        builder = builder.with_execution_providers([ort::ep::DirectML::default().build()])?;
    }
    builder.commit_from_file(model)
}

/// The people in `picture`.
fn find(session: &mut Session, picture: &Picture) -> ort::Result<People> {
    let mut input = vec![0.0f32; 3 * SIZE * SIZE];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let rgb = sample(picture, (x as f32 + 0.5) / SIZE as f32, (y as f32 + 0.5) / SIZE as f32);
            for c in 0..3 {
                input[c * SIZE * SIZE + y * SIZE + x] = (rgb[c] / 255.0 - MEAN[c]) / STD[c];
            }
        }
    }
    let outputs = session.run(ort::inputs!["input" => TensorRef::from_array_view(([1usize, 3, SIZE, SIZE], &*input))?])?;
    let (label_shape, labels) = outputs["labels"].try_extract_tensor::<f32>()?;
    let (mask_shape, masks) = outputs["masks"].try_extract_tensor::<f32>()?;
    let (queries, slots) = (label_shape[1] as usize, label_shape[2] as usize);
    let (mh, mw) = (mask_shape[2] as usize, mask_shape[3] as usize);
    let mut people = People { scores: Vec::new(), maps: Vec::new() };
    for query in 0..queries {
        let score = sigmoid(labels[query * slots + PERSON]);
        if score < SCORE {
            continue;
        }
        let mask = &masks[query * mh * mw..(query + 1) * mh * mw];
        let map = (0..picture.width * picture.height)
            .map(|at| {
                let (u, v) = (
                    ((at % picture.width) as f32 + 0.5) / picture.width as f32,
                    ((at / picture.width) as f32 + 0.5) / picture.height as f32,
                );
                sigmoid(bilinear(mask, (mw, mh), u, v))
            })
            .collect();
        people.scores.push(score);
        people.maps.push(map);
    }
    Ok(people)
}

/// The Kinect's infrared live through the model for `seconds`: its time a frame, and every `every`th frame saved (the
/// picture with its mask, the infrared and depth as `grab` writes them, to run again from the files, and the mask
/// snapped to the depth as `mask_N.pgm`, 65535 for a person, for the creature probe on the `depth-dream` branch).
fn live(session: &mut Session, out: &Path, seconds: u64, mode: kinect::Mode, every: usize) {
    let mut device = kinect::Kinect::open(None).unwrap_or_else(|e| panic!("{e}"));
    let json = device.calibration_json().unwrap_or_else(|e| panic!("{e}"));
    let block = device.start(mode, 30).unwrap_or_else(|e| panic!("{e}"));
    let mut decoder = kinect::Decoder::new(mode, &block, &json).unwrap_or_else(|e| panic!("{e}"));
    let (width, height) = mode.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    let (start, mut frames, mut model_ms) = (Instant::now(), 0usize, 0.0f32);
    while start.elapsed() < Duration::from_secs(seconds) {
        let decoded = device.next_frame(Duration::from_millis(500), |raw| decoder.decode(raw, &mut depth, &mut ir));
        let Ok(Some(Ok(()))) = decoded else { continue };
        let picture = Picture { width, height, rgb: infrared_grey(&ir), depth: Some(depth.clone()) };
        let ran = Instant::now();
        let people = find(session, &picture).expect("running the model");
        model_ms += ran.elapsed().as_secs_f32() * 1000.0;
        if frames % every == 0 {
            save(&out.join(format!("live_{frames}_people.png")), &picture, &people);
            pgm(&out.join(format!("ir_{frames}.pgm")), (width, height), &ir);
            pgm(&out.join(format!("depth_{frames}.pgm")), (width, height), &depth);
            let mask: Vec<u16> = snapped(&depth, &people).iter().map(|&person| if person { 65535 } else { 0 }).collect();
            pgm(&out.join(format!("mask_{frames}.pgm")), (width, height), &mask);
            println!("frame {frames}: {} people {:?}", people.scores.len(), rounded(&people.scores));
        }
        frames += 1;
    }
    let seconds = start.elapsed().as_secs_f32();
    println!(
        "{frames} frames in {seconds:.1} s ({:.1} fps), the model {:.1} ms a frame",
        frames as f32 / seconds,
        model_ms / frames.max(1) as f32
    );
}

/// Infrared as grey: the square root against the frame's 99th percentile, so a dim room and a lit one both fill the range.
fn infrared_grey(ir: &[u16]) -> Vec<[u8; 3]> {
    let mut sorted: Vec<u16> = ir.iter().copied().filter(|v| *v > 0).collect();
    sorted.sort_unstable();
    let white = sorted.get(sorted.len() * 99 / 100).copied().unwrap_or(1).max(1) as f32;
    ir.iter().map(|v| [((*v as f32 / white).min(1.0).sqrt() * 255.0) as u8; 3]).collect()
}

/// A colour picture, or a Kinect infrared PGM (with the `depth_N.pgm` beside an `ir_N.pgm`).
fn read(path: &Path) -> Picture {
    if path.extension().is_some_and(|e| e == "pgm") {
        let ((width, height), ir) = read_pgm(path);
        let name = path.file_name().unwrap().to_string_lossy();
        let depth_path = path.with_file_name(name.replacen("ir_", "depth_", 1));
        let depth = (name.starts_with("ir_") && depth_path.exists()).then(|| read_pgm(&depth_path).1);
        return Picture { width, height, rgb: infrared_grey(&ir), depth };
    }
    let image = image::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).to_rgb8();
    let (width, height) = (image.width() as usize, image.height() as usize);
    Picture { width, height, rgb: image.pixels().map(|p| p.0).collect(), depth: None }
}

/// A 16-bit binary PGM, as `grab` writes them.
fn read_pgm(path: &Path) -> ((usize, usize), Vec<u16>) {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // the header is four whitespace-separated words: P5, width, height, maxval
    let mut words = Vec::new();
    let mut at = 0;
    while words.len() < 4 {
        while data[at].is_ascii_whitespace() {
            at += 1;
        }
        let begin = at;
        while !data[at].is_ascii_whitespace() {
            at += 1;
        }
        words.push(String::from_utf8_lossy(&data[begin..at]).to_string());
    }
    assert_eq!((words[0].as_str(), words[3].as_str()), ("P5", "65535"), "{}: not a 16-bit PGM", path.display());
    let (width, height): (usize, usize) = (words[1].parse().unwrap(), words[2].parse().unwrap());
    let pixels = data[at + 1..].chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
    ((width, height), pixels)
}

fn pgm(path: &Path, (width, height): (usize, usize), pixels: &[u16]) {
    let mut data = format!("P5\n{width} {height}\n65535\n").into_bytes();
    data.extend(pixels.iter().flat_map(|p| p.to_be_bytes()));
    std::fs::write(path, data).expect("writing a picture");
}

/// Left the picture in grey with each person tinted; right, where there is depth, the mask snapped to it.
fn save(path: &Path, picture: &Picture, people: &People) {
    let (w, h) = (picture.width, picture.height);
    let snapped = picture.depth.as_ref().map(|depth| snapped(depth, people));
    let panels = if snapped.is_some() { 2 } else { 1 };
    let mut image = image::RgbImage::new((w * panels) as u32, h as u32);
    for at in 0..w * h {
        let (x, y) = ((at % w) as u32, (at / w) as u32);
        let [r, g, b] = picture.rgb[at];
        let grey = (0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32) * 0.7;
        let person = people.maps.iter().map(|map| map[at]).fold(0.0f32, f32::max);
        let tint = if person > 0.5 { [255.0, 70.0, 200.0] } else { [grey; 3] };
        let mixed = |c: usize| (grey * 0.4 + tint[c] * 0.6) as u8;
        image.put_pixel(x, y, image::Rgb(if person > 0.5 { [mixed(0), mixed(1), mixed(2)] } else { [grey as u8; 3] }));
        if let Some(snapped) = &snapped {
            image.put_pixel(x + w as u32, y, image::Rgb([if snapped[at] { 255 } else { 0 }; 3]));
        }
    }
    image.save(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// The people's masks snapped to the depth: a pixel is a person where the model leans that way (above 0.3, so the
/// coarse mask's soft edge still reaches the body's) and its depth lies within `BODY_DEPTH_MM` of that person's
/// median depth inside the model's mask.
fn snapped(depth: &[u16], people: &People) -> Vec<bool> {
    let mut kept = vec![false; depth.len()];
    for map in &people.maps {
        let mut inside: Vec<u16> = (0..depth.len()).filter(|at| map[*at] > 0.5 && depth[*at] > 0).map(|at| depth[at]).collect();
        if inside.is_empty() {
            continue;
        }
        inside.sort_unstable();
        let middle = inside[inside.len() / 2] as f32;
        for at in 0..depth.len() {
            kept[at] |= map[at] > 0.3 && depth[at] > 0 && (depth[at] as f32 - middle).abs() < BODY_DEPTH_MM;
        }
    }
    kept
}

/// The picture's colour at `u`, `v` (0..1), bilinear, as 0..255 floats.
fn sample(picture: &Picture, u: f32, v: f32) -> [f32; 3] {
    let mut rgb = [0.0; 3];
    for (c, out) in rgb.iter_mut().enumerate() {
        *out = bilinear_by(|at| picture.rgb[at][c] as f32, (picture.width, picture.height), u, v);
    }
    rgb
}

/// `grid` (`width` × `height`, rows first) at `u`, `v` (0..1), bilinear, edges held.
fn bilinear(grid: &[f32], size: (usize, usize), u: f32, v: f32) -> f32 {
    bilinear_by(|at| grid[at], size, u, v)
}

fn bilinear_by(value: impl Fn(usize) -> f32, (width, height): (usize, usize), u: f32, v: f32) -> f32 {
    let (x, y) = ((u * width as f32 - 0.5).clamp(0.0, (width - 1) as f32), (v * height as f32 - 0.5).clamp(0.0, (height - 1) as f32));
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| value(y * width + x);
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn rounded(scores: &[f32]) -> Vec<f32> {
    scores.iter().map(|s| (s * 100.0).round() / 100.0).collect()
}
