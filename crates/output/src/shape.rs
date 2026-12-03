//! Slice shapes (quad, ellipse, triangle and other polygons), curved points on polygons and masks,
//! and warp presets. Shapes live in the slice's own (s, t) space, 0..1 across and down before
//! the warp, so a shape follows every corner and mesh move and the mapper cuts it per pixel.
use serde::{Deserialize, Serialize};

use crate::setup::Slice;

/// Most points an outline reaches the shaders with, curves included: they hold it in a fixed array.
pub const OUTLINE_POINTS: usize = 64;

/// The outline of a slice in its (s, t) space.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Shape {
    /// The whole slice.
    #[default]
    Quad,
    /// The ellipse inside the slice's four sides.
    Ellipse,
    /// Any outline of 3 or more points; `curved` lists the points that bend smoothly through.
    Polygon {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        curved: Vec<usize>,
    },
}

impl Shape {
    pub fn is_quad(&self) -> bool {
        *self == Shape::Quad
    }

    pub fn triangle() -> Shape {
        Shape::Polygon { points: vec![[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]], curved: Vec::new() }
    }

    /// What the Shape picker calls it: a straight three-point polygon is a triangle.
    pub fn name(&self) -> &'static str {
        match self {
            Shape::Quad => "Quad",
            Shape::Ellipse => "Ellipse",
            Shape::Polygon { points, curved } if points.len() == 3 && curved.is_empty() => "Triangle",
            Shape::Polygon { .. } => "Polygon",
        }
    }

    /// The closed outline in (s, t), curves smoothed, at most `OUTLINE_POINTS` points.
    pub fn outline(&self) -> Vec<[f32; 2]> {
        match self {
            Shape::Quad => vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            Shape::Ellipse => (0..OUTLINE_POINTS)
                .map(|i| {
                    let angle = i as f32 / OUTLINE_POINTS as f32 * std::f32::consts::TAU;
                    [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin()]
                })
                .collect(),
            Shape::Polygon { points, curved } => smooth(points, curved, OUTLINE_POINTS),
        }
    }
}

/// A closed outline through `points`, bending smoothly through the `curved` ones and straight into
/// corners, as at most `limit` points. A curved point gets a Catmull-Rom tangent, a corner none, so
/// the side between two corners stays straight.
pub fn smooth(points: &[[f32; 2]], curved: &[usize], limit: usize) -> Vec<[f32; 2]> {
    let n = points.len();
    if n < 3 || curved.is_empty() {
        return points.iter().take(limit).copied().collect();
    }
    let steps = (limit / n).clamp(1, 8);
    let tangent = |i: usize| {
        if curved.contains(&i) {
            let (before, after) = (points[(i + n - 1) % n], points[(i + 1) % n]);
            [(after[0] - before[0]) / 2.0, (after[1] - before[1]) / 2.0]
        } else {
            [0.0; 2]
        }
    };
    let mut outline = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        outline.push(points[i]);
        if !curved.contains(&i) && !curved.contains(&j) {
            continue;
        }
        let (p1, p2, m1, m2) = (points[i], points[j], tangent(i), tangent(j));
        for step in 1..steps {
            let u = step as f32 / steps as f32;
            let (u2, u3) = (u * u, u * u * u);
            let (h00, h10, h01, h11) = (2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, -2.0 * u3 + 3.0 * u2, u3 - u2);
            outline.push([0, 1].map(|k| h00 * p1[k] + h10 * m1[k] + h01 * p2[k] + h11 * m2[k]));
        }
    }
    outline.truncate(limit);
    outline
}

/// Make point `index` a curve or a corner.
pub fn set_curved(curved: &mut Vec<usize>, index: usize, on: bool) {
    curved.retain(|i| *i != index);
    if on {
        curved.push(index);
        curved.sort_unstable();
    }
}

/// Remove point `index`, keeping the other points' curves.
pub fn remove_point(points: &mut Vec<[f32; 2]>, curved: &mut Vec<usize>, index: usize) {
    points.remove(index);
    curved.retain(|i| *i != index);
    for i in curved.iter_mut().filter(|i| **i > index) {
        *i -= 1;
    }
}

