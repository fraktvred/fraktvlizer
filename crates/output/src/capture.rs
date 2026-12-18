//! Capture's grab of the composition: the part a frame takes, turned and scaled to the file's size
//! on the GPU, read back to the CPU without ever waiting for the GPU. The render thread does it
//! for each new composition while the UI asks (`Wants`); the pixels go to whoever asked, through a
//! channel. What is made of them (a video file, a still) is the UI's.
use engine::completion::Ring;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::{Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A quarter turn of the composition before the frame takes its part, so a landscape show can
/// fill an upright file whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Turn {
    #[default]
    None,
    /// Clockwise: the composition's left edge becomes the top.
    Right,
    Left,
}

impl Turn {
    /// The composition's size once turned.
    pub fn turned(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self == Turn::None { (width, height) } else { (height, width) }
    }
}

/// What a grab takes: a file of `size` pixels, its frame the largest of that aspect that fits the
/// (turned) composition, moved along the free side by `pan` (0 one end, 1 the other). `whole`
/// takes the whole turned composition at its own size instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub size: (u32, u32),
    pub turn: Turn,
    pub pan: f32,
    pub whole: bool,
}

impl Framing {
    /// The frame in the turned composition, in its pixels: left, top, width, height.
    pub fn frame(&self, composition: (u32, u32)) -> [f32; 4] {
        let (width, height) = self.turn.turned(composition);
        let (width, height) = (width.max(1) as f32, height.max(1) as f32);
        if self.whole {
            return [0.0, 0.0, width, height];
        }
        let aspect = self.size.0.max(1) as f32 / self.size.1.max(1) as f32;
        let (w, h) = if aspect <= width / height { (height * aspect, height) } else { (width, width / aspect) };
        let pan = if self.pan.is_finite() { self.pan.clamp(0.0, 1.0) } else { 0.5 };
        [(width - w) * pan, (height - h) * pan, w, h]
    }

    /// The file's size: `size`, or the turned composition's for `whole`.
    pub fn file_size(&self, composition: (u32, u32)) -> (u32, u32) {
        if self.whole { self.turn.turned(composition) } else { self.size }
    }
}

/// One grabbed picture: when its composition was made, its size, its RGBA rows tightly packed.
pub struct Grab {
    pub at: Instant,
    pub size: (u32, u32),
    pub rgba: Vec<u8>,
}

/// What the UI wants grabbed, read by the render thread at each new composition.
#[derive(Default)]
pub struct Wants {
    /// Every new composition, until taken away: for a take or the replay buffer.
    pub frames: Option<(Framing, SyncSender<Grab>)>,
    /// One picture each, then dropped: stills.
    pub stills: Vec<(Framing, Sender<Grab>)>,
    /// Stills drawn at this many times the composition's size (`Sharp`); the framing's size is
    /// the file's, at that scale.
    pub sharp: Vec<(f32, Framing, Sender<Grab>)>,
    /// Frames the receiver of `frames` had no room for, since the UI last took the count.
    pub dropped: u64,
}

pub type SharedCapture = Arc<Mutex<Wants>>;

/// Where a read's pixels go once the GPU has them.
enum To {
    Frames(SyncSender<Grab>),
    Still(Sender<Grab>),
}

/// What a read keeps beside the buffer the GPU copies one grab into.
struct Read {
    uniform: wgpu::Buffer,
    /// The picture's size and its padded row length in the buffer.
    size: (u32, u32),
    row: u32,
}

/// Reads in flight at most: the GPU is a frame or two behind, and a still may join a take.
const READS: usize = 6;

