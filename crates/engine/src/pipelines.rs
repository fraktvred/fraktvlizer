//! The render pipelines of generators, effects, blend modes and patches, shared by every engine
//! on a device, and built off the render thread when asked to be (`Pipelines::in_background`).
//! Building one compiles its shader, which stalls for 55 to 92 ms the first time a machine sees
//! it and on every patch edit; on the render thread that was three to five dropped frames.
use crate::{
    BELOW_FRAGMENT, BRIGHTEN_FRAGMENT, Blend, COMPOSITE_FRAGMENT, DEPTH_STUB, EFFECT_SOURCE, EFFECTS, GENERATOR_FRAGMENT, GENERATORS,
    KEY_FRAGMENT, LIT_FRAGMENT, LIT_OVER, MOVE_FRAGMENT, Memory, OBJECT_EFFECT_FRAGMENT, PARTICLE_DRAW, PARTICLE_FORMAT,
    PARTICLE_STATE_WGSL, PARTICLE_STREAK_DRAW, PARTICLE_TRAIL_WEIGHT, SIM_FRAGMENT, SIM_STATE, SOURCE, TRANSITION_FRAGMENT, UNIFORM,
    UNIFORM_BYTES, VERTEX, WORK_FORMAT, blend_state, depth_read, depth_read_for_steps, effect_history, generator_history,
    patch_pass_source, patch_source, pipeline, shader,
};

/// `depth_at` for the passes of a generator that reads the depth only in its steps (`GeneratorDef::reads_depth`).
fn depth_stub(generator: usize) -> &'static str {
    if GENERATORS[generator].reads_depth() { DEPTH_STUB } else { "" }
}
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

/// What a pipeline draws. Generators and effects by their index in `GENERATORS` and `EFFECTS`,
/// a patch by its `Patch::shape_hash`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Generator(usize),
    /// The `sim` step of a generator that simulates (`GeneratorDef::simulates`).
    Simulation(usize),
    /// The pass that adds a particle generator's dots (`GeneratorDef::particles`).
    Particles(usize),
    Effect(usize),
    Patch(u64),
    /// Pass n of a patch drawn in passes (`Patch::compile_with_passes`), by its `shape_hash`.
    PatchPass(u64, usize),
    /// The output of a patch drawn in passes, which samples what they drew.
    PatchSplit(u64),
    /// A run of point-wise effects as one pass, by `fused::fused_key`. shortcut: never dropped, one
    /// per chain shape seen in a session; prune them as patches are if that ever adds up.
    Fused(u64),
    /// The mesh pass of 3D sources (`three::mesh_pipeline`).
    Mesh,
    /// The same pass for a Wireframe surface: the mesh's lines.
    Wire,
    /// The same pass for a Particles surface: dots on the mesh.
    Dots,
    /// Dots too big to need multisampling, drawn straight into the picture (`three::BIG_DOT`).
    BigDots,
    /// The same pass for a Hologram surface: the faces added up, seen through.
    Glass,
    /// Beads' balls (the solid under them is `Mesh`).
    Beads,
    /// Voxels' cubes.
    Voxels,
}

impl Key {
    /// The graph (`Patch::shape_hash`) of a patch's pipeline, whole or in passes.
    fn patch(&self) -> Option<u64> {
        match self {
            Key::Patch(graph) | Key::PatchPass(graph, _) | Key::PatchSplit(graph) => Some(*graph),
            _ => None,
        }
    }
}

/// Patch pipelines kept, in the store and by each engine: every edit to a patch's graph or shader
/// code leaves one behind. shortcut: past this many both start over instead of tracking which are
/// in use: the store drops every built patch (`Pipelines::keep`; engines hold on to theirs), an
/// engine all but each slot's last good one (`Taken::drop_patches`), whose WGSL it keeps to build
/// it again.
pub(crate) const PATCHES_KEPT: usize = 64;

/// How many pipelines a store has built and what that took: on the render thread without
/// `Pipelines::in_background`, each of these is a hitch of its length.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Builds {
    pub count: usize,
    pub ms: f32,
    pub longest_ms: f32,
}

