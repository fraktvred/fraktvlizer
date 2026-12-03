//! The Generative sources (`GENERATIVE`): sculptures grown from a Seed, built on the "model" thread
//! (`three::build`), the same Seed always the same sculpture. Seed, Density and Swirl build a new
//! mesh; Drift never does: the sculpture's parts sit in node slots (at most `MOST_NODES`) and each
//! slot turns a little about its own axis along a slow fixed-rate path (`drifted`), which the vertex
//! shader already applies to every vertex, line and dot. So Drift scales how far, never time, and
//! moves nothing on the CPU but sixteen matrices a frame.

use super::{Mesh, V3, add, cross, dot, length, normalize, scale, sub, transported, turned_about};
use crate::model::{IDENTITY, MOST_NODES, Mat};
use std::f32::consts::{PI, TAU};

/// How a node slot drifts: it turns about `axis` through `pivot`, and after its `parent` (a coral
/// branch rides on the one it grew from).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drift {
    pub(crate) pivot: V3,
    axis: V3,
    /// Where on its path it starts, 0..1, and how long the path takes in seconds.
    phase: f32,
    period: f32,
    /// The turn at Drift 1, in radians.
    reach: f32,
    parent: Option<usize>,
}

/// Seeded random numbers (xorshift64*): the same Seed, the same sculpture.
struct Random(u64);

impl Random {
    fn new(seed: f32, salt: u64) -> Random {
        // the Seed in hundredths, as its value shows it: a Seed that reads the same grows the same
        let mut z = ((seed.clamp(0.0, 1.0) * 100.0).round() as u64).wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Random((z ^ (z >> 31)) | 1)
    }

    /// 0..1.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A direction, even over the sphere.
    fn direction(&mut self) -> V3 {
        let y = self.next() * 2.0 - 1.0;
        let a = self.next() * TAU;
        let r = (1.0 - y * y).max(0.0).sqrt();
        [r * a.cos(), y, r * a.sin()]
    }

    /// A point inside a ball of `radius`, even through it.
    fn inside(&mut self, radius: f32) -> V3 {
        scale(self.direction(), radius * self.next().cbrt())
    }

    /// A slot's drift about a random axis through `pivot`.
    fn drift(&mut self, pivot: V3, reach: f32, parent: Option<usize>) -> Drift {
        Drift { pivot, axis: self.direction(), phase: self.next(), period: 16.0 + 16.0 * self.next(), reach, parent }
    }
}

/// The swirling flow Ribbons follow and Strands curl in: a steady drift one way, curled by a few
/// vortices as Swirl rises, held inside the ball.
struct Flow {
    along: V3,
    vortices: Vec<(V3, V3, f32)>,
    swirl: f32,
}

impl Flow {
    fn new(random: &mut Random, swirl: f32) -> Flow {
        let along = random.direction();
        let vortices = (0..4).map(|_| (random.inside(0.6), random.direction(), if random.next() < 0.5 { -1.0 } else { 1.0 })).collect();
        Flow { along, vortices, swirl: 0.15 + 0.85 * swirl }
    }

    /// The vortices' pull at `p`, not normalised: zero at Swirl 0 far from them.
    fn curl(&self, p: V3) -> V3 {
        let mut v = [0.0; 3];
        for (centre, axis, turn) in &self.vortices {
            let d = sub(p, *centre);
            v = add(v, scale(cross(*axis, d), turn * 4.0 * self.swirl * (-dot(d, d) * 1.5).exp()));
        }
        v
    }

    /// Which way the flow goes at `p`, of length 1.
    fn at(&self, p: V3) -> V3 {
        let mut v = add(scale(self.along, 1.2 - self.swirl), self.curl(p));
        // past 0.8 from the middle it is turned back in
        let r = length(p);
        if r > 0.8 {
            v = sub(normalize(v), scale(p, (r - 0.8) * 12.0));
        }
        normalize(v)
    }

    /// The flow's line from `start`: `steps` points `step` apart.
    fn line(&self, start: V3, steps: usize, step: f32) -> Vec<V3> {
        let mut points = Vec::with_capacity(steps);
        let mut p = start;
        for _ in 0..steps {
            points.push(p);
            // midpoint step: smooth curls at this spacing
            let half = add(p, scale(self.at(p), step * 0.5));
            p = add(p, scale(self.at(half), step));
        }
        points
    }
}

