//! Meshes on the CPU: the common shapes (`SHAPES`), made fine enough that a deformer never shows
//! facets, and fitted into the unit ball around the origin, the size every preset works in.
//!
//! A mesh is unindexed triangles, each vertex its position, normal and its triangle's centre
//! (`VERTEX_FLOATS`): Explode moves a face along its centre, and the chain runs on the centre too.
//!
//! Its lines (Wireframe's) are the edges a person would draw, not the tessellation: a flat face's
//! border, a curved surface's meridians and parallels at a coarser spacing. They stay polylines at
//! the tessellation's resolution, so a deformer bends them with the faces.

use std::f32::consts::{PI, TAU};

mod crazy;
mod generative;
pub(crate) use crazy::crazy;
pub(crate) use generative::{drifted, generative};

/// Floats per vertex: position, normal, the centre of its triangle, its node's slot (a model's
/// part that moves by itself, `model.rs`; 0 for a shape), then its paint (`Paint`): texture
/// coordinates, image layer (-1 none), base colour, gloss and metal.
pub(crate) const VERTEX_FLOATS: usize = 18;

/// Where a vertex's triangle centre starts among its `VERTEX_FLOATS` (three floats).
pub(crate) const CENTRE_AT: usize = 6;

/// Floats per line vertex: the segment's two ends, which corner of its quad this is, its node's slot,
/// and how far along its line each end is (`line_distances`, Wireframe's Dash).
pub(crate) const LINE_FLOATS: usize = 10;

/// Floats per dot (Particles, Points, Beads, Voxels): its place, its normal, its seed 0..1, its node's slot,
/// then its paint as `VERTEX_FLOATS` ends (texture coordinates, layer, colour, gloss, metal). One record a
/// dot, read per instance: the shaders make its quad's (or cube's) corners from the vertex number (2026-11-20:
/// six copies a dot made the first frame of a dot look 25 ms of the render thread at 65 536 samples).
pub(crate) const DOT_FLOATS: usize = 16;

/// The finest face a mesh's shards fly the whole way from (`Mesh::shard_reach`): a hair under the
/// Cone's `Mesh::face_size` (0.0571), the finest common shape at its own grid, so every common shape
/// (Cube 0.082, Sphere 0.063, Torus 0.059) breaks as before; a Plane (0.034), a subdivided shape (×4:
/// about 0.015 to 0.02) and the bundled models (Skull 0.025, Hand 0.018, DJ deck 0.014; Brain 0.14
/// is coarse) less far.
const COARSE_FACE_SIZE: f32 = 0.057;

/// The least `Mesh::shard_reach` (a guess): the finest meshes still come apart.
const LEAST_SHARD_REACH: f32 = 0.25;

/// The share of a model's feature-edge segments that may end in a loose end before its lines are a
/// net instead (`Mesh::model_lines`): the bundled hard-surface models are at 6 % or less, the scans 27 % or more.
const MOST_LOOSE_ENDS: f32 = 0.15;

/// A net's cell in the unit ball (`Mesh::net_lines`; a guess): about 20 across a head that fills the
/// picture, a line every 30 pixels at 1080 rows.
const NET_CELL: f32 = 0.12;

/// How long a run of a scanned model's feature edges must be, in the unit ball, to be drawn over its net
/// (`Mesh::model_lines`; a guess).
const LONG_FEATURE: f32 = 0.3;

/// One dot's floats (`DOT_FLOATS`), written whole: chained iterators pushed them one by one.
fn dot_record(point: V3, normal: V3, seed: f32, node: u32, uv: [f32; 2], paint: &Paint) -> [f32; DOT_FLOATS] {
    let [x, y, z] = point;
    let [nx, ny, nz] = normal;
    let [r, g, b] = paint.colour;
    [x, y, z, nx, ny, nz, seed, node as f32, uv[0], uv[1], paint.layer, r, g, b, paint.gloss, paint.metal]
}

/// A model's own colour on one triangle (its material's base colour, `model.rs`): each corner's texture
/// coordinates, which of the mesh's `images` (-1 none) and the colour it is multiplied by, linear; how
/// glossy it is (0 matt, 1 a mirror-smooth coat: its glTF roughness, `model::gloss`) and how metallic (a
/// metal's reflection takes its colour).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Paint {
    pub(crate) uv: [[f32; 2]; 3],
    pub(crate) layer: f32,
    pub(crate) colour: [f32; 3],
    pub(crate) gloss: f32,
    pub(crate) metal: f32,
}

/// What a triangle without a material of its own is: white, matt, no image (shapes, text, every built body).
pub(crate) const UNPAINTED: Paint = Paint { uv: [[0.0; 2]; 3], layer: -1.0, colour: [1.0; 3], gloss: 0.0, metal: 0.0 };

/// The side of every image layer of a mesh (`Mesh::images`), so they fit one texture array.
/// shortcut: one size for all; per-size arrays if a model's small images look soft or big ones too coarse.
pub(crate) const IMAGE_SIZE: u32 = 1024;

/// Images one model keeps; a material past them shows its colour alone. shortcut: raise it (4 MB each) if a model needs more.
pub(crate) const MOST_IMAGES: usize = 16;

/// Dots Particles' Count draws at most, the first of the mesh's samples.
pub(crate) const MOST_DOTS: usize = 20_000;

/// Dots a mesh carries (`dot_floats`): Particles draws the first `MOST_DOTS`, Points' Density and
/// Beads' Spacing up to `MOST_SPREAD`, Voxels' smallest cells all of them (16 MB a mesh, made on the
/// render thread the first time one of them draws it). 4× `MOST_SPREAD` since Voxels' cell went
/// down to 0.011 (user, 2026-12-04), so a sphere's cells fill as they did at 0.022.
pub(crate) const MOST_SAMPLES: usize = 262_144;

/// Dots Points and Beads draw at most: what every mesh carried before Voxels needed more, so their
/// looks stayed as they were.
pub(crate) const MOST_SPREAD: usize = 65_536;

