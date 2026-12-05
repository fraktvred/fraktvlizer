//! The people finder: RF-DETR-Seg Nano (Roboflow, Apache-2.0, COCO weights; exported to ONNX) run on the Azure
//! Kinect's infrared, which sees in the dark by its own light, through ONNX Runtime. It says for each depth pixel
//! whose person it is by that person's middle depth, not a bare yes: the mask comes a frame or more after the depth
//! it is drawn over, and a shader that checks each pixel's own depth against that middle drops the wall a moving
//! dancer just left (`engine::depth`, `person_in` in its WGSL).
//!
//! The model learnt on colour photos; on the infrared it found a person in a dark room at 0.96 (Narrow, M3 Pro,
//! 2026-12-04, `tools/people-probe`). Blocking and thread-free: the engine's "people" worker owns the thread.

use std::path::Path;
use std::sync::OnceLock;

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
/// Where a person's mask counts for its middle depth, and how far it reaches as a whole: wider, so its soft edge
/// (78 cells across the picture) still covers the body's, which the depth check then trims. Guesses.
const CORE: f32 = 0.5;
const REACH: f32 = 0.3;
/// How far each person's mask is grown, as a share of the picture's width (13 pixels at the wide mode's 512): the
/// mask comes a frame or two late, and a quick arm left its edge behind, so the body came through choppy (user,
/// 2026-12-04). The depth check (`person_in`) still keeps the wall behind out. A guess.
const GROW: f32 = 1.0 / 40.0;

/// The model, loaded once.
pub struct Finder {
    session: Session,
}

/// What a frame holds: per depth pixel its person's middle depth in millimetres (0: nobody, or nothing measured
/// there), and how many people.
pub struct Found {
    pub middles: Vec<u16>,
    pub people: usize,
}

/// ONNX Runtime allows one environment a process, kept for every load.
static ENVIRONMENT: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

impl Finder {
    /// Loads `model` (ONNX). On a Mac the first load compiles it for CoreML (30 to 50 s on an M3 Pro), kept in
    /// `cache` for the next.
    pub fn load(model: &Path, cache: &Path) -> Result<Finder, String> {
        let environment = ENVIRONMENT
            .get_or_init(|| ort::init().with_name("fraktvlizer").build().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| format!("ONNX Runtime did not start: {e}"))?;
        let session = session(environment, model, cache).map_err(|e| format!("The people finder did not load: {e}"))?;
        Ok(Finder { session })
    }

