//! What the engine keeps for 3D sources between frames (`Stage`), and the mesh each body asks for.

use super::*;

/// guess: how long frames must need fewer resolved pictures than are kept before the rest go (a
/// 4K one is 66 MB; the multisampled colour and depth, about 400 MB, go when none is needed). Longer
/// than a transition, so a count going up and down while clips fade in and out makes nothing anew.
const RELEASE_AFTER: f32 = 10.0;

/// How many resolved pictures to keep: the most a frame needed within the last `RELEASE_AFTER`
/// seconds of needing fewer.
#[derive(Default)]
pub(super) struct Kept {
    most: usize,
    /// When `most` was last needed.
    since: f32,
}

impl Kept {
    /// A frame at `now` (seconds) needs `needed`: how many to keep.
    pub(super) fn keep(&mut self, now: f32, needed: usize) -> usize {
        if needed >= self.most || now - self.since >= RELEASE_AFTER {
            (self.most, self.since) = (needed, now);
        }
        self.most
    }
}

/// The textures mesh passes draw into, at the engine's size: one multisampled colour and depth
/// shared by all, and a resolved picture per 3D clip of the frame.
pub(super) struct Targets {
    pub(super) size: (u32, u32),
    pub(super) colour: wgpu::TextureView,
    pub(super) depth: wgpu::TextureView,
    pub(super) resolved: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

/// One mesh pass waiting to be encoded.
pub(super) struct Draw {
    pub(super) mesh: String,
    /// The layer it draws for, whose cost it is (`lowering.rs`).
    pub(super) layer: Option<usize>,
    /// The pixels it draws, from the top left of its picture: all of it, or a lowered layer's
    /// smaller size (`lowering.rs`).
    pub(super) drawn: (u32, u32),
    pub(super) values: [f32; MESH_FLOATS],
    /// Instances: all the cloners' copies, twice that for Toon's outline.
    pub(super) copies: u32,
    /// What its surface draws: the faces, the lines (Wireframe) or the dots (Particles).
    pub(super) surface: Drawn,
    /// Of the dots, how many (Particles' Count, Points' corners).
    pub(super) dots: u32,
    /// Dots big enough to draw single-sampled, straight into the picture (`BIG_DOT`).
    pub(super) big: bool,
    /// Beads: whether the solid draws under them (Solid above 0).
    pub(super) solid: bool,
    /// Whether its faces draw from the shared corners (`Uploaded::shared`): nothing reads a face's
    /// centre (no row moving faces whole, no Toon outline).
    pub(super) shared: bool,
}

/// Which pass a surface draws with.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Drawn {
    Faces,
    Lines,
    Dots,
    /// Points: the dots pass on the mesh's corners.
    Corners,
    /// Hologram: the faces added up, seen through.
    Glass,
    /// Beads: the faces, then balls on the dots.
    Beads,
    /// Voxels: a cube on each dot's cell.
    Voxels,
}

impl Drawn {
    pub(super) fn of(surface: Option<&str>) -> Drawn {
        match surface {
            Some("Wireframe") => Drawn::Lines,
            Some("Particles") => Drawn::Dots,
            Some("Points") => Drawn::Corners,
            Some("Hologram" | "X-ray" | "Iridescent") => Drawn::Glass,
            Some("Beads") => Drawn::Beads,
            Some("Voxels") => Drawn::Voxels,
            _ => Drawn::Faces,
        }
    }

    pub(super) fn key(self) -> Key {
        match self {
            Drawn::Faces => Key::Mesh,
            Drawn::Lines => Key::Wire,
            Drawn::Dots | Drawn::Corners => Key::Dots,
            Drawn::Glass => Key::Glass,
            Drawn::Beads => Key::Beads,
            Drawn::Voxels => Key::Voxels,
        }
    }
}

