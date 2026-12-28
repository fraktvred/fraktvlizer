//! The helper's OpenGL context on Windows, made through WGL on a message-only window (it is never
//! shown, and a message-only window gets no broadcasts, which the helper, reading its stdin, would
//! never answer). The shared pictures are taken in by `memory.rs`.
//!
//! For plugins the context is a compatibility one, the newest the driver gives: FFGL 2 plugins are
//! written against 4.1 core, which a compatibility context runs too, and older Windows plugins call
//! what a core one refuses. Scenes get a core one (`host::make_context`).
use super::{gl, memory};
use std::ffi::{CStr, c_void};
use windows_sys::Win32::Graphics::Gdi::{GetDC, HDC};
use windows_sys::Win32::Graphics::OpenGL::{
    ChoosePixelFormat, HGLRC, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_MAIN_PLANE, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA,
    PIXELFORMATDESCRIPTOR, SetPixelFormat, wglCreateContext, wglDeleteContext, wglGetProcAddress, wglMakeCurrent,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WS_POPUP};

const WGL_CONTEXT_MAJOR_VERSION_ARB: i32 = 0x2091;
const WGL_CONTEXT_MINOR_VERSION_ARB: i32 = 0x2092;
const WGL_CONTEXT_PROFILE_MASK_ARB: i32 = 0x9126;
const WGL_CONTEXT_CORE_PROFILE_BIT_ARB: i32 = 0x1;
const WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB: i32 = 0x2;

/// The OpenGL function `name` of the current context: wglGetProcAddress has every one past 1.1,
/// opengl32.dll itself the 1.1 ones. 0 when there is none.
pub(super) fn find(name: &CStr) -> usize {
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

/// Makes an OpenGL context (`core` or compatibility) current on this thread, for the rest of the
/// process, with every function the helper calls found.
pub(super) fn make_context(core: bool) -> Result<*mut c_void, String> {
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
        let context = match newest(dc, core) {
            Some(context) => context,
            // the first is a compatibility one, which a scene must not get
            None if core => return Err("this computer's OpenGL has no version 4.1 or later".into()),
            None => first,
        };
        if context != first {
            wglMakeCurrent(dc, context);
            wglDeleteContext(first);
        }
        gl::load(&find)?;
        memory::load(&find)?;
        Ok(context)
    }
}

/// The newest context, `core` or compatibility, `wglCreateContextAttribsARB` gives, from 4.6 down to
/// 4.1; None where there is no such call or it gives none.
///
/// # Safety
/// A context is current on `dc`.
unsafe fn newest(dc: HDC, core: bool) -> Option<HGLRC> {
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
            if core { WGL_CONTEXT_CORE_PROFILE_BIT_ARB } else { WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB },
            0,
        ];
        // SAFETY: the attribute list ends in 0; no context is shared
        let made = unsafe { create(dc, std::ptr::null_mut(), attributes.as_ptr()) };
        (!made.is_null()).then_some(made)
    })
}
