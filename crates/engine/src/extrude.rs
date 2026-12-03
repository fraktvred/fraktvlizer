//! 3D text and extruded SVG (user, 2026-11-19): outlines made solid. Each filled shape gets a front
//! and a back cap (filled by `lyon_tessellation`, so holes stay holes), sides along its outlines,
//! and with a Bevel a 45° edge between the two, cut in from the outline so the shape keeps its size.
//! One solid, however many shapes a file has. Built on the "model" thread like a model file, at a
//! thickness of 1 (z ±0.5); Depth scales it on the GPU (`three/draw.rs`), so only Bevel, Spacing, the
//! words, the font or the file build it again.

use crate::mesh::Mesh;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers, math::point, path::Path};

/// A closed outline, its points in order, no point repeated at the end.
type Contour = Vec<[f32; 2]>;

/// A filled shape: its outlines and how they fill.
struct Filled {
    contours: Vec<Contour>,
    even_odd: bool,
}

/// The bundled fonts 3D text may use, by the name the picker shows (user, 2026-11-19), each with
/// its file; a font file of the show folder is named by its path instead. All SIL OFL 1.1, their
/// licences beside them in `crates/ui/fonts`.
/// In `text::Font::ALL`'s order, so both pickers read alike (tested).
pub const FONTS: [&str; 14] = [
    "Russo One",
    "Inter",
    "Geist Mono",
    "Anton",
    "Bebas Neue",
    "Archivo Black",
    "Unbounded Black",
    "Syne ExtraBold",
    "Orbitron Black",
    "Audiowide",
    "Monoton",
    "Press Start 2P",
    "Playfair Display Black",
    "UnifrakturCook",
];

/// The Text source's font of that name: both draw the same bundled files.
fn bundled(name: &str) -> Option<crate::text::Font> {
    crate::text::Font::ALL.into_iter().find(|font| font.name() == name)
}

/// Segments a curve is cut into.
const CURVE_STEPS: usize = 8;

fn signed_area(contour: &Contour) -> f32 {
    let n = contour.len();
    (0..n).map(|i| contour[i][0] * contour[(i + 1) % n][1] - contour[(i + 1) % n][0] * contour[i][1]).sum::<f32>() * 0.5
}

fn perimeter(contour: &Contour) -> f32 {
    let n = contour.len();
    (0..n).map(|i| (contour[(i + 1) % n][0] - contour[i][0]).hypot(contour[(i + 1) % n][1] - contour[i][1])).sum()
}

/// Collects outlines from curves: a point that is not where the last one ended starts another.
#[derive(Default)]
struct Outliner {
    contours: Vec<Contour>,
    current: Contour,
}

impl Outliner {
    fn start(&mut self, at: [f32; 2]) {
        self.close();
        self.current.push(at);
    }
    fn line(&mut self, to: [f32; 2]) {
        if self.current.last() != Some(&to) {
            self.current.push(to);
        }
    }
    fn quad(&mut self, control: [f32; 2], to: [f32; 2]) {
        let from = *self.current.last().unwrap_or(&control);
        for step in 1..=CURVE_STEPS {
            let t = step as f32 / CURVE_STEPS as f32;
            let s = 1.0 - t;
            self.line(std::array::from_fn(|k| s * s * from[k] + 2.0 * s * t * control[k] + t * t * to[k]));
        }
    }
    fn cubic(&mut self, a: [f32; 2], b: [f32; 2], to: [f32; 2]) {
        let from = *self.current.last().unwrap_or(&a);
        for step in 1..=CURVE_STEPS {
            let t = step as f32 / CURVE_STEPS as f32;
            let s = 1.0 - t;
            self.line(std::array::from_fn(|k| s * s * s * from[k] + 3.0 * s * s * t * a[k] + 3.0 * s * t * t * b[k] + t * t * t * to[k]));
        }
    }
    fn close(&mut self) {
        let mut contour = std::mem::take(&mut self.current);
        if contour.len() > 1 && contour.first() == contour.last() {
            contour.pop();
        }
        if contour.len() >= 3 && signed_area(&contour).abs() > 1e-9 {
            self.contours.push(contour);
        }
    }
    fn done(mut self) -> Vec<Contour> {
        self.close();
        self.contours
    }
}