/// Insert a point in the middle of the longest side, keeping the other points' curves.
pub fn add_point(points: &mut Vec<[f32; 2]>, curved: &mut [usize]) {
    let n = points.len();
    let length = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % n]);
        (a[0] - b[0]).hypot(a[1] - b[1])
    };
    let Some(longest) = (0..n).max_by(|a, b| length(*a).total_cmp(&length(*b))) else { return };
    let (a, b) = (points[longest], points[(longest + 1) % n]);
    points.insert(longest + 1, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
    for i in curved.iter_mut().filter(|i| **i > longest) {
        *i += 1;
    }
}

/// A common surface the mesh can be bent to in one go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpPreset {
    Flat,
    CylinderBulging,
    CylinderHollow,
    Sphere,
    Corner,
}

impl WarpPreset {
    pub const ALL: [WarpPreset; 5] =
        [WarpPreset::Flat, WarpPreset::CylinderBulging, WarpPreset::CylinderHollow, WarpPreset::Sphere, WarpPreset::Corner];

    pub fn name(self) -> &'static str {
        match self {
            WarpPreset::Flat => "Flat",
            WarpPreset::CylinderBulging => "Cylinder, bulging",
            WarpPreset::CylinderHollow => "Cylinder, hollow",
            WarpPreset::Sphere => "Sphere",
            WarpPreset::Corner => "Corner",
        }
    }
}

/// Where a point `s` (0..1) across a cylinder's front lands when seen from straight on: the picture
/// crowds towards the sides as the surface turns away.
fn around(s: f32) -> f32 {
    const ARC: f32 = 2.0; // radians of the cylinder the slice covers
    0.5 + (ARC * (s - 0.5)).sin() / (2.0 * (ARC / 2.0).sin())
}

impl Slice {
    /// Bend the mesh to `preset`, sized to the slice, starting a fresh grid. Flat keeps the grid.
    // shortcut: the presets are a starting point drawn from the slice's bounding box, not fitted to the surface; the user moves the points
    // from there
    pub fn warp_preset(&mut self, preset: WarpPreset) {
        let xs = self.corners.map(|[x, _]| x);
        let ys = self.corners.map(|[_, y]| y);
        let span = |v: [f32; 4]| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
        let (width, height) = (span(xs), span(ys));
        let (columns, rows) = match preset {
            WarpPreset::Flat => {
                self.mesh.flatten();
                return;
            }
            WarpPreset::Corner => (2, 1),
            WarpPreset::Sphere => (4, 4),
            _ => (4, 1),
        };
        self.mesh = crate::Mesh { columns, rows, offsets: Vec::new() };
        for row in 0..=rows {
            for column in 0..=columns {
                let (s, t) = (column as f32 / columns as f32, row as f32 / rows as f32);
                let bow = 0.06 * height * (1.0 - (2.0 * s - 1.0).powi(2));
                let edge = if row == 0 {
                    -1.0
                } else if row == rows {
                    1.0
                } else {
                    0.0
                };
                let offset = match preset {
                    WarpPreset::CylinderBulging => [(around(s) - s) * width, edge * bow],
                    WarpPreset::CylinderHollow => [(s - around(s)) * width, -edge * bow],
                    WarpPreset::Sphere => [(around(s) - s) * width, (around(t) - t) * height],
                    // the fold where two walls meet is further away, so it is drawn shorter
                    WarpPreset::Corner => [0.0, if column == 1 { -edge * 0.08 * height } else { 0.0 }],
                    WarpPreset::Flat => [0.0; 2],
                };
                *self.mesh.point_mut(column, row) = offset;
            }
        }
    }

    /// The slice's outline on the screen: its shape through the warp, the sides of a quad followed
    /// along their bends.
    pub fn outline(&self) -> Vec<[f32; 2]> {
        let outline = match &self.shape {
            Shape::Quad => {
                const SIDE: usize = 16;
                let corners = Shape::Quad.outline();
                (0..4)
                    .flat_map(|side| {
                        let (a, b) = (corners[side], corners[(side + 1) % 4]);
                        (0..SIDE).map(move |i| {
                            let f = i as f32 / SIDE as f32;
                            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
                        })
                    })
                    .collect()
            }
            shape => shape.outline(),
        };
        outline.into_iter().map(|[s, t]| self.place(s, t)).collect()
    }

