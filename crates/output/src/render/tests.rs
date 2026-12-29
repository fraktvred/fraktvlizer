//! The output windows' recovery paths, on fake surfaces (`Surface`): what a real window only shows on hardware.
use super::main_loop::new_target;
use super::*;
use std::collections::VecDeque;

const RACE: &str = "Surface: Failed to wait for GPU to come idle";
const REFUSED: &str = "Surface does not support the adapter's queue family";

/// A window that answers as it is told: each configure takes the next of `configures` (an error's
/// description, or None for one that takes; it takes once they run out), each frame the next of `frames`
/// (a frame once they run out).
struct Fake {
    supported: bool,
    configures: VecDeque<Option<&'static str>>,
    frames: VecDeque<Acquired<()>>,
    configured: u32,
}

impl Fake {
    fn new() -> Fake {
        Fake { supported: true, configures: VecDeque::new(), frames: VecDeque::new(), configured: 0 }
    }
}

impl Surface for Fake {
    type Frame = ();

    fn supported(&self, _: &wgpu::Adapter) -> bool {
        self.supported
    }

    fn default_config(&self, _: &wgpu::Adapter, _: u32, _: u32) -> Option<wgpu::SurfaceConfiguration> {
        None
    }

    fn formats(&self, _: &wgpu::Adapter) -> (Vec<wgpu::TextureFormat>, bool) {
        (vec![wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba16Float], true)
    }

    fn configure(&mut self, _: &wgpu::Device, _: &wgpu::SurfaceConfiguration) -> Option<wgpu::Error> {
        self.configured += 1;
        let description = self.configures.pop_front().flatten()?;
        Some(wgpu::Error::Validation { source: "test".into(), description: description.into() })
    }

    fn next_frame(&mut self) -> Acquired<()> {
        self.frames.pop_front().unwrap_or(Acquired::Frame(()))
    }
}

fn open(gpu: &engine::Gpu, surface: Fake, hdr: bool) -> Target<Fake> {
    new_target((&gpu.adapter, &gpu.device, 4096, hdr), surface, (640, 360), true, false)
}

fn drew(acquired: Acquired<((), (u32, u32), wgpu::TextureFormat)>) -> bool {
    matches!(acquired, Acquired::Frame(_))
}

/// A trouble's retry is due: as if it began a `RETRY` ago.
fn age(target: &mut Target<Fake>) {
    if let Some((_, since)) = &mut target.trouble {
        *since -= RETRY;
    }
}

/// Needs a GPU (the seam takes a real device and adapter, which the fake ignores). A window whose
/// configure is refused gets `trouble` and draws nothing; it is configured again only after a
/// `RETRY`, and draws once a configure takes.
#[test]
fn a_window_whose_configure_fails_is_retried_after_a_second() {
    let gpu = engine::Gpu::open();
    let mut target = open(&gpu, Fake { configures: [Some(REFUSED), Some(REFUSED)].into(), ..Fake::new() }, false);
    assert!(target.trouble.is_some() && target.configured.is_none());
    assert!(!drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 1, "configured again within a RETRY");
    age(&mut target);
    assert!(!drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 2);
    assert!(target.trouble.is_some(), "a second refusal keeps the trouble");
    assert!(!drew(target.frame(&gpu.device)), "the kept trouble started its RETRY over");
    age(&mut target);
    assert!(drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 3);
    assert!(target.trouble.is_none());
    assert_eq!(target.configured, Some(((640, 360), wgpu::TextureFormat::Bgra8Unorm)));
}

/// A first configure that loses the `surface_race` is no trouble: the next frame configures it again.
#[test]
fn a_configure_that_lost_its_race_is_tried_at_the_next_frame() {
    let gpu = engine::Gpu::open();
    let mut target = open(&gpu, Fake { configures: [Some(RACE)].into(), ..Fake::new() }, false);
    assert!(target.trouble.is_none() && target.configured.is_none());
    assert!(drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 2);
}

