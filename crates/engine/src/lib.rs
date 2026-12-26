//! The renderer. Draws a `Show` into the composition texture, which the
//! `output` crate maps onto screens, and copies it small into the textures
//! the UI shows as previews. Knows nothing about windows or the UI.
// tests may `lock().unwrap()` (clippy.toml); the non-test build still lints the crate's own code
#![cfg_attr(test, allow(clippy::disallowed_methods))]
pub mod benchmark;
mod bloom;
mod blur;
mod camera;
mod centre;
mod cloud;
mod depth;
pub use depth::{
    DEPTH_ABOUT, DEPTH_PARAMS, DEPTH_RANGE_M, GpuDecode, INFRARED_ABOUT, INFRARED_PARAMS, KinectState, depth_error, depth_view_elsewhere,
    keep_kinect_going, kinect_stands_in, kinect_states, kinects, put_test_cloud, put_test_depth, put_test_infrared, put_test_people,
};
mod colour;
pub use colour::{Colour, hsb_of, rgb_of};
pub mod completion;
mod draw;
mod drawn_cache;
mod effects;
mod extrude;
pub mod ffgl;
mod fm;
mod frames;
mod fused;
mod generators;
mod gpu;
pub mod hap;
pub mod lfo;
pub use lfo::Lfo;
mod look;
mod lowering;
mod media;
pub mod memory;
mod mesh;
mod mips;
mod model;
mod neon;
mod object;
mod param_texts;
pub use param_texts::{param_about, preset_param_about};
mod patch;
pub mod people;
mod picture;
mod pictures;
mod pipelines;
mod plan;
mod plugins;
mod presets;
pub mod program;
pub mod random;
pub use random::Random;
mod reading;
mod resources;
mod rhythm;
mod shader_check;
mod shapes;
mod show;
mod star;
mod steps;
mod stills;
mod text;
mod three;
mod timing;
mod trace;
mod track;
pub mod trail;
mod transition;
mod transport;
mod values;
mod video;
mod wgsl;
pub mod worker;

/// Beats in a bar (Settings › Beats per bar) for every bar the engine counts: a text's bar, video
/// timed in bars, transition lengths shown in bars, and the bar steps of generators and effects
/// (`u.audio.w`, `bar_beats()` in WGSL). One for the whole app, as its tempo is.
static BEATS_PER_BAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);

/// Beats in a bar; 4 unless Settings says otherwise.
pub fn beats_per_bar() -> f32 {
    BEATS_PER_BAR.load(std::sync::atomic::Ordering::Relaxed) as f32
}

/// Count `beats` beats to a bar from now on: a whole number, 2 to 16.
pub fn set_beats_per_bar(beats: u32) {
    BEATS_PER_BAR.store(beats.clamp(2, 16), std::sync::atomic::Ordering::Relaxed);
}

pub use camera::{CAMERA_PARAMS, Feed, Flow, camera_error, cameras, choose_camera, choose_camera_size, put_test_frame};
use draw::*;
use drawn_cache::DrawnCache;
pub use effects::{EFFECTS, EffectDef, Memory, PAST_FRAMES, PAST_WIDTH};
pub use extrude::{FONTS, LOGO};
use frames::*;
pub use generators::{GENERATORS, GeneratorDef};
pub use gpu::{Gpu, HeldSubmits, hold_submits, submit};
pub use look::{FINGERPRINT, Look};
pub use lowering::{LADDER, Lowering};
use media::*;
pub use model::{BUNDLED, BundledModel, Credit, FBX_REFUSED, ModelInfo, is_model, model_info, test_gltf, test_painted_gltf};
pub use object::{
    Body, CRAZY, Child, DEPTH_VALUE, GENERATIVE, MOST_SUBDIVISION, Object, PLACEMENT, SHAPE_STEPS, SHAPES, SourceDef, placement_reading,
};
pub use patch::{
    BLEND_NAME, CAMERA_NODE, FIELD_KIT, MOST_MEDIA, MOST_PASSES, MOST_PAST_RINGS, MOST_STOPS, Node, OBJECT_NODE, OPERATORS, OUTPUT,
    PATCH_PARAMS, Patch, Port, RAMP_BLEND, RAMP_BLENDS, RAMP_NODE, RAMP_STOPS, RampStop, SHADER, STOP_VALUES, Snapshot, Snapshots,
    TEXT_NODE, TEXTURE_NODE, VIDEO_NODE, Wire, about, generator_as_shader, kit_examples, look, ramp_colour, ramp_port, ramp_stops,
    templates,
};
pub use picture::Picture;
pub use pipelines::{Builds, Pipelines};
use pipelines::{Key, Taken};
use plan::*;
pub use presets::{AXES, COUNT, EVERY_STEPS, POST, PRESETS, PresetDef, PresetKind, WHICH, every_beats, post_category, preset, presets};
pub use reading::{Reading, Steps};
use resources::*;
pub use rhythm::Rhythm;
pub use shader_check::*;
pub use shapes::{Order, ShapeEffect, ShapeKind};
pub use show::{
    AutoNext, Clip, ColumnAuto, Deck, Effect, Envelope, GATES, Group, HATS_HZ, Held, How, KICK_HZ, Launch, Layer, LightsOn, MAX_SIDE,
    MOST_WITH, Master, Modulation, NEVER, NEVER_GATE, OwnAutopilot, Param, SPECTRUM_BINS, Shape, SharedShow, Show, ShowFile, Signals,
    Source, StrobeShows, With, fit_in_f32, fix_random_seed, spectrum_hz, write_whole,
};
use steps::*;
pub use stills::{EVERY, IMAGE_ABOUT, IMAGE_PARAMS, image_reading, images_in, is_folder, is_still, save_picture};
pub use text::{Advance, Align, Flash, Font, Motion, TEXT_PARAMS, TOKENS, Text, until_seconds};
pub use three::not_drawn;
pub use timing::Timing;
pub use transition::{Blend, Crossfade, Crossfader, Fade, MOST_UNDER, Side, Transition, TransitionKind, morph, morph_object};
pub use transport::{AtEnd, Clock, Direction, Transport};
use values::{MOST_VALUES, Values};
pub use video::{probe, still};
pub use wgsl::*;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Size of the program monitor's preview, and of the RGBA frames `read_preview` returns. 320 * 4
/// bytes per row meets wgpu's 256-byte row alignment for buffer copies, so no padding.
pub const PREVIEW_SIZE: (u32, u32) = (320, 180);