/// The node slot of the anchor nearest `p`: neighbouring parts drift together.
fn nearest(anchors: &[V3], p: V3) -> u32 {
    let far = |a: &V3| length(sub(*a, p));
    (0..anchors.len()).min_by(|x, y| far(&anchors[*x]).total_cmp(&far(&anchors[*y]))).unwrap_or(0) as u32
}

/// The Generative source `name` from its Seed, Density and Swirl (each 0..1), fitted into the unit
/// ball; None for another name.
pub(crate) fn generative(name: &str, seed: f32, density: f32, swirl: f32) -> Option<Mesh> {
    let (density, swirl) = (density.clamp(0.0, 1.0), swirl.clamp(0.0, 1.0));
    let mut random = Random::new(seed, name.len() as u64);
    let mut mesh = Mesh::default();
    // slots by place round the middle, each turning about the middle
    fn anchored(mesh: &mut Mesh, random: &mut Random, reach: f32) -> Vec<V3> {
        let anchors: Vec<V3> = (0..MOST_NODES).map(|_| random.inside(0.8)).collect();
        mesh.drifts = (0..MOST_NODES).map(|_| random.drift([0.0; 3], reach, None)).collect();
        anchors
    }
    match name {
        "Strands" => {
            // 200 to 2000 hair-thin tubes of 3 sides, tapered at both ends, bursting from the middle
            // every way, mostly short with a few long, curled by the vortices (user, 2026-11-20: combed
            // inside a ball they looked too uniform)
            let anchors = anchored(&mut mesh, &mut random, 0.45);
            let flow = Flow::new(&mut random, swirl);
            let count = 200 + (density * 1800.0) as usize;
            let steps = 24;
            let taper: Vec<f32> = (0..steps).map(|i| 0.008 * (PI * (i as f32 + 0.5) / steps as f32).sin().sqrt()).collect();
            // 3 to 6 arms reach far, the rest stays a short fuzz: lopsided, not a round puff
            let arms: Vec<V3> = (0..3 + (random.next() * 4.0) as usize).map(|_| random.direction()).collect();
            for _ in 0..count {
                let out = random.direction();
                let reach = arms.iter().map(|arm| dot(out, *arm).max(0.0).powi(8)).fold(0.0, f32::max);
                let step = 0.008 + 0.012 * random.next() + 0.07 * reach * (0.5 + 0.5 * random.next());
                let mut p = scale(out, 0.1 * random.next());
                let mut points = Vec::with_capacity(steps);
                for _ in 0..steps {
                    points.push(p);
                    p = add(p, scale(normalize(add(out, flow.curl(p))), step));
                }
                mesh.node = nearest(&anchors, points[steps - 1]);
                mesh.tube(&points, &taper, false, 3, None);
                for pair in points.windows(2) {
                    mesh.segment(pair[0], pair[1]);
                }
            }
        }
        "Ribbons" => {
            // 3 to 12 bands along the flow, a slot each, twisting with Swirl
            mesh.drifts = (0..MOST_NODES).map(|_| random.drift([0.0; 3], 0.45, None)).collect();
            let flow = Flow::new(&mut random, swirl);
            let count = 3 + (density * 9.0).round() as usize;
            let steps = 180;
            for band in 0..count {
                let points = flow.line(random.inside(0.6), steps, 0.012);
                let (tangents, normals) = transported(&points, false);
                let (half, twist) = (0.05 + 0.04 * random.next(), (random.next() - 0.5) * 0.08 * swirl);
                let side = |i: usize| {
                    let width = half * (PI * i as f32 / (steps - 1) as f32).sin().powf(0.3).max(0.05);
                    scale(turned_about(normals[i], tangents[i], twist * i as f32), width)
                };
                mesh.node = band as u32 % MOST_NODES as u32;
                mesh.surface(steps - 1, 4, |u, v| {
                    let i = (u * (steps - 1) as f32).round() as usize;
                    let across = side(i);
                    (add(points[i], scale(across, v * 2.0 - 1.0)), Some(normalize(cross(tangents[i], across))))
                });
                for i in 0..steps - 1 {
                    for edge in [-1.0, 1.0] {
                        mesh.segment(add(points[i], scale(side(i), edge)), add(points[i + 1], scale(side(i + 1), edge)));
                    }
                }
            }
        }
        "Coral" => {
            // a stem from below that splits 2 or 3 ways, again and again (Density: deeper and bushier)
            let depth = 4 + (density * 2.0).round() as usize;
            let bushy = density * 0.6;
            mesh.drifts.push(random.drift([0.0, -1.0, 0.0], 0.12, None));
            grow(
                &mut mesh,
                &mut random,
                Grown { start: [0.0, -1.0, 0.0], dir: [0.0, 1.0, 0.0], long: 0.35, radius: 0.08 },
                0,
                depth,
                0,
                bushy,
                swirl,
            );
        }
        "Shards" => {
            // 40 to 400 splinters flying out, longer near the middle, spiralling with Swirl
            let anchors = anchored(&mut mesh, &mut random, 0.4);
            let count = 40 + (density * 360.0) as usize;
            for _ in 0..count {
                let out = random.direction();
                let far = 0.12 + 0.8 * random.next().powf(0.7);
                let spun = turned_about(out, [0.0, 1.0, 0.0], swirl * 2.5 * far);
                let centre = scale(spun, far);
                // pointing outwards, leaning round the spiral
                let axis = normalize(add(spun, scale(cross([0.0, 1.0, 0.0], spun), swirl * 0.8)));
                let long = (0.08 + 0.32 * random.next()) * (1.1 - far * 0.5);
                let wide = long * (0.08 + 0.1 * random.next());
                mesh.node = nearest(&anchors, centre);
                splinter(&mut mesh, &mut random, centre, axis, long, wide);
            }
        }
        _ => return None,
    }
    Some(mesh.fitted())
}

