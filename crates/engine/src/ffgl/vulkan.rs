//! The app's side of sharing pictures with a helper on Windows and Linux: Vulkan images of RGBA
//! half floats, each in a dedicated allocation exported as an NT handle on Windows or a file
//! descriptor on Linux (wgpu turns on VK_KHR_external_memory_win32 / _fd wherever the driver has
//! them), made wgpu textures. On Windows the handles are duplicated into the helper's process and
//! named in the `Surfaces` line (`Handover`); on Linux the descriptors go over a Unix socket
//! (`fds.rs`). The helper's OpenGL takes them in (`memory.rs`).
//!
//! The frames are handed over as on macOS, by the CPU: the helper gets a frame only once the GPU
//! finished the copy into it, and answers once `glFinish` returned, so no GPU semaphore is shared.
//! shortcut: neither side tells the other an image's layout (wgpu keeps its own, OpenGL assumes
//! one), which NVIDIA's drivers do not mind; share semaphores with layouts
//! (OpenGL's EXT_semaphore_win32 / _fd) if pictures come out garbled on AMD or Intel.
use super::Handover;
use crate::program::Child;
use ash::vk;
use std::time::Duration;

#[cfg(target_os = "linux")]
pub(super) use super::fds::service_name;

#[cfg(windows)]
const HANDLE_TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
#[cfg(target_os = "linux")]
const HANDLE_TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
#[cfg(windows)]
const EXTENSION: &std::ffi::CStr = ash::khr::external_memory_win32::NAME;
#[cfg(target_os = "linux")]
const EXTENSION: &std::ffi::CStr = ash::khr::external_memory_fd::NAME;

/// A name for helper `number` of this process (the helper is told it but needs none on Windows).
#[cfg(windows)]
pub(super) fn service_name(number: u64) -> String {
    format!("fraktvlizer.ffgl.{}.{number}", std::process::id())
}

/// A handle this process owns, closed on drop.
#[cfg(windows)]
struct Owned(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: a kernel handle is a number any thread of the process may use
#[cfg(windows)]
unsafe impl Send for Owned {}

#[cfg(windows)]
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(target_os = "linux")]
type Owned = std::os::fd::OwnedFd;

/// One picture both APIs see: a wgpu texture whose memory is also `memory`, a handle to it.
pub(super) struct Shared {
    pub texture: wgpu::Texture,
    memory: Owned,
    bytes: u64,
}

/// The way to the helper: its process, opened to duplicate handles into it (Windows), or the
/// socket to it (Linux).
#[cfg(windows)]
pub(super) struct Outbox(Owned);
#[cfg(target_os = "linux")]
pub(super) use super::fds::Outbox;

/// The way to the helper `child`, started under `service`.
#[cfg(windows)]
pub(super) fn outbox(_: &str, child: &Child, _: Duration) -> Result<Outbox, String> {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_DUP_HANDLE};
    let id = child.id().ok_or("the plugin's helper has already ended")?;
    // SAFETY: opening a process this one started, for duplicating handles only
    let process = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, id) };
    if process.is_null() {
        return Err(format!("the plugin's helper could not be reached ({})", std::io::Error::last_os_error()));
    }
    Ok(Outbox(Owned(process)))
}

#[cfg(target_os = "linux")]
pub(super) fn outbox(service: &str, child: &Child, within: Duration) -> Result<Outbox, String> {
    let id = child.id().ok_or("the plugin's helper has already ended")?;
    Outbox::look_up(service, id, within)
}

/// Duplicates each of `made`'s handles into the helper, for the `Surfaces` line.
#[cfg(windows)]
pub(super) fn hand_over(outbox: &Outbox, device: &wgpu::Device, made: &[Shared]) -> Result<Handover, String> {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut handles = Vec::with_capacity(made.len());
    for shared in made {
        let mut theirs: HANDLE = std::ptr::null_mut();
        // SAFETY: the source handle is ours and open; the target is the helper's process, opened with
        // PROCESS_DUP_HANDLE; the copy is the helper's to close (it does once OpenGL took it in)
        let done = unsafe { DuplicateHandle(GetCurrentProcess(), shared.memory.0, outbox.0.0, &mut theirs, 0, 0, DUPLICATE_SAME_ACCESS) };
        if done == 0 {
            return Err(format!("the pictures could not be handed to the plugin ({})", std::io::Error::last_os_error()));
        }
        handles.push(theirs as usize as u64);
    }
    Ok(Handover { handles, bytes: made.first().map_or(0, |shared| shared.bytes), gpu: gpu(device) })
}

/// Sends `made`'s descriptors to the helper in one message; the `Surfaces` line says their size.
#[cfg(target_os = "linux")]
pub(super) fn hand_over(outbox: &Outbox, device: &wgpu::Device, made: &[Shared]) -> Result<Handover, String> {
    use std::os::fd::AsFd;
    let fds: Vec<_> = made.iter().map(|shared| shared.memory.as_fd()).collect();
    outbox.send(&fds)?;
    Ok(Handover { handles: Vec::new(), bytes: made.first().map_or(0, |shared| shared.bytes), gpu: gpu(device) })
}