/// A lost or outdated frame is skipped and the window configured again; a covered one is said so.
#[test]
fn a_lost_frame_is_skipped_and_its_window_configured_again() {
    let gpu = engine::Gpu::open();
    let frames = [Acquired::Stale, Acquired::Covered, Acquired::Skip].into();
    let mut target = open(&gpu, Fake { frames, ..Fake::new() }, false);
    assert!(!drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 2);
    assert!(matches!(target.frame(&gpu.device), Acquired::Covered));
    assert!(matches!(target.frame(&gpu.device), Acquired::Skip));
    assert!(drew(target.frame(&gpu.device)));
    assert_eq!(target.surface.configured, 2);
}

/// What a real surface says: lost, outdated and refused frames are all configured again.
#[test]
fn lost_outdated_and_refused_frames_are_stale() {
    use wgpu::CurrentSurfaceTexture as Current;
    let kind = |current| match acquired(current) {
        Acquired::Frame(_) => "frame",
        Acquired::Stale => "stale",
        Acquired::Covered => "covered",
        Acquired::Skip => "skip",
    };
    let kinds = [Current::Lost, Current::Outdated, Current::Validation, Current::Occluded, Current::Timeout].map(kind);
    assert_eq!(kinds, ["stale", "stale", "stale", "covered", "skip"]);
}

/// A surface the GPU can't draw to is never configured, keeps its place, and the windows after it draw.
#[test]
fn other_windows_keep_drawing_beside_one_in_trouble() {
    let gpu = engine::Gpu::open();
    let mut targets = [
        open(&gpu, Fake::new(), false),
        open(&gpu, Fake { supported: false, ..Fake::new() }, false),
        open(&gpu, Fake { configures: [Some(REFUSED)].into(), ..Fake::new() }, false),
        open(&gpu, Fake::new(), false),
    ];
    let drawn: Vec<bool> = targets.iter_mut().map(|target| drew(target.frame(&gpu.device))).collect();
    assert_eq!(drawn, [true, false, false, true]);
    assert!(targets[1].trouble.as_ref().is_some_and(|(why, _)| why.contains("GPU")), "unsupported says which setting");
    assert_eq!(targets[1].surface.configured, 0);
    let troubles = targets.iter().map(|target| target.trouble.as_ref().map(|(trouble, _)| trouble.as_str()));
    let problems = gpu_problems(false, 0, troubles);
    assert_eq!(problems.iter().map(|(problem, _)| &problem[..8]).collect::<Vec<_>>(), ["Screen 2", "Screen 3"]);
}

/// HDR picks the float format where the surface shows extended sRGB, and a change of format configures at once.
#[test]
fn hdr_picks_the_float_format() {
    let gpu = engine::Gpu::open();
    let mut target = open(&gpu, Fake::new(), true);
    assert_eq!(target.configured, Some(((640, 360), wgpu::TextureFormat::Rgba16Float)));
    target.pick_format(&gpu.adapter, false);
    target.configure(&gpu.device);
    assert_eq!(target.configured, Some(((640, 360), wgpu::TextureFormat::Bgra8Unorm)));
}

