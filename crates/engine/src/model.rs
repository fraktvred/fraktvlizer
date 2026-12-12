//! 3D sources from files: glTF 2.0 (`.glb`, `.gltf`) and Wavefront `.obj` (user, 2026-11-19; FBX
//! later). Read on a thread of its own (`Engine::object_step` asks, the "model" thread reads), never
//! in an output frame. Its materials' base colours (factor and image) come with it as each
//! triangle's paint (`mesh::Paint`), shown by the object's Texture (user, 2026-11-20; before that
//! models were drawn white); every other map (normal, metal, roughness, occlusion) is ignored.
//!
//! A model keeps its meshes in their nodes' own space, each vertex naming its node's slot; each
//! frame the slots' matrices (`Model::matrices`) place them: the node's place in the hierarchy at
//! the Clip child's time (rigid motion only), then `fit`, which centres the whole at rest and
//! scales it into the unit ball every preset works in. A file with bones imports as a still pose.
//! With `own_pivot` (`Object::own_pivot`) the file's origin stays the middle instead of its
//! bounds' centre, so Spin and the other turns go round the pivot it was made with.

use crate::mesh::{IMAGE_SIZE, MOST_IMAGES, Mesh, Paint, UNPAINTED};
use std::path::Path;

/// How glossy a material of glTF `roughness` is: none from 0.6 up (most files' plain materials stay
/// matt), a mirror at 0. Guess, untried by the user.
fn gloss(roughness: f32) -> f32 {
    (1.0 - roughness / 0.6).clamp(0.0, 1.0)
}

/// An image file's bytes as one `IMAGE_SIZE` square RGBA layer (sRGB, as files hold it) with its mip
/// levels after it (`mips::with_levels`, made here on the "model" thread), or None if it is no image
/// the `image` crate reads (png, jpeg).
fn image_layer(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let mut level0 = image::imageops::resize(&image, IMAGE_SIZE, IMAGE_SIZE, image::imageops::FilterType::Triangle).into_raw();
    // drawn solid, the shader reads only colour: an image's alpha must not weigh its smaller levels
    level0.as_chunks_mut::<4>().0.iter_mut().for_each(|texel| texel[3] = 255);
    Some(crate::mips::with_levels(level0, (IMAGE_SIZE, IMAGE_SIZE), true))
}

/// The images a model's materials use, each read once: by its key in the file, its layer in
/// `Mesh::images`, or -1 where it could not be read or `MOST_IMAGES` are taken.
#[derive(Default)]
struct Layers(std::collections::HashMap<String, f32>);

impl Layers {
    fn layer(&mut self, mesh: &mut Mesh, key: String, bytes: impl FnOnce() -> Option<Vec<u8>>) -> f32 {
        *self.0.entry(key).or_insert_with(|| {
            if mesh.images.len() >= MOST_IMAGES {
                return -1.0;
            }
            match bytes().as_deref().and_then(image_layer) {
                Some(layer) => {
                    mesh.images.push(layer);
                    (mesh.images.len() - 1) as f32
                }
                None => -1.0,
            }
        })
    }
}

/// Nodes with a mesh that can each move by themselves. shortcut: a model with more has every node
/// baked where it rests (no animation); a uniform array of more matrices if a file needs it.
pub const MOST_NODES: usize = 16;

pub(crate) type Mat = [f32; 16];

pub(crate) const IDENTITY: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Column-major, as WGSL's `mat4x4f` reads them.
pub(crate) fn multiply(a: &Mat, b: &Mat) -> Mat {
    let mut out = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum();
        }
    }
    out
}

fn apply(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row])
}

/// Translation, rotation (a quaternion x, y, z, w) and scale as one matrix.
fn compose(t: [f32; 3], r: [f32; 4], s: [f32; 3]) -> Mat {
    let [x, y, z, w] = r;
    let rotation = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    let mut m = IDENTITY;
    for column in 0..3 {
        for row in 0..3 {
            m[column * 4 + row] = rotation[column * 3 + row] * s[column];
        }
    }
    (m[12], m[13], m[14]) = (t[0], t[1], t[2]);
    m
}