/// A mesh on the GPU: its triangles and its lines (`mesh::Mesh`), each a buffer and a vertex count.
pub(super) struct Uploaded {
    pub(super) triangles: (wgpu::Buffer, u32),
    /// The same triangles with each corner once (`mesh::Bytes::corners`) and the index buffer that
    /// draws them; for a draw that reads no face centre (`Draw::shared`).
    pub(super) shared: (wgpu::Buffer, wgpu::Buffer),
    pub(super) lines: (wgpu::Buffer, u32),
    /// The dots (Particles, Points at a Density, Beads, Voxels), made the first time one draws it (4 MB a mesh),
    /// by whichever engine sharing it does (`shared.rs`).
    pub(super) dots: std::sync::OnceLock<wgpu::Buffer>,
    /// Points' corners and their count, made the first time a Points surface draws it.
    pub(super) corners: std::sync::OnceLock<(wgpu::Buffer, u32)>,
    /// The mesh on the CPU, for its dots.
    pub(super) mesh: mesh::Mesh,
    /// A model's nodes and animations, for its slots' matrices; None for a shape.
    pub(super) model: Option<crate::model::Model>,
    /// Its images (`paint_bind`); None for a mesh without any, which binds `Stage::white`.
    pub(super) paint: Option<wgpu::BindGroup>,
    /// Whether it has colours of its own (`mesh::Mesh::painted`), so Texture means something.
    pub(super) painted: bool,
    /// How far its shards fly (`mesh::Mesh::shard_reach`, `m.more.w`), measured once at its rest pose.
    pub(super) shards: f32,
}

/// A mesh's images as one texture array (each `mesh::IMAGE_SIZE` square, sRGB) and a repeating
/// sampler (texture coordinates past 0..1 tile, as glTF's default); with no images one white texel.
pub(super) fn paint_bind(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    images: &[Vec<u8>],
) -> wgpu::BindGroup {
    use wgpu::util::DeviceExt;
    let side = if images.is_empty() { 1 } else { mesh::IMAGE_SIZE };
    let white = [vec![255u8; 4]];
    let layers = if images.is_empty() { &white[..] } else { images };
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("mesh paint"),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers.len() as u32 },
            // each image layer carries its levels (`mips::with_levels`); the white texel is one level alone
            mip_level_count: crate::mips::levels((side, side)),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &layers.concat(),
    );
    let view =
        texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    let repeat = wgpu::AddressMode::Repeat;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("mesh paint"),
        address_mode_u: repeat,
        address_mode_v: repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mesh paint"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    })
}

/// A Spin's turn so far (in turns) and the beat it was last moved at.
pub(super) struct Spun {
    pub(super) turns: f64,
    pub(super) beat: f32,
}

/// A Tumble's turn so far, a quaternion (x, y, z, w), and the beat it was summed to.
pub(super) struct Tumbled {
    pub(super) pose: [f64; 4],
    pub(super) beat: f32,
}

