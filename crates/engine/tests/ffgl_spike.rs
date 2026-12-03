//! Spike (2026-12-03, macOS only): can an FFGL 2 effect plugin run on the frames of wgpu's Metal
//! device without a trip through the CPU? Nothing in the app uses this; it measures the way in.
//!
//! The way: each frame crosses between Metal and OpenGL through an IOSurface that both APIs see
//! as a texture (Metal `newTextureWithDescriptor:iosurface:plane:`, wrapped for wgpu with
//! `create_texture_from_hal`; OpenGL `CGLTexImageIOSurface2D`). OpenGL binds an IOSurface only as
//! a rectangle texture while plugins sample `sampler2D`, so the input is blitted into a 2D
//! texture and the plugin draws into a 2D one that is blitted back; both blits flip, as Metal's
//! rows run top down and OpenGL's bottom up. Metal and OpenGL share no fence, so the test times
//! the frame both ways: OpenGL finished (`glFinish`) or only flushed (`glFlush`, Apple's rule for
//! IOSurfaces), and checks every frame's picture is that frame's and not the one before.
//!
//! Run (ignored: needs a built plugin): `FRAKTVLIZER_FFGL=<path>/AddSubtract.bundle cargo test
//! --release -p engine --test ffgl_spike -- --ignored --nocapture`, the bundle built from the
//! FFGL SDK's examples (github.com/resolume/ffgl, `build/osx`). `FRAKTVLIZER_SHOT=<dir>` saves
//! the picture before and after as PNG.
#![cfg(target_os = "macos")]

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_surface::{IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureType, MTLTextureUsage};
use std::ffi::{CStr, c_char, c_void};
use std::time::{Duration, Instant};

type GLenum = u32;
type GLuint = u32;
type GLint = i32;
type GLsizei = i32;

const GL_VERSION: GLenum = 0x1F02;
const GL_TEXTURE_2D: GLenum = 0x0DE1;
const GL_TEXTURE_RECTANGLE: GLenum = 0x84F5;
const GL_RGBA: GLenum = 0x1908;
const GL_RGBA16F: GLenum = 0x881A;
const GL_HALF_FLOAT: GLenum = 0x140B;
const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
const GL_LINEAR: GLint = 0x2601;
const GL_NEAREST: GLenum = 0x2600;
const GL_FRAMEBUFFER: GLenum = 0x8D40;
const GL_READ_FRAMEBUFFER: GLenum = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: GLenum = 0x8CA9;
const GL_COLOR_ATTACHMENT0: GLenum = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_FLOAT: GLenum = 0x1406;

const CGL_ACCELERATED: i32 = 73;
const CGL_OPENGL_PROFILE: i32 = 99;
const CGL_GL4_CORE: i32 = 0x4100;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const i32, format: *mut *mut c_void, count: *mut i32) -> i32;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> i32;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> i32;
    fn CGLSetCurrentContext(context: *mut c_void) -> i32;
    fn CGLDestroyContext(context: *mut c_void) -> i32;
    fn CGLTexImageIOSurface2D(
        context: *mut c_void,
        target: GLenum,
        internal_format: GLenum,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        kind: GLenum,
        surface: *const c_void,
        plane: u32,
    ) -> i32;
    fn glGetString(name: GLenum) -> *const c_char;
    fn glGetError() -> GLenum;
    fn glGenTextures(count: GLsizei, textures: *mut GLuint);
    fn glDeleteTextures(count: GLsizei, textures: *const GLuint);
    fn glBindTexture(target: GLenum, texture: GLuint);
    fn glTexParameteri(target: GLenum, name: GLenum, value: GLint);
    #[allow(clippy::too_many_arguments)]
    fn glTexImage2D(
        target: GLenum,
        level: GLint,
        internal_format: GLint,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
        format: GLenum,
        kind: GLenum,
        pixels: *const c_void,
    );
    fn glGenFramebuffers(count: GLsizei, framebuffers: *mut GLuint);
    fn glDeleteFramebuffers(count: GLsizei, framebuffers: *const GLuint);
    fn glBindFramebuffer(target: GLenum, framebuffer: GLuint);
    fn glFramebufferTexture2D(target: GLenum, attachment: GLenum, texture_target: GLenum, texture: GLuint, level: GLint);
    fn glCheckFramebufferStatus(target: GLenum) -> GLenum;
    #[allow(clippy::too_many_arguments)]
    fn glBlitFramebuffer(
        x0: GLint,
        y0: GLint,
        x1: GLint,
        y1: GLint,
        to_x0: GLint,
        to_y0: GLint,
        to_x1: GLint,
        to_y1: GLint,
        mask: u32,
        filter: GLenum,
    );
    fn glViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
    fn glFlush();
    fn glFinish();
    fn glReadPixels(x: GLint, y: GLint, width: GLsizei, height: GLsizei, format: GLenum, kind: GLenum, pixels: *mut c_void);
}

