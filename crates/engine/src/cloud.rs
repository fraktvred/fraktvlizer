//! The depth camera as a 3D source (`Body::DepthCamera`): each depth frame made into a mesh on the
//! "kinect" worker (`depth.rs`), so every preset (Points, Particles, Wireframe, Spin...) plays on it
//! as on any mesh. A grid of the depth's points, joined into triangles where neighbours lie close:
//! a person in front of a wall stays apart from it.
//!
//! It keeps one place in space whatever is seen (no fitting to its bounds, which would make it
//! breathe as people move): `CENTRE_M` from the camera is the 3D source's middle, `UNIT_M` one unit
//! of the 3D tab's space. Mirrored, as the Depth clip is by default, so people see themselves as in
//! a mirror; nearer the camera is nearer the viewer.

use crate::mesh::Mesh;

/// A grid point every this many depth pixels each way: the wide mode's 512² makes 128² points.
pub(crate) const STEP: usize = 4;
/// The distance from the camera that sits at the 3D source's middle, and the metres one unit holds
/// (guesses: a person 1.5 to 2 m away stands in the middle and fills most of the view at Size's default;
/// 1.5 m a unit left them a small figure).
const CENTRE_M: f32 = 1.5;
const UNIT_M: f32 = 0.75;
/// Neighbours whose distances differ by more than this share of the nearer are not joined.
const JUMP: f32 = 0.05;
/// Every this many grid lines is a Wireframe line.
const LINE_EVERY: usize = 2;