/// What the engine keeps for 3D sources.
pub(crate) struct Stage {
    /// The show's objects, as the caller last set them (`Engine::set_objects`).
    pub(super) objects: Vec<Object>,
    /// Drawn in place of the show's object of its id while one clip's steps are made: the version a
    /// transition's picture going out shows, or a glide's object on its way (`Fade::objects`).
    pub(crate) stand_in: Option<Object>,
    /// The meshes this engine draws, by key; None for one that cannot be made. Built ones are shared with
    /// the other engines of the pipeline store (`shared.rs`).
    pub(super) meshes: HashMap<String, Option<std::sync::Arc<Uploaded>>>,
    /// The depth frame's serial whose cloud is uploaded under each depth camera's key (`ready_mesh`).
    pub(super) cloud_serials: HashMap<String, u64>,
    /// The mesh each object last drew, by its id: it plays on while the next one builds.
    pub(super) shown: HashMap<u32, String>,
    /// The mesh each object last asked for, by its id: the key of its body as drawn, with a
    /// modulated Shape at that frame's step, which `mesh_stale` compares with `shown`.
    pub(super) asked: HashMap<u32, String>,
    /// Each Spin's turn by the layer it draws on and the child's id (a picture's layer is its slot's),
    /// so a clip going out and one coming in of the same object turn on together. Summed, since its
    /// Amount and Every set its speed (no value scales time). shortcut: kept until 256 are, then
    /// started over; drop the ones not drawn if a show ever has that many.
    pub(super) spins: HashMap<(usize, u32), Spun>,
    /// Each Strobe's flashes, kept as `spins` are (by layer and child id), so its hold to 3 flashes a
    /// second counts across frames. shortcut: started over past 256, as `spins`.
    pub(super) strobes: HashMap<(usize, u32), crate::presets::Flashes>,
    /// Each Roll's landed pose, kept as `spins` are; only a cache (`presets::Rolled`).
    pub(super) rolls: HashMap<(usize, u32), crate::presets::Rolled>,
    /// Each Tumble's turn so far, kept as `spins` are: summed, since its axis wanders as it turns.
    pub(super) tumbles: HashMap<(usize, u32), Tumbled>,
    /// The triangles each object drew last, by its id: its mesh's times the copies its cloners make
    /// (`Engine::triangles`, the 3D tab's count). Started over past 256 ids, as pictures draw copies under ids of their own.
    pub(super) triangles: HashMap<u32, u32>,
    pub(super) draws: Vec<Draw>,
    /// The values of the mesh passes encoded and not yet submitted, written in one go by `take_encoder`.
    pub(super) bytes: Vec<u8>,
    pub(super) uniform: (wgpu::Buffer, wgpu::BindGroup),
    pub(super) stride: u64,
    pub(super) targets: Option<Targets>,
    /// How many of `targets`' resolved pictures stay.
    pub(super) kept: Kept,
    /// The source step's (`OBJECT_FRAGMENT`).
    pub(crate) pipeline: wgpu::RenderPipeline,
    /// `KEEP_FRAGMENT`'s, into `WORK_FORMAT`.
    pub(crate) keep: wgpu::RenderPipeline,
    /// `KEEP_FRAGMENT`'s into `PREVIEW_FORMAT`: `Step::Remember`, so the frames an effect keeps keep their
    /// alpha for a Post row on a 3D object (`effect_history`); a clip's read only their colour.
    pub(crate) remember: wgpu::RenderPipeline,
    /// The paint of every mesh without images of its own: one white layer.
    pub(super) white: wgpu::BindGroup,
    /// `pipelines::Layouts::paint_bind`, for each mesh's own.
    pub(super) paint_layout: wgpu::BindGroupLayout,
}

impl Stage {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, layouts: &pipelines::Layouts) -> Stage {
        let align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let stride = ((MESH_FLOATS * 4) as u64).div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh values"),
            size: stride * MOST_DRAWS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layouts.mesh_bind,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new((MESH_FLOATS * 4) as u64),
                }),
            }],
        });
        let source =
            pipeline(device, &layouts.source, &shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{OBJECT_FRAGMENT}")), WORK_FORMAT, None);
        let copy = shader(device, &format!("{VERTEX}{KEEP_FRAGMENT}"));
        let keep = pipeline(device, &layouts.blit, &copy, WORK_FORMAT, None);
        let remember = pipeline(device, &layouts.blit, &copy, crate::PREVIEW_FORMAT, None);
        Stage {
            remember,
            white: paint_bind(device, queue, &layouts.paint_bind, &[]),
            paint_layout: layouts.paint_bind.clone(),
            keep,
            objects: Vec::new(),
            stand_in: None,
            meshes: HashMap::new(),
            cloud_serials: HashMap::new(),
            shown: HashMap::new(),
            asked: HashMap::new(),
            spins: HashMap::new(),
            strobes: HashMap::new(),
            rolls: HashMap::new(),
            tumbles: HashMap::new(),
            triangles: HashMap::new(),
            draws: Vec::new(),
            bytes: Vec::new(),
            uniform: (buffer, bind),
            stride,
            targets: None,
            kept: Kept::default(),
            pipeline: source,
        }
    }

    /// The bind group of the picture mesh pass `index` resolved into.
    pub(crate) fn picture(&self, index: usize) -> &wgpu::BindGroup {
        &self.targets.as_ref().expect("made before the passes that read them").resolved[index].1
    }

    /// Forget the targets: the engine's size changed.
    pub(crate) fn resized(&mut self) {
        self.targets = None;
    }

    /// The mesh passes queued, to be dropped (a readiness check that draws nothing).
    pub(crate) fn queued(&self) -> usize {
        self.draws.len()
    }

    /// The objects set last (`Engine::set_objects`).
    pub(crate) fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// Object `id` as this clip's steps draw it: the stand-in where it is that one, else the show's.
    pub(super) fn object(&self, id: u32) -> Option<&Object> {
        self.stand_in.as_ref().filter(|object| object.id == id).or_else(|| self.objects.iter().find(|object| object.id == id))
    }

    pub(crate) fn truncate(&mut self, queued: usize) {
        self.draws.truncate(queued);
    }

    /// Whether the mesh passes queued fit beside those waiting for the submission.
    pub(crate) fn fits(&self) -> bool {
        self.bytes.len() as u64 / self.stride + self.draws.len() as u64 <= MOST_DRAWS as u64
    }

    /// Write the waiting values (`take_encoder`, before the submission that draws with them).
    pub(crate) fn write(&mut self, queue: &wgpu::Queue) {
        if !self.bytes.is_empty() {
            queue.write_buffer(&self.uniform.0, 0, &self.bytes);
            self.bytes.clear();
        }
    }
}