    /// The people in the infrared `ir` with its `depth` (millimetres, 0 = no reading), both `size` wide and high.
    pub fn find(&mut self, ir: &[u16], depth: &[u16], size: (usize, usize)) -> Result<Found, String> {
        let input = input(ir, size);
        let outputs = self
            .session
            .run(ort::inputs!["input" => TensorRef::from_array_view(([1usize, 3, SIZE, SIZE], &*input)).map_err(|e| e.to_string())?])
            .map_err(|e| format!("The people finder failed: {e}"))?;
        let (label_shape, labels) = outputs["labels"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let (mask_shape, masks) = outputs["masks"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let (queries, slots) = (label_shape[1] as usize, label_shape[2] as usize);
        let cells = (mask_shape[3] as usize, mask_shape[2] as usize);
        let maps: Vec<Vec<f32>> = (0..queries)
            .filter(|query| sigmoid(labels[query * slots + PERSON]) >= SCORE)
            .map(|query| {
                let mask = &masks[query * cells.0 * cells.1..(query + 1) * cells.0 * cells.1];
                upsampled(mask, cells, size)
            })
            .collect();
        let reach = (size.0 as f32 * GROW).round() as usize;
        Ok(Found { middles: grown(&middles(&maps, depth), size, reach), people: maps.len() })
    }
}

/// The model on the GPU where `ort` has a way there: CoreML's ML Program on CPU and GPU (30 ms a frame on an M3
/// Pro against 120 on the CPU; its older format split the graph into 108 parts and took 170 ms; the Neural Engine
/// 62 ms), DirectML on Windows. shortcut: the CPU on Linux, add CUDA there when a Linux machine runs it live.
fn session(environment: &ort::environment::Environment, model: &Path, cache: &Path) -> ort::Result<Session> {
    #[allow(unused_mut)]
    let mut builder = Session::builder(environment)?;
    #[cfg(target_os = "macos")]
    {
        use ort::ep::coreml::{ComputeUnits, ModelFormat};
        std::fs::create_dir_all(cache).ok();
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
    let _ = cache;
    builder.commit_from_file(model)
}

/// The infrared as the model's input: grey (the square root against the frame's 99th percentile, so a dim room
/// and a lit one both fill the range), squashed to `SIZE`², three channels normalised as ImageNet's.
fn input(ir: &[u16], (width, height): (usize, usize)) -> Vec<f32> {
    let mut lit: Vec<u16> = ir.iter().copied().filter(|v| *v > 0).collect();
    let white = if lit.is_empty() {
        1.0
    } else {
        let at = lit.len() * 99 / 100;
        *lit.select_nth_unstable(at).1 as f32
    }
    .max(1.0);
    let grey: Vec<f32> = ir.iter().map(|v| (*v as f32 / white).min(1.0).sqrt()).collect();
    let mut input = vec![0.0f32; 3 * SIZE * SIZE];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let g = bilinear(&grey, (width, height), (x as f32 + 0.5) / SIZE as f32, (y as f32 + 0.5) / SIZE as f32);
            for c in 0..3 {
                input[c * SIZE * SIZE + y * SIZE + x] = (g - MEAN[c]) / STD[c];
            }
        }
    }
    input
}

/// A person's mask logits (`cells` wide and high, over the whole picture) as probabilities at `size`.
fn upsampled(mask: &[f32], cells: (usize, usize), (width, height): (usize, usize)) -> Vec<f32> {
    (0..width * height)
        .map(|at| {
            let (u, v) = (((at % width) as f32 + 0.5) / width as f32, ((at / width) as f32 + 0.5) / height as f32);
            sigmoid(bilinear(mask, cells, u, v))
        })
        .collect()
}

/// Per pixel the middle depth (the median of its `CORE`'s readings) of the person most sure of it, where one
/// reaches it (`REACH`); 0 elsewhere. A person with no reading inside is left out.
fn middles(maps: &[Vec<f32>], depth: &[u16]) -> Vec<u16> {
    let middle_of = |map: &Vec<f32>| {
        let mut inside: Vec<u16> = (0..depth.len()).filter(|at| map[*at] > CORE && depth[*at] > 0).map(|at| depth[at]).collect();
        let at = inside.len() / 2;
        (!inside.is_empty()).then(|| *inside.select_nth_unstable(at).1)
    };
    let people: Vec<(&Vec<f32>, u16)> = maps.iter().filter_map(|map| Some((map, middle_of(map)?))).collect();
    (0..depth.len())
        .map(|at| {
            let best = people.iter().map(|(map, middle)| (map[at], *middle)).max_by(|a, b| a.0.total_cmp(&b.0));
            best.filter(|(p, _)| *p > REACH).map_or(0, |(_, middle)| middle)
        })
        .collect()
}

/// `middles` with every nobody's pixel (0) within `reach` pixels of a person's (a square around it) taking the
/// nearest person's middle: across each row, then down each column.
fn grown(middles: &[u16], (width, height): (usize, usize), reach: usize) -> Vec<u16> {
    // one line of `count` pixels `step` apart from `start`: each 0 takes the nearest non-0 within `reach`
    let grow_line = |values: &mut [u16], start: usize, step: usize, count: usize| {
        let line: Vec<u16> = (0..count).map(|i| values[start + i * step]).collect();
        for i in (0..count).filter(|i| line[*i] == 0) {
            let near = (1..=reach).find_map(|d| {
                let before = i.checked_sub(d).map(|j| line[j]).filter(|v| *v != 0);
                before.or_else(|| line.get(i + d).copied().filter(|v| *v != 0))
            });
            if let Some(middle) = near {
                values[start + i * step] = middle;
            }
        }
    };
    let mut out = middles.to_vec();
    for row in 0..height {
        grow_line(&mut out, row * width, 1, width);
    }
    for column in 0..width {
        grow_line(&mut out, column, width, height);
    }
    out
}

/// `grid` (`width` × `height`, rows first) at `u`, `v` (0..1), bilinear, edges held.
fn bilinear(grid: &[f32], (width, height): (usize, usize), u: f32, v: f32) -> f32 {
    let x = (u * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (v * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| grid[y * width + x];
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    // two people side by side at 1 m and 2 m: each pixel takes the middle of the one most sure of it, the
    // reading-less pixel inside still takes it, and the empty right edge is nobody
    #[test]
    fn each_pixel_takes_the_middle_of_its_person() {
        let near = vec![0.9, 0.9, 0.1, 0.1, 0.0];
        let far = vec![0.0, 0.1, 0.8, 0.9, 0.0];
        let depth = [1000, 0, 2000, 2100, 3000];
        // the far one's two readings: the upper middle
        assert_eq!(middles(&[near, far], &depth), vec![1000, 1000, 2100, 2100, 0]);
    }

    // a person in the middle of a 5 × 3 picture grows two pixels each way, a square: everything but nothing
    #[test]
    fn a_mask_grows_by_its_reach_each_way() {
        let mut middles = vec![0; 5 * 3];
        middles[5 + 2] = 1000;
        assert_eq!(grown(&middles, (5, 3), 1), vec![0, 1000, 1000, 1000, 0, 0, 1000, 1000, 1000, 0, 0, 1000, 1000, 1000, 0]);
        assert_eq!(grown(&middles, (5, 3), 2), vec![1000; 15]);
        assert_eq!(grown(&[0; 4], (2, 2), 3), vec![0; 4], "nobody stays nobody");
    }

    #[test]
    fn a_person_with_no_reading_inside_is_left_out() {
        assert_eq!(middles(&[vec![0.9, 0.9]], &[0, 0]), vec![0, 0]);
    }

    #[test]
    fn the_input_is_normalised_grey_in_three_channels() {
        let input = input(&[0, 100, 100, 100], (2, 2));
        assert_eq!(input.len(), 3 * SIZE * SIZE);
        // the bottom-right corner is white (100 is the 99th percentile), in each channel as ImageNet's
        let corner = SIZE * SIZE - 1;
        for c in 0..3 {
            assert!((input[c * SIZE * SIZE + corner] - (1.0 - MEAN[c]) / STD[c]).abs() < 1e-5);
        }
    }
}
