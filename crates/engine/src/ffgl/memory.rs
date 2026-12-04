//! The shared pictures in the helper's OpenGL on Windows and Linux: memory wgpu's Vulkan device
//! exported (`vulkan.rs`), taken in as memory objects (OpenGL's EXT_memory_object, with its win32
//! handles on Windows and file descriptors on Linux), and the check that OpenGL draws on the app's
//! GPU, since memory is shared only on one.
use super::gl::{self, GL_RGBA16F, GL_TEXTURE_2D, GLenum, GLint, GLsizei, GLuint, Target};
use std::ffi::CStr;

const GL_DEDICATED_MEMORY_OBJECT_EXT: GLenum = 0x9581;
const GL_RENDERER: GLenum = 0x1F01;
#[cfg(windows)]
const GL_HANDLE_TYPE_OPAQUE_WIN32_EXT: GLenum = 0x9587;
#[cfg(windows)]
const GL_DEVICE_LUID_EXT: GLenum = 0x9599;
#[cfg(target_os = "linux")]
const GL_HANDLE_TYPE_OPAQUE_FD_EXT: GLenum = 0x9586;
#[cfg(target_os = "linux")]
const GL_DEVICE_UUID_EXT: GLenum = 0x9597;

/// Memory objects, and asking which GPU OpenGL is on.
mod ext {
    use super::super::gl::{GLenum, GLint, GLsizei, GLuint};

    super::super::gl::gl_functions! {
        pub(super) fn glCreateMemoryObjectsEXT(count: GLsizei, objects: *mut GLuint);
        pub(super) fn glDeleteMemoryObjectsEXT(count: GLsizei, objects: *const GLuint);
        pub(super) fn glMemoryObjectParameterivEXT(memory: GLuint, name: GLenum, values: *const GLint);
        pub(super) fn glTexStorageMem2DEXT(
            target: GLenum,
            levels: GLsizei,
            format: GLenum,
            width: GLsizei,
            height: GLsizei,
            memory: GLuint,
            offset: u64,
        );
        pub(super) fn glGetString(name: GLenum) -> *const u8;
    }
}

/// Taking in this system's kind of handle, and asking for its kind of GPU id.
#[cfg(windows)]
mod import {
    use super::super::gl::{GLenum, GLuint};
    use std::ffi::c_void;

    super::super::gl::gl_functions! {
        pub(super) fn glImportMemoryWin32HandleEXT(memory: GLuint, size: u64, kind: GLenum, handle: *mut c_void);
        pub(super) fn glGetUnsignedBytevEXT(name: GLenum, data: *mut u8);
    }
}

#[cfg(target_os = "linux")]
mod import {
    use super::super::gl::{GLenum, GLuint};

    super::super::gl::gl_functions! {
        pub(super) fn glImportMemoryFdEXT(memory: GLuint, size: u64, kind: GLenum, fd: i32);
        pub(super) fn glGetUnsignedBytei_vEXT(name: GLenum, index: GLuint, data: *mut u8);
    }
}

/// Finds the calls of this file with `find`, after `gl::load`.
pub(super) fn load(find: &dyn Fn(&CStr) -> usize) -> Result<(), String> {
    ext::load(find).and_then(|()| import::load(find)).map_err(|why| format!("this GPU's OpenGL cannot share pictures with Vulkan ({why})"))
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

/// What OpenGL says its GPU is: its LUID on Windows, its UUID on Linux, as Vulkan names the app's
/// (`vulkan::gpu`). Zeros where the driver does not say.
fn our_gpu(length: usize) -> Vec<u8> {
    let mut ours = vec![0u8; length];
    // SAFETY: a context is current; the buffer is as long as the id (GL_LUID_SIZE_EXT 8,
    // GL_UUID_SIZE_EXT 16)
    #[cfg(windows)]
    unsafe {
        import::glGetUnsignedBytevEXT(GL_DEVICE_LUID_EXT, ours.as_mut_ptr())
    };
    // SAFETY: as above, the first of OpenGL's devices
    #[cfg(target_os = "linux")]
    unsafe {
        import::glGetUnsignedBytei_vEXT(GL_DEVICE_UUID_EXT, 0, ours.as_mut_ptr())
    };
    gl::drain_errors();
    ours
}

/// Err when OpenGL draws on another GPU than the app's (`gpu`, from `vulkan::gpu`; empty where
/// Vulkan did not say). A laptop with two may give OpenGL the other one.
pub(super) fn same_gpu(gpu: &[u8]) -> Result<(), String> {
    if gpu.is_empty() {
        return Ok(());
    }
    let ours = our_gpu(gpu.len());
    if ours.iter().all(|byte| *byte == 0) || ours == gpu {
        return Ok(());
    }
    let how = if cfg!(windows) {
        "give Fraktvlizer one GPU in Windows' graphics settings"
    } else {
        "start Fraktvlizer with OpenGL on the GPU it draws with (DRI_PRIME, __NV_PRIME_RENDER_OFFLOAD)"
    };
    Err(format!("OpenGL draws on {} here, not on the app's GPU: {how}", renderer()))
}

/// A handle to shared memory as the app hands it over: a number of a handle already in this process
/// on Windows, a file descriptor received on Linux.
#[cfg(windows)]
pub(super) type Handle = u64;
#[cfg(target_os = "linux")]
pub(super) type Handle = std::os::fd::OwnedFd;

/// Memory the app shared, taken into OpenGL; deleted on drop, after the textures over it.
pub(super) struct Memory(GLuint);

impl Memory {
    /// Takes in `handle`, a dedicated allocation of `bytes` bytes. On Windows the NT handle stays
    /// the importer's and is closed here; on Linux OpenGL owns the descriptor once it took it.
    pub(super) fn import(handle: Handle, bytes: u64) -> Result<Memory, String> {
        let mut memory = 0;
        // SAFETY: a context is current
        unsafe {
            ext::glCreateMemoryObjectsEXT(1, &mut memory);
            let dedicated: GLint = 1;
            ext::glMemoryObjectParameterivEXT(memory, GL_DEDICATED_MEMORY_OBJECT_EXT, &dedicated);
        }
        let memory = Memory(memory);
        #[cfg(windows)]
        {
            let handle = handle as usize as windows_sys::Win32::Foundation::HANDLE;
            // SAFETY: the handle is this process's own, of an exported Vulkan allocation of `bytes`
            unsafe {
                import::glImportMemoryWin32HandleEXT(memory.0, bytes, GL_HANDLE_TYPE_OPAQUE_WIN32_EXT, handle);
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
            gl::check("taking in a shared picture")?;
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::{FromRawFd, IntoRawFd};
            let fd = handle.into_raw_fd();
            // SAFETY: the descriptor is this process's own, of an exported Vulkan allocation of `bytes`
            unsafe { import::glImportMemoryFdEXT(memory.0, bytes, GL_HANDLE_TYPE_OPAQUE_FD_EXT, fd) };
            if let Err(why) = gl::check("taking in a shared picture") {
                // not taken: still ours to close
                // SAFETY: the descriptor came from `into_raw_fd` above and OpenGL refused it
                drop(unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) });
                return Err(why);
            }
        }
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