/// Bind group and pipeline layouts. One set per `Pipelines`, so every engine sharing it binds
/// with the very layouts its pipelines were built with.
#[derive(Clone)]
pub(crate) struct Layouts {
    pub uniform_bind: wgpu::BindGroupLayout,
    pub blit_bind: wgpu::BindGroupLayout,
    /// A ring of earlier frames (`HISTORY`).
    pub history_bind: wgpu::BindGroupLayout,
    /// A particle generator's state (`PARTICLE_FORMAT`): 32-bit floats, read texel by texel, so no sampler.
    pub particle_bind: wgpu::BindGroupLayout,
    /// For a particle generator's steps and dots: its state in group 2.
    pub particle_state: wgpu::PipelineLayout,
    /// As `particle_state`, with the depth picture in group 1 for the steps of one that reads it (Depth dust).
    pub particle_depth: wgpu::PipelineLayout,
    /// For passes that read nothing (generators, dim).
    pub plain: wgpu::PipelineLayout,
    /// For passes that read a scratch texture (effects, composite).
    pub source: wgpu::PipelineLayout,
    /// For composites that read the layer and what is below it.
    pub below: wgpu::PipelineLayout,
    /// Group 3 of a patch: the textures of its passes and a sampler (`shader_check::patch_passes`).
    pub patch_bind: wgpu::BindGroupLayout,
    /// For patches: the camera in group 1, nothing in 2, the passes in 3.
    pub patch: wgpu::PipelineLayout,
    /// For effects that read earlier frames too.
    pub history: wgpu::PipelineLayout,
    /// For generators that read their own last frame: no picture in group 1, the frames in 2.
    pub generator_history: wgpu::PipelineLayout,
    pub blit: wgpu::PipelineLayout,
    /// A mesh pass's values (`three::MESH_UNIFORM`), at a dynamic offset.
    pub mesh_bind: wgpu::BindGroupLayout,
    /// A mesh's paint (`three::paint_bind`): its images as one texture array and a repeating sampler.
    pub paint_bind: wgpu::BindGroupLayout,
    /// For the mesh pass: its values, then its mesh's paint.
    pub mesh: wgpu::PipelineLayout,
}

/// Cloning shares the store: give every engine on a device a clone, so each shader is built once.
#[derive(Clone)]
pub struct Pipelines {
    device: wgpu::Device,
    pub(crate) layouts: Layouts,
    /// One per blend mode, built here at once: they come from two small shaders, and a layer
    /// with no composite could not be drawn at all.
    pub(crate) composites: Arc<HashMap<Blend, wgpu::RenderPipeline>>,
    /// None while the worker builds it; Some(None) for a patch that is not a valid shader.
    built: Arc<Built>,
    builds: Arc<Mutex<Builds>>,
    /// To the worker thread, with a patch's WGSL. None: `get` builds on the calling thread and
    /// waits, which is what tests and benchmarks want (a picture from the first render).
    jobs: Option<mpsc::Sender<(Key, Option<String>)>>,
    /// The 3D meshes built from files, text and the like, shared by the store's engines (`three/shared.rs`):
    /// here since the store is what ties engines to one device and one set of layouts.
    pub(crate) meshes: Arc<crate::three::Meshes>,
}

type Built = Mutex<HashMap<Key, Option<Option<wgpu::RenderPipeline>>>>;