// --- FFGL 2's host side, as `FFGL.h` declares it ---

const FF_GET_INFO: u32 = 0;
const FF_INITIALISE_V2: u32 = 34;
const FF_DEINITIALISE: u32 = 2;
const FF_GET_NUM_PARAMETERS: u32 = 4;
const FF_GET_PARAMETER_NAME: u32 = 5;
const FF_GET_PARAMETER_DEFAULT: u32 = 6;
const FF_SET_PARAMETER: u32 = 8;
const FF_GET_PARAMETER_TYPE: u32 = 15;
const FF_PROCESS_OPENGL: u32 = 17;
const FF_INSTANTIATE_GL: u32 = 18;
const FF_DEINSTANTIATE_GL: u32 = 19;
const FF_SUCCESS: u32 = 0;
const FF_FAIL: u32 = 0xFFFF_FFFF;

/// `FFMixed`: a 32-bit number or a pointer in one 64-bit slot.
#[repr(C)]
#[derive(Clone, Copy)]
union Mixed {
    number: u32,
    pointer: *mut c_void,
}

impl Mixed {
    fn number(number: u32) -> Mixed {
        // the upper half zeroed, as a C host's would be
        let mut mixed = Mixed { pointer: std::ptr::null_mut() };
        mixed.number = number;
        mixed
    }

    fn pointer<T>(to: *mut T) -> Mixed {
        Mixed { pointer: to.cast() }
    }
}

type PlugMain = unsafe extern "C" fn(code: u32, input: Mixed, instance: *mut c_void) -> Mixed;

#[repr(C)]
struct PluginInfo {
    api_major: u32,
    api_minor: u32,
    id: [u8; 4],
    name: [u8; 16],
    kind: u32,
}

#[repr(C)]
struct Viewport {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[repr(C)]
struct FfTexture {
    width: u32,
    height: u32,
    hardware_width: u32,
    hardware_height: u32,
    handle: GLuint,
}

#[repr(C)]
struct ProcessOpenGl {
    inputs: u32,
    textures: *mut *mut FfTexture,
    host_fbo: GLuint,
}

#[repr(C)]
struct SetParameter {
    number: u32,
    value: Mixed,
}

/// An OpenGL 4.1 core context, current on this thread: what FFGL 2 plugins are written against.
fn gl_context() -> *mut c_void {
    let attributes = [CGL_ACCELERATED, CGL_OPENGL_PROFILE, CGL_GL4_CORE, 0];
    let mut format = std::ptr::null_mut();
    let mut count = 0;
    let mut context = std::ptr::null_mut();
    // SAFETY: the attribute list ends in 0; the format is released once the context holds it
    unsafe {
        assert_eq!(CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut count), 0, "no OpenGL 4.1 pixel format");
        assert_eq!(CGLCreateContext(format, std::ptr::null_mut(), &mut context), 0, "no OpenGL context");
        CGLDestroyPixelFormat(format);
        assert_eq!(CGLSetCurrentContext(context), 0);
        println!("OpenGL {}", CStr::from_ptr(glGetString(GL_VERSION)).to_string_lossy());
    }
    context
}

fn gl_ok(what: &str) {
    // SAFETY: a context is current
    let error = unsafe { glGetError() };
    assert_eq!(error, 0, "OpenGL error {error:#x} after {what}");
}

/// A framebuffer drawing into `texture`.
fn framebuffer(target: GLenum, texture: GLuint) -> GLuint {
    let mut framebuffer = 0;
    // SAFETY: a context is current and `texture` is one of its textures
    unsafe {
        glGenFramebuffers(1, &mut framebuffer);
        glBindFramebuffer(GL_FRAMEBUFFER, framebuffer);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, target, texture, 0);
        assert_eq!(glCheckFramebufferStatus(GL_FRAMEBUFFER), GL_FRAMEBUFFER_COMPLETE, "framebuffer incomplete");
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
    }
    framebuffer
}