/// The key a body's mesh is kept under, with a common shape's Subdivision, a model's Pivot from file
/// (`Object::own_pivot`) and the depth camera's Kinect (`Object::device`).
pub(super) fn mesh_key(body: &Body, (subdivision, own_pivot): (f32, bool), device: Option<&str>) -> String {
    let pivot = if own_pivot { ":own pivot" } else { "" };
    match body {
        Body::Shape(name) if subdivision > 0.0 => format!("shape:{name}:{subdivision}"),
        Body::Shape(name) => format!("shape:{name}"),
        Body::File(path) => format!("file{pivot}:{path}"),
        Body::Model(name) => format!("model{pivot}:{name}"),
        // Depth is not in it: it scales the mesh on the GPU, so only these build it again
        Body::Text { words, font, bevel, spacing, .. } => {
            format!("text:{font}:{}:{}:{words}", (bevel * 100.0).round(), (spacing * 100.0).round())
        }
        Body::Svg { path, bevel, .. } => format!("svg:{}:{path}", (bevel * 100.0).round()),
        // a body as `as_drawn` makes it: Shape on its step
        Body::Crazy { name, shape } => format!("crazy:{name}:{}", (shape.value * crate::SHAPE_STEPS).round()),
        // Drift is not in it: it turns the node slots on the GPU
        Body::Generative { name, seed, density, swirl, .. } => {
            format!("generative:{name}:{}:{}:{}", (seed * 100.0).round(), (density * 100.0).round(), (swirl * 100.0).round())
        }
        // one key, its mesh replaced in place frame by frame (`ready_mesh`): a key a frame would draw nothing while each loads
        Body::DepthCamera => device.map_or_else(|| "depth camera".into(), |device| format!("depth camera:{device}")),
    }
}

/// The body as this frame builds it: a crazy shape's Shape, modulation and all, put on its step of
/// `SHAPE_STEPS` (each step one build on the "model" thread, so a modulated Shape does not build
/// every frame: rebuilt rather than morphed in the vertex shader, which would need each formula
/// in WGSL and the mesh shader's code).
pub(super) fn as_drawn(body: &Body, signals: &Signals) -> Body {
    match body {
        Body::Crazy { name, shape } => {
            let step = (shape.at(signals).clamp(0.0, 1.0) * crate::SHAPE_STEPS).round() / crate::SHAPE_STEPS;
            Body::Crazy { name: name.clone(), shape: crate::Param::new(step) }
        }
        body => body.clone(),
    }
}