/// What the UI says about a model file once it is read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelInfo {
    /// The names of its animations (Clip children play them).
    pub clips: Vec<String>,
    /// It has bones: imported as a still pose, its animation not played yet.
    pub bones: bool,
    pub triangles: usize,
}

/// One node of the hierarchy: its parent, its resting place, and its slot if it carries a mesh.
struct Node {
    parent: Option<usize>,
    rest: ([f32; 3], [f32; 4], [f32; 3]),
}

/// Keyframes of one property of one node.
struct Channel {
    node: usize,
    times: Vec<f32>,
    values: Vec<[f32; 4]>,
    /// Which part of the node it moves: 0 translation, 1 rotation, 2 scale.
    what: u8,
    step: bool,
}

struct Animation {
    name: String,
    duration: f32,
    channels: Vec<Channel>,
}

pub(crate) struct Model {
    pub(crate) mesh: Mesh,
    nodes: Vec<Node>,
    /// The node of each slot, in slot order.
    slots: Vec<usize>,
    animations: Vec<Animation>,
    /// Centres and scales the rest pose into the unit ball.
    fit: Mat,
    pub(crate) info: ModelInfo,
}

/// Who made a bundled object and on what terms: what Settings › About lists (and
/// `models/CREDITS.md` repeats; a test keeps the two alike).
#[derive(Clone, Copy, Debug)]
pub struct Credit {
    /// The work's own title, as its source names it.
    pub title: &'static str,
    pub author: &'static str,
    pub licence: &'static str,
    pub source: &'static str,
}

/// A model bundled with the app (`crates/engine/models/`, user 2026-11-20): a 3D source anyone can
/// make from the 3D tab's Objects, drawn from these bytes (glb) as a file is.
pub struct BundledModel {
    pub name: &'static str,
    /// For people (the Info View).
    pub about: &'static str,
    pub credit: Credit,
    bytes: &'static [u8],
}

macro_rules! bundled {
    ($name:literal, $about:literal, $title:literal, $author:literal, $licence:literal, $source:literal) => {
        BundledModel {
            name: $name,
            about: $about,
            credit: Credit { title: $title, author: $author, licence: $licence, source: $source },
            bytes: include_bytes!(concat!("../models/", $name, ".glb")),
        }
    };
}

/// The bundled objects, in the 3D tab's order. Shows name them by `name`: renaming one orphans saved
/// sources. Each file is reduced, keeping only base colours (`models/CREDITS.md` says how).
pub const BUNDLED: [BundledModel; 8] = [
    bundled!(
        "Skull",
        "A human skull, white.",
        "ScatteringSkull",
        "Vladimir Petkovic",
        "CC0 1.0",
        "https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/ScatteringSkull"
    ),
    bundled!(
        "Hand",
        "An open hand raised, white.",
        "Open Hand Raised",
        "robcha",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/open-hand-raised-890a43932f5643e7864ff266db2d5fc2"
    ),
    bundled!(
        "Brain",
        "A human brain, low-poly, blue-grey.",
        "the brain",
        "veryfAtfr0G",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/the-brain-007847f9d2b5481a882d8996c0fd1847"
    ),
    bundled!(
        "Eye",
        "An eyeball with a blue iris and veins.",
        "Starlight eyeball",
        "ewa_podermanska",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/starlight-eyeball-blender-file-cd7630ef616248818439522399aa8d5c"
    ),
    bundled!(
        "David",
        "The head of Michelangelo's David, marble grey.",
        "Head Of Michelangelo's David, Optimised",
        "Thomas Flynn",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/head-of-michelangelos-david-optimised-d29af50360624e5e9b1855666475380d"
    ),
    bundled!(
        "Rose",
        "A red rose on its stem.",
        "Rose",
        "Heliona",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/rose-6281bf3703584323bb4d8326f1f1b59d"
    ),
    bundled!(
        "DJ deck",
        "A two-deck DJ controller, black.",
        "Pioneer DDJ-SB3",
        "Howie Duhzit",
        "CC BY 4.0",
        "https://sketchfab.com/3d-models/pioneer-ddj-sb3-ade0c945b1cd42f39463e0168d2dea5f"
    ),
    bundled!(
        "Sports car",
        "A red sports car.",
        "CarConcept",
        "Eric Chadwick, Darmstadt Graphics Group",
        "CC BY 4.0",
        "https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/CarConcept"
    ),
];