/// A plain OpenGL 2D texture of half floats, and a framebuffer onto it.
fn gl_texture(width: u32, height: u32) -> (GLuint, GLuint) {
    let mut texture = 0;
    // SAFETY: a context is current
    unsafe {
        glGenTextures(1, &mut texture);
        glBindTexture(GL_TEXTURE_2D, texture);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexImage2D(
            GL_TEXTURE_2D,
            0,
            GL_RGBA16F as GLint,
            width as GLsizei,
            height as GLsizei,
            0,
            GL_RGBA,
            GL_HALF_FLOAT,
            std::ptr::null(),
        );
        glBindTexture(GL_TEXTURE_2D, 0);
    }
    gl_ok("a 2D texture");
    (texture, framebuffer(GL_TEXTURE_2D, texture))
}

/// One picture both APIs see: an IOSurface of RGBA half floats, as a wgpu texture and as an
/// OpenGL rectangle texture with a framebuffer onto it.
struct Shared {
    _surface: CFRetained<IOSurfaceRef>,
    texture: wgpu::Texture,
    gl: GLuint,
    framebuffer: GLuint,
}

/// Core Video's pixel format 'RGhA': RGBA half floats.
const RGBA_HALF: i32 = 0x5247_6841;

fn shared(device: &wgpu::Device, context: *mut c_void, width: u32, height: u32) -> Shared {
    let keys: [&CFString; 4] =
        // SAFETY: IOSurface's constant keys, alive for the process
        unsafe { [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat] };
    let values = [CFNumber::new_i32(width as i32), CFNumber::new_i32(height as i32), CFNumber::new_i32(8), CFNumber::new_i32(RGBA_HALF)];
    let values: Vec<&CFNumber> = values.iter().map(|value| &**value).collect();
    let properties = CFDictionary::from_slices(&keys, &values);
    // SAFETY: the properties are strings to numbers, as IOSurfaceCreate takes them
    let surface = unsafe { IOSurfaceRef::new(properties.as_ref()) }.expect("no IOSurface");

    // SAFETY: the device is wgpu's own Metal device; the texture is made on it, of the
    // descriptor's size and format, and its storage is the surface, which `Shared` keeps alive
    let texture = unsafe {
        let hal = device.as_hal::<wgpu::hal::api::Metal>().expect("wgpu is not on Metal");
        let descriptor = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA16Float,
            width as usize,
            height as usize,
            false,
        );
        descriptor.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite | MTLTextureUsage::RenderTarget);
        let raw =
            hal.raw_device().newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0).expect("no Metal texture on the IOSurface");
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

    let mut gl = 0;
    // SAFETY: the context is current; the surface holds width × height RGBA half floats
    unsafe {
        glGenTextures(1, &mut gl);
        glBindTexture(GL_TEXTURE_RECTANGLE, gl);
        let surface_pointer: *const IOSurfaceRef = &*surface;
        let error = CGLTexImageIOSurface2D(
            context,
            GL_TEXTURE_RECTANGLE,
            GL_RGBA16F,
            width as GLsizei,
            height as GLsizei,
            GL_RGBA,
            GL_HALF_FLOAT,
            surface_pointer.cast(),
            0,
        );
        assert_eq!(error, 0, "CGLTexImageIOSurface2D refused RGBA half floats");
        glBindTexture(GL_TEXTURE_RECTANGLE, 0);
    }
    gl_ok("binding the IOSurface");
    let framebuffer = framebuffer(GL_TEXTURE_RECTANGLE, gl);
    Shared { _surface: surface, texture, gl, framebuffer }
}

/// A loaded plugin and one instance of it.
struct Plugin {
    main: PlugMain,
    instance: *mut c_void,
    _library: libloading::Library,
}