/// Corners a mesh carries for Points.
pub(crate) const MOST_CORNERS: usize = 65_536;

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(a: V3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l > 1e-12 { scale(a, 1.0 / l) } else { [0.0, 0.0, 1.0] }
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// `p` turned by `angle` about the unit `axis` through the origin (Rodrigues).
fn turned_about(p: V3, axis: V3, angle: f32) -> V3 {
    let (s, c) = angle.sin_cos();
    add(add(scale(p, c), scale(cross(axis, p), s)), scale(axis, dot(axis, p) * (1.0 - c)))
}

/// Along a curve of `points` (at least two; closed: the last joins the first), each point's
/// tangent and a normal carried by parallel transport, so it never twists; a closed curve's
/// leftover twist is spread along it so its seam meets.
fn transported(points: &[V3], closed: bool) -> (Vec<V3>, Vec<V3>) {
    let n = points.len();
    let tangent = |i: usize| {
        let (before, after) = if closed { ((i + n - 1) % n, (i + 1) % n) } else { (i.saturating_sub(1), (i + 1).min(n - 1)) };
        normalize(sub(points[after], points[before]))
    };
    let tangents: Vec<V3> = (0..n).map(tangent).collect();
    let start = tangents[0];
    let side = if start[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let mut frames = Vec::with_capacity(n);
    let mut normal = normalize(cross(cross(start, side), start));
    for t in &tangents {
        normal = normalize(sub(normal, scale(*t, dot(normal, *t))));
        frames.push(normal);
    }
    if closed {
        // how far the frame turned round the loop, taken back evenly
        let end = normalize(sub(frames[n - 1], scale(start, dot(frames[n - 1], start))));
        let twist = dot(cross(end, frames[0]), start).atan2(dot(end, frames[0]));
        for (i, frame) in frames.iter_mut().enumerate() {
            *frame = turned_about(*frame, tangents[i], twist * i as f32 / n as f32);
        }
    }
    (tangents, frames)
}

/// A model's corners for `Mesh::add_indexed`: positions, normals if it has them, texture coordinates if it has them.
pub(crate) type Corners<'a> = (&'a [V3], Option<&'a [V3]>, Option<&'a [[f32; 2]]>);

/// Triangles with a normal per corner, built up and then flattened into vertex floats. Cloned only for the
/// depth camera's cloud, built once a frame and uploaded by every engine that draws it.
#[derive(Default, Clone)]
pub(crate) struct Mesh {
    triangles: Vec<[(V3, V3); 3]>,
    /// Each triangle's node slot.
    nodes: Vec<u32>,
    /// Each triangle's paint, as many as `triangles` or none at all (all `UNPAINTED`): only a model's have one.
    paints: Vec<Paint>,
    /// Its materials' images, each `IMAGE_SIZE` square, RGBA in sRGB, layer by layer (`Paint::layer`),
    /// each followed by its mip levels (`mips::with_levels`).
    pub(crate) images: Vec<Vec<u8>>,
    lines: Vec<(V3, V3)>,
    /// Each line's node slot.
    line_nodes: Vec<u32>,
    /// The node slot the triangles and lines added next take (a Generative source's parts).
    node: u32,
    /// How each node slot drifts (a Generative source's, `generative::drifted`); empty for the rest.
    drifts: Vec<generative::Drift>,
    /// Its vertex and line floats as bytes, made on the thread that built it (`flattened`), so the
    /// render thread only uploads them.
    bytes: Option<Bytes>,
}

/// A mesh's bytes for upload: every triangle's three vertices (`faces`), its lines, and the same
/// triangles drawn by `indices` into `corners`, each vertex once.
#[derive(Clone)]
pub(crate) struct Bytes {
    pub(crate) faces: Vec<u8>,
    pub(crate) lines: Vec<u8>,
    pub(crate) corners: Vec<u8>,
    pub(crate) indices: Vec<u8>,
}

impl Bytes {
    fn of(mesh: &Mesh) -> Bytes {
        let faces = to_bytes(mesh.floats());
        let (corners, indices) = shared(&faces);
        Bytes { faces, lines: to_bytes(mesh.line_floats()), corners, indices }
    }
}

/// `faces`' vertices (`VERTEX_FLOATS` each) with the ones alike but for their triangle's centre kept
/// once, and an index (u32) per vertex of `faces` into them. Drawn so, a corner the triangles round it
/// share runs the vertex shader once, not once a triangle (about 6 on a smooth mesh): with cloners
/// most of a 3D clip's cost. Each kept vertex has the centre of the first triangle it came in, so
/// only a draw that never reads the centre may use them (`rows::reads_face_centres`).
fn shared(faces: &[u8]) -> (Vec<u8>, Vec<u8>) {
    const SIZE: usize = VERTEX_FLOATS * 4;
    let mut seen: std::collections::HashMap<[u32; VERTEX_FLOATS - 3], u32> = std::collections::HashMap::new();
    let mut corners = Vec::new();
    let mut indices = Vec::with_capacity(faces.len() / SIZE * 4);
    for vertex in faces.as_chunks::<SIZE>().0 {
        let floats = vertex.as_chunks::<4>().0;
        // compared by their bits, the centre left out
        let key = std::array::from_fn(|at| u32::from_ne_bytes(floats[if at < CENTRE_AT { at } else { at + 3 }]));
        let next = seen.len() as u32;
        let index = *seen.entry(key).or_insert_with(|| {
            corners.extend_from_slice(vertex);
            next
        });
        indices.extend_from_slice(&index.to_ne_bytes());
    }
    (corners, indices)
}

fn to_bytes(floats: Vec<f32>) -> Vec<u8> {
    floats.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

impl Mesh {
    /// A surface `at(u, v)` → (position, normal) over a grid of `nu` × `nv` quads. A normal of
    /// None is the flat normal of each triangle.
    /// Its lines: every `every.0`-th line of constant u and every `every.1`-th of constant v (the
    /// first and last too), as segments along the grid.
    fn surface_lined(&mut self, (nu, nv): (usize, usize), every: (usize, usize), at: impl Fn(f32, f32) -> (V3, Option<V3>)) {
        let point = |i: usize, j: usize| at(i as f32 / nu as f32, j as f32 / nv as f32).0;
        for i in (0..=nu).filter(|i| i % every.0 == 0 || *i == nu) {
            for j in 0..nv {
                self.line(point(i, j), point(i, j + 1));
            }
        }
        for j in (0..=nv).filter(|j| j % every.1 == 0 || *j == nv) {
            for i in 0..nu {
                self.line(point(i, j), point(i + 1, j));
            }
        }
        self.surface(nu, nv, at);
    }

    /// A line segment, unless it is a point (a pole, a pyramid's tip) or there already (a seam).
    fn line(&mut self, a: V3, b: V3) {
        let same = |x: V3, y: V3| length(sub(x, y)) < 1e-5;
        if !same(a, b) && !self.lines.iter().any(|(p, q)| (same(*p, a) && same(*q, b)) || (same(*p, b) && same(*q, a))) {
            self.lines.push((a, b));
            self.line_nodes.push(self.node);
        }
    }

    /// A line segment as it is, without `line`'s search for one there already (which is
    /// quadratic, too slow for a Generative source's thousands).
    pub(crate) fn segment(&mut self, a: V3, b: V3) {
        self.lines.push((a, b));
        self.line_nodes.push(self.node);
    }

    fn surface(&mut self, nu: usize, nv: usize, at: impl Fn(f32, f32) -> (V3, Option<V3>)) {
        for i in 0..nu {
            for j in 0..nv {
                let corner = |di: usize, dj: usize| at((i + di) as f32 / nu as f32, (j + dj) as f32 / nv as f32);
                let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1));
                for tri in [[a, b, c], [a, c, d]] {
                    let flat = normalize(cross(sub(tri[1].0, tri[0].0), sub(tri[2].0, tri[0].0)));
                    // a pole or a pyramid's tip: the quad folds into one triangle
                    if length(cross(sub(tri[1].0, tri[0].0), sub(tri[2].0, tri[0].0))) < 1e-9 {
                        continue;
                    }
                    self.triangles.push(tri.map(|(p, n)| (p, n.unwrap_or(flat))));
                    self.nodes.push(self.node);
                }
            }
        }
    }

    /// A flat face between four corners (a triangle when the last two are the same), `n` × `n` quads.
    fn face(&mut self, corners: [V3; 4], n: usize) {
        let [a, b, c, d] = corners;
        self.surface_lined((n, n), (n, n), |u, v| {
            let bottom = add(a, scale(sub(b, a), u));
            let top = add(d, scale(sub(c, d), u));
            (add(bottom, scale(sub(top, bottom), v)), None)
        });
    }

    /// A surface given by its points alone (a formula with no normal of its own): each normal is
    /// found from the points a hair along u and v, so it is as smooth as the formula. Its side does
    /// not matter (both sides are lit); where the grid folds to a point, the direction from the middle.
    fn smooth(&mut self, grid: (usize, usize), every: (usize, usize), at: impl Fn(f32, f32) -> V3) {
        let e = 1e-3;
        self.surface_lined(grid, every, |u, v| {
            let p = at(u, v);
            let normal = cross(sub(at(u + e, v), at(u - e, v)), sub(at(u, v + e), at(u, v - e)));
            (p, Some(if length(normal) > 1e-9 { normalize(normal) } else { normalize(p) }))
        });
    }

    /// A round tube of `around` sides through `points` (closed: the last joins the first), its
    /// radius per point, framed by parallel transport so it never twists; a closed tube's leftover
    /// twist is spread along it so its seam meets. Lined as `surface_lined` with `every`, or not
    /// lined at all (None).
    fn tube(&mut self, points: &[V3], radius: &[f32], closed: bool, around: usize, every: Option<(usize, usize)>) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let (tangents, frames) = transported(points, closed);
        let along = if closed { n } else { n - 1 };
        let at = |u: f32, v: f32| {
            let i = ((u * along as f32).round() as usize) % n;
            let (s, c) = (v * TAU).sin_cos();
            let out = add(scale(frames[i], c), scale(cross(tangents[i], frames[i]), s));
            (add(points[i], scale(out, radius[i])), Some(out))
        };
        match every {
            Some(every) => self.surface_lined((along, around), every, at),
            None => self.surface(along, around, at),
        }
    }

    /// A flat round lid of `radius` at `centre`, facing `facing` (an open tube's end).
    fn lid(&mut self, centre: V3, facing: V3, radius: f32, around: usize) {
        let side = if facing[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let a = normalize(cross(facing, side));
        let b = cross(facing, a);
        self.surface(around, 2, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            (add(centre, scale(add(scale(a, c), scale(b, s)), radius * (1.0 - v))), Some(facing))
        });
    }

    /// With its bytes made now, on the thread that built it.
    pub(crate) fn flattened(mut self) -> Mesh {
        self.bytes = Some(Bytes::of(&self));
        self
    }

    /// Its bytes for upload: the ones `flattened` made, else made now.
    pub(crate) fn take_bytes(&mut self) -> Bytes {
        self.bytes.take().unwrap_or_else(|| Bytes::of(self))
    }

    /// Centred on its bounds and scaled so its farthest point is 1 from the origin.
    pub(crate) fn fitted(mut self) -> Mesh {
        let points = || self.triangles.iter().flatten().map(|(p, _)| *p);
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in points() {
            for k in 0..3 {
                (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
            }
        }
        let middle = scale(add(low, high), 0.5);
        let reach = points().map(|p| length(sub(p, middle))).fold(0.0, f32::max).max(1e-6);
        for corner in self.triangles.iter_mut().flatten() {
            corner.0 = scale(sub(corner.0, middle), 1.0 / reach);
        }
        for (a, b) in &mut self.lines {
            (*a, *b) = (scale(sub(*a, middle), 1.0 / reach), scale(sub(*b, middle), 1.0 / reach));
        }
        for drift in &mut self.drifts {
            drift.pivot = scale(sub(drift.pivot, middle), 1.0 / reach);
        }
        self
    }

    /// Indexed triangles of a model's node slot `node`, in the node's own space; without normals
    /// each triangle gets its flat one. `uvs` and its material (`look`, its `uv` unused) are their paint.
    pub(crate) fn add_indexed(&mut self, (positions, normals, uvs): Corners, indices: &[u32], node: u32, look: Paint) {
        // the triangles before got no paint of their own: white, so they keep matching their paint
        self.paints.resize(self.triangles.len(), UNPAINTED);
        for three in indices.as_chunks::<3>().0 {
            let Some(corners) = three.iter().map(|i| positions.get(*i as usize).copied()).collect::<Option<Vec<V3>>>() else { continue };
            let flat = normalize(cross(sub(corners[1], corners[0]), sub(corners[2], corners[0])));
            let normal = |k: usize| normals.and_then(|normals| normals.get(three[k] as usize)).map_or(flat, |n| normalize(*n));
            self.triangles.push([(corners[0], normal(0)), (corners[1], normal(1)), (corners[2], normal(2))]);
            self.nodes.push(node);
            let uv = |k: usize| uvs.and_then(|uvs| uvs.get(three[k] as usize)).copied().unwrap_or_default();
            let layer = if uvs.is_some() { look.layer } else { -1.0 };
            self.paints.push(Paint { uv: [uv(0), uv(1), uv(2)], layer, ..look });
        }
    }

    /// One triangle of (position, normal) corners in node slot 0, `colour` its base colour (white: none, as a
    /// shape's): the depth camera's cloud (`cloud.rs`), a frame's grid at a time.
    pub(crate) fn add_coloured(&mut self, corners: [(V3, V3); 3], colour: [f32; 3]) {
        self.paints.resize(self.triangles.len(), UNPAINTED);
        self.triangles.push(corners);
        self.nodes.push(0);
        self.paints.push(Paint { colour, ..UNPAINTED });
    }

    /// Triangle `index`'s paint.
    fn paint(&self, index: usize) -> &Paint {
        self.paints.get(index).unwrap_or(&UNPAINTED)
    }

    /// Whether any triangle has a colour or image of its own (a model's materials): only then does
    /// Texture show anything (a file without materials keeps its Surface's look at any Texture).
    pub(crate) fn painted(&self) -> bool {
        self.paints.iter().any(|paint| *paint != UNPAINTED)
    }

    /// The bounds of its points placed by each slot's matrix.
    pub(crate) fn bounds(&self, slots: &[crate::model::Mat]) -> (V3, V3) {
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in self.placed(slots) {
            for k in 0..3 {
                (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
            }
        }
        (low, high)
    }

    /// The farthest of its placed points from `middle`.
    pub(crate) fn reach(&self, slots: &[crate::model::Mat], middle: V3) -> f32 {
        self.placed(slots).map(|p| length(sub(p, middle))).fold(0.0, f32::max)
    }

    /// Its triangles' mean edge length with each node slot placed by `slots` (a model's fitted rest pose;
    /// a shape's one slot is the identity), in the unit ball: how fine the mesh is.
    pub(crate) fn face_size(&self, slots: &[crate::model::Mat]) -> f32 {
        let mut points = self.placed(slots);
        let mut edges = 0.0f64;
        while let (Some(a), Some(b), Some(c)) = (points.next(), points.next(), points.next()) {
            edges += (length(sub(a, b)) + length(sub(b, c)) + length(sub(c, a))) as f64;
        }
        (edges / (self.triangles.len().max(1) * 3) as f64) as f32
    }

    /// How far Explode, Burst and Swarm move its faces, 0..1: 1 for faces as big as the common shapes'
    /// (`COARSE_FACE_SIZE`) or bigger, less on a finer mesh, straight with `face_size`, so a Skull breaks
    /// into shards close to its shape as the Cube does instead of a cloud twice its size (user,
    /// 2026-11-20); at least `LEAST_SHARD_REACH`.
    pub(crate) fn shard_reach(&self, slots: &[crate::model::Mat]) -> f32 {
        (self.face_size(slots) / COARSE_FACE_SIZE).clamp(LEAST_SHARD_REACH, 1.0)
    }

    fn placed<'a>(&'a self, slots: &'a [crate::model::Mat]) -> impl Iterator<Item = V3> + 'a {
        self.triangles.iter().zip(&self.nodes).flat_map(move |(tri, node)| {
            let m = slots.get(*node as usize).copied().unwrap_or(crate::model::IDENTITY);
            tri.iter().map(move |(p, _)| std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row]))
        })
    }

    /// A model's lines: the edges a person would draw, where two faces meet at more than 30° or a
    /// face has no neighbour, not every edge of its triangles.
    pub(crate) fn feature_lines(&mut self) {
        // edges by their ends, rounded so two faces' copies of one edge meet
        let key = |a: V3, b: V3| {
            let q = |p: V3| p.map(|x| (x * 1e4).round() as i64);
            let (a, b) = (q(a), q(b));
            if a < b { (a, b) } else { (b, a) }
        };
        // by its ends: the edge, its node, the normals of the faces meeting there
        type Edges = std::collections::HashMap<([i64; 3], [i64; 3]), (V3, V3, u32, Vec<V3>)>;
        let mut edges: Edges = Default::default();
        for (tri, node) in self.triangles.iter().zip(&self.nodes) {
            let flat = normalize(cross(sub(tri[1].0, tri[0].0), sub(tri[2].0, tri[0].0)));
            for k in 0..3 {
                let (a, b) = (tri[k].0, tri[(k + 1) % 3].0);
                edges.entry(key(a, b)).or_insert_with(|| (a, b, *node, Vec::new())).3.push(flat);
            }
        }
        let crease = 30f32.to_radians().cos();
        let mut found: Vec<((V3, V3), u32)> = edges
            .into_values()
            .filter(|(.., normals)| {
                normals.len() == 1
                    || normals.iter().any(|n| (n[0] * normals[0][0] + n[1] * normals[0][1] + n[2] * normals[0][2]).abs() < crease)
            })
            .map(|(a, b, node, _)| ((a, b), node))
            .collect();
        // the same lines every load, whatever order the map gave
        // (by both ends: by the first alone, segments sharing it kept the map's order)
        found.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        (self.lines, self.line_nodes) = found.into_iter().unzip();
    }

    /// A model's lines (user, 2026-11-20: David's Wireframe was broken curly strokes): its feature edges
    /// (`feature_lines`) where they join into lines, as a hard-surface model's do (DJ deck, Sports car,
    /// the low-poly Brain: at most 6 % of their ends lead nowhere); on a scanned, organic model they
    /// are short scraps along its folds (Skull, Hand, Eye, David, Rose: 27 to 82 %), so it gets the
    /// net of a simplified copy instead (`net_lines`). `slots` places each node slot at the fitted rest pose.
    pub(crate) fn model_lines(&mut self, slots: &[crate::model::Mat]) {
        self.feature_lines();
        if self.loose_ends() > MOST_LOOSE_ENDS * self.lines.len() as f32 {
            // the long ones stay over the net (an eye's lid, a skull's sockets): they are what makes it this model
            let long = self.long_lines(slots, LONG_FEATURE);
            self.net_lines(slots, NET_CELL);
            for ((a, b), node) in long {
                self.lines.push((a, b));
                self.line_nodes.push(node);
            }
        }
    }

    /// The lines joined into runs at least `least` long in the unit ball (at the rest pose `slots` gives).
    fn long_lines(&self, slots: &[crate::model::Mat], least: f32) -> Vec<((V3, V3), u32)> {
        let key = |p: V3| p.map(|c| (c * 1e4).round() as i64);
        let mut index: std::collections::HashMap<[i64; 3], usize> = std::collections::HashMap::new();
        let mut parent: Vec<usize> = Vec::new();
        fn root(parent: &mut [usize], mut at: usize) -> usize {
            while parent[at] != at {
                parent[at] = parent[parent[at]];
                at = parent[at];
            }
            at
        }
        let mut ends = Vec::with_capacity(self.lines.len());
        for (a, b) in &self.lines {
            let mut id = |p: V3| {
                let next = parent.len();
                let id = *index.entry(key(p)).or_insert(next);
                if id == next {
                    parent.push(next);
                }
                id
            };
            let (a, b) = (id(*a), id(*b));
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            parent[ra] = rb;
            ends.push(a);
        }
        let placed_length = |(a, b): &(V3, V3), node: u32| {
            let m = slots.get(node as usize).copied().unwrap_or(crate::model::IDENTITY);
            let place = |p: V3| -> V3 { std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row]) };
            length(sub(place(*b), place(*a)))
        };
        let mut run_length: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
        let roots: Vec<usize> = ends.iter().map(|end| root(&mut parent, *end)).collect();
        for ((line, node), run) in self.lines.iter().zip(&self.line_nodes).zip(&roots) {
            *run_length.entry(*run).or_default() += placed_length(line, *node);
        }
        self.lines
            .iter()
            .zip(&self.line_nodes)
            .zip(&roots)
            .filter(|(_, run)| run_length[run] >= least)
            .map(|((line, node), _)| (*line, *node))
            .collect()
    }

    /// How many line ends meet no other line.
    fn loose_ends(&self) -> f32 {
        let key = |p: V3| p.map(|c| (c * 1e4).round() as i64);
        let mut meeting: std::collections::HashMap<[i64; 3], u32> = std::collections::HashMap::new();
        for (a, b) in &self.lines {
            *meeting.entry(key(*a)).or_default() += 1;
            *meeting.entry(key(*b)).or_default() += 1;
        }
        meeting.values().filter(|count| **count == 1).count() as f32
    }

    /// Lines as the edges of a simplified copy of the surface: its corners gathered into cubes `cell`
    /// wide in the unit ball (at the rest pose `slots` gives; per node slot, so moving parts keep
    /// theirs), each cube's corners one point (their mean, in the node's own space), and a line between
    /// two cubes wherever an edge of the mesh joins them. An even net of about `cell`-sized cells that
    /// follows the surface, thin parts (a stem) a line of points, whatever the scan's tessellation.
    fn net_lines(&mut self, slots: &[crate::model::Mat], cell: f32) {
        type Cube = (u32, [i32; 3]);
        let mut points: std::collections::HashMap<Cube, (V3, f32)> = std::collections::HashMap::new();
        let mut joined: std::collections::HashSet<(Cube, Cube)> = std::collections::HashSet::new();
        for (tri, node) in self.triangles.iter().zip(&self.nodes) {
            let m = slots.get(*node as usize).copied().unwrap_or(crate::model::IDENTITY);
            let cube = |p: V3| -> Cube {
                let at: V3 = std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row]);
                (*node, at.map(|c| (c / cell).floor() as i32))
            };
            let cubes = tri.map(|(p, _)| cube(p));
            for ((p, _), cube) in tri.iter().zip(&cubes) {
                let (sum, count) = points.entry(*cube).or_insert(([0.0; 3], 0.0));
                *sum = add(*sum, *p);
                *count += 1.0;
            }
            for k in 0..3 {
                let (a, b) = (cubes[k], cubes[(k + 1) % 3]);
                if a != b {
                    joined.insert(if a < b { (a, b) } else { (b, a) });
                }
            }
        }
        // the same lines every load, whatever order the sets gave
        let mut joined: Vec<(Cube, Cube)> = joined.into_iter().collect();
        joined.sort_unstable();
        let mean = |cube: &Cube| {
            let (sum, count) = points[cube];
            sum.map(|c| c / count)
        };
        self.lines = joined.iter().map(|(a, b)| (mean(a), mean(b))).collect();
        self.line_nodes = joined.iter().map(|(a, _)| a.0).collect();
    }

    /// The line vertex floats (`LINE_FLOATS` each), six per segment: two triangles of a quad the
    /// wire pass widens on screen.
    pub(crate) fn line_floats(&self) -> Vec<f32> {
        let mut floats = Vec::with_capacity(self.lines.len() * 6 * LINE_FLOATS);
        let distances = self.line_distances();
        for (((a, b), node), (at_a, at_b)) in self.lines.iter().zip(&self.line_nodes).zip(distances) {
            for corner in 0..6 {
                floats.extend(a.iter().chain(b).chain(&[corner as f32, *node as f32, at_a, at_b]));
            }
        }
        floats
    }

    /// How far along its line each end of each segment is: a curved line (a Sphere's circle, a model's
    /// edge) is many short segments, which a dash must run across. A line goes on through a corner
    /// into the segment pointing most nearly the same way (within about 45°), so a grid's lines run
    /// straight through their crossings and a Cube's edges stop at its corners.
    fn line_distances(&self) -> Vec<(f32, f32)> {
        let key = |p: V3| p.map(|c| (c * 4096.0).round() as i64);
        let mut at: std::collections::HashMap<[i64; 3], Vec<usize>> = std::collections::HashMap::new();
        for (index, (a, b)) in self.lines.iter().enumerate() {
            at.entry(key(*a)).or_default().push(index);
            at.entry(key(*b)).or_default().push(index);
        }
        let mut distances: Vec<Option<(f32, f32)>> = vec![None; self.lines.len()];
        for first in 0..self.lines.len() {
            if distances[first].is_some() {
                continue;
            }
            let (a, b) = self.lines[first];
            distances[first] = Some((0.0, length(sub(b, a))));
            // on from b counting up, then back from a counting down
            for (from, towards, sign) in [(a, b, 1.0), (b, a, -1.0)] {
                let (mut from, mut corner, mut walked) = (from, towards, if sign > 0.0 { length(sub(b, a)) } else { 0.0 });
                loop {
                    let heading = normalize(sub(corner, from));
                    let next =
                        at.get(&key(corner)).into_iter().flatten().copied().filter(|index| distances[*index].is_none()).max_by(|x, y| {
                            let ahead = |index: usize| {
                                let (p, q) = self.lines[index];
                                let far = if key(p) == key(corner) { q } else { p };
                                dot(normalize(sub(far, corner)), heading)
                            };
                            ahead(*x).total_cmp(&ahead(*y))
                        });
                    let Some(next) = next else { break };
                    let (p, q) = self.lines[next];
                    let far = if key(p) == key(corner) { q } else { p };
                    if dot(normalize(sub(far, corner)), heading) < 0.7 {
                        break;
                    }
                    let further = walked + sign * length(sub(far, corner));
                    distances[next] = Some(if key(p) == key(corner) { (walked, further) } else { (further, walked) });
                    (from, corner, walked) = (corner, far, further);
                }
            }
        }
        distances.into_iter().map(Option::unwrap_or_default).collect()
    }

    /// `MOST_SAMPLES` dots spread evenly over the surface (by area), in a random order, so the first
    /// n are as even as all of them: one record each (`DOT_FLOATS`). The same every time, and the
    /// first `MOST_DOTS` the same as when that was all of them (Particles' look).
    pub(crate) fn dot_floats(&self) -> Vec<f32> {
        let areas: Vec<f32> = self.triangles.iter().map(|t| length(cross(sub(t[1].0, t[0].0), sub(t[2].0, t[0].0))) * 0.5).collect();
        let total: f32 = areas.iter().sum::<f32>().max(1e-9);
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut random = || {
            // xorshift64*
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut floats = Vec::with_capacity(MOST_SAMPLES * DOT_FLOATS);
        // a running sum of the areas: each dot picks its triangle by a share of the whole
        let mut sums = Vec::with_capacity(areas.len());
        let mut sum = 0.0;
        for area in &areas {
            sum += area / total;
            sums.push(sum);
        }
        for _ in 0..MOST_SAMPLES {
            let pick = random();
            let at = sums.partition_point(|sum| *sum < pick).min(self.triangles.len().saturating_sub(1));
            let t = &self.triangles[at];
            let (mut u, mut v) = (random(), random());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let point = add(add(scale(t[0].0, 1.0 - u - v), scale(t[1].0, u)), scale(t[2].0, v));
            let normal = normalize(add(add(scale(t[0].1, 1.0 - u - v), scale(t[1].1, u)), scale(t[2].1, v)));
            let seed = random();
            let paint = self.paint(at);
            let uv: [f32; 2] = std::array::from_fn(|k| paint.uv[0][k] * (1.0 - u - v) + paint.uv[1][k] * u + paint.uv[2][k] * v);
            floats.extend_from_slice(&dot_record(point, normal, seed, self.nodes[at], uv, paint));
        }
        floats
    }

    /// Points' dots: one per corner of the mesh (a corner the triangles share counted once, by its
    /// place and node), as `dot_floats` lays them out, the normal the first triangle's there.
    /// shortcut: past `MOST_CORNERS` only every n-th corner; raise it if a big model looks thin.
    pub(crate) fn corner_floats(&self) -> Vec<f32> {
        let mut seen = std::collections::HashSet::new();
        let corners: Vec<(V3, V3, u32, [f32; 2], &Paint)> = self
            .triangles
            .iter()
            .zip(&self.nodes)
            .enumerate()
            .flat_map(|(index, (tri, node))| {
                tri.iter().enumerate().map(move |(k, (p, n))| (*p, *n, *node, self.paint(index).uv[k], self.paint(index)))
            })
            .filter(|(p, _, node, ..)| seen.insert((p.map(|x| (x * 1e4).round() as i64), *node)))
            .collect();
        let every = corners.len().div_ceil(MOST_CORNERS).max(1);
        let mut floats = Vec::with_capacity(corners.len().min(MOST_CORNERS) * DOT_FLOATS);
        for (index, (p, n, node, uv, paint)) in corners.iter().step_by(every).enumerate() {
            // the same seed for a corner every load
            let seed = (index as f32 * 0.618_034).fract();
            floats.extend_from_slice(&dot_record(*p, *n, seed, *node, *uv, paint));
        }
        floats
    }

    pub(crate) fn line_vertex_count(&self) -> u32 {
        self.lines.len() as u32 * 6
    }

    /// The vertex floats (`VERTEX_FLOATS` each), three per triangle.
    pub(crate) fn floats(&self) -> Vec<f32> {
        let mut floats = Vec::with_capacity(self.triangles.len() * 3 * VERTEX_FLOATS);
        for (index, (tri, node)) in self.triangles.iter().zip(&self.nodes).enumerate() {
            let centre = scale(add(add(tri[0].0, tri[1].0), tri[2].0), 1.0 / 3.0);
            let paint = self.paint(index);
            for (k, (p, n)) in tri.iter().enumerate() {
                floats.extend(p.iter().chain(n).chain(&centre).chain(&[*node as f32]));
                floats.extend(paint.uv[k].iter().chain(&[paint.layer]).chain(&paint.colour).chain(&[paint.gloss, paint.metal]));
            }
        }
        floats
    }

    pub(crate) fn vertex_count(&self) -> u32 {
        self.triangles.len() as u32 * 3
    }
}

