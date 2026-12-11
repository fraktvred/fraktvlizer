//! Opening the GPU: the one place that decides which backend, adapter, limits and features the
//! app draws with. The app (`output::open_gpu`), the GPU tests and the benchmarks all open it
//! here, so a test or a benchmark measures the device the app runs on (2026-11-14: they each
//! opened their own, with wgpu's defaults, which on Windows need not be the app's backend).
//!
//! Game overlays' Vulkan layers are kept out by `VK_LOADER_LAYERS_DISABLE`, which must be set
//! before any thread starts: the app's `main` sets it, and `.cargo/config.toml` sets it for
//! everything cargo runs (tests, benchmarks, `cargo run`).

/// Held for reading by every submit (`submit`), for writing while a surface takes its first configure.
static SUBMITS: std::sync::RwLock<()> = std::sync::RwLock::new(());

thread_local! { static HOLDS_SUBMITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Sends `buffers` to the GPU, waiting while a surface takes its first configure (`hold_submits`).
/// Every submit of the app goes through here (clippy's `disallowed-methods`).
#[allow(clippy::disallowed_methods)]
pub fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(queue: &wgpu::Queue, buffers: I) -> wgpu::SubmissionIndex {
    // the thread holding them back may submit itself
    let _turn = (!HOLDS_SUBMITS.get()).then(|| SUBMITS.read().unwrap_or_else(|poisoned| poisoned.into_inner()));
    queue.submit(buffers)
}

/// Keeps every other thread from submitting until it is dropped. wgpu 30 waits for the GPU to be
/// idle in a surface's configure and fails it when another thread submits meanwhile; a surface
/// whose first configure failed has no error sink, and its first frame then panics inside wgpu
/// (2026-12-08: a floating monitor opened while the output played). Hold it around whatever makes
/// a new surface on this thread; the wait is the GPU finishing what it has.
pub fn hold_submits() -> HeldSubmits {
    let guard = SUBMITS.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    HOLDS_SUBMITS.set(true);
    HeldSubmits(guard)
}

/// `hold_submits`' hold, let go when dropped.
pub struct HeldSubmits(#[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>);

impl Drop for HeldSubmits {
    fn drop(&mut self) {
        HOLDS_SUBMITS.set(false);
    }
}

/// The GPU everything draws with: the engine, the output windows and the control window share
/// one device, so the previews are textures the UI draws directly.
#[derive(Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// The fastest GPU, chosen before any window exists. The output windows check it can draw to
    /// them when the first one opens (`render_loop`). Panics when there is none.
    ///
    /// The device keeps wgpu's own error handler, which panics on every error; the app replaces it
    /// with one that lets a lost surface configure pass (`output::open_gpu`).
    pub fn open() -> Gpu {
        Gpu::open_preferring(None)
    }

    /// As `open`, with the GPU named `prefer` (as `Gpu::names` lists it) where there is one by
    /// that name: Settings › GPU, on a laptop with two. A name not found (another computer's) opens the fastest.
    pub fn open_preferring(prefer: Option<&str>) -> Gpu {
        let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() };
        let (instance, fastest) = adapter(&options);
        let named = prefer.and_then(|name| {
            let all = pollster::block_on(instance.enumerate_adapters(fastest.get_info().backend.into()));
            all.into_iter().find(|adapter| adapter.get_info().name == name)
        });
        let adapter = named.unwrap_or(fastest);
        // egui wants 8192-pixel textures for large displays; wgpu's default limits have them
        // timestamps for the GPU timings in the status bar, where the GPU has them; BC textures for
        // HAP files (`hap.rs`), which every desktop GPU has (without them HAP goes to ffmpeg)
        let required_features = adapter.features() & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TEXTURE_COMPRESSION_BC);
        // buffers as big as the GPU takes: the default 256 MB refused a scanned OBJ of 1.3M triangles
        // (its faces are 283 MB) and the panic stopped the pictures thread (2026-12-11)
        let limits = wgpu::Limits {
            max_texture_dimension_2d: crate::MAX_SIDE,
            max_buffer_size: adapter.limits().max_buffer_size,
            ..wgpu::Limits::default()
        };
        let descriptor =
            wgpu::DeviceDescriptor { label: Some("fraktvlizer"), required_features, required_limits: limits, ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).expect("could not open the GPU");
        Gpu { instance, adapter, device, queue }
    }
}

impl Gpu {
    /// The names of the GPUs the app can draw with, on the backend it uses, for Settings › GPU.
    pub fn names(&self) -> Vec<String> {
        let all = pollster::block_on(self.instance.enumerate_adapters(self.adapter.get_info().backend.into()));
        let mut names: Vec<String> = all.iter().map(|adapter| adapter.get_info().name).collect();
        names.dedup();
        names
    }
}

/// The instance and adapter for `options`.
///
/// Windows: Vulkan before DX12. wgpu's DX12 compiles shaders with FXC unless dxcompiler.dll ships
/// beside the app, and FXC took 28 s for the built-in shaders where Vulkan took 2 (Wireframe alone
/// 24 s; RTX 3080, 2026-11-14), so every generator, effect and patch edit would wait. DX12 stays
/// the fallback where there is no Vulkan driver. `WGPU_BACKEND` (vulkan, dx12, metal, gl)
/// overrides the choice: a way out where a driver misbehaves.
fn adapter(options: &wgpu::RequestAdapterOptions) -> (wgpu::Instance, wgpu::Adapter) {
    let from_env = wgpu::InstanceDescriptor::new_without_display_handle_from_env;
    let preferred = (cfg!(windows) && wgpu::Backends::from_env().is_none()).then(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..from_env() });
        let adapter = pollster::block_on(instance.request_adapter(options)).ok()?;
        Some((instance, adapter))
    });
    preferred.flatten().unwrap_or_else(|| {
        let instance = wgpu::Instance::new(from_env());
        let adapter = pollster::block_on(instance.request_adapter(options)).expect("no GPU found");
        (instance, adapter)
    })
}
