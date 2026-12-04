//! The helper's OpenGL: the few calls the helper itself makes, on the context plugins draw with.
//! On macOS that is a 4.1 core context (CGL), what FFGL 2 plugins are written against, and OpenGL
//! binds an IOSurface only as a rectangle texture; on Windows and Linux a compatibility context
//! (`wgl.rs`, `egl.rs`) and the shared pictures are 2D textures over memory Vulkan exported
//! (`memory.rs`). Plugins sample
//! `sampler2D`, so the input is blitted into a 2D texture and the plugin draws into a 2D one that is
//! blitted back; both blits flip, as Metal's and Vulkan's rows run top down and OpenGL's bottom up
//! (the spike, 2026-12-03, checked the plugin sees the picture upright).
#[cfg(target_os = "macos")]
use objc2_io_surface::IOSurfaceRef;
use std::ffi::c_void;

pub(super) type GLenum = u32;
pub(super) type GLuint = u32;
pub(super) type GLint = i32;
pub(super) type GLsizei = i32;

pub(super) const GL_TEXTURE_2D: GLenum = 0x0DE1;
#[cfg(target_os = "macos")]
const GL_TEXTURE_RECTANGLE: GLenum = 0x84F5;
const GL_RGBA: GLenum = 0x1908;
pub(super) const GL_RGBA16F: GLenum = 0x881A;
const GL_HALF_FLOAT: GLenum = 0x140B;
const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
const GL_LINEAR: GLint = 0x2601;
const GL_NEAREST: GLenum = 0x2600;
pub(super) const GL_FRAMEBUFFER: GLenum = 0x8D40;
const GL_READ_FRAMEBUFFER: GLenum = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: GLenum = 0x8CA9;
const GL_COLOR_ATTACHMENT0: GLenum = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;
pub(super) const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