const SHADER: &str = r"
struct U { rect: vec4<f32>, turn: vec4<f32> };
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> u: U;
struct V { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var v: V;
    v.position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    v.uv = vec2<f32>(x, y);
    return v;
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    // where in the turned composition, then where that is in the composition itself
    let r = u.rect.xy + v.uv * u.rect.zw;
    var at = r;
    if (u.turn.x > 0.5) { at = vec2<f32>(r.y, 1.0 - r.x); }
    if (u.turn.x < -0.5) { at = vec2<f32>(1.0 - r.y, r.x); }
    let c = textureSampleLevel(picture, linear, at, 0.0);
    // the composition's values are display-ready; brighter than white (HDR boost) clips here
    return vec4<f32>(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
";

/// The file's pixels: 8 bits, display-ready values as the composition holds them.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The render thread's half of Capture.
pub(crate) struct Grabber {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// A texture per file size in use.
    targets: HashMap<(u32, u32), (wgpu::Texture, wgpu::TextureView)>,
    /// Each in use holds its picture's composition time and where it goes.
    reads: Ring<Read, (Instant, To)>,
    /// The frames being dropped now, if any, for the crash trail.
    dropping: Option<Dropping>,
}

/// A run of frames dropped in a row (2026-12-03: a take froze for 3.9 s while the output played,
/// and nothing said whether its grabs found no free read or the recorder no room).
struct Dropping {
    since: Instant,
    /// Frames that found every read still waiting for the GPU.
    no_read: u64,
    /// Frames the receiver's queue had no room for.
    full: u64,
    /// The run was noted once it lasted `LONG_DROP`.
    noted: bool,
}

/// A run of dropped frames this long goes in the crash trail; shorter ones are a busy moment.
const LONG_DROP: std::time::Duration = std::time::Duration::from_millis(250);

impl Grabber {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Grabber {
        let shader = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("capture"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    2,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("capture"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("capture"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Grabber {
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            layout,
            sampler,
            targets: HashMap::new(),
            reads: Ring::new(READS),
            dropping: None,
        }
    }

    /// A frame for `Wants::frames` dropped; the run's reason goes in the trail once it is long.
    fn dropped(&mut self, no_read: bool) {
        let run = self.dropping.get_or_insert(Dropping { since: Instant::now(), no_read: 0, full: 0, noted: false });
        if no_read {
            run.no_read += 1;
        } else {
            run.full += 1;
        }
        if !run.noted && run.since.elapsed() >= LONG_DROP {
            run.noted = true;
            let free = self.reads.free();
            engine::trail::note(format!(
                "grabs dropped for {} ms so far: {} found no free read, {} found the receiver full; {free} of {READS} reads free",
                run.since.elapsed().as_millis(),
                run.no_read,
                run.full
            ));
        }
    }

    /// A frame went through, or none is wanted: a long run of drops before it is noted with its length.
    fn drops_over(&mut self) {
        let Some(run) = self.dropping.take() else { return };
        if run.since.elapsed() >= LONG_DROP {
            engine::trail::note(format!(
                "grabs dropped for {} ms: {} found no free read, {} found the receiver full",
                run.since.elapsed().as_millis(),
                run.no_read,
                run.full
            ));
        }
    }

    /// Hand on the grabs the GPU has finished. Called once per loop turn.
    pub(crate) fn take_finished(&mut self, wants: &SharedCapture) {
        // what became of this turn's last frame for `Wants::frames`: Some(true) went through
        let mut went = None;
        self.reads.take_finished(|bytes, read, (at, to)| {
            let (width, height) = read.size;
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for row in 0..height as usize {
                let start = row * read.row as usize;
                rgba.extend_from_slice(&bytes[start..start + width as usize * 4]);
            }
            let grab = Grab { at, size: read.size, rgba };
            match to {
                To::Frames(sender) => {
                    let full = matches!(sender.try_send(grab), Err(TrySendError::Full(_)));
                    if full {
                        engine::lock(wants).dropped += 1;
                    }
                    went = Some(!full);
                }
                To::Still(sender) => {
                    let _ = sender.send(grab);
                }
            }
        });
        match went {
            Some(true) => self.drops_over(),
            Some(false) => self.dropped(false),
            None => {}
        }
    }

    /// Encode what the UI wants grabbed from this composition into `encoder`, after its passes.
    /// A grab that finds no free read is left out: a frame dropped, or a still taken next time.
    pub(crate) fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        composition: &wgpu::TextureView,
        size: (u32, u32),
        wants: &SharedCapture,
        at: Instant,
    ) {
        let mut asked: Vec<(Framing, To)> = Vec::new();
        {
            let mut wants = engine::lock(wants);
            if let Some((framing, sender)) = &wants.frames {
                asked.push((*framing, To::Frames(sender.clone())));
            } else {
                self.drops_over();
            }
            let free = self.reads.free();
            let stills = std::mem::take(&mut wants.stills);
            let room = free.saturating_sub(asked.len());
            let (now, later): (Vec<_>, Vec<_>) = stills.into_iter().enumerate().partition(|(index, _)| *index < room);
            wants.stills = later.into_iter().map(|(_, still)| still).collect();
            asked.extend(now.into_iter().map(|(_, (framing, sender))| (framing, To::Still(sender))));
        }
        if asked.is_empty() {
            return;
        }
        let (device, layout, sampler) = (self.device.clone(), self.layout.clone(), self.sampler.clone());
        let bind = |texture: &wgpu::TextureView, uniform: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("capture"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(texture) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
                ],
            })
        };
        for (framing, to) in asked {
            let file = framing.file_size(size);
            let file = (file.0.clamp(2, 8192), file.1.clamp(2, 8192));
            let Some(index) = self.free_read(file) else {
                if let To::Frames(_) = to {
                    engine::lock(wants).dropped += 1;
                    self.dropped(true);
                }
                continue;
            };
            let [x, y, w, h] = framing.frame(size);
            let (width, height) = framing.turn.turned(size);
            let (width, height) = (width.max(1) as f32, height.max(1) as f32);
            let turn = match framing.turn {
                Turn::None => 0.0,
                Turn::Right => 1.0,
                Turn::Left => -1.0,
            };
            let values: [f32; 8] = [x / width, y / height, w / width, h / height, turn, 0.0, 0.0, 0.0];
            let bytes: Vec<u8> = values.iter().flat_map(|value| value.to_ne_bytes()).collect();
            let read = self.reads.slot(index);
            self.queue.write_buffer(&read.kept.uniform, 0, &bytes);
            let group = bind(composition, &read.kept.uniform);
            let device = self.device.clone();
            let (texture, view) = self.targets.entry(file).or_insert_with(|| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("capture"),
                    size: wgpu::Extent3d { width: file.0, height: file.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                (texture, view)
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("capture"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
            let read = self.reads.slot(index);
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &read.buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(read.kept.row), rows_per_image: None },
                },
                wgpu::Extent3d { width: file.0, height: file.1, depth_or_array_layers: 1 },
            );
            self.reads.fill(index, (at, to), encoder);
        }
        let used: Vec<(u32, u32)> = self.reads.in_use().map(|read| read.size).collect();
        self.targets.retain(|size, _| used.contains(size));
    }

    /// A read for a picture of `size` that is not in use, made or remade for that size.
    fn free_read(&mut self, size: (u32, u32)) -> Option<usize> {
        let row = (size.0 * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let device = &self.device;
        let make = || {
            let buffer = |size, usage| {
                device.create_buffer(&wgpu::BufferDescriptor { label: Some("capture"), size, usage, mapped_at_creation: false })
            };
            (
                buffer(row as u64 * size.1 as u64, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                Read { uniform: buffer(32, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST), size, row },
            )
        };
        self.reads.claim(|read| read.size == size, make)
    }

    /// Let go of the textures of every file size but `size`: a Send screen's size dragged through
    /// a hundred sizes would otherwise keep a texture of each. Reads of another size are remade
    /// as they come free (`free_read`).
    pub(crate) fn keep_only(&mut self, size: (u32, u32)) {
        self.targets.retain(|kept, _| *kept == size);
    }
}

/// Compositions a sharp still's engine draws before it is grabbed, so feedback, trails, fluid and
/// particles have filled; about half a second (guess).
const WARM: u32 = 30;

/// Stills drawn sharp (`Wants::sharp`, user 2026-12-05): scaling the composition up made a bigger
/// file, not a sharper one, so a second engine draws the same show, time and signals at the scale
/// asked, and only while such a still waits. The live engine's size never changes: that would
/// clear what its memory effects hold, on the output. shortcut: the second engine starts empty,
/// so the still is of a moment `WARM` frames after it was asked (video starts its decoders again);
/// keep it running while Stills asks for a scale if stills must land on the frame pressed. During
/// Freeze the render loop hands it the held moment's time and signals, every frame the same.
pub(crate) struct Sharp {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: engine::Pipelines,
    /// The engine, its scale and the compositions it drew; None while no sharp still waits.
    drawing: Option<(engine::Engine, f32, u32)>,
    grabber: Grabber,
    /// The stills being grabbed from `drawing`, as `Grabber` takes them.
    grabbing: SharedCapture,
    /// The show's master chain is skipped, as on the main engine (`Wanted::master_off`).
    pub(crate) master_off: bool,
}

impl Sharp {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, pipelines: engine::Pipelines) -> Sharp {
        Sharp {
            device: device.clone(),
            queue: queue.clone(),
            pipelines,
            drawing: None,
            grabber: Grabber::new(device, queue),
            grabbing: Default::default(),
            master_off: false,
        }
    }

    /// Hand on the stills the GPU has finished. Called once per loop turn.
    pub(crate) fn take_finished(&mut self) {
        self.grabber.take_finished(&self.grabbing);
    }

    /// After each new composition: draw `show` at the scale the first sharp still asks, and grab
    /// the stills of that scale once it has drawn `WARM` times. `largest` is the GPU's largest side.
    pub(crate) fn draw(&mut self, wants: &SharedCapture, show: &engine::Show, time: f32, signals: &engine::Signals, largest: u32) {
        let waiting = engine::lock(&self.grabbing).stills.len();
        let asked = engine::lock(wants).sharp.first().map(|(scale, ..)| *scale);
        let Some(scale) = self.drawing.as_ref().filter(|_| waiting > 0).map(|(_, scale, _)| *scale).or(asked) else {
            self.drawing = None;
            return;
        };
        let fits = (largest.min(8192) as f32 / show.width.max(show.height).max(1) as f32).max(1.0);
        let size = sharp_size((show.width, show.height), scale.min(fits));
        if !self.drawing.as_ref().is_some_and(|(_, drew, ..)| *drew == scale) {
            let mut engine =
                engine::Engine::with_pipelines(self.device.clone(), self.queue.clone(), size.0, size.1, self.pipelines.clone());
            // a still is no live frame: every generator at its whole size
            engine.heavy_at_half = false;
            self.drawing = Some((engine, scale, 0));
        }
        // a resized composition resizes this engine too, in `encode`
        let Some((engine, scale, drawn)) = &mut self.drawing else { return };
        engine.master_off = self.master_off;
        engine.encode_with_parts(&engine::Show { width: size.0, height: size.1, ..show.clone() }, time, signals, &[]);
        *drawn += 1;
        let mut encoder = engine.take_encoder();
        if *drawn >= WARM {
            let mut wants = engine::lock(wants);
            let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut wants.sharp).into_iter().partition(|(of, ..)| of == scale);
            wants.sharp = later;
            drop(wants);
            engine::lock(&self.grabbing).stills.extend(now.into_iter().map(|(_, framing, sender)| (framing, sender)));
            self.grabber.encode(&mut encoder, engine.composition(), size, &self.grabbing, Instant::now());
        }
        engine.submit_encoder(encoder);
    }
}

/// A composition of `size` drawn `scale` times larger.
fn sharp_size((width, height): (u32, u32), scale: f32) -> (u32, u32) {
    let side = |value: u32| ((value as f32 * scale).round() as u32).max(1);
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a GPU. A 16 × 8 composition, red in its top-left quarter, grabbed whole and turned
    /// right: the red lands top right of the upright 8 × 16 file, as a clockwise turn has it.
    #[test]
    fn a_turned_grab_reads_back_turned() {
        let engine::Gpu { device, queue, .. } = engine::Gpu::open();
        let (width, height) = (16u32, 8u32);
        let composition = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| if x < width / 2 && y < height / 2 { [255, 0, 0, 255] } else { [0, 0, 0, 255] }))
            .collect();
        queue.write_texture(
            composition.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
            composition.size(),
        );
        let view = composition.create_view(&Default::default());
        let wants: SharedCapture = Default::default();
        let (send, receive) = std::sync::mpsc::channel();
        engine::lock(&wants).stills.push((Framing { size: (1, 1), turn: Turn::Right, pan: 0.5, whole: true }, send));
        let mut grabber = Grabber::new(&device, &queue);
        let mut encoder = device.create_command_encoder(&Default::default());
        grabber.encode(&mut encoder, &view, (width, height), &wants, Instant::now());
        engine::submit(&queue, [encoder.finish()]);
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        grabber.take_finished(&wants);
        let grab = receive.try_recv().expect("the still came back");
        assert_eq!(grab.size, (height, width));
        let red = |x: u32, y: u32| grab.rgba[((y * grab.size.0 + x) * 4) as usize] > 128;
        assert!(red(6, 1) && !red(1, 1) && !red(6, 14) && !red(1, 14), "the red quarter is not top right");
    }

    /// Needs a GPU. A 2× still comes back at twice the composition's pixels after `WARM` frames,
    /// and the second engine goes once it is grabbed.
    #[test]
    fn a_sharp_still_is_drawn_at_its_scale() {
        let engine::Gpu { device, queue, .. } = engine::Gpu::open();
        let mut sharp = Sharp::new(&device, &queue, engine::Pipelines::new(&device));
        let show = engine::Show { width: 64, height: 32, ..engine::Show::demo() };
        let wants: SharedCapture = Default::default();
        let (send, receive) = std::sync::mpsc::channel();
        engine::lock(&wants).sharp.push((2.0, Framing { size: (128, 64), turn: Turn::None, pan: 0.5, whole: false }, send));
        let signals = engine::Signals::default();
        for turn in 0..WARM + 3 {
            sharp.draw(&wants, &show, turn as f32 / 60.0, &signals, 8192);
            device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
            sharp.take_finished();
        }
        assert_eq!(receive.try_recv().expect("the still came back").size, (128, 64));
        assert!(sharp.drawing.is_none() && engine::lock(&wants).sharp.is_empty());
        assert_eq!(sharp_size((1920, 1080), 1.5), (2880, 1620));
    }

    #[test]
    fn a_frame_is_the_largest_of_its_aspect_that_fits() {
        let reel = Framing { size: (1080, 1920), turn: Turn::None, pan: 0.5, whole: false };
        let [x, y, w, h] = reel.frame((1920, 1080));
        assert_eq!((y, h), (0.0, 1080.0));
        assert!((w - 607.5).abs() < 0.01 && (x - (1920.0 - 607.5) / 2.0).abs() < 0.01);
        // turned, the 16:9 composition fills a 9:16 file whole
        let turned = Framing { turn: Turn::Right, ..reel };
        assert_eq!(turned.frame((1920, 1080)), [0.0, 0.0, 1080.0, 1920.0]);
        // wider than the composition: the frame moves up and down
        let cinema = Framing { size: (2560, 1080), turn: Turn::None, pan: 1.0, whole: false };
        let [x, y, w, h] = cinema.frame((1920, 1080));
        assert_eq!((x, w), (0.0, 1920.0));
        assert!((h - 810.0).abs() < 0.01 && (y - 270.0).abs() < 0.01);
        // the whole composition, turned, at its own size
        let whole = Framing { whole: true, turn: Turn::Left, ..reel };
        assert_eq!((whole.frame((1920, 1080)), whole.file_size((1920, 1080))), ([0.0, 0.0, 1080.0, 1920.0], (1080, 1920)));
        assert_eq!(Framing { pan: f32::NAN, ..reel }.frame((1920, 1080)), reel.frame((1920, 1080)));
    }
}