/// The worker's next build: what a render asked for (`queue`), else the next of `ahead` no render
/// asked for meanwhile, marked as being built. None once every store that could ask is gone.
fn next(
    queue: &mpsc::Receiver<(Key, Option<String>)>,
    ahead: &mut impl Iterator<Item = Key>,
    built: &Built,
) -> Option<(Key, Option<String>)> {
    loop {
        match queue.try_recv() {
            Ok(job) => return Some(job),
            Err(mpsc::TryRecvError::Disconnected) => return None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let Some(key) = ahead.next() else { return queue.recv().ok() };
        if let std::collections::hash_map::Entry::Vacant(free) = crate::lock(built).entry(key) {
            free.insert(None);
            return Some((key, None));
        }
    }
}

/// The worker's builds, each by `make` (which keeps it), until every store is gone. A build that
/// panics is kept as one that cannot be built: it was marked as building, and `get` would have
/// answered "building" for it for ever.
fn work(
    queue: &mpsc::Receiver<(Key, Option<String>)>,
    ahead: &mut impl Iterator<Item = Key>,
    built: &Built,
    mut make: impl FnMut(Key, Option<&str>),
) {
    while let Some((key, wgsl)) = next(queue, ahead, built) {
        if crate::worker::caught("pipelines", || make(key, wgsl.as_deref())).is_none() {
            crate::lock(built).insert(key, Some(None));
        }
    }
}

impl Pipelines {
    /// A store whose pipelines are built where they are first asked for, waiting.
    pub fn new(device: &wgpu::Device) -> Pipelines {
        let uniform_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // the vertex stage too: a particle pass places its dots by them (`PARTICLE_DRAW`)
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_BYTES),
                },
                count: None,
            }],
        });
        let blit_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let history_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let particle_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    // 32-bit floats filter only with an optional feature
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let patch_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            // the passes' textures, their sampler, the frames each pass's node keeps, the media (`patch_passes`)
            entries: &(0..=crate::PATCH_MEDIA_AT as u32)
                .map(|binding| {
                    let texture = |view_dimension| wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension,
                        multisampled: false,
                    };
                    wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: match binding as usize {
                            at if at < crate::MOST_PASSES => texture(wgpu::TextureViewDimension::D2),
                            at if at < crate::PATCH_HIST_AT => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            _ => texture(wgpu::TextureViewDimension::D2Array),
                        },
                        count: None,
                    }
                })
                .collect::<Vec<_>>(),
        });
        let mesh_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new((crate::three::MESH_FLOATS * 4) as u64),
                },
                count: None,
            }],
        });
        let paint_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mesh paint"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = |binds: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: binds, immediate_size: 0 })
        };
        let layouts = Layouts {
            plain: pipeline_layout(&[Some(&uniform_bind)]),
            source: pipeline_layout(&[Some(&uniform_bind), Some(&blit_bind)]),
            below: pipeline_layout(&[Some(&uniform_bind), Some(&blit_bind), Some(&blit_bind)]),
            patch: pipeline_layout(&[Some(&uniform_bind), Some(&blit_bind), None, Some(&patch_bind)]),
            patch_bind,
            history: pipeline_layout(&[Some(&uniform_bind), Some(&blit_bind), Some(&history_bind)]),
            generator_history: pipeline_layout(&[Some(&uniform_bind), None, Some(&history_bind)]),
            particle_state: pipeline_layout(&[Some(&uniform_bind), None, Some(&particle_bind)]),
            particle_depth: pipeline_layout(&[Some(&uniform_bind), Some(&blit_bind), Some(&particle_bind)]),
            particle_bind,
            blit: pipeline_layout(&[Some(&blit_bind)]),
            mesh: pipeline_layout(&[Some(&mesh_bind), Some(&paint_bind)]),
            mesh_bind,
            paint_bind,
            uniform_bind,
            blit_bind,
            history_bind,
        };
        let below = shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{BELOW_FRAGMENT}"));
        let blended = shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{COMPOSITE_FRAGMENT}"));
        let as_transition = shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{TRANSITION_FRAGMENT}"));
        let composites = Blend::LAYER_BLENDS
            .iter()
            .map(|blend| {
                (
                    *blend,
                    if blend.draws_as_transition() {
                        pipeline(device, &layouts.below, &as_transition, WORK_FORMAT, None)
                    } else if blend.reads_below() {
                        pipeline(device, &layouts.below, &below, WORK_FORMAT, None)
                    } else {
                        pipeline(device, &layouts.source, &blended, WORK_FORMAT, Some(blend_state(*blend)))
                    },
                )
            })
            .collect();
        Pipelines {
            device: device.clone(),
            layouts,
            composites: Arc::new(composites),
            built: Default::default(),
            builds: Default::default(),
            jobs: None,
            meshes: Default::default(),
        }
    }

    /// A store whose pipelines a worker thread builds: `get` never waits, and answers None until
    /// one is ready. What a render asks for is built first, in the order asked; between those the
    /// worker builds every generator and effect ahead, so by the time a clip is played its pipeline
    /// is there. A patch is queued when it is first drawn or edited.
    ///
    /// Until 2026-11-18 everything was queued at once in table order, and what the show played
    /// waited its turn: 10.8 s for all 142 where the system had none compiled (76 ms each on an
    /// M3 Pro; the first start on a computer, after an OS update, or when shared WGSL changed).
    pub fn in_background(device: &wgpu::Device) -> Pipelines {
        let (jobs, queue) = mpsc::channel::<(Key, Option<String>)>();
        let store = Pipelines { jobs: Some(jobs), ..Pipelines::new(device) };
        // the worker's copy sends nothing, so the thread ends when the last store with the sender is dropped
        let worker = Pipelines { jobs: None, ..store.clone() };
        let mut ahead = (0..GENERATORS.len())
            .map(Key::Generator)
            .chain((0..GENERATORS.len()).filter(|index| GENERATORS[*index].simulates()).map(Key::Simulation))
            .chain((0..GENERATORS.len()).filter(|index| GENERATORS[*index].particles()).map(Key::Particles))
            .chain((0..EFFECTS.len()).map(Key::Effect));
        crate::worker::spawn("pipelines", crate::worker::After::Restart, move || {
            work(&queue, &mut ahead, &worker.built, |key, wgsl| {
                worker.make(key, wgsl);
            })
        })
        .expect("could not start the pipeline thread");
        store
    }

    /// The pipeline for `key`: Some(None) if it cannot be built (a patch that is not a valid
    /// shader), None while the worker is still building it. `wgsl` gives a patch's compiled
    /// graph and is called only the first time a key is asked for.
    pub(crate) fn get(&self, key: Key, wgsl: impl FnOnce() -> Option<String>) -> Option<Option<wgpu::RenderPipeline>> {
        let mut built = crate::lock(&self.built);
        if let Some(state) = built.get(&key) {
            return state.clone();
        }
        let wgsl = wgsl();
        let wgsl = match &self.jobs {
            Some(jobs) => {
                // marked before it is sent, under the lock: the worker's `keep` must come after
                built.insert(key, None);
                match jobs.send((key, wgsl)) {
                    Ok(()) => return None,
                    // the worker was let go (`worker::spawn`): built here from now on, slowly, and so is
                    // every key it left marked as building, or those would never draw
                    Err(mpsc::SendError((_, wgsl))) => {
                        built.retain(|_, state| state.is_some());
                        wgsl
                    }
                }
            }
            None => wgsl,
        };
        drop(built); // building takes a while; another engine may ask meanwhile
        Some(self.make(key, wgsl.as_deref()))
    }

    /// The pipelines built so far by every engine sharing this store, and the time they took.
    pub fn builds(&self) -> Builds {
        *crate::lock(&self.builds)
    }

    /// Build `key`'s pipeline, count it and keep it for every later `get`.
    fn make(&self, key: Key, wgsl: Option<&str>) -> Option<wgpu::RenderPipeline> {
        let start = std::time::Instant::now();
        let made = self.build(key, wgsl);
        let ms = start.elapsed().as_secs_f32() * 1000.0;
        {
            let mut builds = crate::lock(&self.builds);
            *builds = Builds { count: builds.count + 1, ms: builds.ms + ms, longest_ms: builds.longest_ms.max(ms) };
        }
        self.keep(key, made.clone());
        made
    }

    fn keep(&self, key: Key, made: Option<wgpu::RenderPipeline>) {
        let mut built = crate::lock(&self.built);
        // the patches start over now and then (`PATCHES_KEPT`); an engine holds on to the ones it plays (`Taken`)
        let patch = |key: &Key| key.patch().is_some();
        if built.keys().filter(|key| patch(key)).count() >= PATCHES_KEPT {
            built.retain(|key, state| !patch(key) || state.is_none());
        }
        built.insert(key, Some(made));
    }

    fn build(&self, key: Key, wgsl: Option<&str>) -> Option<wgpu::RenderPipeline> {
        let (source, layout) = match key {
            // both read the state in group 2, where a generator with memory has its frame
            Key::Generator(index) if GENERATORS[index].simulates() => (
                format!("{VERTEX}{UNIFORM}{SIM_STATE}{GENERATOR_FRAGMENT}{}{}", GENERATORS[index].wgsl, depth_stub(index)),
                &self.layouts.generator_history,
            ),
            // only its steps read the depth; its picture and dots passes get `depth_stub`
            Key::Simulation(index) if GENERATORS[index].reads_depth() && GENERATORS[index].particles() => (
                format!("{VERTEX}{UNIFORM}{PARTICLE_STATE_WGSL}{}{SIM_FRAGMENT}{}", depth_read_for_steps(), GENERATORS[index].wgsl),
                &self.layouts.particle_depth,
            ),
            // a simulation without dots (Depth coral): its state is sampled, as Reaction diffusion's
            Key::Simulation(index) if GENERATORS[index].reads_depth() => (
                format!("{VERTEX}{UNIFORM}{SIM_STATE}{}{SIM_FRAGMENT}{}", depth_read_for_steps(), GENERATORS[index].wgsl),
                &self.layouts.history,
            ),
            Key::Simulation(index) if GENERATORS[index].particles() => {
                (format!("{VERTEX}{UNIFORM}{PARTICLE_STATE_WGSL}{SIM_FRAGMENT}{}", GENERATORS[index].wgsl), &self.layouts.particle_state)
            }
            Key::Simulation(index) => {
                (format!("{VERTEX}{UNIFORM}{SIM_STATE}{SIM_FRAGMENT}{}", GENERATORS[index].wgsl), &self.layouts.generator_history)
            }
            // its own vertex stage and additive blending (a beam's brightest-wins), so not through the shared build below
            Key::Particles(index) => {
                let beam = GENERATORS[index].beam();
                let mut draw = if GENERATORS[index].streaks() { PARTICLE_STREAK_DRAW } else { PARTICLE_DRAW }.to_string();
                if beam {
                    draw = draw.replace(PARTICLE_TRAIL_WEIGHT, "");
                    assert_ne!(draw, PARTICLE_DRAW, "PARTICLE_DRAW's trail weight changed");
                }
                let source = format!("{UNIFORM}{PARTICLE_STATE_WGSL}{}{}{draw}", GENERATORS[index].wgsl, depth_stub(index));
                let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
                let add = wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: if beam { wgpu::BlendOperation::Max } else { wgpu::BlendOperation::Add },
                };
                let made = pipeline(
                    &self.device,
                    &self.layouts.particle_state,
                    &shader(&self.device, &source),
                    WORK_FORMAT,
                    Some(wgpu::BlendState { color: add, alpha: add }),
                );
                if let Some(error) = pollster::block_on(scope.pop()) {
                    eprintln!("a built-in shader was refused by the GPU: {error}");
                    return None;
                }
                return Some(made);
            }
            Key::Generator(index) if GENERATORS[index].memory() => (
                format!("{VERTEX}{UNIFORM}{}{GENERATOR_FRAGMENT}{}", generator_history(), GENERATORS[index].wgsl),
                &self.layouts.generator_history,
            ),
            Key::Generator(index) => (format!("{VERTEX}{UNIFORM}{GENERATOR_FRAGMENT}{}", GENERATORS[index].wgsl), &self.layouts.plain),
            Key::Effect(index) if EFFECTS[index].memory() == Memory::None => {
                let fragment = match &EFFECTS[index] {
                    def if def.keys() => KEY_FRAGMENT,
                    def if def.moves() => MOVE_FRAGMENT,
                    def if def.brightens() => BRIGHTEN_FRAGMENT,
                    def if def.lights() => &format!("{LIT_OVER}{LIT_FRAGMENT}"),
                    _ => OBJECT_EFFECT_FRAGMENT,
                };
                // the depth picture rides in group 2, the third slot `below` has for what lies under a composite
                if EFFECTS[index].reads_depth() {
                    (format!("{VERTEX}{UNIFORM}{EFFECT_SOURCE}{}{fragment}{}", depth_read(), EFFECTS[index].wgsl), &self.layouts.below)
                } else {
                    let (matte, cut) = if EFFECTS[index].mattes() { (crate::MATTE, crate::CUT) } else { ("", "") };
                    (format!("{VERTEX}{UNIFORM}{EFFECT_SOURCE}{matte}{cut}{fragment}{}", EFFECTS[index].wgsl), &self.layouts.source)
                }
            }
            Key::Effect(index) => (
                format!("{VERTEX}{UNIFORM}{EFFECT_SOURCE}{}{OBJECT_EFFECT_FRAGMENT}{}", effect_history(), EFFECTS[index].wgsl),
                &self.layouts.history,
            ),
            Key::Fused(_) => (wgsl?.to_string(), &self.layouts.source),
            // vertex buffers, depth and MSAA: not through the shared build below
            Key::Mesh | Key::Wire | Key::Dots | Key::BigDots | Key::Glass | Key::Beads | Key::Voxels => {
                let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
                let made = crate::three::mesh_pipeline(&self.device, &self.layouts.mesh, key);
                if let Some(error) = pollster::block_on(scope.pop()) {
                    eprintln!("the 3D mesh shader was refused by the GPU: {error}");
                    return None;
                }
                return Some(made);
            }
            Key::Patch(_) | Key::PatchPass(..) | Key::PatchSplit(_) => {
                let source = if let Key::PatchPass(..) = key { patch_pass_source(wgsl?) } else { patch_source(wgsl?) };
                // checked first: wgpu would panic on a shader the user mistyped
                let valid = wgpu::naga::front::wgsl::parse_str(&source).is_ok_and(|module| {
                    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty())
                        .validate(&module)
                        .is_ok()
                        && crate::fits(&module).is_ok()
                });
                if !valid {
                    return None;
                }
                // group 1 is the camera (`CAMERA`), 3 the passes, bound for every patch
                (source, &self.layouts.patch)
            }
        };
        // A patch's shader can pass naga's check and still not fit the pipeline (a binding of its
        // own, an `override` without a value), and a driver can refuse a built-in one (none has on
        // the dev Mac; Windows and Linux are untried). wgpu reports that as an error on this
        // thread, and the device's handler panics: on the worker that ended every later build of
        // the session. So every build is in a scope, and one refused shader costs only its clip.
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let format = if matches!(key, Key::Simulation(index) if GENERATORS[index].particles()) { PARTICLE_FORMAT } else { WORK_FORMAT };
        let made = pipeline(&self.device, layout, &shader(&self.device, &source), format, None);
        if let Some(error) = pollster::block_on(scope.pop()) {
            if !matches!(key, Key::Patch(_) | Key::PatchPass(..) | Key::PatchSplit(_)) {
                eprintln!("a built-in shader was refused by the GPU: {error}");
            }
            return None;
        }
        Some(made)
    }
}