/// `words` in `font` (a bundled name or a font file's path), lines centred, a letter `spacing` em
/// further apart: the shapes, one per letter, in em.
fn text_shapes(words: &str, font: &str, spacing: f32) -> Result<Vec<Filled>, String> {
    use ab_glyph::{Font, VariableFont};
    let mut owned = match bundled(font) {
        Some(bundled) => ab_glyph::FontVec::try_from_vec(bundled.bytes().to_vec()),
        None => {
            ab_glyph::FontVec::try_from_vec(std::fs::read(font).map_err(|error| format!("The font {font} could not be read: {error}"))?)
        }
    }
    .map_err(|_| format!("{font} is not a font file"))?;
    // a bundled variable font at its weight (Playfair Display at Black); a show's own variable font draws as its file says
    if let Some(weight) = bundled(font).and_then(|font| font.weight()) {
        assert!(owned.set_variation(b"wght", weight), "a bundled variable font has a weight axis");
    }
    let units = owned.units_per_em().unwrap_or(1000.0);
    let mut shapes = Vec::new();
    let lines: Vec<&str> = words.lines().collect();
    for (row, line) in lines.iter().enumerate() {
        let glyphs: Vec<ab_glyph::GlyphId> = line.chars().map(|c| owned.glyph_id(c)).collect();
        let advance = |at: usize| owned.h_advance_unscaled(glyphs[at]) / units + spacing;
        let width: f32 = (0..glyphs.len()).map(advance).sum::<f32>() - if glyphs.is_empty() { 0.0 } else { spacing };
        let mut x = -width * 0.5;
        let y = (lines.len() as f32 * 0.5 - row as f32 - 1.0) * 1.2;
        for (at, glyph) in glyphs.iter().enumerate() {
            if at > 0 {
                x += owned.kern_unscaled(glyphs[at - 1], *glyph) / units;
            }
            if let Some(outline) = owned.outline(*glyph) {
                let mut outliner = Outliner::default();
                let place = |p: ab_glyph::Point| [x + p.x / units, y + p.y / units];
                for curve in &outline.curves {
                    let (from, to) = match curve {
                        ab_glyph::OutlineCurve::Line(a, b) => (*a, *b),
                        ab_glyph::OutlineCurve::Quad(a, _, b) => (*a, *b),
                        ab_glyph::OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
                    };
                    if outliner.current.last() != Some(&place(from)) {
                        outliner.start(place(from));
                    }
                    match curve {
                        ab_glyph::OutlineCurve::Line(_, _) => outliner.line(place(to)),
                        ab_glyph::OutlineCurve::Quad(_, c, _) => outliner.quad(place(*c), place(to)),
                        ab_glyph::OutlineCurve::Cubic(_, a, b, _) => outliner.cubic(place(*a), place(*b), place(to)),
                    }
                }
                let contours = outliner.done();
                if !contours.is_empty() {
                    shapes.push(Filled { contours, even_odd: false });
                }
            }
            x += advance(at);
        }
    }
    if shapes.is_empty() {
        return Err("No letter to draw".into());
    }
    Ok(shapes)
}

/// The filled shapes of the SVG file at `path`, outlines (strokes) made thin fills, y up.
/// The Fraktvred logo, an SVG that comes with the app: an `Svg` body whose path is this name reads
/// the bundled file instead of the disk, as a bundled font's name does.
pub const LOGO: &str = "Fraktvred logo";

fn svg_shapes(path: &str) -> Result<Vec<Filled>, String> {
    let bytes = if path == LOGO {
        include_bytes!("../models/Fraktvred.svg").to_vec()
    } else {
        std::fs::read(path).map_err(|error| format!("Could not read it: {error}"))?
    };
    let tree = usvg::Tree::from_data(&bytes, &usvg::Options::default()).map_err(|error| format!("Not an SVG file: {error}"))?;
    let mut shapes = Vec::new();
    fn walk(group: &usvg::Group, shapes: &mut Vec<Filled>) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => walk(group, shapes),
                usvg::Node::Path(path) => {
                    let Some(placed) = path.data().clone().transform(path.abs_transform()) else { continue };
                    if let Some(fill) = path.fill() {
                        shapes.push(Filled { contours: contours_of(&placed), even_odd: fill.rule() == usvg::FillRule::EvenOdd });
                    } else if let Some(stroke) = path.stroke() {
                        let width = stroke.width().get() * path.abs_transform().get_scale().0.max(1e-3);
                        let outline = usvg::tiny_skia_path::Stroke { width, ..Default::default() };
                        if let Some(stroked) = placed.stroke(&outline, 1.0) {
                            shapes.push(Filled { contours: contours_of(&stroked), even_odd: false });
                        }
                    }
                }
                _ => {}
            }
        }
    }
    fn contours_of(path: &usvg::tiny_skia_path::Path) -> Vec<Contour> {
        use usvg::tiny_skia_path::PathSegment;
        let mut outliner = Outliner::default();
        // SVG's y points down
        let p = |point: usvg::tiny_skia_path::Point| [point.x, -point.y];
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(a) => outliner.start(p(a)),
                PathSegment::LineTo(a) => outliner.line(p(a)),
                PathSegment::QuadTo(c, a) => outliner.quad(p(c), p(a)),
                PathSegment::CubicTo(c1, c2, a) => outliner.cubic(p(c1), p(c2), p(a)),
                PathSegment::Close => outliner.close(),
            }
        }
        outliner.done()
    }
    walk(tree.root(), &mut shapes);
    shapes.retain(|shape| !shape.contours.is_empty());
    if shapes.is_empty() {
        return Err("There is no filled shape or outline in it".into());
    }
    Ok(shapes)
}