/// Declares OpenGL functions once for every system: linked from the OpenGL framework on macOS; on
/// Windows, where opengl32.dll exports only OpenGL 1.1, and on Linux, where the helper loads EGL at
/// run time, each is a pointer `load` asks the context for (one `load` per use of the macro, so a
/// second list goes in a module of its own).
macro_rules! gl_functions {
    ($($(#[$meta:meta])* $vis:vis fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
        #[cfg(target_os = "macos")]
        #[link(name = "OpenGL", kind = "framework")]
        unsafe extern "C" {
            $($(#[$meta])* $vis fn $name($($arg: $ty),*) $(-> $ret)?;)*
        }

        #[cfg(not(target_os = "macos"))]
        #[allow(non_upper_case_globals)]
        mod loaded {
            $(pub(super) static $name: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);)*
        }

        /// Finds every function of the list with `find` (null for one the context lacks).
        #[cfg(not(target_os = "macos"))]
        pub(super) fn load(find: &dyn Fn(&std::ffi::CStr) -> usize) -> Result<(), String> {
            $(
                let name = concat!(stringify!($name), "\0");
                let at = std::ffi::CStr::from_bytes_with_nul(name.as_bytes()).map_or(0, find);
                if at == 0 {
                    return Err(format!("this computer's OpenGL has no {}", stringify!($name)));
                }
                loaded::$name.store(at, std::sync::atomic::Ordering::Relaxed);
            )*
            Ok(())
        }

        $(
            #[cfg(not(target_os = "macos"))]
            #[allow(non_snake_case)]
            $(#[$meta])*
            $vis unsafe fn $name($($arg: $ty),*) $(-> $ret)? {
                let at = loaded::$name.load(std::sync::atomic::Ordering::Relaxed);
                // SAFETY: `load` stored OpenGL's own pointer for this name, which has this signature,
                // before the helper calls any of these (the helper ends when `load` fails)
                let function = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn($($ty),*) $(-> $ret)?>(at) };
                // SAFETY: as the caller promises for the OpenGL call
                unsafe { function($($arg),*) }
            }
        )*
    };
}
#[cfg(not(target_os = "macos"))]
pub(super) use gl_functions;

gl_functions! {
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
    pub(super) fn glBindFramebuffer(target: GLenum, framebuffer: GLuint);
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
    pub(super) fn glViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
    pub(super) fn glClearColor(red: f32, green: f32, blue: f32, alpha: f32);
    pub(super) fn glClear(mask: u32);
    pub(super) fn glFinish();
}

#[cfg(target_os = "macos")]
const CGL_ACCELERATED: i32 = 73;
#[cfg(target_os = "macos")]
const CGL_OPENGL_PROFILE: i32 = 99;
#[cfg(target_os = "macos")]
const CGL_GL4_CORE: i32 = 0x4100;

#[cfg(target_os = "macos")]
#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const i32, format: *mut *mut c_void, count: *mut i32) -> i32;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> i32;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> i32;
    fn CGLSetCurrentContext(context: *mut c_void) -> i32;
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
}

/// Makes an OpenGL 4.1 core context current on this thread, for the rest of the process.
#[cfg(target_os = "macos")]
pub(super) fn make_context() -> Result<*mut c_void, String> {
    let attributes = [CGL_ACCELERATED, CGL_OPENGL_PROFILE, CGL_GL4_CORE, 0];
    let (mut format, mut count, mut context) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
    // SAFETY: the attribute list ends in 0; the format is released once the context holds it
    unsafe {
        if CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut count) != 0 || format.is_null() {
            return Err("this Mac offers no OpenGL 4.1".into());
        }
        let made = CGLCreateContext(format, std::ptr::null_mut(), &mut context);
        CGLDestroyPixelFormat(format);
        if made != 0 || CGLSetCurrentContext(context) != 0 {
            return Err("no OpenGL context".into());
        }
    }
    Ok(context)
}

pub(super) fn check(what: &str) -> Result<(), String> {
    // SAFETY: a context is current
    match unsafe { glGetError() } {
        0 => Ok(()),
        error => Err(format!("OpenGL error {error:#x} {what}")),
    }
}

/// Clears every error OpenGL has recorded.
pub(super) fn drain_errors() {
    // SAFETY: a context is current; at most a few errors are ever queued
    for _ in 0..16 {
        if unsafe { glGetError() } == 0 {
            break;
        }
    }
}

/// A texture with a framebuffer drawing into it, deleted on drop.
pub(super) struct Target {
    pub texture: GLuint,
    pub framebuffer: GLuint,
}

impl Target {
    pub(super) fn onto(target: GLenum, texture: GLuint) -> Result<Target, String> {
        let mut framebuffer = 0;
        // SAFETY: a context is current and `texture` is one of its textures
        let status = unsafe {
            glGenFramebuffers(1, &mut framebuffer);
            glBindFramebuffer(GL_FRAMEBUFFER, framebuffer);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, target, texture, 0);
            let status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            status
        };
        let made = Target { texture, framebuffer };
        if status != GL_FRAMEBUFFER_COMPLETE {
            return Err(format!("framebuffer incomplete ({status:#x})"));
        }
        Ok(made)
    }

    /// A 2D texture of RGBA half floats, the kind plugins sample.
    pub(super) fn plain(width: u32, height: u32) -> Result<Target, String> {
        let mut texture = 0;
        // SAFETY: a context is current
        unsafe {
            glGenTextures(1, &mut texture);
            glBindTexture(GL_TEXTURE_2D, texture);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            let (w, h) = (width as GLsizei, height as GLsizei);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA16F as GLint, w, h, 0, GL_RGBA, GL_HALF_FLOAT, std::ptr::null());
            glBindTexture(GL_TEXTURE_2D, 0);
        }
        check("making a texture")?;
        Target::onto(GL_TEXTURE_2D, texture)
    }

    /// A new texture name, bound as a 2D texture, for `memory.rs` to give storage.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn new_texture() -> GLuint {
        let mut texture = 0;
        // SAFETY: a context is current
        unsafe {
            glGenTextures(1, &mut texture);
            glBindTexture(GL_TEXTURE_2D, texture);
        }
        texture
    }

    /// Unbinds the 2D texture `new_texture` bound.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn unbind_texture() {
        // SAFETY: a context is current
        unsafe { glBindTexture(GL_TEXTURE_2D, 0) };
    }

    /// The IOSurface `surface` (RGBA half floats, `width` × `height`) as a rectangle texture.
    #[cfg(target_os = "macos")]
    pub(super) fn surface(context: *mut c_void, surface: &IOSurfaceRef, width: u32, height: u32) -> Result<Target, String> {
        let mut texture = 0;
        // SAFETY: `context` is current; the surface holds width × height RGBA half floats and outlives
        // the texture (the host keeps both together)
        let error = unsafe {
            glGenTextures(1, &mut texture);
            glBindTexture(GL_TEXTURE_RECTANGLE, texture);
            let pointer: *const IOSurfaceRef = surface;
            let error = CGLTexImageIOSurface2D(
                context,
                GL_TEXTURE_RECTANGLE,
                GL_RGBA16F,
                width as GLsizei,
                height as GLsizei,
                GL_RGBA,
                GL_HALF_FLOAT,
                pointer.cast(),
                0,
            );
            glBindTexture(GL_TEXTURE_RECTANGLE, 0);
            error
        };
        if error != 0 {
            return Err(format!("OpenGL refused the shared picture ({error})"));
        }
        Target::onto(GL_TEXTURE_RECTANGLE, texture)
    }

    /// Copies this picture into `to`, upside down, both `width` × `height`.
    pub(super) fn blit_flipped(&self, to: &Target, width: u32, height: u32) {
        let (w, h) = (width as GLint, height as GLint);
        // SAFETY: a context is current; both framebuffers are its own
        unsafe {
            glBindFramebuffer(GL_READ_FRAMEBUFFER, self.framebuffer);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, to.framebuffer);
            glBlitFramebuffer(0, 0, w, h, 0, h, w, 0, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
        }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: the context that made them is still current (the host drops these before it ends)
        unsafe {
            glDeleteFramebuffers(1, &self.framebuffer);
            glDeleteTextures(1, &self.texture);
        }
    }
}