/// The common shape `name` (one of `SHAPES`), fitted into the unit ball; None for another name.
/// `subdivision` (`Object::subdivision`) makes its grid that many times finer again each way; its
/// lines are drawn every as many quads, so they stay where they were.
pub(crate) fn shape(name: &str, subdivision: usize) -> Option<Mesh> {
    let mut mesh = Mesh::default();
    let k = subdivision + 1;
    // rings round an axis: radius and height along the profile at t 0..1, with its outward normal in that plane
    let around = |mesh: &mut Mesh, segments: usize, steps: usize, every: (usize, usize), profile: &dyn Fn(f32) -> (f32, f32, f32, f32)| {
        mesh.surface_lined((segments * k, steps * k), (every.0 * k, every.1 * k), |u, v| {
            let (radius, height, nr, ny) = profile(v);
            let (s, c) = (u * TAU).sin_cos();
            ([radius * c, height, radius * s], Some(normalize([nr * c, ny, nr * s])))
        });
    };
    match name {
        "Cube" => {
            let corners = |axis: usize, sign: f32| {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let point = |a: f32, b: f32| {
                    let mut p = [0.0; 3];
                    (p[axis], p[u], p[v]) = (sign, a, b);
                    p
                };
                [point(-1.0, -1.0), point(1.0, -1.0), point(1.0, 1.0), point(-1.0, 1.0)]
            };
            for axis in 0..3 {
                for sign in [-1.0, 1.0] {
                    mesh.face(corners(axis, sign), 16 * k);
                }
            }
        }
        "Sphere" => around(&mut mesh, 96, 48, (8, 6), &|v| {
            let a = v * PI;
            (a.sin(), -a.cos(), a.sin(), -a.cos())
        }),
        "Torus" => {
            let (big, small) = (1.0, 0.4);
            mesh.surface_lined((96 * k, 32 * k), (8 * k, 4 * k), |u, v| {
                let (su, cu) = (u * TAU).sin_cos();
                let (sv, cv) = (v * TAU).sin_cos();
                let normal = [cv * cu, sv, cv * su];
                ([(big + small * cv) * cu, small * sv, (big + small * cv) * su], Some(normal))
            });
        }
        "Cylinder" => {
            around(&mut mesh, 96, 16, (12, 16), &|v| (1.0, v * 2.0 - 1.0, 1.0, 0.0));
            around(&mut mesh, 96, 8, (96, 8), &|v| (1.0 - v, 1.0, 0.0, 1.0));
            around(&mut mesh, 96, 8, (96, 8), &|v| (v, -1.0, 0.0, -1.0));
        }
        "Cone" => {
            // the side's normal leans up by the slope: radius 1 over height 2
            let slope = 0.5;
            around(&mut mesh, 96, 24, (12, 24), &|v| (v, 1.0 - v * 2.0, 1.0, slope));
            around(&mut mesh, 96, 8, (96, 8), &|v| (v, -1.0, 0.0, -1.0));
        }
        "Pyramid" => {
            let base = [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]];
            let tip = [0.0, 1.0, 0.0];
            mesh.face(base, 16 * k);
            for side in 0..4 {
                mesh.face([base[side], base[(side + 1) % 4], tip, tip], 16 * k);
            }
        }
        "Icosa" => {
            let t = (1.0 + 5f32.sqrt()) / 2.0;
            let points: [V3; 12] = [
                [-1.0, t, 0.0],
                [1.0, t, 0.0],
                [-1.0, -t, 0.0],
                [1.0, -t, 0.0],
                [0.0, -1.0, t],
                [0.0, 1.0, t],
                [0.0, -1.0, -t],
                [0.0, 1.0, -t],
                [t, 0.0, -1.0],
                [t, 0.0, 1.0],
                [-t, 0.0, -1.0],
                [-t, 0.0, 1.0],
            ];
            const FACES: [[usize; 3]; 20] = [
                [0, 11, 5],
                [0, 5, 1],
                [0, 1, 7],
                [0, 7, 10],
                [0, 10, 11],
                [1, 5, 9],
                [5, 11, 4],
                [11, 10, 2],
                [10, 7, 6],
                [7, 1, 8],
                [3, 9, 4],
                [3, 4, 2],
                [3, 2, 6],
                [3, 6, 8],
                [3, 8, 9],
                [4, 9, 5],
                [2, 4, 11],
                [6, 2, 10],
                [8, 6, 7],
                [9, 8, 1],
            ];
            for [a, b, c] in FACES {
                mesh.face([points[a], points[b], points[c], points[c]], 10 * k);
            }
        }
        "Plane" => mesh.face([[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], 48 * k),
        _ => return None,
    }
    Some(mesh.fitted())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scanned model's Wireframe is a net, whole lines with hardly a loose end; a hard-surface one
    /// keeps its feature edges (user, 2026-11-20: David's lines were scraps).
    #[test]
    fn scanned_models_get_a_net_and_hard_ones_their_edges() {
        for name in ["David", "Hand", "Skull"] {
            let model = crate::model::load_bundled(name, false).unwrap();
            let loose = model.mesh.loose_ends() / model.mesh.lines.len() as f32;
            // the net has none; the long feature runs over it a few (were 0.31 of David's, 0.82 of the Hand's)
            assert!(loose < MOST_LOOSE_ENDS, "{name}: {loose} of its segments end loose");
            assert!((500..10_000).contains(&model.mesh.lines.len()), "{name} has {} segments", model.mesh.lines.len());
        }
        let mut deck = crate::model::load_bundled("DJ deck", false).unwrap().mesh;
        // in any order: segments sharing a first end come in the map's order
        let sorted = |mesh: &Mesh| {
            let mut lines = mesh.lines.clone();
            lines.sort_by(|x, y| x.partial_cmp(y).unwrap());
            lines
        };
        let kept = sorted(&deck);
        deck.feature_lines();
        assert_eq!(kept, sorted(&deck), "the DJ deck keeps its feature edges");
    }

    /// Explode's shards fly as far as before on every common shape but the Plane at its own grid
    /// (`COARSE_FACE_SIZE`), and less on a finer mesh: the Cube at ×4, the bundled Skull.
    #[test]
    fn the_common_shapes_break_as_before() {
        let still = [crate::model::IDENTITY];
        for name in crate::SHAPES.into_iter().filter(|name| *name != "Plane") {
            assert_eq!(shape(name, 0).unwrap().shard_reach(&still), 1.0, "{name}");
        }
        assert!(shape("Cube", 3).unwrap().shard_reach(&still) < 0.4);
        let skull = crate::model::load_bundled("Skull", false).unwrap();
        let reach = skull.mesh.shard_reach(&skull.matrices(None, 0.0));
        assert!(reach < 0.5, "the Skull's shards reach {reach}");
    }

    /// Every common shape is made, fits the unit ball touching it, and has unit normals; the
    /// curved ones are fine enough for a deformer.
    /// Shared corners draw the same triangles: each index finds the vertex it stands for, alike but
    /// for the centre, and a smooth Sphere keeps far fewer vertices than three a triangle.
    #[test]
    fn shared_corners_draw_the_same_triangles() {
        for name in ["Sphere", "Cube", "Torus"] {
            let bytes = shape(name, 0).unwrap().take_bytes();
            let size = VERTEX_FLOATS * 4;
            let vertices = bytes.faces.len() / size;
            assert_eq!(bytes.indices.len() / 4, vertices, "{name}: an index a vertex");
            for (at, index) in bytes.indices.as_chunks::<4>().0.iter().enumerate() {
                let index = u32::from_ne_bytes(*index) as usize;
                let (face, corner) = (&bytes.faces[at * size..][..size], &bytes.corners[index * size..][..size]);
                assert_eq!(face[..CENTRE_AT * 4], corner[..CENTRE_AT * 4], "{name} vertex {at}");
                assert_eq!(face[(CENTRE_AT + 3) * 4..], corner[(CENTRE_AT + 3) * 4..], "{name} vertex {at}");
            }
            if name == "Sphere" {
                assert!(bytes.corners.len() * 4 < bytes.faces.len(), "{name}: {} of {vertices}", bytes.corners.len() / size);
            }
        }
    }

    #[test]
    fn every_shape_fits_the_unit_ball() {
        for name in crate::SHAPES {
            let mesh = shape(name, 0).unwrap_or_else(|| panic!("{name} is made"));
            let floats = mesh.floats();
            assert_eq!(floats.len(), mesh.vertex_count() as usize * VERTEX_FLOATS);
            let reach = floats.chunks(VERTEX_FLOATS).map(|v| length([v[0], v[1], v[2]])).fold(0.0, f32::max);
            assert!((reach - 1.0).abs() < 1e-4, "{name} reaches {reach}");
            assert!(floats.chunks(VERTEX_FLOATS).all(|v| (length([v[3], v[4], v[5]]) - 1.0).abs() < 1e-3), "{name}'s normals");
            assert!(mesh.vertex_count() >= 3 * 1000, "{name} has {} vertices", mesh.vertex_count());
            assert!((24..20_000).contains(&mesh.lines.len()), "{name} has {} line segments", mesh.lines.len());
        }
        assert!(shape("Teapot", 0).is_none());
    }

    /// Subdivision makes every common shape's grid finer (about four times the triangles at 1, poles fold a few),
    /// still fitted, with its lines where they were: the same total length.
    #[test]
    fn subdivision_makes_the_grid_finer_and_keeps_the_lines() {
        let line_length = |mesh: &Mesh| mesh.lines.iter().map(|(a, b)| length(sub(*b, *a))).sum::<f32>();
        for name in crate::SHAPES {
            let (plain, finer) = (shape(name, 0).unwrap(), shape(name, 1).unwrap());
            let ratio = finer.vertex_count() as f32 / plain.vertex_count() as f32;
            assert!((3.5..=4.1).contains(&ratio), "{name}: {ratio} times the triangles");
            assert!((line_length(&finer) / line_length(&plain) - 1.0).abs() < 0.01, "{name}'s lines moved");
        }
    }

    /// A line's distance runs on across its segments: a Sphere's circles go a long way round, a Cube's
    /// edges stop at the corners, and each segment spans its own length.
    #[test]
    fn line_distances_run_along_whole_lines() {
        let span = |name: &str| {
            let mesh = shape(name, 0).unwrap();
            let distances = mesh.line_distances();
            for ((a, b), (at_a, at_b)) in mesh.lines.iter().zip(&distances) {
                assert!(((at_b - at_a).abs() - length(sub(*b, *a))).abs() < 1e-4, "{name}");
            }
            distances.iter().flat_map(|(a, b)| [a.abs(), b.abs()]).fold(0.0, f32::max)
        };
        assert!(span("Sphere") > 3.0, "a Sphere's circle: {}", span("Sphere"));
        assert!(span("Cube") < 1.2, "a Cube's edge, 1.15 long: {}", span("Cube"));
    }
}