/// `contour` moved `by` towards its filled side at every point (`left`: the fill is on its left),
/// mitred at the corners, a sharp corner's mitre held to three times `by`.
fn inset(contour: &Contour, by: f32, left: bool) -> Contour {
    let n = contour.len();
    let normal = |a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy).max(1e-9);
        if left { [-dy / length, dx / length] } else { [dy / length, -dx / length] }
    };
    (0..n)
        .map(|i| {
            let (before, here, after) = (contour[(i + n - 1) % n], contour[i], contour[(i + 1) % n]);
            let (a, b) = (normal(before, here), normal(here, after));
            let sum = [a[0] + b[0], a[1] + b[1]];
            let length = sum[0].hypot(sum[1]).max(1e-9);
            let mitre = [sum[0] / length, sum[1] / length];
            let stretch = (1.0 / (mitre[0] * a[0] + mitre[1] * a[1]).max(1.0 / 3.0)).min(3.0);
            [here[0] + mitre[0] * by * stretch, here[1] + mitre[1] * by * stretch]
        })
        .collect()
}

/// Fill `contours` at height `z` into `mesh`, facing `+z` or `-z`.
fn cap(mesh: &mut Mesh, contours: &[Contour], even_odd: bool, z: f32) {
    let mut builder = Path::builder();
    for contour in contours {
        builder.begin(point(contour[0][0], contour[0][1]));
        for p in &contour[1..] {
            builder.line_to(point(p[0], p[1]));
        }
        builder.end(true);
    }
    let path = builder.build();
    let mut geometry: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let rule = if even_odd { FillRule::EvenOdd } else { FillRule::NonZero };
    let filled = FillTessellator::new().tessellate_path(
        &path,
        &FillOptions::default().with_fill_rule(rule).with_tolerance(1e-4),
        &mut BuffersBuilder::new(&mut geometry, |vertex: FillVertex| vertex.position().to_array()),
    );
    if filled.is_err() {
        return;
    }
    let positions: Vec<[f32; 3]> = geometry.vertices.iter().map(|p| [p[0], p[1], z]).collect();
    let normals = vec![[0.0, 0.0, z.signum()]; positions.len()];
    mesh.add_indexed((&positions, Some(&normals), None), &geometry.indices, 0, crate::mesh::UNPAINTED);
}