/// The bundled object `name`, read from its bytes; `own_pivot` as `load`'s.
pub(crate) fn load_bundled(name: &str, own_pivot: bool) -> Result<Model, String> {
    let bundled = BUNDLED.iter().find(|model| model.name == name).ok_or_else(|| format!("No object is called {name}"))?;
    load_gltf_bytes(bundled.bytes, None)?.finish(own_pivot)
}

/// What a `.fbx` dropped or picked is told (user, 2026-11-19: FBX later).
pub const FBX_REFUSED: &str = "Export it as glTF from your 3D program";

/// Whether `path` names a file a 3D source can be made from, by its extension.
pub fn is_model(path: &str) -> bool {
    let extension = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase());
    matches!(extension.as_deref(), Some("glb" | "gltf" | "obj"))
}

/// Read `path` and say what it holds (the UI's Import, on its own thread). An OBJ has no animations or
/// bones, so it is only parsed and counted, not built: the whole load of a scanned 1.3M-triangle OBJ
/// (wireframe lines, fitting) took over a second and a gigabyte for an answer of nothing (2026-12-11).
pub fn model_info(path: &str) -> Result<ModelInfo, String> {
    let path = Path::new(path);
    if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("obj")) {
        let options = tobj::LoadOptions { triangulate: true, ..Default::default() };
        let (models, _) = tobj::load_obj(path, &options).map_err(|error| format!("Not an OBJ file: {error}"))?;
        let triangles = models.iter().map(|part| part.mesh.indices.len() / 3).sum();
        if triangles == 0 {
            return Err("There is nothing to draw in it".into());
        }
        return Ok(ModelInfo { triangles, ..ModelInfo::default() });
    }
    load(path, false).map(|model| model.info)
}

/// The model in `path`, fitted round its bounds' centre, or with `own_pivot` round the file's origin.
pub(crate) fn load(path: &Path, own_pivot: bool) -> Result<Model, String> {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "glb" | "gltf" => load_gltf(path),
        "obj" => load_obj(path),
        "fbx" => Err(FBX_REFUSED.into()),
        _ => Err("Not a 3D file: .glb, .gltf or .obj".into()),
    }?
    .finish(own_pivot)
}

/// Plain base64, for a glTF's data URIs (the `gltf` crate's reading of them comes with an image decoder).
fn base64(text: &str) -> Result<Vec<u8>, String> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        bits = (bits << 6) | value(c).ok_or("The file's data is not base64")? as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Ok(out)
}

fn load_gltf(path: &Path) -> Result<Model, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("Could not read it: {error}"))?;
    load_gltf_bytes(&bytes, Some(path.parent().unwrap_or(Path::new("."))))
}

