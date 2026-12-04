//! The helper's OpenGL on Windows: a context made through WGL on a message-only window (it is never
//! shown, and a message-only window gets no broadcasts, which the helper, reading its stdin, would
//! never answer), and the shared pictures taken in as memory objects (OpenGL's EXT_memory_object_win32)
//! over the memory wgpu's Vulkan device exported (`vulkan.rs`).
//!
//! The context is a compatibility one, the newest the driver gives: FFGL 2 plugins are written
//! against 4.1 core, which a compatibility context runs too, and older Windows plugins call what a
//! core one refuses.
use super::gl::{self, GL_RGBA16F, GL_TEXTURE_2D, GLenum, GLint, GLsizei, GLuint, Target};
use std::ffi::{CStr, c_void};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Graphics::Gdi::{GetDC, HDC};
use windows_sys::Win32::Graphics::OpenGL::{
    ChoosePixelFormat, HGLRC, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_MAIN_PLANE, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA,
    PIXELFORMATDESCRIPTOR, SetPixelFormat, wglCreateContext, wglDeleteContext, wglGetProcAddress, wglMakeCurrent,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WS_POPUP};

const GL_DEDICATED_MEMORY_OBJECT_EXT: GLenum = 0x9581;
const GL_HANDLE_TYPE_OPAQUE_WIN32_EXT: GLenum = 0x9587;
const GL_DEVICE_LUID_EXT: GLenum = 0x9599;
const GL_RENDERER: GLenum = 0x1F01;

const WGL_CONTEXT_MAJOR_VERSION_ARB: i32 = 0x2091;
const WGL_CONTEXT_MINOR_VERSION_ARB: i32 = 0x2092;
const WGL_CONTEXT_PROFILE_MASK_ARB: i32 = 0x9126;
const WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB: i32 = 0x2;

/// The calls only Windows makes: sharing memory with Vulkan, and asking which GPU OpenGL is on.
mod ext {
    use super::super::gl::{GLenum, GLint, GLsizei, GLuint};
    use std::ffi::c_void;

    super::super::gl::gl_functions! {
        pub(super) fn glCreateMemoryObjectsEXT(count: GLsizei, objects: *mut GLuint);
        pub(super) fn glDeleteMemoryObjectsEXT(count: GLsizei, objects: *const GLuint);
        pub(super) fn glMemoryObjectParameterivEXT(memory: GLuint, name: GLenum, values: *const GLint);
        pub(super) fn glImportMemoryWin32HandleEXT(memory: GLuint, size: u64, kind: GLenum, handle: *mut c_void);
        pub(super) fn glTexStorageMem2DEXT(
            target: GLenum,
            levels: GLsizei,
            format: GLenum,
            width: GLsizei,
            height: GLsizei,
            memory: GLuint,
            offset: u64,
        );
        pub(super) fn glGetUnsignedBytevEXT(name: GLenum, data: *mut u8);
        pub(super) fn glGetString(name: GLenum) -> *const u8;
    }
}

/// The OpenGL function `name` of the current context: wglGetProcAddress has every one past 1.1,
/// opengl32.dll itself the 1.1 ones. 0 when there is none.
fn find(name: &CStr) -> usize {
    // SAFETY: a nul-terminated name; a context is current
    let at = unsafe { wglGetProcAddress(name.as_ptr().cast()) }.map_or(0, |function| function as usize);
    // some drivers answer 1, 2, 3 or −1 for a function they lack (the OpenGL wiki)
    if at > 3 && at != usize::MAX {
        return at;
    }
    let library: Vec<u16> = "opengl32.dll\0".encode_utf16().collect();
    // SAFETY: opengl32.dll is loaded (the context came from it); the name is nul-terminated
    unsafe { GetProcAddress(GetModuleHandleW(library.as_ptr()), name.as_ptr().cast()) }.map_or(0, |function| function as usize)
}

/// Makes an OpenGL context current on this thread, for the rest of the process, with every function
/// the helper calls found.
pub(super) fn make_context() -> Result<*mut c_void, String> {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: a built-in window class, a message-only window that lives as long as the process; the
    // pixel format and contexts are made on its device context as WGL asks
    unsafe {
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window.is_null() {
            return Err("no window for OpenGL".into());
        }
        let dc = GetDC(window);
        let format = PIXELFORMATDESCRIPTOR {
            nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            iPixelType: PFD_TYPE_RGBA,
            cColorBits: 32,
            cDepthBits: 24,
            cStencilBits: 8,
            iLayerType: PFD_MAIN_PLANE as u8,
            ..Default::default()
        };
        let chosen = ChoosePixelFormat(dc, &format);
        if chosen == 0 || SetPixelFormat(dc, chosen, &format) == 0 {
            return Err("this computer offers no OpenGL pixel format".into());
        }
        let first = wglCreateContext(dc);
        if first.is_null() || wglMakeCurrent(dc, first) == 0 {
            return Err("this computer offers no OpenGL".into());
        }
        let context = newest_compatible(dc).unwrap_or(first);
        if context != first {
            wglMakeCurrent(dc, context);
            wglDeleteContext(first);
        }
        gl::load(&find)?;
        ext::load(&find).map_err(|why| format!("this GPU's OpenGL cannot share pictures with Vulkan ({why})"))?;
        Ok(context)
    }
}

