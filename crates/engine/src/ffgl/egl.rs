//! The helper's OpenGL context on Linux, made through EGL with no window: libEGL is loaded at run
//! time (`libloading`), so the app starts on a computer without it and only its plugins say why.
//! The shared pictures are taken in by `memory.rs`.
//!
//! The display is tried as Mesa's surfaceless platform (the default GPU, no window system), then the
//! first EGL device (NVIDIA's way without one), then the default display (X11 or Wayland). The
//! context is a compatibility one for plugins, the newest the driver gives, as on Windows (`wgl.rs` says
//! why), and a core one for scenes (`host::make_context`).
//! shortcut: plugins that load OpenGL through a GLX-only GLEW and check `glewInit`'s answer refuse
//! under EGL (no GLX display); a GLX context while an X display is set would suit them, when one turns up.
use super::{gl, memory};
use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

type Display = *mut c_void;
type Config = *mut c_void;
type Context = *mut c_void;
type Surface = *mut c_void;

const EGL_NONE: i32 = 0x3038;
const EGL_EXTENSIONS: i32 = 0x3055;
const EGL_OPENGL_API: u32 = 0x30A2;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_BIT: i32 = 0x0008;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_ALPHA_SIZE: i32 = 0x3021;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_CONTEXT_MAJOR_VERSION: i32 = 0x3098;
const EGL_CONTEXT_MINOR_VERSION: i32 = 0x30FB;
const EGL_CONTEXT_OPENGL_PROFILE_MASK: i32 = 0x30FD;
const EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT: i32 = 0x1;
const EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT: i32 = 0x2;
const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
const EGL_PLATFORM_DEVICE_EXT: u32 = 0x313F;

/// The EGL calls the helper makes, from libEGL.
struct Egl {
    get_display: unsafe extern "C" fn(*mut c_void) -> Display,
    initialize: unsafe extern "C" fn(Display, *mut i32, *mut i32) -> u32,
    bind_api: unsafe extern "C" fn(u32) -> u32,
    choose_config: unsafe extern "C" fn(Display, *const i32, *mut Config, i32, *mut i32) -> u32,
    create_context: unsafe extern "C" fn(Display, Config, Context, *const i32) -> Context,
    create_pbuffer: unsafe extern "C" fn(Display, Config, *const i32) -> Surface,
    make_current: unsafe extern "C" fn(Display, Surface, Surface, Context) -> u32,
    get_proc_address: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    query_string: unsafe extern "C" fn(Display, i32) -> *const c_char,
}

/// libEGL and the GL libraries looked in for what eglGetProcAddress lacks, loaded once and kept for
/// the life of the helper (the context and plugins call into them).
struct Libraries {
    egl: Egl,
    gl: Vec<libloading::Library>,
    _egl: libloading::Library,
}

static LIBRARIES: OnceLock<Result<Libraries, String>> = OnceLock::new();

fn libraries() -> Result<&'static Libraries, String> {
    LIBRARIES.get_or_init(open).as_ref().map_err(Clone::clone)
}

fn open() -> Result<Libraries, String> {
    // SAFETY: loading the system's EGL runs its initialisers, as any OpenGL program does
    let library = ["libEGL.so.1", "libEGL.so"]
        .into_iter()
        .find_map(|name| unsafe { libloading::Library::new(name) }.ok())
        .ok_or("this computer has no EGL (libEGL.so.1), which FFGL plugins need")?;
    /// One EGL function by name, as the field's type.
    macro_rules! get {
        ($name:literal) => {
            // SAFETY: each EGL function has the type of the field it goes in (egl.h)
            *unsafe { library.get($name) }.map_err(|_| format!("this computer's EGL has no {}", String::from_utf8_lossy($name)))?
        };
    }
    let egl = Egl {
        get_display: get!(b"eglGetDisplay\0"),
        initialize: get!(b"eglInitialize\0"),
        bind_api: get!(b"eglBindAPI\0"),
        choose_config: get!(b"eglChooseConfig\0"),
        create_context: get!(b"eglCreateContext\0"),
        create_pbuffer: get!(b"eglCreatePbufferSurface\0"),
        make_current: get!(b"eglMakeCurrent\0"),
        get_proc_address: get!(b"eglGetProcAddress\0"),
        query_string: get!(b"eglQueryString\0"),
    };
    // SAFETY: as libEGL; these hold OpenGL's 1.x functions, which eglGetProcAddress need not give
    let gl = ["libOpenGL.so.0", "libGL.so.1"].into_iter().filter_map(|name| unsafe { libloading::Library::new(name) }.ok()).collect();
    Ok(Libraries { egl, gl, _egl: library })
}

/// The OpenGL or EGL function `name`: eglGetProcAddress, else the GL libraries' own. 0 when none has it.
pub(super) fn find(name: &CStr) -> usize {
    let Ok(libraries) = libraries() else { return 0 };
    // SAFETY: a nul-terminated name
    let at = unsafe { (libraries.egl.get_proc_address)(name.as_ptr()) } as usize;
    if at != 0 {
        return at;
    }
    libraries
        .gl
        .iter()
        .find_map(|library| {
            // SAFETY: only the address is read; the caller casts it to the function's own type
            let symbol = unsafe { library.get::<*mut c_void>(name.to_bytes_with_nul()) }.ok()?;
            Some(*symbol as usize).filter(|at| *at != 0)
        })
        .unwrap_or(0)
}

