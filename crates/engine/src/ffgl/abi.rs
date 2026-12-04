//! FFGL 2's plugin side as `FFGL.h` declares it, and one loaded plugin with one instance. Every
//! call into the plugin is the plugin's own code: it runs only in the helper, never in the app.
use super::gl::GLuint;
use super::{ParamInfo, ParamKind, PluginInfo, PluginKind};
use std::ffi::{CStr, c_char, c_void};
use std::path::Path;

const FF_GET_INFO: u32 = 0;
const FF_DEINITIALISE: u32 = 2;
const FF_GET_NUM_PARAMETERS: u32 = 4;
const FF_GET_PARAMETER_NAME: u32 = 5;
const FF_GET_PARAMETER_DEFAULT: u32 = 6;
const FF_SET_PARAMETER: u32 = 8;
const FF_GET_PARAMETER_TYPE: u32 = 15;
const FF_PROCESS_OPENGL: u32 = 17;
const FF_INSTANTIATE_GL: u32 = 18;
const FF_DEINSTANTIATE_GL: u32 = 19;
const FF_SET_TIME: u32 = 20;
const FF_GET_NUM_PARAMETER_ELEMENTS: u32 = 31;
const FF_INITIALISE_V2: u32 = 34;
const FF_GET_PARAMETER_ELEMENT_NAME: u32 = 35;
const FF_GET_PARAMETER_ELEMENT_VALUE: u32 = 36;
const FF_SET_BEATINFO: u32 = 38;
const FF_SET_HOSTINFO: u32 = 39;
const FF_GET_RANGE: u32 = 41;
const FF_GET_PARAM_DISPLAY_NAME: u32 = 51;
const FF_SUCCESS: u32 = 0;
const FF_FAIL: u32 = 0xFFFF_FFFF;

const FF_TYPE_BOOLEAN: u32 = 0;
const FF_TYPE_EVENT: u32 = 1;
const FF_TYPE_RED: u32 = 2;
const FF_TYPE_YPOS: u32 = 6;
const FF_TYPE_STANDARD: u32 = 10;
const FF_TYPE_OPTION: u32 = 11;
const FF_TYPE_INTEGER: u32 = 13;
const FF_TYPE_HUE: u32 = 200;
const FF_TYPE_ALPHA: u32 = 203;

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
struct InfoStruct {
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

#[repr(C)]
struct Element {
    parameter: u32,
    element: u32,
}

#[repr(C)]
struct GetRange {
    parameter: u32,
    min: f32,
    max: f32,
}

#[repr(C)]
struct BeatInfo {
    bpm: f32,
    bar_phase: f32,
}

#[repr(C)]
struct HostInfo {
    name: *const c_char,
    version: *const c_char,
}

/// The binary inside a `.bundle`: `Contents/MacOS/<the bundle's name>`.
#[cfg(target_os = "macos")]
pub(super) fn binary_of(bundle: &Path) -> std::path::PathBuf {
    let stem = bundle.file_stem().unwrap_or_default();
    bundle.join("Contents/MacOS").join(stem)
}

/// A Windows or Linux plugin is its `.dll` or `.so`.
#[cfg(not(target_os = "macos"))]
pub(super) fn binary_of(dll: &Path) -> std::path::PathBuf {
    dll.to_path_buf()
}

/// A string the plugin owns, copied; None for a null pointer or the FFGL failure value.
///
/// A failing call sets only the low half of `FFMixed` to `FF_FAIL` (`retval.UIntValue = FF_FAIL`
/// in the SDK), so the high half is whatever was there: zero with clang on macOS, garbage with MSVC
/// (2026-12-04: the helper crashed reading it as a name). So the low half alone says failure; no
/// string's address ends in 0xFFFFFFFF.
///
/// # Safety
/// `pointer` is null, has `FF_FAIL` in its low half, or is a nul-terminated string alive for this call.
unsafe fn text(pointer: *mut c_void) -> Option<String> {
    if pointer.is_null() || pointer as usize as u32 == FF_FAIL {
        return None;
    }
    // SAFETY: as the caller promises
    Some(unsafe { CStr::from_ptr(pointer as *const c_char) }.to_string_lossy().into_owned())
}

/// A loaded plugin, and its one instance once the helper has an OpenGL context and a size.
pub(super) struct Plugin {
    main: PlugMain,
    instance: *mut c_void,
    pub info: PluginInfo,
    /// What each parameter was last set to, so only changes are sent.
    sent: Vec<f32>,
    _library: libloading::Library,
}

impl Plugin {
    /// Loads the plugin in `bundle` and reads what it says about itself. A context is current.
    pub(super) fn load(bundle: &Path) -> Result<Plugin, String> {
        let binary = binary_of(bundle);
        // SAFETY: loading runs the plugin's static initialisers; that is why this is the helper
        let library = unsafe { libloading::Library::new(&binary) }.map_err(|e| format!("could not load {}: {e}", binary.display()))?;
        // SAFETY: `plugMain` has this signature in every FFGL plugin (FFGL.h)
        let main: PlugMain =
            *unsafe { library.get::<PlugMain>(b"plugMain\0") }.map_err(|_| "not an FFGL plugin (no plugMain)".to_string())?;
        let call = |code: u32, input: Mixed| unsafe { main(code, input, std::ptr::null_mut()) };
        // SAFETY: the global calls as FFGL.cpp's `plugMain` answers them
        unsafe {
            let info = call(FF_GET_INFO, Mixed::number(0)).pointer as *const InfoStruct;
            if info.is_null() {
                return Err("the plugin gives no info".into());
            }
            let info = &*info;
            if info.api_major < 2 {
                return Err(format!("an FFGL {}.{} plugin: only FFGL 2 is supported", info.api_major, info.api_minor));
            }
            let kind = match info.kind {
                0 => PluginKind::Effect,
                1 => PluginKind::Source,
                _ => PluginKind::Mixer,
            };
            let trimmed = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end_matches('\0').trim().to_string();
            let (name, id) = (trimmed(&info.name), trimmed(&info.id));
            if call(FF_INITIALISE_V2, Mixed::number(0)).number != FF_SUCCESS {
                return Err("the plugin would not start".into());
            }
            let count = call(FF_GET_NUM_PARAMETERS, Mixed::number(0)).number;
            let count = if count == FF_FAIL { 0 } else { count.min(256) };
            let params = (0..count).map(|number| param(main, number)).collect();
            let info = PluginInfo { name, id, kind, params };
            Ok(Plugin { main, instance: std::ptr::null_mut(), sent: Vec::new(), info, _library: library })
        }
    }

