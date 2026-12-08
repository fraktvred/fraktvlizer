//! Needs a GPU (any adapter wgpu finds). Draws real frames and reads them back.
use engine::hap::Format;
use engine::{
    Blend, Clip, Crossfade, Crossfader, Deck, EFFECTS, Effect, Engine, Fade, GENERATORS, Group, Held, Layer, Master, Modulation, Node,
    OPERATORS, OUTPUT, PREVIEW_SIZE, Param, Patch, Pipelines, SHADER, Shape, Show, Side, Signals, Source, Transition, TransitionKind,
    check_patch, spectrum_hz,
};

mod compositing;
mod effects;
mod generators;
mod looks;
mod media;
mod patch;
mod three;
mod transitions;

fn engine() -> Engine {
    let (device, queue) = gpu();
    Engine::new(device, queue, 64, 36)
}

fn layer(generator: &str, blend: Blend, opacity: f32) -> Layer {
    Layer { blend, opacity: Param::new(opacity), clips: vec![Some(Clip::new(generator))], playing: Some(0), ..Layer::new(generator, 1) }
}

fn show(layers: Vec<Layer>) -> Show {
    Show { width: 64, height: 36, master: Master::default(), layers, ..Show::new() }
}

/// Red channel of the centre pixel of the composition.
fn centre_of(engine: &mut Engine, show: &Show, signals: &Signals) -> i32 {
    engine.render(show, 0.0, signals);
    let pixels = engine.read_preview();
    assert_eq!(pixels.len(), (PREVIEW_SIZE.0 * PREVIEW_SIZE.1 * 4) as usize);
    pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize] as i32
}

fn near(got: i32, want: i32) {
    assert!((got - want).abs() <= 2, "got {got}, want {want}");
}

fn centre(engine: &mut Engine, layers: Vec<Layer>) -> i32 {
    centre_of(engine, &show(layers), &Signals::default())
}

/// Saves a preview-sized frame for looking, as PNG (`engine::save_picture`).
fn save_shot(path: impl AsRef<std::path::Path>, pixels: &[u8]) {
    engine::save_picture(path.as_ref(), PREVIEW_SIZE, pixels).unwrap();
}

/// The device and queue `engine()` drew with; one per test process, so a texture made here can be
/// drawn into by any engine of the same test.
fn gpu() -> (wgpu::Device, wgpu::Queue) {
    GPU.get_or_init(open_gpu).clone()
}

static GPU: std::sync::OnceLock<(wgpu::Device, wgpu::Queue)> = std::sync::OnceLock::new();

fn open_gpu() -> (wgpu::Device, wgpu::Queue) {
    let gpu = engine::Gpu::open();
    (gpu.device, gpu.queue)
}

/// Red channel of the centre pixel of a 64 × 36 texture, read back from the GPU.
fn texture_centre(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> i32 {
    texture_at(device, queue, texture, 32, 18)
}

/// Red channel of the pixel at (`x`, `y`) of a 64 × 36 texture.
fn texture_at(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, x: usize, y: usize) -> i32 {
    texture_pixels(device, queue, texture)[y * 256 + x * 4] as i32
}

/// The bytes of a 64 × 36 texture, 256 a row.
fn texture_pixels(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256 * 36,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: None };
    encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, texture.size());
    engine::submit(queue, [encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    buffer.slice(..).get_mapped_range().unwrap().to_vec()
}

/// A layer playing `patch` at full opacity.
fn patched(patch: &Patch) -> Layer {
    Layer { clips: vec![Some(Clip { patch: Some(patch.clone()), ..Clip::new("Patch") })], ..layer("Patch", Blend::Normal, 1.0) }
}

/// A solid grey clip at `level` 0..1.
fn grey(level: f32) -> Clip {
    let mut clip = Clip::new("Solid");
    clip.params[2] = Param::new(level);
    clip
}

/// Red channel at `x` (0..1 across) on the middle row.
fn red_at(engine: &mut Engine, show: &Show, signals: &Signals, x: f32) -> i32 {
    engine.render(show, 0.0, signals);
    let pixels = engine.read_preview();
    let column = ((PREVIEW_SIZE.0 as f32 - 1.0) * x) as u32;
    pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + column) * 4) as usize] as i32
}