/// A coral branch: where it starts, which way it grows, how long and how thick at its foot.
#[derive(Clone, Copy)]
struct Grown {
    start: V3,
    dir: V3,
    long: f32,
    radius: f32,
}

/// One branch in slot `node`, bending as it grows, then its children: 2, or 3 by chance
/// (`bushy`), until `depth`. Each of the first branches gets a slot of its own riding on its
/// parent's and swaying about its foot, while there are slots.
#[allow(clippy::too_many_arguments)]
fn grow(mesh: &mut Mesh, random: &mut Random, branch: Grown, level: usize, depth: usize, node: usize, bushy: f32, swirl: f32) {
    let segments = 6;
    let mut points = vec![branch.start];
    let mut dir = branch.dir;
    let curl = (random.next() - 0.5) * 0.3 + swirl * 0.35;
    for _ in 0..segments {
        dir = normalize(add(turned_about(dir, [0.0, 1.0, 0.0], curl), scale(random.direction(), 0.12)));
        let last = points[points.len() - 1];
        points.push(add(last, scale(dir, branch.long / segments as f32)));
    }
    let radii: Vec<f32> = (0..=segments).map(|i| branch.radius * (1.0 - 0.3 * i as f32 / segments as f32)).collect();
    mesh.node = node as u32;
    mesh.tube(&points, &radii, false, 8, None);
    for pair in points.windows(2) {
        mesh.segment(pair[0], pair[1]);
    }
    let end = points[segments];
    if level + 1 >= depth {
        mesh.lid(end, dir, radii[segments], 8);
        return;
    }
    let children = 2 + usize::from(random.next() < bushy);
    for _ in 0..children {
        // away from the branch by 25° to 50°, round it at random
        let away = normalize(cross(dir, random.direction()));
        let child_dir = turned_about(dir, away, 0.5 + 0.45 * random.next());
        let child = if mesh.drifts.len() < MOST_NODES && level < 3 {
            mesh.drifts.push(random.drift(end, 0.18, Some(node)));
            mesh.drifts.len() - 1
        } else {
            node
        };
        // started a little inside the branch, so the joint is closed
        let start = sub(end, scale(dir, radii[segments]));
        let grown = Grown { start, dir: child_dir, long: branch.long * 0.85, radius: radii[segments] * 0.95 };
        grow(mesh, random, grown, level + 1, depth, child, bushy, swirl);
    }
}

/// A splinter: three long flat faces to a point at each end, thickest a little off its middle.
fn splinter(mesh: &mut Mesh, random: &mut Random, centre: V3, axis: V3, long: f32, wide: f32) {
    let side = if axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let a = normalize(cross(axis, side));
    let b = cross(axis, a);
    let (inner, outer) = (sub(centre, scale(axis, long * 0.35)), add(centre, scale(axis, long * 0.65)));
    let turn = random.next() * TAU;
    let girth: Vec<V3> = (0..3)
        .map(|k| {
            let angle = turn + k as f32 * TAU / 3.0 + (random.next() - 0.5) * 0.6;
            let at = add(centre, scale(axis, long * (random.next() - 0.5) * 0.2));
            add(at, scale(add(scale(a, angle.cos()), scale(b, angle.sin())), wide * (0.6 + 0.6 * random.next())))
        })
        .collect();
    for k in 0..3 {
        let (p, q) = (girth[k], girth[(k + 1) % 3]);
        for tip in [inner, outer] {
            // a flat triangle in 3 × 3 quads, fine enough for a deformer
            mesh.surface(3, 3, |u, v| {
                let along = add(p, scale(sub(q, p), u));
                (add(along, scale(sub(tip, along), v)), None)
            });
            mesh.segment(p, tip);
        }
        mesh.segment(p, q);
    }
}

