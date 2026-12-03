//! The crazy shapes (`CRAZY`): each a formula with one value, Shape 0..1, that reshapes it. As fine
//! as the common shapes so a deformer never shows facets, fitted into the unit ball. Built on the
//! "model" thread (`three::build`), a mesh per step of Shape (`SHAPE_STEPS`).

use super::{Mesh, V3, add, cross, dot, normalize, scale, sub};
use std::f32::consts::{PI, TAU};

/// A direction on the unit sphere from grid place (u, v): u round the vertical, v pole to pole.
fn on_sphere(u: f32, v: f32) -> V3 {
    let (su, cu) = (u * TAU).sin_cos();
    let (sv, cv) = (v * PI).sin_cos();
    [sv * cu, -cv, sv * su]
}

/// `count` directions spread evenly over the sphere (a Fibonacci spiral).
fn spread(count: usize) -> Vec<V3> {
    let golden = PI * (3.0 - 5f32.sqrt());
    (0..count)
        .map(|i| {
            let y = 1.0 - (i as f32 + 0.5) / count as f32 * 2.0;
            let r = (1.0 - y * y).sqrt();
            let (s, c) = (i as f32 * golden).sin_cos();
            [r * c, y, r * s]
        })
        .collect()
}

/// The crazy shape `name` at Shape `shape` 0..1, fitted into the unit ball; None for another name.
pub(crate) fn crazy(name: &str, shape: f32) -> Option<Mesh> {
    let shape = shape.clamp(0.0, 1.0);
    let mut mesh = Mesh::default();
    match name {
        "Torus knot" => {
            // Shape steps the windings: (p, q) turns round the axis and through the hole
            const KNOTS: [(f32, f32); 8] = [(2.0, 3.0), (2.0, 5.0), (3.0, 4.0), (3.0, 5.0), (2.0, 7.0), (3.0, 7.0), (4.0, 5.0), (5.0, 6.0)];
            let (p, q) = KNOTS[((shape * KNOTS.len() as f32) as usize).min(KNOTS.len() - 1)];
            let n = 640;
            let points: Vec<V3> = (0..n)
                .map(|i| {
                    let t = i as f32 / n as f32 * TAU;
                    let r = 2.0 + (q * t).cos();
                    [r * (p * t).cos(), -(q * t).sin(), r * (p * t).sin()]
                })
                .collect();
            let radius = 0.9 / q.max(p);
            mesh.tube(&points, &vec![radius; n], true, 16, Some((40, 4)));
        }
        "Möbius" => {
            // Shape is the band's half width
            let half = 0.25 + 0.45 * shape;
            mesh.smooth((192, 12), (24, 12), |u, v| {
                let a = u * TAU;
                let s = (v * 2.0 - 1.0) * half;
                let (sh, ch) = (a * 0.5).sin_cos();
                let r = 1.0 + s * ch;
                [r * a.cos(), s * sh, r * a.sin()]
            });
        }
        "Spike ball" => {
            // Shape is the spikes' length; each a cone rounded only at its very tip
            let spikes = spread(42);
            let length = 0.15 + 1.1 * shape;
            mesh.smooth((256, 128), (16, 8), |u, v| {
                let d = on_sphere(u, v);
                let near = spikes.iter().map(|s| dot(d, *s)).fold(-1.0, f32::max);
                let angle = (1.0 - near).max(0.0).sqrt();
                scale(d, 0.6 + length * (-angle * 9.0).exp())
            });
        }
        "3D cross" => {
            // Shape is the bars' half thickness: six arms out of a middle cube that none of them shows
            let w = 0.1 + 0.3 * shape;
            for axis in 0..3 {
                let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
                let point = |a: f32, b: f32, c: f32| {
                    let mut p = [0.0; 3];
                    (p[axis], p[j], p[k]) = (a, b, c);
                    p
                };
                for sign in [-1.0, 1.0] {
                    let (from, to) = (sign * w, sign);
                    // the arm's four sides, between its edges along the axis round the square
                    let square = [(-w, -w), (w, -w), (w, w), (-w, w)];
                    for edge in 0..4 {
                        let ((b0, c0), (b1, c1)) = (square[edge], square[(edge + 1) % 4]);
                        mesh.face([point(from, b0, c0), point(to, b0, c0), point(to, b1, c1), point(from, b1, c1)], 16);
                    }
                    mesh.face([point(to, -w, -w), point(to, w, -w), point(to, w, w), point(to, -w, w)], 6);
                }
            }
        }
        "Blob" => {
            // Shape is how lumpy: more waves, and deeper
            const WAVES: [(V3, f32); 5] = [
                ([0.8, 0.5, 0.33], 0.0),
                ([-0.3, 0.9, -0.3], 1.7),
                ([0.2, -0.4, 0.89], 3.1),
                ([-0.7, -0.2, 0.68], 4.4),
                ([0.55, -0.8, -0.24], 5.6),
            ];
            let (deep, often) = (0.06 + 0.22 * shape, 1.5 + 2.5 * shape);
            mesh.smooth((192, 96), (16, 8), |u, v| {
                let d = on_sphere(u, v);
                let lump: f32 = WAVES.iter().map(|(k, phase)| (dot(d, *k) * often * PI + phase).sin()).sum::<f32>() / 2.2;
                scale(d, 1.0 + deep * lump)
            });
        }
        "Spring" => {
            // Shape is the coils, 2 to 8, each the same height, capped at both ends
            let coils = 2.0 + 6.0 * shape;
            let n = (coils * 96.0) as usize;
            let points: Vec<V3> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let (s, c) = (t * coils * TAU).sin_cos();
                    [c, (t - 0.5) * coils * 0.6, s]
                })
                .collect();
            let radius = 0.18;
            mesh.tube(&points, &vec![radius; points.len()], false, 16, Some((48, 4)));
            let (first, last) = (points[0], points[points.len() - 1]);
            mesh.lid(first, normalize(sub(first, points[1])), radius, 16);
            mesh.lid(last, normalize(sub(last, points[points.len() - 2])), radius, 16);
        }
        "Shell" => {
            // Shape is its turns, 2.5 to 5.5, growing from the tip to the same size
            let turns = 2.5 + 3.0 * shape;
            mesh.smooth((320, 32), (32, 8), |u, v| {
                let a = u * turns * TAU;
                // the classic seashell, its growth e over the whole spiral whatever the turns
                let g = u.exp();
                let round = (v * PI).cos().powi(2);
                [2.0 * (g - 1.0) * a.cos() * round, 1.0 - g * g + (g - 1.0) * (v * TAU).sin(), 2.0 * (g - 1.0) * a.sin() * round]
            });
        }
        "Crystal" => {
            // Shape is how many grow, 3 to 12, the same crystals each time (a fixed seed)
            let count = 3 + (shape * 9.0).round() as usize;
            let mut seed = 0x2545_F491_4F6C_DD1D_u64;
            let mut random = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 40) as f32 / (1u64 << 24) as f32
            };
            for i in 0..count {
                // the first stands straight up, the rest lean out round it
                let lean = if i == 0 { 0.0 } else { 0.25 + 0.6 * random() };
                let round = random() * TAU;
                let dir = [lean.sin() * round.cos(), lean.cos(), lean.sin() * round.sin()];
                let long = if i == 0 { 1.6 } else { 0.7 + 0.7 * random() };
                let width = if i == 0 { 0.3 } else { 0.12 + 0.12 * random() };
                let base = [(random() - 0.5) * 0.3, -0.8, (random() - 0.5) * 0.3];
                crystal(&mut mesh, base, dir, long, width, random() * TAU);
            }
        }
        _ => return None,
    }
    Some(mesh.fitted())
}