impl Plugin {
    fn load(bundle: &std::path::Path, width: u32, height: u32) -> Plugin {
        let stem = bundle.file_stem().expect("a bundle's name");
        let binary = bundle.join("Contents/MacOS").join(stem);
        // SAFETY: loading the plugin runs its static initialisers; it is the code under test
        let library = unsafe { libloading::Library::new(&binary) }.unwrap_or_else(|e| panic!("{}: {e}", binary.display()));
        // SAFETY: `plugMain` has this signature in every FFGL plugin (FFGL.h)
        let main: PlugMain = *unsafe { library.get::<PlugMain>(b"plugMain\0") }.expect("no plugMain");
        // SAFETY: the calls as FFGL.cpp's `plugMain` answers them; a GL context is current
        unsafe {
            let info = main(FF_GET_INFO, Mixed::number(0), std::ptr::null_mut()).pointer as *const PluginInfo;
            assert!(!info.is_null(), "no plugin info");
            let info = &*info;
            println!(
                "plugin {:?} \"{}\": API {}.{}, kind {} (0 effect, 1 source)",
                String::from_utf8_lossy(&info.id),
                String::from_utf8_lossy(&info.name).trim_end_matches('\0'),
                info.api_major,
                info.api_minor,
                info.kind
            );
            assert_eq!(main(FF_INITIALISE_V2, Mixed::number(0), std::ptr::null_mut()).number, FF_SUCCESS, "initialise");
            let count = main(FF_GET_NUM_PARAMETERS, Mixed::number(0), std::ptr::null_mut()).number;
            for number in 0..count {
                let name = main(FF_GET_PARAMETER_NAME, Mixed::number(number), std::ptr::null_mut()).pointer as *const c_char;
                let kind = main(FF_GET_PARAMETER_TYPE, Mixed::number(number), std::ptr::null_mut()).number;
                let default = f32::from_bits(main(FF_GET_PARAMETER_DEFAULT, Mixed::number(number), std::ptr::null_mut()).number);
                let name = if name.is_null() { "?".into() } else { CStr::from_ptr(name).to_string_lossy() };
                println!("  param {number} \"{name}\": type {kind}, default {default}");
            }
            let mut viewport = Viewport { x: 0, y: 0, width, height };
            let instance = main(FF_INSTANTIATE_GL, Mixed::pointer(&mut viewport), std::ptr::null_mut()).pointer;
            assert!(!instance.is_null() && instance as usize != FF_FAIL as usize, "instantiate");
            gl_ok("instantiating");
            Plugin { main, instance, _library: library }
        }
    }

    fn set(&self, number: u32, value: f32) {
        let mut set = SetParameter { number, value: Mixed::number(value.to_bits()) };
        // SAFETY: as `load`
        let done = unsafe { (self.main)(FF_SET_PARAMETER, Mixed::pointer(&mut set), self.instance) };
        assert_eq!(unsafe { done.number }, FF_SUCCESS, "set param {number}");
    }

    /// Draws `input` into the bound framebuffer `host`.
    fn process(&self, input: GLuint, host: GLuint, width: u32, height: u32) {
        let mut texture = FfTexture { width, height, hardware_width: width, hardware_height: height, handle: input };
        let mut textures = [&mut texture as *mut FfTexture];
        let mut process = ProcessOpenGl { inputs: 1, textures: textures.as_mut_ptr(), host_fbo: host };
        // SAFETY: as `load`; `host` is bound with the viewport the instance was made with
        let done = unsafe { (self.main)(FF_PROCESS_OPENGL, Mixed::pointer(&mut process), self.instance) };
        assert_eq!(unsafe { done.number }, FF_SUCCESS, "process");
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        // SAFETY: as `load`, the context still current
        unsafe {
            (self.main)(FF_DEINSTANTIATE_GL, Mixed::number(0), self.instance);
            (self.main)(FF_DEINITIALISE, Mixed::number(0), std::ptr::null_mut());
        }
    }
}

/// f32 to half-float bits, for values in 0..1 (normal or zero): enough for the test pictures.
fn half(value: f32) -> u16 {
    if value == 0.0 {
        return 0;
    }
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    (exponent as u16) << 10 | ((bits >> 13) & 0x3ff) as u16
}

fn from_half(bits: u16) -> f32 {
    let exponent = (bits >> 10) & 0x1f;
    let mantissa = (bits & 0x3ff) as f32 / 1024.0;
    match exponent {
        0 => mantissa / 16384.0,
        _ => (1.0 + mantissa) * 2f32.powi(exponent as i32 - 15),
    }
}

/// The test picture `k`: the top half and the bottom half differ, and blue changes with `k`, so
/// a flipped picture, a plugin that did nothing and last frame's picture all fail the check.
fn colours(k: usize) -> [[f32; 4]; 2] {
    let blue = [0.2, 0.4, 0.6, 0.8][k];
    [[0.1, 0.3, blue, 1.0], [0.4, 0.6, 1.0 - blue, 1.0]]
}