/// One engine's pipelines: each taken from the shared store the first time it is asked for and
/// kept, so drawing never locks the store. The one place an engine asks whether a pipeline is
/// ready, and gets it.
pub(crate) struct Taken {
    pub(crate) store: Pipelines,
    /// None for one that cannot be built (a patch that is not a valid shader).
    taken: HashMap<Key, Option<wgpu::RenderPipeline>>,
    /// `want` answered "still building" since this was last set false (`render_pictures`, per picture).
    pub(crate) waited: bool,
}

impl Taken {
    pub(crate) fn new(store: Pipelines) -> Taken {
        Taken { store, taken: HashMap::new(), waited: false }
    }

    /// Whether `key`'s pipeline is there to draw with (`get`): Some(false) if it cannot be built,
    /// None while the store's worker still builds it (asked for now, if it never was). `wgsl`
    /// gives a patch's or fused run's shader and is called only the first time the store is asked.
    pub(crate) fn want(&mut self, key: Key, wgsl: impl FnOnce() -> Option<String>) -> Option<bool> {
        if let Some(taken) = self.taken.get(&key) {
            return Some(taken.is_some());
        }
        let Some(built) = self.store.get(key, wgsl) else {
            self.waited = true;
            return None;
        };
        let ready = built.is_some();
        self.taken.insert(key, built);
        Some(ready)
    }