/// Previews, pictures, the frames motion effects keep, and uploaded text and camera frames: 8-bit,
/// display-ready values.
const PREVIEW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The composition and every texture a pass draws into: 16-bit float, so a picture brighter than
/// white (HDR boost) reaches an HDR output. Values stay display-ready (sRGB-encoded) as in 8 bits;
/// passes clip at white as 8 bits did except where the picture was brighter already (see
/// `EFFECT_FRAGMENT`, `BELOW_FRAGMENT`), so a show without a boost looks as it did.
const WORK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Locks a mutex shared between threads, ignoring poison: what they share are whole snapshots and
/// plain values, never half-done edits, so a panic in one thread must not spread to every other
/// through `lock().unwrap()` (it would abort the app before the status bar can say the output stopped).
#[allow(clippy::disallowed_methods)]
pub fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
#[test]
fn lock_reads_through_poison() {
    let mutex = std::sync::Arc::new(std::sync::Mutex::new(1));
    let held = mutex.clone();
    let _ = std::thread::spawn(move || {
        let _guard = held.lock().unwrap();
        panic!("poison it")
    })
    .join();
    assert!(mutex.is_poisoned());
    *lock(&mutex) += 1;
    assert_eq!(*lock(&mutex), 2);
}

/// A texture of `size` that `Engine::copy_to` can draw a preview into, the UI can show (egui samples
/// `Rgba8Unorm` as display-ready values, which the composition holds) and that can be copied to and
/// from (a snapshot's picture is a copy of a thumbnail).
pub fn preview_texture(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: PREVIEW_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// A picture a slice can show instead of the composition, by position like mappings: one layer or
/// one group, drawn on black with its own blend and opacity (a layer in a group then through the
/// group's effects, blend and opacity), dimmed by the master, without the composition's effects or
/// background. Solo does not hide it (the slice keeps its picture while Perform solos another
/// layer); bypass does. The main pass draws each part as it goes, so a part costs one texture and
/// a few passes, not a second engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Layer(usize),
    Group(usize),
}

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: (u32, u32),
    comp: wgpu::TextureView,
    comp_bind: wgpu::BindGroup,
    /// The layers of the group being drawn, before the group's effects and blend.
    group: (wgpu::TextureView, wgpu::BindGroup),
    /// The clip going out of a layer while its transition runs.
    fade: (wgpu::TextureView, wgpu::BindGroup),
    /// The layer being built. Effects read one and write the other, so two
    /// are enough for any chain, and layers reuse them one after another.
    scratch: [(wgpu::TextureView, wgpu::BindGroup); 2],
    /// Textures smaller than the composition, by size, two each (a run reads one and writes the
    /// other): a step drawn at a lower scale (`Engine::step_scale`) draws here, and the layer is
    /// scaled up into a scratch texture before the first step at full size. Made on first use.
    reduced: HashMap<(u32, u32), [(wgpu::TextureView, wgpu::BindGroup); 2]>,
    /// `GeneratorDef::half_size` generators and `EffectDef::half_size` effects draw at half size
    /// (Settings › Heavy looks; on unless the user turns it off).
    pub heavy_at_half: bool,
    /// The show's master chain (`Show::effects`) is skipped: the UI's Settings › Master layer off.
    pub master_off: bool,
    /// 3D clips drawn for no layer (pictures) draw their mesh and their Post-Processing at half
    /// size: the pictures engine draws twice a thumbnail's size, which 3D, multisampled, doesn't
    /// need, and Jam's nine tiles of one heavy object cost the output its frame rate (user, 2026-11-19).
    pub objects_at_half: bool,
    /// `render_pictures` leaves what is round a picture's object see-through instead of black: the
    /// 3D tab's Alone view, drawn over the UI's floor so the object hides the lines behind it.
    pub pictures_keep_alpha: bool,
    /// `render_pictures` runs FFGL effects, each picture's in a helper of its own (`plugins.rs`): the
    /// thumbnails engine only, so Jam's tiles show them; the looks and the 3D view leave them out.
    pub plugins_in_pictures: bool,
    /// When this pictures engine last dropped the plugin helpers no picture drew since (`plugins.rs`).
    plugins_swept: Instant,
    /// What the picture being planned is (`plugins::fingerprint`), so a plugin's slot knows when its
    /// output still shows an earlier clip.
    picture_fingerprint: u64,
    /// The pictures of the last batch whose plugins show an earlier clip or none (`picture_behind`).
    pictures_behind: HashSet<(usize, usize)>,
    /// The output's frame budget in GPU milliseconds: while set, the costliest layers draw smaller
    /// when the frame keeps going over it (`lowering.rs`; Settings › Over budget). Needs `time_passes`.
    pub budget_ms: Option<f32>,
    /// The layers drawn smaller now, and the state that decides it.
    lowering: Lowering,
    /// When this engine was made: the clock `lowering` counts in.
    born: Instant,
    /// `Timing::taken` when `lowering` last took in a frame.
    lowering_read: u64,
    /// Bloom's levels (`bloom::Chain`), made when a Bloom is first drawn at this size.
    bloom: Option<bloom::Chain>,
    bloom_pipelines: bloom::BloomPipelines,
    /// Blur's levels (`blur::Chain`), made when a Blur is first drawn at this size.
    blur: Option<blur::Chain>,
    blur_pipelines: blur::BlurPipelines,
    /// Star flare's quarter-size textures (`star::Chain`), made when a Star flare is first drawn at this size.
    star: Option<star::Chain>,
    star_pipelines: star::StarPipelines,
    /// Neon's edge picture and its levels (`neon::Chain`), made when a Neon is first drawn at this size.
    neon: Option<neon::Chain>,
    neon_pipelines: neon::NeonPipelines,
    /// FM's grid of lines (`fm::Chain`), made when an FM is first drawn; the same at every composition size.
    fm: Option<fm::Chain>,
    fm_pipelines: fm::FmPipelines,
    /// Track Sparks' and Track Field's trackers (`track.rs`), made when one is first drawn; the same at every size.
    track: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    track_pipelines: track::TrackPipelines,
    /// Where a 3D object is on screen, for Kaleido, Mirror and Feedback as its Post rows (`centre.rs`).
    centre: centre::Centre,
    /// Each Scope trace's path, read and phosphor by slot (`trace.rs`).
    traces: HashMap<FramesKey, trace::Trace>,
    trace_pipelines: trace::TracePipelines,
    uniform_bind_layout: wgpu::BindGroupLayout,
    blit_bind_layout: wgpu::BindGroupLayout,
    blit_layout: wgpu::PipelineLayout,
    blit_shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    /// The values of every pass of a submission, each `uniform_stride` bytes apart, written once
    /// per submission (one `write_buffer` instead of one per pass or per render, each of which costs
    /// wgpu a staging buffer).
    uniform: (wgpu::Buffer, wgpu::BindGroup),
    uniform_stride: u64,
    /// This render's pass values, in pass order; kept to reuse their room.
    values: Vec<Values>,
    /// The steps of the frame (or batch of pictures) being decided, each with the layer it draws for:
    /// `Engine::step` adds one and its values, `Engine::plan` takes them.
    steps: Vec<(Step, Option<usize>)>,
    /// The layer the steps added now draw for (None: a group's, the composition's, a picture's).
    drawing_for: Option<usize>,
    /// What every pass of the frame being decided starts from: its time, signals and aspect.
    frame: Values,
    /// The bytes of the render waiting in `pending`: its pass values, written to the uniform
    /// buffer in one go by `submit`.
    uniform_bytes: Vec<u8>,
    /// Passes encoded and not yet submitted; `submit` sends them.
    pending: Option<wgpu::CommandEncoder>,
    /// Every pipeline this engine draws with, each taken from the shared store on first use
    /// (`pipelines::Taken`). A patch's are keyed by its graph's `Patch::shape_hash` rather than its
    /// WGSL, so an unchanged patch is not compiled again every frame.
    pipelines: Taken,
    /// The last valid graph of the patch in each slot (layer, column), with its WGSL to build it
    /// again after the patch pipelines start over: what plays while the user's edit does not compile.
    patch_last_good: HashMap<(usize, usize), (u64, String)>,
    /// Patches drawn in passes (`Patch::passes`), by graph, with how many: all of their pipelines
    /// (`Key::PatchPass`, `Key::PatchSplit`) are ready. Until then the output draws it as one shader
    /// (`Key::Patch`), the same picture, and a picture waits (`split_pending`).
    patch_split: HashMap<u64, usize>,
    /// The nodes of each graph in `patch_split` that keep frames (`Patch::remembering`), from the passes its
    /// pipelines were compiled with.
    patch_memory: HashMap<u64, Vec<patch::Remembering>>,
    /// The passes of each graph in `patch_split` the main render draws its own way (`Patch::own_ways`).
    patch_ways: HashMap<u64, Vec<patch::PassWay>>,
    /// The media nodes of each graph as it compiled, with their layers (`Patch::media_layers`), so a last good
    /// graph playing while an edit builds draws the layers its shader reads (`Engine::patch_media_steps`).
    patch_media: HashMap<u64, Vec<(u32, usize)>>,
    /// The last graph each slot drew in passes (`Engine::patch_keeping_frames`).
    patch_drawn: HashMap<(usize, usize), u64>,
    /// Draw patches in passes; off only to compare in tests.
    split_patches: bool,
    /// Graphs with no node worth a pass, or whose passes did not build: drawn as one shader.
    patch_whole: std::collections::HashSet<u64>,
    /// The graph each picture slot last drew in passes: what it keeps drawing while an edit's passes build
    /// (`render_pictures`), as the output keeps a patch's last good version.
    picture_split: HashMap<(usize, usize), u64>,
    /// The textures patch passes draw into, by size (one per pass, made as needed, each with its binding for
    /// a copy into a node's frames to read it), and for each pass k the group 3 that reads the textures before
    /// it (the output's is the last). A pass whose node keeps frames gets a group 3 of its own each frame.
    patch_targets: HashMap<(u32, u32), PatchTargets>,
    /// What group 3 holds where a pass's node keeps no frames: a 1 × 1 ring of one layer.
    patch_dummy_ring: wgpu::TextureView,
    /// Group 3 of a patch drawn as one shader: a 1 × 1 texture in every place.
    patch_none: wgpu::BindGroup,
    patch_bind_layout: wgpu::BindGroupLayout,
    patch_dummy: wgpu::TextureView,
    /// By path, for the clips playing now; None for a file that could not be
    /// started. A video stops when no clip plays it, so it starts over when
    /// its clip is played again.
    videos: HashMap<VideoKey, Option<Video>>,
    /// The clock a video drawn as a picture plays by (`render_pictures`): the live clip's on Jam's
    /// layer, so its tiles show the file where the output is. None draws no video as a picture.
    pub picture_clock: Option<Clock>,
    /// The players the last `render_pictures` kept, so the next drops those no picture plays.
    picture_videos: Vec<VideoKey>,
    /// Draw runs of point-wise effects as one pass; off only to compare in tests.
    fuse_effects: bool,
    /// The frames of effects that read earlier ones, kept while the effect is drawn every frame.
    frames: DrawnCache<FramesKey, Frames>,
    /// The FFGL effects playing and their helpers (`plugins.rs`), kept while drawn every frame.
    plugins: DrawnCache<plugins::PluginKey, plugins::Slot>,
    /// Simulating generators' states, their `sim` pipelines, and this render's steps (the state,
    /// the texture each writes, its values), encoded before every other pass.
    sims: HashMap<FramesKey, Sim>,
    sim_queue: Vec<(FramesKey, SimPass, Values)>,
    /// Each turning generator's turn by clip slot (`GeneratorDef::turn_rate`, `Engine::turn`); the
    /// slots that did not turn since the last render leave it.
    turns: DrawnCache<(usize, usize), Turn>,
    /// Gliding parameters by clip or effect (`glide`); kept for the main render only, so a picture
    /// shows the value as it is.
    glides: HashMap<FramesKey, Glide>,
    /// The pictures' rings for `Memory::Output` and `Memory::Input` effects.
    picture_rings: [Option<PictureRing>; 2],
    history_bind_layout: wgpu::BindGroupLayout,
    particle_bind_layout: wgpu::BindGroupLayout,
    /// Text drawn into textures, with each texture's size; kept while the text does not change.
    /// Those not drawn since `drop_old_texts` last ran go when the cache is big.
    texts: DrawnCache<TextKey, (wgpu::BindGroup, (u32, u32))>,
    text_pipeline: wgpu::RenderPipeline,
    /// Image files by path, from their decode on until a render draws (or waits for) them no more.
    stills: DrawnCache<String, Still>,
    /// A slideshow folder's pictures and when they were listed.
    folders: HashMap<String, (Instant, Vec<String>)>,
    image_pipeline: wgpu::RenderPipeline,
    camera_pipeline: wgpu::RenderPipeline,
    depth_pipeline: wgpu::RenderPipeline,
    infrared_pipeline: wgpu::RenderPipeline,
    /// The default camera's newest frame this engine uploaded (0 for none), and its texture in group 1,
    /// bound for camera clips and every patch.
    camera: (u64, wgpu::Texture, wgpu::BindGroup),
    /// The first Kinect's newest depth picture this engine uploaded, as `camera`, bound for depth clips
    /// and the Depth mask.
    depth: (u64, wgpu::Texture, wgpu::BindGroup),
    /// The first Kinect's infrared, as `depth`, bound for infrared clips.
    infrared: (u64, wgpu::Texture, wgpu::BindGroup),
    /// As those, for clips that name their camera or Kinect (`Clip::device`), by feed and device.
    devices: DrawnCache<(Feed, String), (u64, wgpu::Texture, wgpu::BindGroup)>,
    /// The Text nodes' glyph atlas (`text::glyph_atlas`) in group 2, bound for every patch.
    glyphs: wgpu::BindGroup,
    dim_pipeline: wgpu::RenderPipeline,
    flash_pipeline: wgpu::RenderPipeline,
    transition_pipeline: wgpu::RenderPipeline,
    blit_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    video_pipeline: wgpu::RenderPipeline,
    /// HAP clips' (`HAP_FRAGMENT`): their texture in group 1, HAP Q Alpha's alpha in group 2.
    hap_pipeline: wgpu::RenderPipeline,
    picture_pipeline: wgpu::RenderPipeline,
    picture_alpha_pipeline: wgpu::RenderPipeline,
    /// `PICTURE_RING_FRAGMENT`'s: a picture's frame into its effects' ring, alpha kept.
    picture_ring_pipeline: wgpu::RenderPipeline,
    /// The same shader into `WORK_FORMAT`: a picture's cell into its FFGL helper's input, or passed
    /// on through a plugin step with nothing to show yet.
    picture_cell_pipeline: wgpu::RenderPipeline,
    /// What `render_pictures` draws a batch into before scaling it down: two textures of this
    /// many cells a side, each cell the engine's size; effects read one and write the other.
    atlas: Option<(u32, [(wgpu::TextureView, wgpu::BindGroup); 2])>,
    /// The parts the last render was asked for, at the composition's size.
    parts: HashMap<Part, (wgpu::TextureView, wgpu::BindGroup)>,
    /// For `read_preview` (tests and one-off reads): the composition at `PREVIEW_SIZE` and the buffer it is read into.
    preview_texture: wgpu::Texture,
    preview: wgpu::TextureView,
    readback: wgpu::Buffer,
    /// GPU time per pass, once `time_passes` turned it on.
    timing: Option<Timing>,
    /// 3D sources: the objects, their meshes and this frame's mesh passes (`three.rs`, `three/`).
    three: three::Stage,
}

