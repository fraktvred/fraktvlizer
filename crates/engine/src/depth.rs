//! The Azure Kinect's depth, through the `kinect` crate: no driver, no SDK, the depth decoded in
//! the app. Run the way the camera is (`camera.rs`): one stream for the whole process on the
//! "kinect" worker, started when a clip first draws it and stopped `IDLE` after the last one did,
//! its newest frame read by every engine.
//!
//! The worker decodes each frame on the GPU (`GpuDecode`, the `kinect` crate's shader) into one
//! picture, `packed` RGBA, that every engine binds; a mode the shader does not decode goes through
//! the CPU decode and is uploaded as that RGBA. `DEPTH_FRAGMENT` draws it grey between the clip's
//! Near (white) and Far (black).
//!
//! shortcut: the wide binned mode only; the others come with the clip's Wide / Narrow choice.
use crate::camera::{Frame, Pixels};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const MODE: kinect::Mode = kinect::Mode::WfovBinned;
const FPS: u32 = 30;
/// The distance the packed depth and Near / Far reach, in metres: past the farthest mode's 5.46 m.
pub const DEPTH_RANGE_M: f32 = 6.0;

/// A depth clip's parameters: the camera's Fill and Mirror, then Near and Far as shares of
/// `DEPTH_RANGE_M`, at the wide binned mode's own reach, 0.25 to 2.88 m.
pub const DEPTH_PARAMS: [(&str, f32); 4] = [("Fill", 1.0), ("Mirror", 1.0), ("Near", 0.25 / DEPTH_RANGE_M), ("Far", 2.88 / DEPTH_RANGE_M)];

pub const DEPTH_ABOUT: &str = "An Azure Kinect's depth, grey from *Near* (white) to *Far* (black); \
    nothing measured is black. Needs USB 3.";

/// How a depth clip's value at `index` reads: Near and Far in metres.
pub fn depth_reading(index: usize) -> crate::Reading {
    match index {
        2 | 3 => crate::Reading::Range { min: 0.0, max: DEPTH_RANGE_M },
        _ => crate::Reading::Plain,
    }
}
const IDLE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    running: bool,
    wanted: Option<Instant>,
    failed: Option<Instant>,
    error: Option<String>,
    frame: Option<Frame>,
    serial: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// Why the depth camera gives no picture, when it tried and failed.
pub fn depth_error() -> Option<String> {
    crate::lock(&STATE).error.clone()
}