/// What AddSubtract makes of `colours(k)` with Brightness (red) at 0.75: red + 0.5.
fn expected(k: usize) -> [[f32; 4]; 2] {
    colours(k).map(|[r, g, b, a]| [(r + 0.5).min(1.0), g, b, a])
}

const PICTURES: usize = 4;

/// A texture of the composition's format, as the engine's are.
fn plain_texture(gpu: &engine::Gpu, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ffgl plain"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn source_texture(gpu: &engine::Gpu, width: u32, height: u32, k: usize) -> wgpu::Texture {
    let texture = plain_texture(gpu, width, height);
    let [top, bottom] = colours(k).map(|colour| colour.map(half));
    let rows: Vec<u8> = (0..height)
        .flat_map(|y| {
            let colour = if y < height / 2 { top } else { bottom };
            (0..width).flat_map(move |_| colour.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
        })
        .collect();
    gpu.queue.write_texture(
        texture.as_image_copy(),
        &rows,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
        texture.size(),
    );
    texture
}

fn copy(gpu: &engine::Gpu, from: &wgpu::Texture, to: &wgpu::Texture) {
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ffgl copy") });
    encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
    gpu.queue.submit([encoder.finish()]);
}

fn wait(gpu: &engine::Gpu) {
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU");
}

/// The picture as RGBA floats, read back.
fn read(gpu: &engine::Gpu, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
    let size = texture.size();
    let bytes_per_row = size.width * 8;
    assert_eq!(bytes_per_row % 256, 0, "rows must be whole 256-byte steps");
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ffgl read"),
        size: (bytes_per_row * size.height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ffgl read") });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
    wait(gpu);
    let mapped = buffer.slice(..).get_mapped_range().expect("mapped");
    mapped.as_chunks::<8>().0.iter().map(|p| std::array::from_fn(|c| from_half(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]])))).collect()
}

fn check(pixels: &[[f32; 4]], width: u32, height: u32, k: usize, how: &str) {
    let [top, bottom] = expected(k);
    let at = |x: u32, y: u32| pixels[(y * width + x) as usize];
    for (x, y, want) in [(width / 2, height / 4, top), (7, 3, top), (width / 2, height * 3 / 4, bottom), (width - 9, height - 2, bottom)] {
        let got = at(x, y);
        let close = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.01);
        assert!(close, "{how}, picture {k}: at {x},{y} got {got:?}, want {want:?}");
    }
}

fn save(pixels: &[[f32; 4]], width: u32, height: u32, name: &str) {
    let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") else { return };
    let rgba: Vec<u8> = pixels.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
    let path = std::path::Path::new(&dir).join(name);
    engine::save_picture(&path, (width, height), &rgba).unwrap();
    println!("saved {}", path.display());
}

/// One frame: the composition stand-in through the plugin into `result`. Returns the time spent
/// on the Metal side before OpenGL, in OpenGL, and on the Metal side after.
#[allow(clippy::too_many_arguments)]
fn frame(
    gpu: &engine::Gpu,
    plugin: &Plugin,
    source: &wgpu::Texture,
    shared_in: &Shared,
    shared_out: &Shared,
    plugin_in: (GLuint, GLuint),
    plugin_out: (GLuint, GLuint),
    result: &wgpu::Texture,
    finish: bool,
) -> [Duration; 3] {
    let (width, height) = (source.width() as GLint, source.height() as GLint);
    let start = Instant::now();
    copy(gpu, source, &shared_in.texture);
    // Metal → OpenGL: nothing is shared to wait on, so the copy must be done before OpenGL reads
    wait(gpu);
    let metal_in = start.elapsed();

    let start = Instant::now();
    // SAFETY: the context is current; every name is one of its textures or framebuffers
    unsafe {
        glBindFramebuffer(GL_READ_FRAMEBUFFER, shared_in.framebuffer);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, plugin_in.1);
        glBlitFramebuffer(0, 0, width, height, 0, height, width, 0, GL_COLOR_BUFFER_BIT, GL_NEAREST);
        glBindFramebuffer(GL_FRAMEBUFFER, plugin_out.1);
        glViewport(0, 0, width, height);
        plugin.process(plugin_in.0, plugin_out.1, width as u32, height as u32);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, plugin_out.1);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, shared_out.framebuffer);
        glBlitFramebuffer(0, 0, width, height, 0, height, width, 0, GL_COLOR_BUFFER_BIT, GL_NEAREST);
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        if finish { glFinish() } else { glFlush() }
    }
    let gl = start.elapsed();

    let start = Instant::now();
    copy(gpu, &shared_out.texture, result);
    wait(gpu);
    [metal_in, gl, start.elapsed()]
}