/// A six-sided crystal: a prism from `base` along `dir`, `long` to the start of its point, `width`
/// across, turned `turn` about its axis, and a point as tall as it is wide.
fn crystal(mesh: &mut Mesh, base: V3, dir: V3, long: f32, width: f32, turn: f32) {
    let dir = normalize(dir);
    let side = if dir[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let a = normalize(cross(dir, side));
    let b = cross(dir, a);
    let corner = |k: usize, along: f32| {
        let angle = turn + k as f32 * TAU / 6.0;
        add(add(base, scale(dir, along)), add(scale(a, angle.cos() * width), scale(b, angle.sin() * width)))
    };
    let tip = add(base, scale(dir, long + width * 1.6));
    for k in 0..6 {
        let next = (k + 1) % 6;
        mesh.face([corner(k, 0.0), corner(next, 0.0), corner(next, long), corner(k, long)], 6);
        mesh.face([corner(k, long), corner(next, long), tip, tip], 6);
        mesh.face([corner(next, 0.0), corner(k, 0.0), base, base], 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{VERTEX_FLOATS, length};

    /// Every crazy shape is made at both ends of Shape and between, fits the unit ball touching it,
    /// has unit normals, is fine enough for a deformer, and Shape changes it.
    #[test]
    fn every_crazy_shape_fits_the_unit_ball_and_shape_reshapes_it() {
        for def in crate::CRAZY {
            let name = def.name;
            let mut made = Vec::new();
            for shape in [0.0, 0.5, 1.0] {
                let mesh = crazy(name, shape).unwrap_or_else(|| panic!("{name} is made"));
                let floats = mesh.floats();
                let reach = floats.chunks(VERTEX_FLOATS).map(|v| length([v[0], v[1], v[2]])).fold(0.0, f32::max);
                assert!((reach - 1.0).abs() < 1e-4, "{name} at {shape} reaches {reach}");
                assert!(floats.chunks(VERTEX_FLOATS).all(|v| (length([v[3], v[4], v[5]]) - 1.0).abs() < 1e-3), "{name}'s normals");
                assert!(floats.iter().all(|f| f.is_finite()), "{name} at {shape} is all numbers");
                assert!(mesh.vertex_count() >= 3 * 1000, "{name} has {} vertices", mesh.vertex_count());
                assert!((24..20_000).contains(&mesh.lines.len()), "{name} has {} line segments", mesh.lines.len());
                made.push(floats);
            }
            assert!(made[0] != made[2], "{name}: Shape changes it");
        }
        assert!(crazy("Teapot", 0.5).is_none());
    }
}