/// The GPU of wgpu's Vulkan device as the helper's OpenGL can name it too: its LUID on Windows, its
/// UUID on Linux (`memory::same_gpu`). Empty where the driver does not say.
fn gpu(device: &wgpu::Device) -> Vec<u8> {
    // SAFETY: reading the physical device's properties through wgpu's own instance; the ID
    // properties need Vulkan 1.1, asked for first
    unsafe {
        let Some(hal) = device.as_hal::<wgpu::hal::api::Vulkan>() else { return Vec::new() };
        let shared = hal.shared_instance();
        if shared.instance_api_version() < vk::API_VERSION_1_1 {
            return Vec::new();
        }
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        shared.raw_instance().get_physical_device_properties2(hal.raw_physical_device(), &mut properties);
        if cfg!(windows) {
            if id.device_luid_valid == vk::TRUE { id.device_luid.to_vec() } else { Vec::new() }
        } else {
            id.device_uuid.to_vec()
        }
    }
}

/// The exported handle of `memory`, ours to close.
///
/// # Safety
/// `memory` is an allocation of `device`, made exportable as `HANDLE_TYPE` and bound.
unsafe fn export(instance: &ash::Instance, device: &ash::Device, memory: vk::DeviceMemory) -> Result<Owned, vk::Result> {
    #[cfg(windows)]
    {
        let win32 = ash::khr::external_memory_win32::Device::new(instance, device);
        let get = vk::MemoryGetWin32HandleInfoKHR::default().memory(memory).handle_type(HANDLE_TYPE);
        // SAFETY: as the caller promises
        unsafe { win32.get_memory_win32_handle(&get) }.map(|handle| Owned(handle as windows_sys::Win32::Foundation::HANDLE))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::FromRawFd;
        let fd = ash::khr::external_memory_fd::Device::new(instance, device);
        let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(HANDLE_TYPE);
        // SAFETY: as the caller promises; the descriptor Vulkan gives is a new one, ours
        unsafe { fd.get_memory_fd(&get).map(|fd| Owned::from_raw_fd(fd)) }
    }
}

const USAGE: wgpu::TextureUsages = wgpu::TextureUsages::COPY_SRC
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::TEXTURE_BINDING)
    .union(wgpu::TextureUsages::RENDER_ATTACHMENT);

/// A new picture of `width` × `height` RGBA half floats in exportable memory, as a wgpu texture on
/// `device` (Vulkan).
pub(super) fn shared(device: &wgpu::Device, width: u32, height: u32) -> Result<Shared, String> {
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let descriptor = wgpu::TextureDescriptor {
        label: Some("ffgl shared"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: USAGE,
        view_formats: &[],
    };
    // SAFETY: the image is made on wgpu's own Vulkan device as the descriptor says (its usages
    // those of `USAGE`), bound to a dedicated allocation, and handed to wgpu with that allocation,
    // which wgpu frees with the texture; the exported handle is kept and closed by `Shared`
    unsafe {
        let hal = device.as_hal::<wgpu::hal::api::Vulkan>().ok_or("FFGL plugins need wgpu on Vulkan")?;
        if !hal.enabled_device_extensions().contains(&EXTENSION) {
            return Err(format!("this GPU's Vulkan driver cannot share pictures with OpenGL ({})", EXTENSION.to_string_lossy()));
        }
        let raw = hal.raw_device();
        let instance = hal.shared_instance().raw_instance();
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(HANDLE_TYPE);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R16G16B16A16_SFLOAT)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(
                vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::COLOR_ATTACHMENT,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external);
        let image = raw.create_image(&info, None).map_err(|e| format!("no shared picture ({e})"))?;
        let needs = raw.get_image_memory_requirements(image);
        let types = instance.get_physical_device_memory_properties(hal.raw_physical_device());
        let kind = types.memory_types_as_slice().iter().enumerate().position(|(at, kind)| {
            needs.memory_type_bits & (1 << at) != 0 && kind.property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        });
        let Some(kind) = kind else {
            raw.destroy_image(image, None);
            return Err("no GPU memory for a shared picture".into());
        };
        let mut export_info = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE_TYPE);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let allocate = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(kind as u32)
            .push_next(&mut export_info)
            .push_next(&mut dedicated);
        let memory = match raw.allocate_memory(&allocate, None) {
            Ok(memory) => memory,
            Err(e) => {
                raw.destroy_image(image, None);
                return Err(format!("no GPU memory for a shared picture ({e})"));
            }
        };
        let exported = raw.bind_image_memory(image, memory, 0).and_then(|()| export(instance, raw, memory));
        let handle = match exported {
            Ok(handle) => handle,
            Err(e) => {
                raw.destroy_image(image, None);
                raw.free_memory(memory, None);
                return Err(format!("the shared picture could not be exported ({e})"));
            }
        };
        let hal_descriptor = wgpu::hal::TextureDescriptor {
            label: descriptor.label,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUses::COPY_SRC
                | wgpu::TextureUses::COPY_DST
                | wgpu::TextureUses::RESOURCE
                | wgpu::TextureUses::COLOR_TARGET,
            memory_flags: wgpu::hal::MemoryFlags::empty(),
            view_formats: Vec::new(),
        };
        let hal_texture = hal.texture_from_raw(image, &hal_descriptor, None, wgpu::hal::vulkan::TextureMemory::Dedicated(memory));
        let texture = device.create_texture_from_hal::<wgpu::hal::api::Vulkan>(hal_texture, &descriptor, wgpu::TextureUses::UNINITIALIZED);
        Ok(Shared { texture, memory: handle, bytes: needs.size })
    }
}