impl Engine {
    /// An engine with pipelines of its own, built where they are first drawn, waiting: a picture
    /// from the first render, which tests and benchmarks want.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32) -> Engine {
        let pipelines = Pipelines::new(&device);
        Engine::with_pipelines(device, queue, width, height, pipelines)
    }

    /// An engine drawing with `pipelines`, which other engines on the device may share. With
    /// `Pipelines::in_background` it never builds one itself: until a pipeline is ready its
    /// clip is not drawn, its effect is left out, and an edited patch plays as it last did.
    pub fn with_pipelines(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32, pipelines: Pipelines) -> Engine {
        let pipelines::Layouts {
            uniform_bind: uniform_bind_layout,
            blit_bind: blit_bind_layout,
            history_bind: history_bind_layout,
            particle_bind: particle_bind_layout,
            plain: plain_layout,
            source: source_layout,
            below: below_layout,
            blit: blit_layout,
            patch_bind: patch_bind_layout,
            ..
        } = pipelines.layouts.clone();
        let blit_shader = shader(&device, &format!("{VERTEX}{BLIT_FRAGMENT}"));
        let dim_blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let dim_pipeline = pipeline(
            &device,
            &plain_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{DIM_FRAGMENT}")),
            WORK_FORMAT,
            Some(wgpu::BlendState { color: dim_blend, alpha: dim_blend }),
        );
        let flash_pipeline =
            pipeline(&device, &plain_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{FLASH_FRAGMENT}")), WORK_FORMAT, None);
        let text_pipeline =
            pipeline(&device, &source_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{TEXT_FRAGMENT}")), WORK_FORMAT, None);
        let image_pipeline =
            pipeline(&device, &source_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{IMAGE_FRAGMENT}")), WORK_FORMAT, None);
        let camera_pipeline =
            pipeline(&device, &source_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{CAMERA}{CAMERA_FRAGMENT}")), WORK_FORMAT, None);
        let depth_source = format!("{VERTEX}{UNIFORM}{CAMERA}{}{DEPTH_FRAGMENT}", depth::people_wgsl());
        let depth_pipeline = pipeline(&device, &source_layout, &shader(&device, &depth_source), WORK_FORMAT, None);
        let infrared_pipeline = pipeline(
            &device,
            &source_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{CAMERA}{INFRARED_FRAGMENT}")),
            WORK_FORMAT,
            None,
        );
        let video_pipeline =
            pipeline(&device, &source_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{VIDEO_FRAGMENT}")), WORK_FORMAT, None);
        let hap_pipeline =
            pipeline(&device, &below_layout, &shader(&device, &format!("{VERTEX}{UNIFORM}{HAP_FRAGMENT}")), WORK_FORMAT, None);
        let picture_pipeline = pipeline(
            &device,
            &source_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{PICTURE_FRAGMENT}")),
            PREVIEW_FORMAT,
            None,
        );
        let picture_ring_pipeline = pipeline(
            &device,
            &source_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{PICTURE_RING_FRAGMENT}")),
            PREVIEW_FORMAT,
            None,
        );
        let picture_cell_pipeline = pipeline(
            &device,
            &source_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{PICTURE_RING_FRAGMENT}")),
            WORK_FORMAT,
            None,
        );
        let picture_alpha_pipeline = pipeline(
            &device,
            &source_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{PICTURE_ALPHA_FRAGMENT}")),
            PREVIEW_FORMAT,
            None,
        );
        let bloom_pipelines = bloom::BloomPipelines::new(&device, &source_layout, &below_layout);
        let blur_pipelines = blur::BlurPipelines::new(&device, &source_layout, &below_layout);
        let star_pipelines = star::StarPipelines::new(&device, &source_layout, &below_layout);
        let neon_pipelines = neon::NeonPipelines::new(&device, &source_layout, &below_layout);
        let fm_pipelines = fm::FmPipelines::new(&device, &source_layout, &below_layout, &pipelines.layouts.particle_state);
        let track_pipelines =
            track::TrackPipelines::new(&device, &source_layout, &uniform_bind_layout, &blit_bind_layout, &particle_bind_layout);
        let centre = centre::Centre::new(&device, &source_layout, &particle_bind_layout);
        let trace_pipelines = trace::TracePipelines::new(
            &device,
            &source_layout,
            &uniform_bind_layout,
            &blit_bind_layout,
            &history_bind_layout,
            &particle_bind_layout,
        );
        let transition_pipeline = pipeline(
            &device,
            &below_layout,
            &shader(&device, &format!("{VERTEX}{UNIFORM}{SOURCE}{TRANSITION_FRAGMENT}")),
            WORK_FORMAT,
            None,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // only stills have levels (`still_texture`); every other texture has one, which this leaves alone
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let camera = camera_texture(&device, &blit_bind_layout, &sampler, (1, 1));
        let depth = camera_texture(&device, &blit_bind_layout, &sampler, (1, 1));
        let infrared = camera_texture(&device, &blit_bind_layout, &sampler, (1, 1));
        let patch_dummy = target(&device, (1, 1), WORK_FORMAT, "patch dummy").1;
        let patch_dummy_ring = target(&device, (1, 1), PREVIEW_FORMAT, "patch dummy ring")
            .0
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let patch_none = patch_reads(&device, &patch_bind_layout, &sampler, (&[], &patch_dummy), (&[], &patch_dummy_ring), None);
        let glyphs = {
            let (pixels, (width, height)) = text::glyph_atlas();
            let (_, texture, bind) = camera_texture(&device, &blit_bind_layout, &sampler, (*width, *height));
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
            queue.write_texture(texture.as_image_copy(), pixels, layout, texture.size());
            bind
        };
        let bound_target = |size| {
            let view = target(&device, size, WORK_FORMAT, "work").1;
            let bind = blit_bind(&device, &blit_bind_layout, &view, &sampler);
            (view, bind)
        };
        let (comp, comp_bind) = bound_target((width, height));
        let group = bound_target((width, height));
        let fade = bound_target((width, height));
        let scratch = [bound_target((width, height)), bound_target((width, height))];
        let (preview_texture, preview) = target(&device, PREVIEW_SIZE, PREVIEW_FORMAT, "program preview");
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (PREVIEW_SIZE.0 * PREVIEW_SIZE.1 * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        // dynamic offsets must be multiples of the GPU's alignment, so each pass's values take that much room
        let align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let uniform_stride = UNIFORM_BYTES.div_ceil(align) * align;
        let uniform = uniform_buffer(&device, &uniform_bind_layout, uniform_stride * 64);
        let three = three::Stage::new(&device, &queue, &pipelines.layouts);
        Engine {
            device,
            queue,
            size: (width, height),
            comp,
            comp_bind,
            group,
            fade,
            scratch,
            reduced: HashMap::new(),
            heavy_at_half: true,
            master_off: false,
            objects_at_half: false,
            pictures_keep_alpha: false,
            plugins_in_pictures: false,
            plugins_swept: Instant::now(),
            picture_fingerprint: 0,
            pictures_behind: HashSet::new(),
            budget_ms: None,
            lowering: Lowering::default(),
            born: Instant::now(),
            lowering_read: 0,
            bloom: None,
            bloom_pipelines,
            blur: None,
            blur_pipelines,
            star: None,
            star_pipelines,
            neon: None,
            neon_pipelines,
            fm: None,
            fm_pipelines,
            track: None,
            track_pipelines,
            centre,
            traces: HashMap::new(),
            trace_pipelines,
            uniform_bind_layout,
            blit_bind_layout,
            blit_layout,
            blit_shader,
            sampler,
            uniform,
            uniform_stride,
            values: Vec::new(),
            steps: Vec::new(),
            drawing_for: None,
            frame: Values([0.0; UNIFORM_FLOATS]),
            uniform_bytes: Vec::new(),
            pending: None,
            sims: HashMap::new(),
            sim_queue: Vec::new(),
            patch_last_good: HashMap::new(),
            patch_split: HashMap::new(),
            patch_memory: HashMap::new(),
            patch_ways: HashMap::new(),
            patch_drawn: HashMap::new(),
            patch_media: HashMap::new(),
            split_patches: true,
            patch_whole: Default::default(),
            picture_split: HashMap::new(),
            patch_targets: HashMap::new(),
            patch_none,
            patch_bind_layout,
            patch_dummy,
            patch_dummy_ring,
            videos: HashMap::new(),
            picture_clock: None,
            picture_videos: Vec::new(),
            fuse_effects: true,
            frames: DrawnCache::default(),
            plugins: DrawnCache::default(),
            turns: DrawnCache::default(),
            glides: HashMap::new(),
            picture_rings: [None, None],
            history_bind_layout,
            particle_bind_layout,
            pipelines: Taken::new(pipelines),
            dim_pipeline,
            flash_pipeline,
            transition_pipeline,
            texts: DrawnCache::default(),
            text_pipeline,
            stills: DrawnCache::default(),
            folders: HashMap::new(),
            image_pipeline,
            camera_pipeline,
            depth_pipeline,
            infrared_pipeline,
            camera,
            depth,
            infrared,
            devices: DrawnCache::default(),
            glyphs,
            blit_pipelines: HashMap::new(),
            video_pipeline,
            hap_pipeline,
            parts: HashMap::new(),
            preview_texture,
            preview,
            readback,
            timing: None,
            picture_pipeline,
            picture_alpha_pipeline,
            picture_ring_pipeline,
            picture_cell_pipeline,
            atlas: None,
            three,
        }
    }

    /// Time every pass on the GPU from now on, if the device has `TIMESTAMP_QUERY`; whether it does.
    pub fn time_passes(&mut self) -> bool {
        if self.timing.is_none() && self.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            self.timing = Some(Timing::new(&self.device, &self.queue));
        }
        self.timing.is_some()
    }

    /// The GPU milliseconds of each pass of the newest submission read back (a render or a
    /// batch of pictures), in order, each its own share (see `Timing::last`); a few frames
    /// old. Empty until `time_passes`.
    pub fn pass_times(&self) -> &[(String, f32)] {
        self.timing.as_ref().map_or(&[], |timing| &timing.last)
    }

    /// The layer each of `pass_times` drew for (None for the composition's own passes), in the same order.
    pub fn pass_layers(&self) -> &[Option<usize>] {
        self.timing.as_ref().map_or(&[], |timing| &timing.last_tags)
    }

    /// The layers drawn smaller than the show asks (`budget_ms`), each with its scale: the output is not the show.
    pub fn lowered(&self) -> &[(usize, f32)] {
        &self.lowering.layers
    }

    /// Give `lowering` the newest frame read back, if it has not seen it: its GPU time and each layer's share.
    fn report_to_lowering(&mut self, layers: usize) {
        let Some(budget) = self.budget_ms else {
            self.lowering = Lowering::default();
            return;
        };
        // shortcut: a layer index moved by an edit keeps the lowering of whatever is at its place now
        self.lowering.layers.retain(|(layer, _)| *layer < layers);
        // nothing measured (no `time_passes`): it stays as it is
        let Some(timing) = &self.timing else { return };
        if timing.taken == self.lowering_read {
            return;
        }
        self.lowering_read = timing.taken;
        let costs: Vec<(usize, f32)> =
            timing.last_tags.iter().zip(&timing.last).filter_map(|(tag, (_, ms))| tag.map(|layer| (layer, *ms))).collect();
        self.lowering.report(self.born.elapsed().as_secs_f32(), timing.span, budget, &costs);
    }

    /// The GPU milliseconds of that submission from its first pass's start to its last one's end:
    /// the frame's GPU time. 0 until `time_passes`.
    pub fn gpu_time(&self) -> f32 {
        self.timing.as_ref().map_or(0.0, |timing| timing.span)
    }

    /// A texture of the composition's size, bound for passes to read.
    fn bound_target(&self) -> (wgpu::TextureView, wgpu::BindGroup) {
        self.bound_target_of(self.size)
    }

    fn bound_target_of(&self, size: (u32, u32)) -> (wgpu::TextureView, wgpu::BindGroup) {
        let view = target(&self.device, size, WORK_FORMAT, "work").1;
        let bind = blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler);
        (view, bind)
    }

    /// The texture `base` names, and its binding for a pass to read it.
    fn view_of(&self, base: Base) -> &wgpu::TextureView {
        match base {
            Base::Comp => &self.comp,
            Base::Group => &self.group.0,
            Base::Part(part) => &self.parts[&part].0,
        }
    }

    fn bind_of(&self, base: Base) -> &wgpu::BindGroup {
        match base {
            Base::Comp => &self.comp_bind,
            Base::Group => &self.group.1,
            Base::Part(part) => &self.parts[&part].1,
        }
    }
}

/// A memory generator's pass gets the time and beat of the frame `prev` holds as `u.last` (its
/// step clock), on the output and as a picture, each keeping its own.
#[cfg(test)]
#[test]
fn a_memory_generator_gets_the_clock_of_its_last_frame() {
    let Gpu { device, queue, .. } = Gpu::open();
    let mut engine = Engine::new(device.clone(), queue, 64, 36);
    let clip = Clip::new("Life");
    let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Life", 1) };
    let show = Show { width: 64, height: 36, layers: vec![layer], ..Show::new() };
    let lasts =
        |engine: &Engine| -> Vec<[f32; 2]> { engine.values.iter().map(Values::last_clock).filter(|last| *last != [0.0; 2]).collect() };
    engine.render(&show, 1.0, &Signals { beat: 3.0, ..Signals::default() });
    assert!(lasts(&engine).is_empty());
    engine.render(&show, 2.0, &Signals { beat: 5.0, ..Signals::default() });
    assert_eq!(lasts(&engine), [[1.0, 3.0]]);

    let atlas = preview_texture(&device, (64, 36)).create_view(&Default::default());
    engine.render_pictures(&[(&clip, (0, 0), 0)], 7.0, &Signals { beat: 9.0, ..Signals::default() }, &atlas, 1, (64, 36));
    assert!(lasts(&engine).is_empty());
    engine.render_pictures(&[(&clip, (0, 0), 0)], 8.0, &Signals { beat: 10.0, ..Signals::default() }, &atlas, 1, (64, 36));
    assert_eq!(lasts(&engine), [[7.0, 9.0]]);
}

/// A gliding parameter starts at its value, eases towards a new one without overshooting, and
/// jumps after a pause; one that does not glide always jumps.
#[cfg(test)]
#[test]
fn a_gliding_parameter_eases_to_a_new_step() {
    let mut kept = None;
    let gliding = |index: usize| index == 0;
    let mut all = [0.25; MOST_VALUES];
    glide(&mut kept, &mut all, gliding, 10.0);
    assert_eq!(all[0], 0.25);
    let mut last = 0.25;
    for frame in 1..=30 {
        let mut all = [0.5; MOST_VALUES];
        glide(&mut kept, &mut all, gliding, 10.0 + frame as f32 / 60.0);
        assert!(all[0] > last && all[0] <= 0.5, "frame {frame}: {} after {last}", all[0]);
        assert_eq!(all[1], 0.5);
        last = all[0];
    }
    assert!(last > 0.49, "settled within half a second: {last}");
    // between two steps it rests on the nearer one: Corridor's Grid at 0.4 is 3.8 lines, so 4
    let corridor = GENERATORS.iter().find(|def| def.name == "Corridor").unwrap();
    let mut all = [0.4; MOST_VALUES];
    on_steps(&mut all, |index| corridor.glides(index), |index| corridor.reading(index));
    assert_eq!((all[1] * 7.0 + 1.0, all[0]), (4.0, 0.4));
    let mut all = [1.0; MOST_VALUES];
    glide(&mut kept, &mut all, gliding, 13.0);
    assert_eq!(all[0], 1.0);
}

/// The float offsets above match where WGSL lays out `struct U`.
#[cfg(test)]
#[test]
fn uniform_offsets_match_the_wgsl_struct() {
    let source = format!("{UNIFORM}\n@fragment fn fs() -> @location(0) vec4f {{ return vec4f(u.time); }}");
    let module = wgpu::naga::front::wgsl::parse_str(&source).unwrap();
    let (span, members) = module
        .types
        .iter()
        .find_map(|(_, ty)| match &ty.inner {
            wgpu::naga::TypeInner::Struct { members, span } if ty.name.as_deref() == Some("U") => Some((*span, members.clone())),
            _ => None,
        })
        .expect("no struct U");
    let offset = |name: &str| members.iter().find(|member| member.name.as_deref() == Some(name)).expect(name).offset as usize;
    assert_eq!(offset("time"), 0);
    assert_eq!(offset("cx"), 4 * CELL_AT);
    assert_eq!(offset("q"), 4 * Q_AT);
    assert_eq!(offset("audio"), 4 * AUDIO_AT);
    assert_eq!(offset("hist"), 4 * HIST_AT);
    assert_eq!(offset("last"), 4 * LAST_AT);
    assert_eq!(offset("spec"), 4 * SPEC_AT);
    assert_eq!(offset("own"), 4 * OWN_AT);
    assert_eq!(offset("chain"), 4 * CHAIN_AT);
    assert_eq!(span as usize, 4 * UNIFORM_FLOATS);
}
