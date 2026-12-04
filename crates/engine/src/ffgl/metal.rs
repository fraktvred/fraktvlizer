//! The app's side of sharing pictures with a helper on macOS: IOSurfaces of RGBA half floats that
//! wgpu's Metal device draws into, handed to the helper as mach ports (`mach.rs`).
use super::Handover;
use crate::program::Child;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_surface::{IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureType, MTLTextureUsage};
use std::time::Duration;

pub(super) use super::mach::{Outbox, service_name};

/// One picture both APIs see: an IOSurface of RGBA half floats and a wgpu texture on it.
pub(super) struct Shared {
    surface: Surface,
    pub texture: wgpu::Texture,
}

/// An IOSurface held across threads: the helper is started on a thread of its own, then lives on
/// the render thread.
struct Surface(CFRetained<IOSurfaceRef>);

// SAFETY: IOSurface objects are thread-safe (IOSurfaceRef.h: they may be used from any thread),
// and this one is only read for its mach port after it was made
unsafe impl Send for Surface {}

/// The way to the helper started under `service`, waiting up to `within` for it to check in.
pub(super) fn outbox(service: &str, _: &Child, within: Duration) -> Result<Outbox, String> {
    Outbox::look_up(service, within)
}

/// Sends `made` to the helper as one mach message; the `Surfaces` line carries nothing more.
pub(super) fn hand_over(outbox: &Outbox, _: &wgpu::Device, made: &[Shared]) -> Result<Handover, String> {
    let surfaces: Vec<&IOSurfaceRef> = made.iter().map(|shared| &*shared.surface.0).collect();
    outbox.send(&surfaces)?;
    Ok(Handover::default())
}

/// Core Video's pixel format 'RGhA': RGBA half floats, the composition's `Rgba16Float`.
const RGBA_HALF: i32 = 0x5247_6841;

/// A new IOSurface of `width` × `height` RGBA half floats, as a wgpu texture on `device` (Metal).
pub(super) fn shared(device: &wgpu::Device, width: u32, height: u32) -> Result<Shared, String> {
    let keys: [&CFString; 4] =
        // SAFETY: IOSurface's constant keys, alive for the process
        unsafe { [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat] };
    let values = [CFNumber::new_i32(width as i32), CFNumber::new_i32(height as i32), CFNumber::new_i32(8), CFNumber::new_i32(RGBA_HALF)];
    let values: Vec<&CFNumber> = values.iter().map(|value| &**value).collect();
    let properties = CFDictionary::from_slices(&keys, &values);
    // SAFETY: the properties are strings to numbers, as IOSurfaceCreate takes them
    let surface = unsafe { IOSurfaceRef::new(properties.as_ref()) }.ok_or("no shared picture (IOSurface)")?;
    // SAFETY: the device is wgpu's own Metal device; the texture is made on it, of the descriptor's
    // size and format, and its storage is the surface, which `Shared` keeps alive beside it
    let texture = unsafe {
        let hal = device.as_hal::<wgpu::hal::api::Metal>().ok_or("FFGL plugins need wgpu on Metal")?;
        let descriptor = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA16Float,
            width as usize,
            height as usize,
            false,
        );
        descriptor.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite | MTLTextureUsage::RenderTarget);
        let raw = hal
            .raw_device()
            .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
            .ok_or("Metal refused the shared picture")?;
        let hal_texture = wgpu::hal::metal::Device::texture_from_raw(
            raw,
            wgpu::TextureFormat::Rgba16Float,
            MTLTextureType::Type2D,
            1,
            1,
            wgpu::hal::CopyExtent { width, height, depth: 1 },
            None,
        );
        device.create_texture_from_hal::<wgpu::hal::api::Metal>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("ffgl shared"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            },
            wgpu::TextureUses::UNINITIALIZED,
        )
    };
    Ok(Shared { surface: Surface(surface), texture })
}