/// Whether the space-separated extension list at `list` names `extension`.
fn has(list: *const c_char, extension: &str) -> bool {
    if list.is_null() {
        return false;
    }
    // SAFETY: EGL's nul-terminated string, alive for the display
    unsafe { CStr::from_ptr(list) }.to_str().is_ok_and(|list| list.split(' ').any(|name| name == extension))
}

/// The display to draw on, initialised: surfaceless, else the first device, else the default.
fn display(egl: &Egl) -> Result<Display, String> {
    type Platform = unsafe extern "C" fn(u32, *mut c_void, *const i32) -> Display;
    type Devices = unsafe extern "C" fn(i32, *mut *mut c_void, *mut i32) -> u32;
    // SAFETY: with no display, the client extensions (null where EGL has none)
    let client = unsafe { (egl.query_string)(std::ptr::null_mut(), EGL_EXTENSIONS) };
    let platform = [c"eglGetPlatformDisplay", c"eglGetPlatformDisplayEXT"].into_iter().map(find).find(|at| *at != 0);
    // SAFETY: both have this type (EGL 1.5, EGL_EXT_platform_base)
    let platform = platform.map(|at| unsafe { std::mem::transmute::<usize, Platform>(at) });
    let mut tries: Vec<Display> = Vec::new();
    if let Some(platform) = platform {
        if has(client, "EGL_MESA_platform_surfaceless") {
            // SAFETY: the surfaceless platform takes the default display and no attributes
            tries.push(unsafe { platform(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), std::ptr::null()) });
        }
        let devices = find(c"eglQueryDevicesEXT");
        if has(client, "EGL_EXT_platform_device") && devices != 0 {
            // SAFETY: EGL_EXT_device_enumeration's function has this type
            let query = unsafe { std::mem::transmute::<usize, Devices>(devices) };
            let (mut device, mut count) = (std::ptr::null_mut(), 0);
            // SAFETY: room for one device
            if unsafe { query(1, &mut device, &mut count) } != 0 && count > 0 {
                // SAFETY: a device EGL gave, no attributes
                tries.push(unsafe { platform(EGL_PLATFORM_DEVICE_EXT, device, std::ptr::null()) });
            }
        }
    }
    // SAFETY: the default display
    tries.push(unsafe { (egl.get_display)(std::ptr::null_mut()) });
    tries
        .into_iter()
        .filter(|display| !display.is_null())
        // SAFETY: a display EGL gave; the version is not wanted
        .find(|display| unsafe { (egl.initialize)(*display, std::ptr::null_mut(), std::ptr::null_mut()) } != 0)
        .ok_or_else(|| "EGL found no GPU to draw on".to_string())
}

/// Makes an OpenGL context (`core` or compatibility) current on this thread, for the rest of the
/// process, with every function the helper calls found.
pub(super) fn make_context(core: bool) -> Result<*mut c_void, String> {
    let profile = if core { EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT } else { EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT };
    let egl = &libraries()?.egl;
    let display = display(egl)?;
    let attributes = [
        EGL_RENDERABLE_TYPE,
        EGL_OPENGL_BIT,
        EGL_SURFACE_TYPE,
        EGL_PBUFFER_BIT,
        EGL_RED_SIZE,
        8,
        EGL_GREEN_SIZE,
        8,
        EGL_BLUE_SIZE,
        8,
        EGL_ALPHA_SIZE,
        8,
        EGL_NONE,
    ];
    let (mut config, mut count) = (std::ptr::null_mut(), 0);
    // SAFETY: an initialised display; the attribute list ends in EGL_NONE; room for one config
    unsafe {
        if (egl.bind_api)(EGL_OPENGL_API) == 0 {
            return Err("this computer's EGL offers no desktop OpenGL".into());
        }
        if (egl.choose_config)(display, attributes.as_ptr(), &mut config, 1, &mut count) == 0 || count == 0 {
            return Err("this computer's EGL offers no OpenGL configuration".into());
        }
    }
    let context = [6, 5, 3, 1]
        .into_iter()
        .map(|minor| {
            let attributes =
                [EGL_CONTEXT_MAJOR_VERSION, 4, EGL_CONTEXT_MINOR_VERSION, minor, EGL_CONTEXT_OPENGL_PROFILE_MASK, profile, EGL_NONE];
            // SAFETY: the display's config; the attribute list ends in EGL_NONE; no context shared
            unsafe { (egl.create_context)(display, config, std::ptr::null_mut(), attributes.as_ptr()) }
        })
        .find(|context| !context.is_null())
        .ok_or("this computer's OpenGL has no version 4.1 or later")?;
    // SAFETY: the display's extensions
    let surfaceless = has(unsafe { (egl.query_string)(display, EGL_EXTENSIONS) }, "EGL_KHR_surfaceless_context");
    let surface = if surfaceless {
        std::ptr::null_mut()
    } else {
        let size = [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE];
        // SAFETY: a pbuffer of the config, which allows one, kept for the life of the helper
        unsafe { (egl.create_pbuffer)(display, config, size.as_ptr()) }
    };
    // SAFETY: the display's context and a surface of its config (or none, where EGL allows it)
    if unsafe { (egl.make_current)(display, surface, surface, context) } == 0 {
        return Err("no OpenGL context".into());
    }
    gl::load(&find)?;
    memory::load(&find)?;
    Ok(context)
}