/// The newest compatibility context `wglCreateContextAttribsARB` gives, from 4.6 down to 4.1; None
/// where there is no such call or it gives none (the first context then stays).
///
/// # Safety
/// A context is current on `dc`.
unsafe fn newest_compatible(dc: HDC) -> Option<HGLRC> {
    type Create = unsafe extern "system" fn(HDC, HGLRC, *const i32) -> HGLRC;
    let at = find(c"wglCreateContextAttribsARB");
    if at == 0 {
        return None;
    }
    // SAFETY: WGL_ARB_create_context's function has this signature
    let create = unsafe { std::mem::transmute::<usize, Create>(at) };
    [6, 5, 3, 1].into_iter().find_map(|minor| {
        let attributes = [
            WGL_CONTEXT_MAJOR_VERSION_ARB,
            4,
            WGL_CONTEXT_MINOR_VERSION_ARB,
            minor,
            WGL_CONTEXT_PROFILE_MASK_ARB,
            WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB,
            0,
        ];
        // SAFETY: the attribute list ends in 0; no context is shared
        let made = unsafe { create(dc, std::ptr::null_mut(), attributes.as_ptr()) };
        (!made.is_null()).then_some(made)
    })
}

/// The name of the GPU OpenGL draws on.
fn renderer() -> String {
    // SAFETY: a context is current; the string is OpenGL's, alive while it is
    let name = unsafe { ext::glGetString(GL_RENDERER) };
    if name.is_null() {
        return "another GPU".into();
    }
    // SAFETY: a nul-terminated string from OpenGL
    unsafe { CStr::from_ptr(name.cast()) }.to_string_lossy().into_owned()
}

/// Err when OpenGL draws on another GPU than the app's (its Vulkan device's `luid`): memory is
/// shared only on one GPU. A laptop with two may give OpenGL the other one.
pub(super) fn same_gpu(luid: Option<[u8; 8]>) -> Result<(), String> {
    let Some(luid) = luid else { return Ok(()) };
    let mut ours = [0u8; 8];
    // SAFETY: a context is current; the device's LUID is 8 bytes (GL_LUID_SIZE_EXT)
    unsafe { ext::glGetUnsignedBytevEXT(GL_DEVICE_LUID_EXT, ours.as_mut_ptr()) };
    gl::drain_errors();
    if ours == [0; 8] || ours == luid {
        return Ok(());
    }
    Err(format!("OpenGL draws on {} here, not on the app's GPU: give Fraktvlizer one GPU in Windows' graphics settings", renderer()))
}

/// Memory the app shared, taken into OpenGL; deleted on drop, after the textures over it.
pub(super) struct Memory(GLuint);

impl Memory {
    /// Takes in the NT handle `handle` (duplicated into this process by the app, closed here) of a
    /// dedicated allocation of `bytes` bytes.
    pub(super) fn import(handle: u64, bytes: u64) -> Result<Memory, String> {
        let handle = handle as usize as HANDLE;
        let mut memory = 0;
        // SAFETY: a context is current; the handle is this process's own, of an exported Vulkan
        // allocation of `bytes`; importing an NT handle leaves it the importer's to close
        unsafe {
            ext::glCreateMemoryObjectsEXT(1, &mut memory);
            let dedicated: GLint = 1;
            ext::glMemoryObjectParameterivEXT(memory, GL_DEDICATED_MEMORY_OBJECT_EXT, &dedicated);
            ext::glImportMemoryWin32HandleEXT(memory, bytes, GL_HANDLE_TYPE_OPAQUE_WIN32_EXT, handle);
            CloseHandle(handle);
        }
        let memory = Memory(memory);
        gl::check("taking in a shared picture")?;
        Ok(memory)
    }

    /// The memory as a 2D texture of `width` × `height` RGBA half floats, as Vulkan made the image
    /// (one level, optimal tiling).
    pub(super) fn target(&self, width: u32, height: u32) -> Result<Target, String> {
        let texture = Target::new_texture();
        // SAFETY: a context is current, the texture bound; the memory holds such an image
        unsafe { ext::glTexStorageMem2DEXT(GL_TEXTURE_2D, 1, GL_RGBA16F, width as GLsizei, height as GLsizei, self.0, 0) };
        Target::unbind_texture();
        let stored = gl::check("making a texture of a shared picture");
        // made first, so the texture is deleted either way
        let target = Target::onto(GL_TEXTURE_2D, texture)?;
        stored.map(|()| target)
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: the context that made it is still current
        unsafe { ext::glDeleteMemoryObjectsEXT(1, &self.0) };
    }
}