/// The mesh of one depth frame: `depth` in millimetres along z (0 = no reading), `size` its width and
/// height, `rays` each pixel's x / z and y / z (NaN where none), `colour` a point's colour (linear) where
/// the colour camera sees it, from the point in the depth camera's millimetres (None: white).
pub(crate) fn mesh(
    depth: &[u16],
    (width, height): (usize, usize),
    rays: &[[f32; 2]],
    colour: Option<&dyn Fn([f32; 3]) -> Option<[f32; 3]>>,
) -> Mesh {
    let (columns, rows) = (width / STEP, height / STEP);
    let pixel = |column: usize, row: usize| row * STEP * width + column * STEP;
    // each grid point's place in units and its depth in metres, None where nothing was measured; and its colour
    let mut colours = vec![[1.0; 3]; rows * columns];
    let points: Vec<Option<([f32; 3], f32)>> = (0..rows * columns)
        .map(|at| {
            let (mm, [x, y]) = (depth[pixel(at % columns, at / columns)], rays[pixel(at % columns, at / columns)]);
            if mm == 0 || x.is_nan() {
                return None;
            }
            let z = mm as f32 / 1000.0;
            if let Some(seen) = colour.and_then(|colour| colour([x * mm as f32, y * mm as f32, mm as f32])) {
                colours[at] = seen;
            }
            Some(([-x * z / UNIT_M, -y * z / UNIT_M, (CENTRE_M - z) / UNIT_M], z))
        })
        .collect();
    let at = |column: usize, row: usize| points[row * columns + column];
    let joined = |a: ([f32; 3], f32), b: ([f32; 3], f32)| (a.1 - b.1).abs() <= JUMP * a.1.min(b.1);
    let normal = |column: usize, row: usize| {
        let Some((p, _)) = at(column, row) else { return [0.0, 0.0, 1.0] };
        // along the grid each way, from the neighbours there are
        let toward = |dc: isize, dr: isize| {
            let (c, r) = (column as isize + dc, row as isize + dr);
            if c < 0 || r < 0 || c >= columns as isize || r >= rows as isize {
                return None;
            }
            at(c as usize, r as usize).map(|(q, _)| q)
        };
        let across = match (toward(1, 0), toward(-1, 0)) {
            (Some(a), Some(b)) => sub(a, b),
            (Some(a), None) => sub(a, p),
            (None, Some(b)) => sub(p, b),
            (None, None) => return [0.0, 0.0, 1.0],
        };
        let down = match (toward(0, 1), toward(0, -1)) {
            (Some(a), Some(b)) => sub(a, b),
            (Some(a), None) => sub(a, p),
            (None, Some(b)) => sub(p, b),
            (None, None) => return [0.0, 0.0, 1.0],
        };
        let n = cross(down, across);
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length > 1e-9 { [n[0] / length, n[1] / length, n[2] / length] } else { [0.0, 0.0, 1.0] }
    };
    let colour_at = |column: usize, row: usize| colours[row * columns + column];
    let mut mesh = Mesh::default();
    for row in 0..rows.saturating_sub(1) {
        for column in 0..columns.saturating_sub(1) {
            let corners = [(column, row), (column + 1, row), (column + 1, row + 1), (column, row + 1)];
            for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                let three = [corners[a], corners[b], corners[c]];
                let Some(found) = three.iter().map(|&(c, r)| at(c, r)).collect::<Option<Vec<_>>>() else { continue };
                if !(joined(found[0], found[1]) && joined(found[1], found[2]) && joined(found[0], found[2])) {
                    continue;
                }
                let tinted = three.map(|(c, r)| colour_at(c, r));
                let mean = std::array::from_fn(|k| (tinted[0][k] + tinted[1][k] + tinted[2][k]) / 3.0);
                mesh.add_coloured(std::array::from_fn(|k| (found[k].0, normal(three[k].0, three[k].1))), mean);
            }
            // Wireframe's grid: the cell's top and left edges on every `LINE_EVERY`-th line, where they join
            for (from, to, on) in [((column, row), (column + 1, row), row), ((column, row), (column, row + 1), column)] {
                if on % LINE_EVERY == 0
                    && let (Some(a), Some(b)) = (at(from.0, from.1), at(to.0, to.1))
                    && joined(a, b)
                {
                    mesh.segment(a.0, b.0);
                }
            }
        }
    }
    mesh.flattened()
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[cfg(test)]
mod tests {
    /// A flat wall with a nearer square in front: both become triangles, never joined across the step.
    #[test]
    fn a_step_in_depth_is_not_bridged() {
        let (width, height) = (32, 32);
        let depth: Vec<u16> = (0..width * height)
            .map(|at| if (8..24).contains(&(at % width)) && (8..24).contains(&(at / width)) { 1000 } else { 2000 })
            .collect();
        // a pinhole: x / z and y / z grow from the middle
        let rays: Vec<[f32; 2]> =
            (0..width * height).map(|at| [((at % width) as f32 - 16.0) / 32.0, ((at / width) as f32 - 16.0) / 32.0]).collect();
        let mesh = super::mesh(&depth, (width, height), &rays, None);
        assert!(mesh.vertex_count() > 0);
        // every triangle lies at one depth or the other, never between them
        let floats = mesh.floats();
        let at_depth = |z: f32| {
            (z - (super::CENTRE_M - 1.0) / super::UNIT_M).abs() < 1e-4 || (z - (super::CENTRE_M - 2.0) / super::UNIT_M).abs() < 1e-4
        };
        assert!(floats.chunks(crate::mesh::VERTEX_FLOATS).all(|vertex| at_depth(vertex[2])), "a triangle bridges the step");
        assert!(!mesh.painted(), "white without colours");
    }

    /// How long a recorded frame's cloud takes to build and flatten, the worker's share of each frame.
    /// `KINECT_GOLD=<dir> cargo test -p engine --lib a_recorded_frames_cloud_builds_in_time -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a capture in KINECT_GOLD"]
    fn a_recorded_frames_cloud_builds_in_time() {
        let dir = std::path::PathBuf::from(std::env::var("KINECT_GOLD").expect("KINECT_GOLD"));
        let mode = kinect::Mode::WfovBinned;
        let block = std::fs::read(dir.join("calibration_block.bin")).unwrap();
        let json = std::fs::read_to_string(dir.join("calibration.json")).unwrap();
        let mut decoder = kinect::Decoder::new(mode, &block, &json).unwrap();
        let (width, height) = mode.size();
        let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
        decoder.decode(&std::fs::read(dir.join("raw_0.bin")).unwrap(), &mut depth, &mut ir).unwrap();
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let mesh = super::mesh(&depth, (width, height), decoder.rays().unwrap(), None);
            println!("{} vertices, {} line vertices in {:.1?}", mesh.vertex_count(), mesh.line_vertex_count(), started.elapsed());
        }
    }

    /// Nothing measured makes no triangles.
    #[test]
    fn no_reading_no_mesh() {
        let mesh = super::mesh(&[0; 64], (8, 8), &[[0.0; 2]; 64], None);
        assert_eq!(mesh.vertex_count(), 0);
    }
}