/// A glTF from its bytes; `folder` is where files it names lie (none for a bundled glb, which holds all).
fn load_gltf_bytes(bytes: &[u8], folder: Option<&Path>) -> Result<Model, String> {
    let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(bytes).map_err(|error| format!("Not a glTF file: {error}"))?;
    let folder = folder.unwrap_or(Path::new("."));
    let buffers: Vec<Vec<u8>> = document
        .buffers()
        .map(|buffer| match buffer.source() {
            gltf::buffer::Source::Bin => blob.clone().ok_or_else(|| "Its binary part is missing".to_string()),
            gltf::buffer::Source::Uri(uri) => match uri.split_once(";base64,") {
                Some((_, data)) => base64(data),
                None => std::fs::read(folder.join(uri)).map_err(|error| format!("Its {uri} could not be read: {error}")),
            },
        })
        .collect::<Result<_, _>>()?;
    let buffer = |b: gltf::Buffer| buffers.get(b.index()).map(Vec::as_slice);
    let image_bytes = |image: gltf::Image| match image.source() {
        gltf::image::Source::View { view, .. } => {
            buffers.get(view.buffer().index()).and_then(|data| data.get(view.offset()..view.offset() + view.length())).map(<[u8]>::to_vec)
        }
        gltf::image::Source::Uri { uri, .. } => match uri.split_once(";base64,") {
            Some((_, data)) => base64(data).ok(),
            None => std::fs::read(folder.join(uri.replace("%20", " "))).ok(),
        },
    };
    let mut layers = Layers::default();
    let nodes: Vec<Node> = {
        let mut parents = vec![None; document.nodes().count()];
        for node in document.nodes() {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        document.nodes().map(|node| Node { parent: parents[node.index()], rest: node.transform().decomposed() }).collect()
    };
    let bones = document.skins().count() > 0;
    // the nodes of the scene shown (the default, else the first, else all)
    let scene: Vec<usize> = {
        let roots: Vec<usize> = document.default_scene().or_else(|| document.scenes().next()).map_or_else(
            || (0..nodes.len()).filter(|n| nodes[*n].parent.is_none()).collect(),
            |scene| scene.nodes().map(|n| n.index()).collect(),
        );
        let mut all = Vec::new();
        let mut stack = roots;
        while let Some(at) = stack.pop() {
            all.push(at);
            stack.extend(document.nodes().nth(at).into_iter().flat_map(|node| node.children().map(|c| c.index())));
        }
        all
    };
    let carrying: Vec<gltf::Node> = document.nodes().filter(|node| node.mesh().is_some() && scene.contains(&node.index())).collect();
    let baked = carrying.len() > MOST_NODES;
    let mut model = Model {
        mesh: Mesh::default(),
        nodes,
        slots: if baked { vec![usize::MAX] } else { carrying.iter().map(|node| node.index()).collect() },
        animations: Vec::new(),
        fit: IDENTITY,
        info: ModelInfo { bones, ..ModelInfo::default() },
    };
    for (slot, node) in carrying.iter().enumerate() {
        let mesh = node.mesh().expect("filtered on it");
        // too many nodes: each where it rests, in one slot that never moves
        let rest = baked.then(|| model.world(node.index(), None));
        for primitive in mesh.primitives().filter(|p| p.mode() == gltf::mesh::Mode::Triangles) {
            let reader = primitive.reader(buffer);
            let Some(positions) = reader.read_positions() else { continue };
            let mut positions: Vec<[f32; 3]> = positions.collect();
            if let Some(rest) = &rest {
                positions.iter_mut().for_each(|p| *p = apply(rest, *p));
            }
            let indices: Vec<u32> = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(Iterator::collect).filter(|_| rest.is_none());
            // its material's base colour: the factor (linear), and its image where it has one
            let base = primitive.material().pbr_metallic_roughness();
            let [r, g, b, _] = base.base_color_factor();
            let (layer, uvs) = match base.base_color_texture() {
                Some(info) => {
                    let image = info.texture().source();
                    let layer = layers.layer(&mut model.mesh, format!("{}", image.index()), || image_bytes(image));
                    // KHR_texture_transform: offset, turn and scale of the coordinates (glTF's order: scale, turn, move)
                    let transform = info.texture_transform();
                    let set = transform.as_ref().and_then(|t| t.tex_coord()).unwrap_or(info.tex_coord());
                    let (offset, turn, scale) = transform.map_or(([0.0; 2], 0.0, [1.0; 2]), |t| (t.offset(), t.rotation(), t.scale()));
                    let (sin, cos) = turn.sin_cos();
                    let moved = |[u, v]: [f32; 2]| {
                        let (u, v) = (u * scale[0], v * scale[1]);
                        [offset[0] + cos * u + sin * v, offset[1] - sin * u + cos * v]
                    };
                    let uvs: Option<Vec<[f32; 2]>> = reader.read_tex_coords(set).map(|uvs| uvs.into_f32().map(moved).collect());
                    (layer, uvs)
                }
                None => (-1.0, None),
            };
            // a colour of its own and no image: every corner reads it alone
            let uvs = uvs.or_else(|| (layer < 0.0 && [r, g, b] != [1.0; 3]).then(|| vec![[0.0; 2]; positions.len()]));
            let node = if baked { 0 } else { slot as u32 };
            let look = Paint {
                layer,
                colour: [r, g, b],
                gloss: gloss(base.roughness_factor()),
                // glTF's default metal is 1, with roughness 1: a plain file would read as painted. Metal only
                // shows on a gloss (the shader multiplies them), so a matt material is no metal
                metal: if gloss(base.roughness_factor()) > 0.0 { base.metallic_factor().clamp(0.0, 1.0) } else { 0.0 },
                ..UNPAINTED
            };
            model.mesh.add_indexed((&positions, normals.as_deref(), uvs.as_deref()), &indices, node, look);
        }
    }
    for animation in document.animations() {
        let mut channels = Vec::new();
        for channel in animation.channels() {
            let reader = channel.reader(buffer);
            let (Some(times), Some(outputs)) = (reader.read_inputs(), reader.read_outputs()) else { continue };
            use gltf::animation::util::ReadOutputs;
            let (what, values): (u8, Vec<[f32; 4]>) = match outputs {
                ReadOutputs::Translations(t) => (0, t.map(|[x, y, z]| [x, y, z, 0.0]).collect()),
                ReadOutputs::Rotations(r) => (1, r.into_f32().collect()),
                ReadOutputs::Scales(s) => (2, s.map(|[x, y, z]| [x, y, z, 0.0]).collect()),
                ReadOutputs::MorphTargetWeights(_) => continue,
            };
            let times: Vec<f32> = times.collect();
            // a cubic spline keeps an in and an out tangent beside each value: the value is the middle one
            let cubic = channel.sampler().interpolation() == gltf::animation::Interpolation::CubicSpline;
            let values = if cubic { values.chunks(3).filter_map(|three| three.get(1).copied()).collect() } else { values };
            let step = channel.sampler().interpolation() == gltf::animation::Interpolation::Step;
            channels.push(Channel { node: channel.target().node().index(), times, values, what, step });
        }
        let duration = channels.iter().filter_map(|channel| channel.times.last()).fold(0.0, |a: f32, b| a.max(*b));
        let name = animation.name().map_or_else(|| format!("Clip {}", animation.index() + 1), str::to_string);
        model.animations.push(Animation { name, duration, channels });
    }
    // bones: a still pose, no clips to play
    if !bones {
        model.info.clips = model.animations.iter().map(|animation| animation.name.clone()).collect();
    } else {
        model.animations.clear();
    }
    Ok(model)
}

fn load_obj(path: &Path) -> Result<Model, String> {
    let options = tobj::LoadOptions { triangulate: true, single_index: true, ..Default::default() };
    let (models, materials) = tobj::load_obj(path, &options).map_err(|error| format!("Not an OBJ file: {error}"))?;
    // a missing or broken .mtl only loses the colours
    let materials = materials.unwrap_or_default();
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut layers = Layers::default();
    let mut model = Model {
        mesh: Mesh::default(),
        nodes: Vec::new(),
        slots: vec![usize::MAX],
        animations: Vec::new(),
        fit: IDENTITY,
        info: ModelInfo::default(),
    };
    for part in models {
        let positions: Vec<[f32; 3]> = part.mesh.positions.chunks(3).map(|p| [p[0], p[1], p[2]]).collect();
        let normals: Vec<[f32; 3]> = part.mesh.normals.chunks(3).map(|n| [n[0], n[1], n[2]]).collect();
        let normals = (normals.len() == positions.len()).then_some(&normals[..]);
        let material = part.mesh.material_id.and_then(|id| materials.get(id));
        let colour = material.and_then(|m| m.diffuse).map_or([1.0; 3], |kd| kd.map(|c| c.clamp(0.0, 1.0)));
        let layer = material
            .and_then(|m| m.diffuse_texture.clone())
            .map_or(-1.0, |file| layers.layer(&mut model.mesh, file.clone(), || std::fs::read(folder.join(file.replace('\\', "/"))).ok()));
        // OBJ counts v up from the bottom, as images do not
        let uvs: Vec<[f32; 2]> = part.mesh.texcoords.chunks(2).map(|t| [t[0], 1.0 - t[1]]).collect();
        let uvs = if uvs.len() == positions.len() { Some(uvs) } else { (colour != [1.0; 3]).then(|| vec![[0.0; 2]; positions.len()]) };
        let layer = if uvs.is_some() && part.mesh.texcoords.len() / 2 == positions.len() { layer } else { -1.0 };
        // shortcut: an OBJ is matt (its Ns ignored); read it if imported OBJs look dull
        model.mesh.add_indexed((&positions, normals, uvs.as_deref()), &part.mesh.indices, 0, Paint { layer, colour, ..UNPAINTED });
    }
    Ok(model)
}

impl Model {
    /// Fit it, check it has something to draw, and count its triangles. Centred on its bounds at rest, or
    /// with `own_pivot` on the file's origin, scaled either way so its farthest point is 1 from the middle.
    fn finish(mut self, own_pivot: bool) -> Result<Model, String> {
        if self.mesh.vertex_count() == 0 {
            return Err("There is nothing to draw in it".into());
        }
        let rest = self.matrices(None, 0.0);
        let (low, high) = self.mesh.bounds(&rest);
        let middle = if own_pivot { [0.0; 3] } else { std::array::from_fn::<f32, 3, _>(|k| (low[k] + high[k]) * 0.5) };
        let reach = self.mesh.reach(&rest, middle).max(1e-6);
        let mut fit = IDENTITY;
        (fit[0], fit[5], fit[10]) = (1.0 / reach, 1.0 / reach, 1.0 / reach);
        (fit[12], fit[13], fit[14]) = (-middle[0] / reach, -middle[1] / reach, -middle[2] / reach);
        self.fit = fit;
        let fitted = self.matrices(None, 0.0);
        self.mesh.model_lines(&fitted);
        self.info.triangles = self.mesh.vertex_count() as usize / 3;
        Ok(self)
    }

    /// The node `at`'s place in the world at `clip`'s time (an animation and seconds into it), or at rest.
    fn world(&self, at: usize, clip: Option<(&Animation, f32)>) -> Mat {
        let mut m = IDENTITY;
        let mut node = Some(at);
        while let Some(index) = node {
            m = multiply(&self.local(index, clip), &m);
            node = self.nodes[index].parent;
        }
        m
    }

    fn local(&self, index: usize, clip: Option<(&Animation, f32)>) -> Mat {
        let (mut t, mut r, mut s) = self.nodes[index].rest;
        for channel in clip.into_iter().flat_map(|(animation, _)| &animation.channels).filter(|channel| channel.node == index) {
            let value = channel.at(clip.map_or(0.0, |(_, time)| time));
            match channel.what {
                0 => t = [value[0], value[1], value[2]],
                1 => r = value,
                _ => s = [value[0], value[1], value[2]],
            }
        }
        compose(t, r, s)
    }

    /// Each slot's matrix this frame: `clip` is which animation and how far through one pass (0..1).
    pub(crate) fn matrices(&self, clip: Option<usize>, through: f32) -> Vec<Mat> {
        let playing = clip.and_then(|index| self.animations.get(index)).map(|animation| (animation, through * animation.duration));
        self.slots.iter().map(|&node| if node == usize::MAX { self.fit } else { multiply(&self.fit, &self.world(node, playing)) }).collect()
    }
}

impl Channel {
    /// The value at `time`, between the keyframes either side (rotations along the shorter way, normalised).
    fn at(&self, time: f32) -> [f32; 4] {
        let after = self.times.partition_point(|t| *t <= time);
        let (Some(first), Some(last)) = (self.values.first(), self.values.last()) else { return [0.0, 0.0, 0.0, 1.0] };
        if after == 0 {
            return *first;
        }
        if after >= self.times.len() || after >= self.values.len() {
            return *last;
        }
        let (a, b) = (self.values[after - 1], self.values[after]);
        if self.step {
            return a;
        }
        let span = (self.times[after] - self.times[after - 1]).max(1e-6);
        let f = ((time - self.times[after - 1]) / span).clamp(0.0, 1.0);
        if self.what == 1 {
            let flip = if a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
            let q: [f32; 4] = std::array::from_fn(|k| a[k] + (b[k] * flip - a[k]) * f);
            let length = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
            return q.map(|x| x / length);
        }
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
    }
}

/// A tiny glTF for tests (`tests/render/three.rs`): see `tests::tiny_gltf`.
mod tests_support {
    fn encode(bytes: &[u8]) -> String {
        const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
            for i in 0..4 {
                out.push(if i <= chunk.len() { TABLE[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
            }
        }
        out
    }

    /// A glTF of one square facing the camera whose material's base colour is an image of `rgb`
    /// (a 2 × 2 PNG, in the file as a data URI), times its factor (white).
    pub fn painted_gltf(rgb: [u8; 3]) -> String {
        let positions: [[f32; 3]; 4] = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let mut bytes: Vec<u8> = positions.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        bytes.extend(uvs.iter().flatten().flat_map(|f| f.to_le_bytes()));
        bytes.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
        let mut png = Vec::new();
        let image = image::RgbImage::from_fn(2, 2, |_, _| image::Rgb(rgb));
        image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("a PNG in memory");
        format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}}],"images":[{{"uri":"data:image/png;base64,{png}"}}],
"buffers":[{{"byteLength":{len},"uri":"data:application/octet-stream;base64,{data}"}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":32}},{{"buffer":0,"byteOffset":80,"byteLength":12}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"}},{{"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}}]}}"#,
            png = encode(&png),
            data = encode(&bytes),
            len = bytes.len()
        )
    }

    /// A glTF file of one cube-ish triangle pair on a node, written for tests: with `moving`, an
    /// animation slides the node along x over a second; with `bones`, a skin names the node.
    pub fn tiny_gltf(moving: bool, bones: bool) -> String {
        let positions: [[f32; 3]; 4] = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let times: [f32; 2] = [0.0, 1.0];
        let slides: [[f32; 3]; 2] = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
        let mut bytes: Vec<u8> = positions.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        bytes.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
        bytes.extend(times.iter().flat_map(|f| f.to_le_bytes()));
        bytes.extend(slides.iter().flatten().flat_map(|f| f.to_le_bytes()));
        let encoded = encode(&bytes);
        let animation = if moving {
            r#","animations":[{"name":"Slide","channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}],"samplers":[{"input":2,"output":3}]}]"#
        } else {
            ""
        };
        let skin = if bones { r#","skins":[{"joints":[0]}]"# } else { "" };
        format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
"buffers":[{{"byteLength":{len},"uri":"data:application/octet-stream;base64,{encoded}"}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":12}},{{"buffer":0,"byteOffset":60,"byteLength":8}},{{"buffer":0,"byteOffset":68,"byteLength":24}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5123,"count":6,"type":"SCALAR"}},{{"bufferView":2,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]}},{{"bufferView":3,"componentType":5126,"count":2,"type":"VEC3"}}]{animation}{skin}}}"#,
            len = bytes.len()
        )
    }
}

#[doc(hidden)]
pub fn test_gltf(moving: bool, bones: bool) -> String {
    tests_support::tiny_gltf(moving, bones)
}

#[doc(hidden)]
pub fn test_painted_gltf(rgb: [u8; 3]) -> String {
    tests_support::painted_gltf(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tests_support::{painted_gltf, tiny_gltf};

    /// A model's clips and bones are found; a clip moves its node; a broken, a missing and an FBX file are refused.
    #[test]
    fn models_are_read_and_refused() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-model-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path.to_string_lossy().into_owned()
        };
        let moving = write("slide.gltf", &tiny_gltf(true, false));
        let info = model_info(&moving).unwrap();
        assert_eq!((info.clips, info.bones, info.triangles), (vec!["Slide".to_string()], false, 2));
        let model = load(Path::new(&moving), false).unwrap();
        let (start, end) = (model.matrices(Some(0), 0.0)[0], model.matrices(Some(0), 1.0)[0]);
        assert!(end[12] - start[12] > 1.0, "the clip slides it: {} to {}", start[12], end[12]);
        // fitted at rest into the unit ball
        let corner = apply(&model.matrices(None, 0.0)[0], [1.0, 1.0, 0.0]);
        assert!((corner.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.0).abs() < 1e-4);
        let boned = model_info(&write("boned.gltf", &tiny_gltf(true, true))).unwrap();
        assert!(boned.bones && boned.clips.is_empty(), "bones: a still pose, no clips");
        assert!(model_info(&write("broken.gltf", "{ not a model")).unwrap_err().starts_with("Not a glTF file"));
        assert!(model_info(&dir.join("gone.glb").to_string_lossy()).is_err());
        assert_eq!(model_info(&write("thing.fbx", "")).unwrap_err(), FBX_REFUSED);
        let obj = write("square.obj", "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nf 1 2 3 4\n");
        assert_eq!(model_info(&obj).unwrap().triangles, 2);
        assert!(!load(Path::new(&obj), false).unwrap().mesh.painted(), "no materials: nothing for Texture to show");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A model off its origin is centred on its bounds, or with its own pivot keeps the file's origin in the
    /// middle, scaled so its farthest point is 1 from it.
    #[test]
    fn a_model_keeps_its_own_pivot_when_asked() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-pivot-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("corner.obj");
        std::fs::write(&path, "v 0 0 0\nv 2 0 0\nv 2 2 0\nv 0 2 0\nf 1 2 3 4\n").unwrap();
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let centred = load(&path, false).unwrap().matrices(None, 0.0)[0];
        assert!(near(apply(&centred, [0.0; 3]), [-half, -half, 0.0]), "{:?}", apply(&centred, [0.0; 3]));
        let pivoted = load(&path, true).unwrap().matrices(None, 0.0)[0];
        assert!(near(apply(&pivoted, [0.0; 3]), [0.0; 3]), "the file's origin stays the middle");
        assert!(near(apply(&pivoted, [2.0, 2.0, 0.0]), [half, half, 0.0]), "the farthest corner lands on the unit ball");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A glTF's base colour image becomes a layer of its mesh's images; an OBJ's .mtl colour and its
    /// image beside it do too, and a model without either stays unpainted.
    #[test]
    fn materials_become_paint() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-paint-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let gltf = load(&write("red.gltf", painted_gltf([255, 0, 0]).as_bytes()), false).unwrap();
        assert!(gltf.mesh.painted());
        assert_eq!(gltf.mesh.images.len(), 1);
        assert_eq!(&gltf.mesh.images[0][..4], &[255, 0, 0, 255], "the image, as large as every layer");
        // its mip levels follow, down to one red texel
        let layer = &gltf.mesh.images[0];
        assert_eq!(
            layer.len() as u32,
            (0..crate::mips::levels((IMAGE_SIZE, IMAGE_SIZE))).map(|l| 4 * (IMAGE_SIZE >> l).pow(2)).sum::<u32>()
        );
        assert_eq!(&layer[layer.len() - 4..], &[255, 0, 0, 255]);
        assert!(!load(&write("plain.gltf", tiny_gltf(false, false).as_bytes()), false).unwrap().mesh.painted());
        let mut png = Vec::new();
        image::RgbImage::from_fn(2, 2, |_, _| image::Rgb([0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        write("blue.png", &png);
        write("paint.mtl", b"newmtl a\nKd 0.5 1 1\nmap_Kd blue.png\n");
        let obj = "mtllib paint.mtl\nv -1 -1 0\nv 1 -1 0\nv 1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nusemtl a\nf 1/1 2/2 3/3\n";
        let obj = load(&write("painted.obj", obj.as_bytes()), false).unwrap();
        assert!(obj.mesh.painted());
        assert_eq!((obj.mesh.images.len(), &obj.mesh.images[0][..3]), (1, &[0, 0, 255][..]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