fn summary(name: &str, times: &mut [Duration]) -> String {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    format!("{name} median {:.2} ms, worst {:.2} ms", ms(times[times.len() / 2]), ms(times[times.len() - 1]))
}

#[test]
#[ignore]
fn an_ffgl_effect_runs_on_wgpu_frames() {
    let bundle = std::env::var_os("FRAKTVLIZER_FFGL").expect("FRAKTVLIZER_FFGL names an FFGL effect's .bundle (AddSubtract)");
    // `FRAKTVLIZER_FFGL_SIZE=1280x720` shows how the cost follows the pixels
    let size = std::env::var("FRAKTVLIZER_FFGL_SIZE").unwrap_or_else(|_| "3840x2160".into());
    let (width, height) = size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).expect("a size as 1280x720");
    let gpu = engine::Gpu::open();
    println!("GPU {}", gpu.adapter.get_info().name);
    let context = gl_context();
    let plugin = Plugin::load(std::path::Path::new(&bundle), width, height);
    plugin.set(0, 0.75);

    let sources: Vec<wgpu::Texture> = (0..PICTURES).map(|k| source_texture(&gpu, width, height, k)).collect();
    let shared_in = shared(&gpu.device, context, width, height);
    let shared_out = shared(&gpu.device, context, width, height);
    let (plugin_in, plugin_out) = (gl_texture(width, height), gl_texture(width, height));
    let result = plain_texture(&gpu, width, height);
    wait(&gpu);

    for finish in [true, false] {
        let how = if finish { "glFinish" } else { "glFlush" };
        // every frame's picture is that frame's: the pictures change each frame
        for k in (0..PICTURES).chain(0..PICTURES) {
            frame(&gpu, &plugin, &sources[k], &shared_in, &shared_out, plugin_in, plugin_out, &result, finish);
            gl_ok("a frame");
            check(&read(&gpu, &result), width, height, k, how);
            // the plugin sees the picture upright: OpenGL's row 0 is the bottom
            let mut bottom_left = [0f32; 4];
            // SAFETY: the context is current; one RGBA float pixel fits
            unsafe {
                glBindFramebuffer(GL_READ_FRAMEBUFFER, plugin_in.1);
                glReadPixels(0, 0, 1, 1, GL_RGBA, GL_FLOAT, bottom_left.as_mut_ptr().cast());
                glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
            }
            let want = colours(k)[1];
            assert!(
                bottom_left.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.01),
                "plugin's row 0 is {bottom_left:?}, not the bottom {want:?}"
            );
        }
        let mut times: [Vec<Duration>; 4] = Default::default();
        for i in 0..300 {
            let start = Instant::now();
            let parts = frame(&gpu, &plugin, &sources[i % PICTURES], &shared_in, &shared_out, plugin_in, plugin_out, &result, finish);
            times[0].push(start.elapsed());
            for (into, part) in times[1..].iter_mut().zip(parts) {
                into.push(part);
            }
            // checked outside the timed span, so flushing alone is checked under load too
            if i % 25 == 0 {
                check(&read(&gpu, &result), width, height, i % PICTURES, how);
            }
        }
        println!("{how} at {width}×{height}, 300 frames:");
        for (name, times) in ["  whole frame", "  Metal in", "  OpenGL", "  Metal out"].into_iter().zip(&mut times) {
            println!("{}", summary(name, times));
        }
    }

    save(&read(&gpu, &sources[1]), width, height, "ffgl_before.png");
    frame(&gpu, &plugin, &sources[1], &shared_in, &shared_out, plugin_in, plugin_out, &result, true);
    save(&read(&gpu, &result), width, height, "ffgl_after.png");

    drop(plugin);
    // SAFETY: the context is current and these are its names; it is destroyed last
    unsafe {
        for (texture, framebuffer) in
            [plugin_in, plugin_out, (shared_in.gl, shared_in.framebuffer), (shared_out.gl, shared_out.framebuffer)]
        {
            glDeleteFramebuffers(1, &framebuffer);
            glDeleteTextures(1, &texture);
        }
        CGLSetCurrentContext(std::ptr::null_mut());
        CGLDestroyContext(context);
    }
}