    /// Makes the instance for frames `width` × `height`, ending one made before. A context is current.
    pub(super) fn instantiate(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.end_instance();
        let mut viewport = Viewport { x: 0, y: 0, width, height };
        // SAFETY: as `load`
        let instance = unsafe { (self.main)(FF_INSTANTIATE_GL, Mixed::pointer(&mut viewport), std::ptr::null_mut()).pointer };
        // the low half alone says failure, as `text` explains
        if instance.is_null() || instance as usize as u32 == FF_FAIL {
            return Err("the plugin made no instance".into());
        }
        self.instance = instance;
        self.sent = vec![f32::NAN; self.info.params.len()];
        let (name, version) = (c"Fraktvlizer", c"1");
        let mut host = HostInfo { name: name.as_ptr(), version: version.as_ptr() };
        self.call(FF_SET_HOSTINFO, Mixed::pointer(&mut host));
        Ok(())
    }

    fn call(&self, code: u32, input: Mixed) -> Mixed {
        // SAFETY: `instance` came from FF_INSTANTIATE_GL and `input` is what `code` takes
        unsafe { (self.main)(code, input, self.instance) }
    }

    /// Sets each parameter that changed to the show's 0..1 value.
    pub(super) fn set_values(&mut self, values: &[f32]) {
        for (number, value) in values.iter().enumerate().take(self.info.params.len()) {
            let kind = &self.info.params[number].kind;
            if matches!(kind, ParamKind::Unsupported(_)) {
                continue;
            }
            let plugin = kind.to_plugin(*value);
            if self.sent[number] == plugin {
                continue;
            }
            self.sent[number] = plugin;
            let mut set = SetParameter { number: number as u32, value: Mixed::number(plugin.to_bits()) };
            self.call(FF_SET_PARAMETER, Mixed::pointer(&mut set));
        }
    }