/// The newest depth picture, starting the stream, decoding on `device`, when it is not running.
/// Never waits.
pub(crate) fn newest(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Frame> {
    let mut state = crate::lock(&STATE);
    state.wanted = Some(Instant::now());
    if !state.running && state.failed.is_none_or(|at| at.elapsed() > RETRY) {
        state.running = stream(device.clone(), queue.clone());
    }
    state.frame.clone()
}

/// Put `depth` (millimetres, 0 = no reading) of `size` in as the newest depth frame and hold off a
/// real stream: for tests, which must never open a Kinect.
#[doc(hidden)]
pub fn put_test_depth(size: (u32, u32), depth: &[u16]) {
    let mut state = crate::lock(&STATE);
    state.running = true;
    state.serial += 1;
    state.frame = Some(Frame { serial: state.serial, size, pixels: Pixels::Rgba(Arc::new(packed(depth))) });
}

/// Start the "kinect" worker; whether it started.
fn stream(device: wgpu::Device, queue: wgpu::Queue) -> bool {
    let mut once = Some(move || ended(read_frames(&device, &queue)));
    crate::worker::named("kinect", crate::worker::After::Stop)
        // the depth clip's inspector says it (`depth_error`)
        .says_itself()
        .on_stop(|_| ended(Err("The depth camera stopped (crash.log in the settings folder has why)".into())))
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .is_ok()
}

fn ended(result: Result<(), String>) {
    let mut state = crate::lock(&STATE);
    (state.running, state.frame) = (false, None);
    if let Err(error) = result {
        (state.failed, state.error) = (Some(Instant::now()), Some(error));
    }
}

/// Stream until nothing has drawn the depth for `IDLE`; the camera is stopped when `kinect` drops.
fn read_frames(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
    let mut kinect = kinect::Kinect::open().map_err(|e| format!("The depth camera did not start: {e}"))?;
    let json = kinect.calibration_json().map_err(|e| format!("The depth camera did not start: {e}"))?;
    let block = kinect.start(MODE, FPS).map_err(|e| format!("The depth camera did not start: {e}"))?;
    let mut decoder = kinect::Decoder::new(MODE, &block, &json).map_err(|e| format!("The depth camera's calibration: {e}"))?;
    let mut gpu = decoder.gpu_tables().map(|tables| GpuDecode::new(device, queue, &tables));
    crate::trail::note(if gpu.is_some() { "kinect: streaming, decoded on the GPU" } else { "kinect: streaming, decoded on the CPU" });
    let (width, height) = MODE.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    loop {
        if crate::lock(&STATE).wanted.is_none_or(|at| at.elapsed() > IDLE) {
            return Ok(());
        }
        let decoded = kinect.next_frame(Duration::from_millis(500), |raw| match &mut gpu {
            Some(gpu) => {
                let params = decoder.follow(raw)?;
                gpu.decode(device, queue, raw, &params);
                Ok(Pixels::Texture(gpu.picture.clone()))
            }
            None => decoder.decode(raw, &mut depth, &mut ir).map(|()| Pixels::Rgba(Arc::new(packed(&depth)))),
        });
        let pixels = match decoded.map_err(|e| format!("The depth camera stopped: {e}"))? {
            Some(Ok(pixels)) => pixels,
            Some(Err(e)) => return Err(format!("A depth frame did not decode: {e}")),
            None => continue,
        };
        let mut state = crate::lock(&STATE);
        state.serial += 1;
        state.frame = Some(Frame { serial: state.serial, size: (width as u32, height as u32), pixels });
        state.error = None;
    }
}

/// Packs the decode's millimetres into the picture as `packed` does.
fn pack_shader() -> String {
    format!(
        "
@group(0) @binding(0) var<storage, read> depth: array<u32>;
@group(0) @binding(1) var picture: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size({side}, {side})
fn pack(@builtin(global_invocation_id) id: vec3u) {{
    let size = textureDimensions(picture);
    if id.x >= size.x || id.y >= size.y {{
        return;
    }}
    let mm = depth[id.y * size.x + id.x];
    if mm == 0u {{
        textureStore(picture, id.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        return;
    }}
    let v = min(f32(mm) / {range_mm:?}f * 255.0, 255.0);
    let whole = floor(v);
    textureStore(picture, id.xy, vec4f(whole / 255.0, round((v - whole) * 255.0) / 255.0, 1.0, 1.0));
}}",
        side = kinect::gpu::WORKGROUP_SIDE,
        range_mm = DEPTH_RANGE_M * 1000.0,
    )
}

/// The depth decode on the GPU, for one mode: the raw frame in, the depth and IR as buffers and the depth
/// packed into `picture`, which every engine binds and which is filled in place frame by frame. Everything
/// is queued on the one queue, so a draw submitted after a decode sees its picture whole.
#[doc(hidden)]
pub struct GpuDecode {
    project: wgpu::ComputePipeline,
    conclude: wgpu::ComputePipeline,
    pack: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    pack_bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    raw: wgpu::Buffer,
    rotate: wgpu::Buffer,
    depth: wgpu::Buffer,
    ir: wgpu::Buffer,
    /// The rotation table uploaded last (`FrameParams::rotation_built`).
    rotation_built: Option<u64>,
    size: (u32, u32),
    pub picture: wgpu::Texture,
}

impl GpuDecode {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, tables: &kinect::gpu::Tables) -> GpuDecode {
        let (width, height) = tables.mode.size();
        let pixels = (width * height) as u64;
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = |binding| entry(binding, wgpu::BufferBindingType::Storage { read_only: true });
        let written = |binding| entry(binding, wgpu::BufferBindingType::Storage { read_only: false });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("depth decode"),
            entries: &[entry(0, wgpu::BufferBindingType::Uniform), read(1), read(2), read(3), read(4), written(5), written(6), written(7)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("depth decode"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth decode"),
            source: wgpu::ShaderSource::Wgsl(kinect::gpu::shader().into()),
        });
        let pipeline = |layout: Option<&wgpu::PipelineLayout>, module: &wgpu::ShaderModule, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout,
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let project = pipeline(Some(&pipeline_layout), &module, "project");
        let conclude = pipeline(Some(&pipeline_layout), &module, "conclude");
        let pack_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth pack"),
            source: wgpu::ShaderSource::Wgsl(pack_shader().into()),
        });
        let pack = pipeline(None, &pack_module, "pack");

        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let (upload, read_back) = (storage | wgpu::BufferUsages::COPY_DST, storage | wgpu::BufferUsages::COPY_SRC);
        let uniform =
            buffer("depth uniform", kinect::gpu::UNIFORM_BYTES as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let raw = buffer("depth raw", tables.mode.frame_bytes() as u64, upload);
        let rotate = buffer("depth rotate", pixels * 6 * 4, upload);
        let per_pixel = buffer("depth per pixel", pixels * 16, upload);
        let lookup = buffer("depth lookup", tables.lookup.len() as u64 * 4, upload);
        let proj = buffer("depth proj", pixels * kinect::gpu::PROJ_FLOATS as u64 * 4, storage);
        let depth = buffer("depth", pixels * 4, read_back);
        let ir = buffer("depth ir", pixels * 4, read_back);
        queue.write_buffer(&per_pixel, 0, &floats(tables.per_pixel.as_flattened()));
        queue.write_buffer(&lookup, 0, &floats(&tables.lookup));
        let entries: Vec<_> = [&uniform, &raw, &rotate, &per_pixel, &lookup, &proj, &depth, &ir]
            .into_iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry { binding: binding as u32, resource: buffer.as_entire_binding() })
            .collect();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("depth decode"), layout: &layout, entries: &entries });

        let size = (width as u32, height as u32);
        let picture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth picture"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::PREVIEW_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let view = picture.create_view(&Default::default());
        let pack_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("depth pack"),
            layout: &pack.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: depth.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        GpuDecode { project, conclude, pack, bind, pack_bind, uniform, raw, rotate, depth, ir, rotation_built: None, size, picture }
    }

    /// Decodes one frame; `params` from `Decoder::follow` for this frame.
    pub fn decode(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, raw: &[u8], params: &kinect::gpu::FrameParams) {
        if self.rotation_built != Some(params.rotation_built) {
            queue.write_buffer(&self.rotate, 0, &floats(&params.rotate));
            self.rotation_built = Some(params.rotation_built);
        }
        queue.write_buffer(&self.uniform, 0, &params.uniform);
        queue.write_buffer(&self.raw, 0, raw);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("depth decode") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("depth decode"), timestamp_writes: None });
            let side = kinect::gpu::WORKGROUP_SIDE;
            let groups = (self.size.0.div_ceil(side), self.size.1.div_ceil(side));
            pass.set_bind_group(0, &self.bind, &[]);
            for pipeline in [&self.project, &self.conclude] {
                pass.set_pipeline(pipeline);
                pass.dispatch_workgroups(groups.0, groups.1, 1);
            }
            pass.set_pipeline(&self.pack);
            pass.set_bind_group(0, &self.pack_bind, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        queue.submit([encoder.finish()]);
    }

    /// The last frame's depth in millimetres and IR, read back: for the test that holds it to the CPU decode.
    pub fn read(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> (Vec<u16>, Vec<u16>) {
        let bytes = self.depth.size();
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("depth readback"),
            size: bytes * 2,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("depth readback") });
        encoder.copy_buffer_to_buffer(&self.depth, 0, &readback, 0, bytes);
        encoder.copy_buffer_to_buffer(&self.ir, 0, &readback, bytes, bytes);
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        let mapped = readback.slice(..).get_mapped_range().expect("mapped");
        let words: Vec<u16> = mapped.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w) as u16).collect();
        let (depth, ir) = words.split_at(words.len() / 2);
        (depth.to_vec(), ir.to_vec())
    }
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Millimetres into the 8-bit texture without losing them: the share `v` of `DEPTH_RANGE_M` in 255ths
/// is red's whole part plus green's 255ths of it, and blue is 1 where there is a reading. Each channel is
/// a sum the sampler's linear filter keeps, so `(r + g / 255) / b` in the shader is the depth averaged
/// over the readings around, never pulled toward the 0 of a pixel without one.
fn packed(depth: &[u16]) -> Vec<u8> {
    depth
        .iter()
        .flat_map(|&mm| {
            if mm == 0 {
                return [0, 0, 0, 255];
            }
            let v = (mm as f32 / (DEPTH_RANGE_M * 1000.0) * 255.0).min(255.0);
            let whole = v.floor();
            [whole as u8, ((v - whole) * 255.0).round() as u8, 255, 255]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// The millimetres the shader reads back from one packed pixel, alone.
    fn unpacked(pixel: &[u8]) -> f32 {
        (pixel[0] as f32 / 255.0 + pixel[1] as f32 / 255.0 / 255.0) / (pixel[2] as f32 / 255.0) * super::DEPTH_RANGE_M * 1000.0
    }

    #[test]
    fn packed_depth_comes_back_within_a_tenth_of_a_millimetre() {
        let picture = super::packed(&[250, 1234, 2880, 5460]);
        for (pixel, mm) in picture.chunks(4).zip([250.0, 1234.0, 2880.0, 5460.0]) {
            assert!((unpacked(pixel) - mm).abs() < 0.1, "{mm} mm came back as {}", unpacked(pixel));
        }
    }

    #[test]
    fn no_reading_has_no_weight_and_is_opaque() {
        assert_eq!(super::packed(&[0]), [0, 0, 0, 255]);
    }
}