/// A band of quads between two outlines of the same points (`a` at `za`, `b` at `zb`), each corner's
/// normal its outward side times `tilt.0` plus `tilt.1` of `+z` (`a`'s, then `b`'s), smoothed where the
/// outline bends gently.
fn band(mesh: &mut Mesh, (a, za): (&Contour, f32), (b, zb): (&Contour, f32), left: bool, tilt: [(f32, f32); 2]) {
    let n = a.len();
    let side = |i: usize| {
        let (p, q) = (a[i], a[(i + 1) % n]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let length = dx.hypot(dy).max(1e-9);
        // outward: away from the fill
        if left { [dy / length, -dx / length] } else { [-dy / length, dx / length] }
    };
    let tilted = |out: [f32; 2], (side, up): (f32, f32)| {
        let norm = side.hypot(up).max(1e-9);
        [out[0] * side / norm, out[1] * side / norm, up / norm]
    };
    // a corner's normal for segment `i` at its end `end`: the average with the neighbour where they turn under 40°
    let smooth = 40f32.to_radians().cos();
    let corner = |i: usize, end: usize, tilt: (f32, f32)| {
        let own = side(i);
        let other = if end == 0 { side((i + n - 1) % n) } else { side((i + 1) % n) };
        if own[0] * other[0] + own[1] * other[1] > smooth {
            let sum = [own[0] + other[0], own[1] + other[1]];
            let length = sum[0].hypot(sum[1]).max(1e-9);
            tilted([sum[0] / length, sum[1] / length], tilt)
        } else {
            tilted(own, tilt)
        }
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let (a0, a1, b0, b1) = (corner(i, 0, tilt[0]), corner(i, 1, tilt[0]), corner(i, 0, tilt[1]), corner(i, 1, tilt[1]));
        let quad = [([a[i][0], a[i][1], za], a0), ([a[j][0], a[j][1], za], a1), ([b[j][0], b[j][1], zb], b1), ([b[i][0], b[i][1], zb], b0)];
        let positions: Vec<[f32; 3]> = quad.iter().map(|(p, _)| *p).collect();
        let normals: Vec<[f32; 3]> = quad.iter().map(|(_, n)| *n).collect();
        mesh.add_indexed((&positions, Some(&normals), None), &[0, 1, 2, 0, 2, 3], 0, crate::mesh::UNPAINTED);
    }
}

/// Steps of a bevel's quarter round: enough that its light runs smoothly from the face into the side.
const BEVEL_STEPS: usize = 5;

/// Wireframe's lines of one outline (user, 2026-11-20: the logo's Wireframe was a few specks): the
/// outline round the front and round the back of its side (`front`, `back`), and a line along the side
/// at each corner sharper than `band` smooths (40°). Feature edges found from the faces missed them:
/// a bevel's quarter round turns in steps of 18°, under the 30° a feature edge needs, so a bevelled
/// solid had none but a few sharp corners.
fn outline_lines(mesh: &mut Mesh, contour: &Contour, front: f32, back: f32) {
    let n = contour.len();
    let smooth = 40f32.to_radians().cos();
    for i in 0..n {
        let (before, here, after) = (contour[(i + n - 1) % n], contour[i], contour[(i + 1) % n]);
        for z in [front, back] {
            mesh.segment([here[0], here[1], z], [after[0], after[1], z]);
        }
        let way = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx.hypot(dy).max(1e-9);
            [dx / length, dy / length]
        };
        let (into, out) = (way(before, here), way(here, after));
        if into[0] * out[0] + into[1] * out[1] < smooth {
            mesh.segment([here[0], here[1], front], [here[0], here[1], back]);
        }
    }
}

/// `shapes` made one solid of thickness 1 with a rounded bevel `bevel` deep (in the shapes' units),
/// each shape's held to a quarter of its own stroke so letters never close up (twice its area over its
/// outline's length, a stroke's mean width): a logo's small marks no longer flatten its big shapes.
fn solid(shapes: &[Filled], bevel: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for shape in shapes {
        let area: f32 = shape.contours.iter().map(signed_area).sum::<f32>().abs();
        let length: f32 = shape.contours.iter().map(perimeter).sum();
        // a quarter of the stroke at most: wider, the round reads as a pillow over the whole face
        let bevel = bevel.min(0.5 * area / length.max(1e-6)).clamp(0.0, 0.45);
        // the fill is on the left of the biggest outline's direction, and so of all of them (outlines and holes turn opposite ways)
        let biggest = shape.contours.iter().max_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs())).expect("not empty");
        let left = signed_area(biggest) > 0.0;
        let (front, back) = (0.5, -0.5);
        if bevel > 1e-4 {
            // a quarter round from the face (step 0: inset the whole bevel, facing +z) to the side
            // (the outline itself, facing out), each step's normal the round's own
            let turn = |step: usize| step as f32 / BEVEL_STEPS as f32 * std::f32::consts::FRAC_PI_2;
            for outer in &shape.contours {
                let rings: Vec<Contour> = (0..=BEVEL_STEPS).map(|step| inset(outer, bevel * (1.0 - turn(step).sin()), left)).collect();
                let drop = |step: usize| bevel * (1.0 - turn(step).cos());
                for step in 0..BEVEL_STEPS {
                    let (t0, t1) = (turn(step), turn(step + 1));
                    let up = [(t0.sin(), t0.cos()), (t1.sin(), t1.cos())];
                    let down = [(t1.sin(), -t1.cos()), (t0.sin(), -t0.cos())];
                    band(&mut mesh, (&rings[step], front - drop(step)), (&rings[step + 1], front - drop(step + 1)), left, up);
                    band(&mut mesh, (&rings[step + 1], back + drop(step + 1)), (&rings[step], back + drop(step)), left, down);
                }
                band(&mut mesh, (outer, front - bevel), (outer, back + bevel), left, [(1.0, 0.0); 2]);
                outline_lines(&mut mesh, outer, front - bevel, back + bevel);
            }
            let inner: Vec<Contour> = shape.contours.iter().map(|contour| inset(contour, bevel, left)).collect();
            cap(&mut mesh, &inner, shape.even_odd, front);
            cap(&mut mesh, &inner, shape.even_odd, back);
        } else {
            cap(&mut mesh, &shape.contours, shape.even_odd, front);
            cap(&mut mesh, &shape.contours, shape.even_odd, back);
            for outer in &shape.contours {
                band(&mut mesh, (outer, front), (outer, back), left, [(1.0, 0.0); 2]);
                outline_lines(&mut mesh, outer, front, back);
            }
        }
    }
    mesh
}