/// Each node slot's matrix at Drift `drift` and `seconds` of the clock: its turn on its slow path
/// (a sine of fixed period), `drift` times its reach, after its parent's. One identity for a mesh
/// with no drifts (anything not Generative).
pub(crate) fn drifted(mesh: &Mesh, drift: f32, seconds: f32) -> Vec<Mat> {
    let mut placed: Vec<Mat> = Vec::with_capacity(mesh.drifts.len().max(1));
    for slot in &mesh.drifts {
        let angle = drift.clamp(0.0, 1.0) * slot.reach * (TAU * (seconds / slot.period + slot.phase)).sin();
        let turn = |p: V3| turned_about(p, slot.axis, angle);
        let (x, y, z) = (turn([1.0, 0.0, 0.0]), turn([0.0, 1.0, 0.0]), turn([0.0, 0.0, 1.0]));
        let moved = sub(slot.pivot, turn(slot.pivot));
        let own: Mat = [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, moved[0], moved[1], moved[2], 1.0];
        let matrix = match slot.parent.and_then(|parent| placed.get(parent)) {
            Some(parent) => crate::model::multiply(parent, &own),
            None => own,
        };
        placed.push(matrix);
    }
    if placed.is_empty() {
        placed.push(IDENTITY);
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::VERTEX_FLOATS;

    /// Every Generative source is made, fits the unit ball, has unit normals and finite numbers, is
    /// the same for the same Seed and another for another; Drift 0 holds every slot still and Drift
    /// moves them, within the slots the shader has.
    #[test]
    fn every_generative_source_is_its_seed_and_drifts() {
        for def in crate::GENERATIVE {
            let name = def.name;
            let mesh = generative(name, 0.5, 0.5, 0.5).unwrap_or_else(|| panic!("{name} is made"));
            let floats = mesh.floats();
            let reach = floats.chunks(VERTEX_FLOATS).map(|v| length([v[0], v[1], v[2]])).fold(0.0, f32::max);
            assert!((reach - 1.0).abs() < 1e-4, "{name} reaches {reach}");
            assert!(floats.iter().all(|f| f.is_finite()), "{name} is all numbers");
            assert!(floats.chunks(VERTEX_FLOATS).all(|v| (length([v[3], v[4], v[5]]) - 1.0).abs() < 1e-3), "{name}'s normals");
            assert!(floats.chunks(VERTEX_FLOATS).all(|v| (v[9] as usize) < MOST_NODES), "{name}'s slots");
            assert!(mesh.vertex_count() >= 3 * 3000 && !mesh.lines.is_empty(), "{name} has {} vertices", mesh.vertex_count());
            assert_eq!(generative(name, 0.5, 0.5, 0.5).unwrap().floats(), floats, "{name}: the same Seed, the same sculpture");
            assert_ne!(generative(name, 0.25, 0.5, 0.5).unwrap().floats(), floats, "{name}: another Seed, another");
            assert_ne!(generative(name, 0.5, 0.5, 1.0).unwrap().floats(), floats, "{name}: Swirl reshapes it");
            assert!(
                drifted(&mesh, 0.0, 7.0).iter().all(|m| m.iter().zip(IDENTITY).all(|(a, b)| (a - b).abs() < 1e-6)),
                "{name} holds still"
            );
            let moved = drifted(&mesh, 1.0, 7.0);
            assert!(moved.len() <= MOST_NODES && moved.iter().any(|m| m.iter().zip(IDENTITY).any(|(a, b)| (a - b).abs() > 1e-3)));
        }
        let (few, many) = (generative("Strands", 0.5, 0.0, 0.5).unwrap(), generative("Strands", 0.5, 1.0, 0.5).unwrap());
        assert!(many.vertex_count() > 5 * few.vertex_count(), "Density adds strands");
        assert!(generative("Teapot", 0.5, 0.5, 0.5).is_none());
    }
}