    /// `want` for a generator's or effect's pipeline, which needs no shader handed in: whether it
    /// can be drawn with now.
    pub(crate) fn ready(&mut self, key: Key) -> bool {
        self.want(key, || None) == Some(true)
    }

    /// The pipeline of a key `want` said is ready: every step of a plan names only those.
    pub(crate) fn get(&self, key: Key) -> &wgpu::RenderPipeline {
        self.taken.get(&key).and_then(Option::as_ref).expect("a pass is only planned with a pipeline that is ready")
    }

    pub(crate) fn composite(&self, blend: Blend) -> &wgpu::RenderPipeline {
        &self.store.composites[&blend.as_layer()]
    }

    /// How many pipelines of a kind this engine holds, refused ones included.
    pub(crate) fn count(&self, of: impl Fn(&Key) -> bool) -> usize {
        self.taken.keys().filter(|key| of(key)).count()
    }

    /// Let go of every patch pipeline (whole or in passes) but those of the graphs `keep` names.
    pub(crate) fn drop_patches(&mut self, keep: impl Fn(u64) -> bool) {
        self.taken.retain(|key, _| key.patch().is_none_or(&keep));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Effect, Engine, Gpu, Layer, Show, Signals};

    /// A pipeline is built once: moving a clip's values, its effects' values or the clock never
    /// builds one; a new effect builds its own and no other; and another engine on the same store
    /// builds nothing.
    #[test]
    fn only_a_new_shader_builds_a_pipeline() {
        let Gpu { device, queue, .. } = Gpu::open();
        let store = Pipelines::new(&device);
        let mut engine = Engine::with_pipelines(device.clone(), queue.clone(), 64, 36, store.clone());
        let show_of = |value: f32, effects: &[&str]| {
            let mut clip = Clip::new("Plasma");
            clip.params[0].value = value;
            clip.effects = effects.iter().map(|kind| Effect::new(kind).expect("a built-in effect")).collect();
            clip.effects.iter_mut().for_each(|effect| effect.params[0].value = value);
            let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("A", 1) };
            Show { width: 64, height: 36, layers: vec![layer], ..Show::new() }
        };
        engine.render(&show_of(0.2, &["Hue"]), 1.0, &Signals::default());
        assert_eq!(store.builds().count, 2, "Plasma and Hue");
        engine.render(&show_of(0.9, &["Hue"]), 2.0, &Signals { beat: 3.0, ..Signals::default() });
        assert_eq!(store.builds().count, 2, "values and the clock build nothing");
        engine.render(&show_of(0.9, &["Hue", "Spin blur"]), 3.0, &Signals::default());
        assert_eq!(store.builds().count, 3, "Spin blur alone");
        let mut second = Engine::with_pipelines(device, queue, 64, 36, store.clone());
        second.render(&show_of(0.5, &["Hue", "Spin blur"]), 1.0, &Signals::default());
        assert_eq!(store.builds().count, 3, "a second engine takes what the first built");
        assert!(store.builds().longest_ms <= store.builds().ms);
    }

    /// What a render asks for is built before the rest of the table, and nothing twice.
    #[test]
    fn the_worker_builds_what_is_asked_for_first() {
        let (jobs, queue) = mpsc::channel();
        let built = Built::default();
        let mut ahead = (0..4).map(Key::Effect);
        let ask = |key| {
            crate::lock(&built).insert(key, None);
            jobs.send((key, None)).unwrap();
        };
        let mut order = Vec::new();
        ask(Key::Effect(2));
        order.push(next(&queue, &mut ahead, &built).unwrap().0);
        order.push(next(&queue, &mut ahead, &built).unwrap().0);
        ask(Key::Generator(7));
        ask(Key::Effect(3));
        while order.len() < 5 {
            order.push(next(&queue, &mut ahead, &built).unwrap().0);
        }
        assert!(order == [Key::Effect(2), Key::Effect(0), Key::Generator(7), Key::Effect(3), Key::Effect(1)]);
        // the rest of the table was asked for meanwhile; the worker ends with the last store
        drop(jobs);
        assert!(next(&queue, &mut ahead, &built).is_none());
    }

    /// A build that panics costs its own key, which reads as one that cannot be built, never as
    /// building for ever; the worker goes on with the rest.
    #[test]
    fn a_build_that_panics_is_never_left_building() {
        let (jobs, queue) = mpsc::channel();
        let built = Built::default();
        for key in (0..3).map(Key::Effect) {
            crate::lock(&built).insert(key, None);
            jobs.send((key, None)).unwrap();
        }
        // asked for, then every store gone: the worker builds what was asked, then ends
        drop(jobs);
        let mut made = Vec::new();
        work(&queue, &mut std::iter::empty(), &built, |key, _| {
            assert!(key != Key::Effect(1), "a test panic");
            made.push(key);
            crate::lock(&built).insert(key, Some(None));
        });
        assert!(made == [Key::Effect(0), Key::Effect(2)]);
        assert!((0..3).all(|index| matches!(crate::lock(&built).get(&Key::Effect(index)), Some(Some(_)))), "none building");
    }
}