const SCREEN: (u32, u32) = (64, 36);
const SCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The render loop's turn without its windows, which `cargo test` can't open (`RenderLoop` holds
/// real surfaces): `encode_with_parts`, each window's `Mapper::encode` with its lights and overlay
/// into one submission, `submit_encoder`; then each window's picture read back.
struct Turns {
    device: wgpu::Device,
    queue: wgpu::Queue,
    engine: Engine,
    mapper: Mapper,
    windows: Vec<wgpu::Texture>,
}

impl Turns {
    fn new(gpu: &engine::Gpu, pipelines: engine::Pipelines, windows: usize) -> Turns {
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let window = || {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("test window"),
                size: wgpu::Extent3d { width: SCREEN.0, height: SCREEN.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let windows = (0..windows).map(|_| window()).collect();
        let engine = Engine::with_pipelines(device.clone(), queue.clone(), SCREEN.0, SCREEN.1, pipelines);
        let mut mapper = Mapper::new(device.clone(), queue.clone());
        mapper.time_passes();
        Turns { device, queue, engine, mapper, windows }
    }

    /// One turn; each window's pixels as RGBA rows (64 pixels are wgpu's 256-byte row alignment).
    fn turn(&mut self, show: &Show, setup: &Setup, editing: &Editing) -> Vec<Vec<u8>> {
        let signals = Signals::default();
        self.engine.encode_with_parts(show, 0.0, &signals, &[]);
        let mut encoder = self.engine.take_encoder();
        let lit = lights(show, setup, &signals);
        for (index, window) in self.windows.iter().enumerate() {
            let view = window.create_view(&Default::default());
            let lit = lit.get(index).map_or(&[][..], Vec::as_slice);
            let overlay = overlay(setup, editing, index, SCREEN);
            self.mapper.encode(&mut encoder, setup, index, self.engine.composition(), &[], lit, &view, SCREEN_FORMAT, SCREEN, &overlay);
        }
        self.engine.submit_encoder(encoder);
        self.windows.iter().map(|window| self.read(window)).collect()
    }

    fn read(&self, window: &wgpu::Texture) -> Vec<u8> {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (SCREEN.0 * SCREEN.1 * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SCREEN.0 * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(window.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, window.size());
        engine::submit(&self.queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        buffer.slice(..).get_mapped_range().expect("buffer not mapped").to_vec()
    }

    /// Turns until window 0's centre is `want`, giving the pipeline worker time; panics if it never is.
    fn until(&mut self, show: &Show, setup: &Setup, want: u8) {
        let start = Instant::now();
        loop {
            let got = centre(&self.turn(show, setup, &Editing::default())[0]);
            if got == want {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "still {got}, not {want}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Red of the centre pixel.
fn centre(pixels: &[u8]) -> u8 {
    pixels[((SCREEN.1 / 2 * SCREEN.0 + SCREEN.0 / 2) * 4) as usize]
}

fn white_layer() -> engine::Layer {
    engine::Layer { clips: vec![Some(Clip::new("Solid"))], playing: Some(0), ..engine::Layer::new("White", 1) }
}

fn show_of(layers: Vec<engine::Layer>) -> Show {
    Show { width: SCREEN.0, height: SCREEN.1, layers, ..Show::new() }
}

/// The render loop's store builds on a worker (`Pipelines::in_background`): a clip whose pipeline is
/// not built yet is left out of the frame, which is drawn at once with the rest. A patch is never
/// built ahead, so its first frame on a new store is always without it: had the turn waited for the
/// build, the black patch would cover the white. It still arrives, so it was building, not refused.
/// (`engine/tests/render/patch.rs` has its arrival and an edited patch playing on, not this frame.)
#[test]
fn a_clip_whose_pipeline_is_still_building_is_left_out_and_the_frame_never_waits() {
    let gpu = engine::Gpu::open();
    let mut turns = Turns::new(&gpu, engine::Pipelines::in_background(&gpu.device), 1);
    let setup = Setup { screens: vec![Screen::new("One")], ..Setup::default() };
    // Solid is built ahead by the worker: the first turns may come before it is
    turns.until(&show_of(vec![white_layer()]), &setup, 255);

    let mut patch = Patch { nodes: vec![engine::Node::new(1, engine::OUTPUT, [0.0; 2])], ..Patch::default() };
    let node = patch.add(engine::SHADER, [0.0; 2]);
    patch.nodes.iter_mut().find(|n| n.id == node).unwrap().code = "fn node(uv: vec2f) -> vec3f { return vec3f(0.0); }".into();
    patch.connect(node, 1, 0);
    let black = engine::Layer { clips: vec![Some(Clip { patch: Some(patch), ..Clip::new("Patch") })], ..white_layer() };
    let both = show_of(vec![white_layer(), black]);
    assert_eq!(centre(&turns.turn(&both, &setup, &Editing::default())[0]), 255, "the turn waited for the patch's pipeline");
    turns.until(&both, &setup, 0);
}

/// A screen deleted from the setup while its window is still open (the window thread closes it a
/// turn later): that window's next frame is black, the other screens draw as before, and the GPU
/// reports no error. Screen 2 was drawn first, antialiased and edited on, so the mapper held its
/// slices, multisampled picture and timing. (`tests/mapping.rs` draws only a screen never built.)
#[test]
fn a_screen_removed_while_drawing_goes_black_and_the_others_draw_on() {
    let gpu = engine::Gpu::open();
    let mut turns = Turns::new(&gpu, engine::Pipelines::new(&gpu.device), 2);
    let show = show_of(vec![white_layer()]);
    let two = Setup { screens: vec![Screen::new("One"), Screen { antialias: true, ..Screen::new("Two") }], ..Setup::default() };
    let editing = Editing { screens: vec![1], ..Editing::default() };
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let before = turns.turn(&show, &two, &editing);
    assert_eq!(centre(&before[0]), 255);
    assert!(centre(&before[1]) > 0, "screen 2 draws before it is removed");

    let one = Setup { screens: vec![two.screens[0].clone()], ..two.clone() };
    for _ in 0..2 {
        let after = turns.turn(&show, &one, &editing);
        assert_eq!(after[0], before[0], "the screen kept draws as before");
        assert!(after[1].chunks(4).all(|pixel| pixel[..3] == [0; 3]), "the removed screen's window is not black");
    }
    assert!(pollster::block_on(errors.pop()).is_none(), "the GPU reported an error");
}

/// An image's slot gets a thumbnail, moving or still, once its file is decoded; a video's never does.
#[test]
fn an_image_in_a_slot_is_pictured_and_a_video_is_not() {
    let gpu = engine::Gpu::open();
    let file = std::env::temp_dir().join(format!("fraktvlizer-slot-picture-{}.png", std::process::id()));
    engine::save_picture(&file, (2, 2), &[255; 16]).unwrap();
    let clips = [&*file, "loop.mov".as_ref(), &*file].map(|path| Some(Clip::video(path))).into();
    let show = Arc::new(show_of(vec![engine::Layer { clips, ..white_layer() }]));
    let wanted = Wanted { slots: vec![(0, 0), (0, 1)], stills: vec![(0, 2)], ..Wanted::default() };
    let ready: PreviewReady = Box::new(|| ());
    let (device, queue, store) = (gpu.device.clone(), gpu.queue.clone(), engine::Pipelines::new(&gpu.device));
    let mut pictures = Pictures::new(device, queue, store, Preview::default(), Arc::new(Mutex::new(ready)), Arc::default());
    let started = Instant::now();
    while pictures.cells.len() < 2 && started.elapsed().as_secs() < 10 {
        pictures.draw(Batch { show: show.clone(), wanted: wanted.clone(), time: 0.0, signals: Signals::default(), drew: false });
    }
    let _ = std::fs::remove_file(&file);
    let mut drawn: Vec<_> = pictures.cells.keys().copied().collect();
    drawn.sort();
    assert_eq!(drawn, [(0, 0), (0, 2)]);
}

#[test]
fn freeze_holds_a_picture_but_never_hides_blackout() {
    assert!(freeze_holds(true, false, false), "frozen on a live picture holds it");
    assert!(!freeze_holds(false, false, false), "not frozen, new pictures");
    assert!(!freeze_holds(true, true, false), "Blackout goes black while frozen");
    assert!(!freeze_holds(true, false, true), "after Blackout one live picture is made before holding");
}