/// What a body's mesh is built from on the "model" thread: a model file, outlines made solid, a
/// subdivided common shape; a model round its own pivot with `own_pivot`.
pub(super) fn build(body: &Body, (subdivision, own_pivot): (f32, bool)) -> Result<(mesh::Mesh, Option<crate::model::Model>), String> {
    let split = |mut model: crate::model::Model| (std::mem::take(&mut model.mesh), Some(model));
    match body {
        Body::File(path) => crate::model::load(std::path::Path::new(path), own_pivot).map(split),
        Body::Model(name) => crate::model::load_bundled(name, own_pivot).map(split),
        Body::Text { words, font, bevel, spacing, .. } => {
            // its lines are its outlines, drawn by `extrude::solid`
            let mesh = crate::extrude::text(words, font, *bevel, *spacing)?;
            Ok((mesh.fitted(), None))
        }
        Body::Svg { path, bevel, .. } => {
            let mesh = crate::extrude::svg(path, *bevel)?;
            Ok((mesh.fitted(), None))
        }
        Body::Shape(name) => {
            mesh::shape(name, subdivision as usize).map(|mesh| (mesh, None)).ok_or_else(|| format!("No shape is called {name}"))
        }
        Body::Crazy { name, shape } => {
            mesh::crazy(name, shape.value).map(|mesh| (mesh, None)).ok_or_else(|| format!("No abstract shape is called {name}"))
        }
        Body::Generative { name, seed, density, swirl, .. } => {
            // on the key's hundredths (what the values show), so the same key always builds the same mesh
            let hundredths = |x: f32| (x * 100.0).round() / 100.0;
            mesh::generative(name, hundredths(*seed), hundredths(*density), hundredths(*swirl))
                .map(|mesh| (mesh, None))
                .ok_or_else(|| format!("No Generative source is called {name}"))
        }
        Body::DepthCamera => Err("the depth camera's cloud is built by its own worker (cloud.rs), never here".into()),
    }
}

/// A file that would not load is tried again after this long (it may have been put back).
pub(super) const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// Column-major 4 × 4 matrices, as WGSL's `mat4x4f` reads them.
type Mat = [f32; 16];

fn multiply(a: &Mat, b: &Mat) -> Mat {
    let mut out = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum();
        }
    }
    out
}

fn turn(axis: usize, angle: f32) -> Mat {
    let (s, c) = angle.sin_cos();
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = [0.0; 16];
    (m[0], m[5], m[10], m[15]) = (1.0, 1.0, 1.0, 1.0);
    (m[i * 4 + i], m[j * 4 + j], m[i * 4 + j], m[j * 4 + i]) = (c, c, s, -s);
    m
}

/// Where the object's placement puts it: scaled by Size, turned (Turn about the vertical, Tilt about
/// the horizontal, Roll about the view), then moved by X, Y (0 at the top, as the 2D sources' Y)
/// and Depth (towards the camera).
pub(super) fn placement(object: &Object, signals: &Signals, aspect: f32) -> Mat {
    let value = |index: usize| object.placement(index).at(signals);
    // half the height the camera sees where the object stands
    let half = DISTANCE * (FIELD * 0.5).tan();
    let size = value(0) * 1.2;
    let angle = |index: usize| (value(index) - 0.5) * std::f32::consts::TAU;
    let mut scaled = [0.0; 16];
    (scaled[0], scaled[5], scaled[10], scaled[15]) = (size, size, size, 1.0);
    let turned = multiply(&turn(2, angle(6)), &multiply(&turn(0, angle(5)), &multiply(&turn(1, angle(4)), &scaled)));
    let mut moved = turned;
    (moved[12], moved[13], moved[14]) = ((value(1) - 0.5) * 2.0 * half * aspect, (0.5 - value(2)) * 2.0 * half, (value(3) - 0.5) * 4.0);
    moved
}

/// The fixed camera: a perspective from (0, 0, `DISTANCE`) looking at the origin, depth 0..1.
pub(super) fn camera(aspect: f32) -> Mat {
    let (near, far) = (0.1, 20.0);
    let f = 1.0 / (FIELD * 0.5).tan();
    let mut m = [0.0; 16];
    (m[0], m[5], m[10], m[11], m[14]) = (f / aspect, f, far / (near - far), -1.0, near * far / (near - far));
    let mut view = [0.0; 16];
    (view[0], view[5], view[10], view[15], view[14]) = (1.0, 1.0, 1.0, 1.0, -DISTANCE);
    multiply(&m, &view)
}