/// 3D text: `words` in `font`, `bevel` and `spacing` 0..1 (Bevel up to 0.08 em, Spacing up to half an em).
pub(crate) fn text(words: &str, font: &str, bevel: f32, spacing: f32) -> Result<Mesh, String> {
    let shapes = text_shapes(words, font, spacing.clamp(0.0, 1.0) * 0.5)?;
    Ok(solid(&shapes, bevel.clamp(0.0, 1.0) * 0.08))
}

/// An extruded SVG: the file's shapes scaled to 1 high, `bevel` 0..1 up to 0.03 of that: a rounded
/// edge, never more (user, 2026-11-19: wider read as bulging, all the more as Depth flattens the round).
pub(crate) fn svg(path: &str, bevel: f32) -> Result<Mesh, String> {
    let mut shapes = svg_shapes(path)?;
    let (low, high) = shapes
        .iter()
        .flat_map(|shape| shape.contours.iter().flatten())
        .fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[1]), high.max(p[1])));
    let size = (high - low).max(1e-6);
    for p in shapes.iter_mut().flat_map(|shape| shape.contours.iter_mut().flatten()) {
        *p = [p[0] / size, p[1] / size];
    }
    Ok(solid(&shapes, bevel.clamp(0.0, 1.0) * 0.03))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled font makes a word; a font that is no file says so; an SVG ring keeps its hole.
    #[test]
    fn words_and_svgs_become_solids() {
        for font in FONTS {
            let mesh = text("Fraktvred", font, 0.3, 0.1).unwrap_or_else(|error| panic!("{font}: {error}"));
            assert!(mesh.vertex_count() > 300, "{font}");
        }
        assert!(text("a", "/no/such/font.ttf", 0.0, 0.0).is_err());
        let dir = std::env::temp_dir().join(format!("fraktvlizer-svg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ring = dir.join("ring.svg");
        std::fs::write(&ring, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill-rule="evenodd" d="M10 10H90V90H10Z M30 30H70V70H30Z"/></svg>"#).unwrap();
        let shapes = svg_shapes(&ring.to_string_lossy()).unwrap();
        assert_eq!(shapes[0].contours.len(), 2, "the hole is an outline of its own");
        let mesh = svg(&ring.to_string_lossy(), 0.0).unwrap();
        // two caps of a square ring (8 triangles each) and its 8 side quads
        assert_eq!(mesh.vertex_count(), (8 + 8 + 16) * 3);
        assert!(svg(&dir.join("gone.svg").to_string_lossy(), 0.0).is_err());
        assert!(svg(LOGO, 0.1).unwrap().vertex_count() > 300, "the bundled logo builds");
        // Wireframe draws the outlines front and back and the side at each corner, bevelled or not (user,
        // 2026-11-20: a bevelled logo had a few specks): the square ring's 8 sides twice, its 8 corners
        for bevel in [0.0, 0.5] {
            assert_eq!(svg(&ring.to_string_lossy(), bevel).unwrap().line_vertex_count(), (16 + 8) * 6, "bevel {bevel}");
        }
        assert!(svg(LOGO, 0.1).unwrap().line_vertex_count() > 300 * 6, "the logo's outlines are lines");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