    /// The point of the slice (s, t) that lands at `screen`: `place` run backwards by Newton's
    /// method, from the middle. Good inside the slice and a little around it.
    pub fn locate(&self, screen: [f32; 2]) -> [f32; 2] {
        let mut st = [0.5f32, 0.5];
        for _ in 0..20 {
            let at = self.place(st[0], st[1]);
            let error = [at[0] - screen[0], at[1] - screen[1]];
            if error[0].abs() + error[1].abs() < 1e-6 {
                break;
            }
            const H: f32 = 1e-3;
            let ds = self.place(st[0] + H, st[1]);
            let dt = self.place(st[0], st[1] + H);
            let (a, b, c, d) = ((ds[0] - at[0]) / H, (dt[0] - at[0]) / H, (ds[1] - at[1]) / H, (dt[1] - at[1]) / H);
            let det = a * d - b * c;
            if det.abs() < 1e-9 {
                break;
            }
            st = [st[0] - (d * error[0] - b * error[1]) / det, st[1] - (a * error[1] - c * error[0]) / det];
        }
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_bend_through_their_points_and_corners_stay_straight() {
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert_eq!(smooth(&square, &[], 64), square.to_vec());
        let rounded = smooth(&square, &[1], 64);
        assert!(rounded.len() > 4 && rounded.len() <= 64);
        assert!(rounded.contains(&[1.0, 0.0]), "a curve runs through its point");
        // the side from 2 to 3 has no curved end and stays two points
        let two = rounded.iter().position(|p| *p == [1.0, 1.0]).unwrap();
        assert_eq!(rounded[two + 1], [0.0, 1.0]);
        // sixteen curved points still fit the shader
        let many: Vec<[f32; 2]> = (0..16).map(|i| [i as f32, (i % 2) as f32]).collect();
        assert_eq!(smooth(&many, &(0..16).collect::<Vec<_>>(), OUTLINE_POINTS).len(), OUTLINE_POINTS);

        let (mut points, mut curved) = (square.to_vec(), vec![1, 3]);
        remove_point(&mut points, &mut curved, 1);
        assert_eq!((points.len(), curved.clone()), (3, vec![2]));
        add_point(&mut points, &mut curved);
        assert_eq!(points.len(), 4);
        assert_eq!(points[curved[0]], [0.0, 1.0], "the curve stays on its point");
    }

    #[test]
    fn presets_bend_the_mesh_and_locate_undoes_place() {
        let mut slice = Slice::default();
        slice.warp_preset(WarpPreset::CylinderBulging);
        let top = |slice: &Slice, s| slice.place(s, 0.0)[1];
        assert!(top(&slice, 0.5) < top(&slice, 0.0) - 0.03, "the top edge bows out");
        assert!(slice.place(0.9, 0.5)[0] > 0.9, "the picture crowds towards the sides");
        slice.warp_preset(WarpPreset::CylinderHollow);
        assert!(top(&slice, 0.5) > top(&slice, 0.0) + 0.03);
        slice.warp_preset(WarpPreset::Flat);
        assert_eq!(slice.place(0.3, 0.6), Slice::default().place(0.3, 0.6));

        slice.corners = [[0.1, 0.2], [0.8, 0.1], [0.9, 0.9], [0.2, 0.7]];
        slice.warp_preset(WarpPreset::Sphere);
        let st = slice.locate(slice.place(0.3, 0.6));
        assert!((st[0] - 0.3).abs() < 1e-3 && (st[1] - 0.6).abs() < 1e-3, "{st:?}");
        assert_eq!(Shape::triangle().name(), "Triangle");
        assert_eq!(Slice { shape: Shape::Ellipse, ..Slice::default() }.outline().len(), OUTLINE_POINTS);
    }
}