    pub(super) fn set_time(&self, seconds: f64, bpm: f32, bar_phase: f32) {
        let mut time = seconds;
        self.call(FF_SET_TIME, Mixed::pointer(&mut time));
        let mut beat = BeatInfo { bpm, bar_phase };
        self.call(FF_SET_BEATINFO, Mixed::pointer(&mut beat));
    }

    /// Draws `input` (a source gets none) into the bound framebuffer `host`, `width` × `height`.
    pub(super) fn process(&self, input: Option<GLuint>, host: GLuint, width: u32, height: u32) -> Result<(), String> {
        let mut texture = FfTexture { width, height, hardware_width: width, hardware_height: height, handle: input.unwrap_or(0) };
        let mut textures = [&mut texture as *mut FfTexture];
        let inputs = u32::from(input.is_some());
        let mut process = ProcessOpenGl { inputs, textures: textures.as_mut_ptr(), host_fbo: host };
        match unsafe { self.call(FF_PROCESS_OPENGL, Mixed::pointer(&mut process)).number } {
            FF_SUCCESS => Ok(()),
            _ => Err("the plugin failed to draw".into()),
        }
    }

    fn end_instance(&mut self) {
        if !self.instance.is_null() {
            self.call(FF_DEINSTANTIATE_GL, Mixed::number(0));
            self.instance = std::ptr::null_mut();
        }
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        self.end_instance();
        // SAFETY: as `load`
        unsafe { (self.main)(FF_DEINITIALISE, Mixed::number(0), std::ptr::null_mut()) };
    }
}

/// Parameter `number` as the plugin describes it.
///
/// # Safety
/// `main` is a loaded plugin's `plugMain`, initialised.
unsafe fn param(main: PlugMain, number: u32) -> ParamInfo {
    let call = |code: u32, input: Mixed| unsafe { main(code, input, std::ptr::null_mut()) };
    // SAFETY: as the caller promises; each call takes what FFGL.h says it does
    unsafe {
        let name = text(call(FF_GET_PARAM_DISPLAY_NAME, Mixed::number(number)).pointer)
            .filter(|name| !name.is_empty())
            .or_else(|| text(call(FF_GET_PARAMETER_NAME, Mixed::number(number)).pointer))
            .unwrap_or_else(|| format!("Value {}", number + 1));
        let kind = call(FF_GET_PARAMETER_TYPE, Mixed::number(number)).number;
        let default = f32::from_bits(call(FF_GET_PARAMETER_DEFAULT, Mixed::number(number)).number);
        let range = || {
            let mut range = GetRange { parameter: number, min: 0.0, max: 1.0 };
            let ok = call(FF_GET_RANGE, Mixed::pointer(&mut range)).number == FF_SUCCESS;
            if ok && range.min.is_finite() && range.max.is_finite() && range.max > range.min { (range.min, range.max) } else { (0.0, 1.0) }
        };
        let kind = match kind {
            FF_TYPE_BOOLEAN => ParamKind::Toggle,
            FF_TYPE_EVENT => ParamKind::Event,
            FF_TYPE_INTEGER => {
                let (min, max) = range();
                ParamKind::Whole { min, max }
            }
            FF_TYPE_OPTION => {
                let count = call(FF_GET_NUM_PARAMETER_ELEMENTS, Mixed::number(number)).number;
                let count = if count == FF_FAIL { 0 } else { count.min(256) };
                let mut names = Vec::new();
                let mut values = Vec::new();
                for element in 0..count {
                    let mut at = Element { parameter: number, element };
                    names.push(text(call(FF_GET_PARAMETER_ELEMENT_NAME, Mixed::pointer(&mut at)).pointer).unwrap_or_default());
                    let mut at = Element { parameter: number, element };
                    values.push(f32::from_bits(call(FF_GET_PARAMETER_ELEMENT_VALUE, Mixed::pointer(&mut at)).number));
                }
                ParamKind::Choice { names, values }
            }
            FF_TYPE_STANDARD | FF_TYPE_RED..=FF_TYPE_YPOS | FF_TYPE_HUE..=FF_TYPE_ALPHA => {
                let (min, max) = range();
                ParamKind::Number { min, max }
            }
            other => ParamKind::Unsupported(other),
        };
        let default = kind.from_plugin(default);
        ParamInfo { name, kind, default }
    }
}
