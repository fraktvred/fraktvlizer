//! The NDI® sender (V1): a Send screen's frames to NDI under the screen's name. NDI® is a
//! registered trademark of Vizrt NDI AB (https://ndi.video).
//!
//! Licence (user, 2026-11-23, after reading NDI's SDK agreement against GPL-3.0-or-later): the
//! app ships no NDI file and no NDI header. It loads the NDI runtime the user installed (NDI
//! Tools, or the runtime from ndi.video) at run time, by the C ABI declared here from NDI's
//! documentation, under the GPLv3 section 7 permission in the repository's NOTICE. Without the
//! runtime the screen says where to get it and sends nothing.
use super::FrameSink;
use crate::capture::Grab;
use std::ffi::{CString, c_char, c_float, c_int, c_void};

/// Where the runtime is: the folder NDI's installer names in an environment variable (every
/// platform), then where its installers put it, then the system's library search.
fn candidates() -> Vec<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    const FILE: &str = "Processing.NDI.Lib.x64.dll";
    #[cfg(target_os = "macos")]
    const FILE: &str = "libndi.dylib";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    const FILE: &str = "libndi.so.6";
    let found: Vec<std::path::PathBuf> = ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| std::path::PathBuf::from(dir).join(FILE))
        .collect();
    // only grown off Windows, where `mut` would be unused
    #[cfg(not(target_os = "windows"))]
    let mut found = found;
    #[cfg(target_os = "macos")]
    found.extend(["/usr/local/lib/libndi.dylib", "/Library/NDI SDK for Apple/lib/macOS/libndi.dylib"].map(Into::into));
    // not on Windows, where a bare name also searches the working folder (a planted DLL); NDI's
    // installer sets the variable there
    #[cfg(not(target_os = "windows"))]
    found.push(FILE.into());
    found
}

/// Where to get the runtime, for the status line (NDI's own short links).
fn get_it() -> &'static str {
    if cfg!(target_os = "windows") {
        "http://ndi.link/NDIRedistV6"
    } else if cfg!(target_os = "macos") {
        "http://ndi.link/NDIRedistV6Apple"
    } else {
        "https://ndi.video/tools (libndi.so.6 and avahi-daemon)"
    }
}

/// `NDIlib_send_create_t`.
#[repr(C)]
struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

/// `NDIlib_video_frame_v2_t`.
#[repr(C)]
struct VideoFrame {
    xres: c_int,
    yres: c_int,
    four_cc: u32,
    frame_rate_n: c_int,
    frame_rate_d: c_int,
    picture_aspect_ratio: c_float,
    frame_format_type: c_int,
    timecode: i64,
    data: *const u8,
    line_stride_in_bytes: c_int,
    metadata: *const c_char,
    timestamp: i64,
}

/// `NDIlib_FourCC_video_type_RGBX`: 8 bits a channel, R first, as Capture's grab reads, alpha
/// ignored: a mask leaves alpha under 1, which a window never shows but an NDI receiver would
/// (OBS, vMix, Resolume keep it), so masked parts would show what is under the source there.
const RGBX: u32 = u32::from_le_bytes(*b"RGBX");
/// `NDIlib_frame_format_type_progressive`.
const PROGRESSIVE: c_int = 1;
/// `NDIlib_send_timecode_synthesize`: NDI stamps the frame itself.
const SYNTHESIZE: i64 = i64::MAX;

type Initialize = unsafe extern "C" fn() -> bool;
type Create = unsafe extern "C" fn(*const SendCreate) -> *mut c_void;
type SendVideo = unsafe extern "C" fn(*mut c_void, *const VideoFrame);
type SendDestroy = unsafe extern "C" fn(*mut c_void);

/// The runtime's sender functions. Loaded and initialised once per process and never unloaded
/// or `NDIlib_destroy`ed: NDI runs threads of its own (discovery, network), and a sender is
/// started anew at every rename or kind change, so unloading under them could pull their code
/// away mid-show.
#[derive(Clone, Copy)]
struct Runtime {
    create: Create,
    send: SendVideo,
    send_destroy: SendDestroy,
}

/// The runtime once found; None until then, so one installed while the app runs is found at
/// the next open.
static RUNTIME: std::sync::Mutex<Option<Runtime>> = std::sync::Mutex::new(None);

fn runtime() -> Result<Runtime, String> {
    let mut found = engine::lock(&RUNTIME);
    if let Some(runtime) = *found {
        return Ok(runtime);
    }
    let mut failed = None;
    let library = candidates().into_iter().find_map(|path| {
        // SAFETY: loading runs the library's initialisers; NDI's runtime is a plain C library
        let loaded = unsafe { libloading::Library::new(&path) };
        // a file that is there but won't load (another architecture) says why, not "not installed"
        if let Err(e) = &loaded
            && path.is_absolute()
            && path.exists()
        {
            failed = Some(format!("The NDI runtime at {} won't load: {e}", path.display()));
        }
        loaded.ok()
    });
    let library = library.ok_or_else(|| failed.unwrap_or_else(|| format!("The NDI runtime isn't installed: get it at {}", get_it())))?;
    // never unloaded (`Runtime`)
    let library: &'static libloading::Library = Box::leak(Box::new(library));
    // SAFETY: each symbol is declared with NDI's documented signature
    let (initialize, runtime) = unsafe {
        let get = |symbol: &[u8]| -> Result<*const c_void, String> {
            library
                .get::<*const c_void>(symbol)
                .map(|found| *found)
                .map_err(|_| "This NDI runtime lacks a sender: install NDI 6".to_string())
        };
        (
            std::mem::transmute::<*const c_void, Initialize>(get(b"NDIlib_initialize\0")?),
            Runtime {
                create: std::mem::transmute::<*const c_void, Create>(get(b"NDIlib_send_create\0")?),
                send: std::mem::transmute::<*const c_void, SendVideo>(get(b"NDIlib_send_send_video_v2\0")?),
                send_destroy: std::mem::transmute::<*const c_void, SendDestroy>(get(b"NDIlib_send_destroy\0")?),
            },
        )
    };
    // SAFETY: called once per process, before any sender is made
    if !unsafe { initialize() } {
        return Err("NDI won't start on this computer (its CPU lacks what NDI needs)".into());
    }
    *found = Some(runtime);
    Ok(runtime)
}

/// One NDI source, alive as long as the Send screen's thread.
pub(super) struct Ndi {
    instance: *mut c_void,
    runtime: Runtime,
}

// SAFETY: an NDI send instance may be used from any one thread at a time; the Send screen's thread
// owns it alone from open to drop.
unsafe impl Send for Ndi {}

impl Ndi {
    pub(super) fn open(name: &str) -> Result<Ndi, String> {
        let runtime = runtime()?;
        let name = CString::new(name.replace('\0', " ")).map_err(|e| e.to_string())?;
        // not clocked: frames go out as the show makes them, never waited for here
        let settings = SendCreate { name: name.as_ptr(), groups: std::ptr::null(), clock_video: false, clock_audio: false };
        // SAFETY: `settings` and the name it points to outlive the call, which copies them
        let instance = unsafe { (runtime.create)(&settings) };
        if instance.is_null() {
            return Err("NDI couldn't make a source of this name".into());
        }
        Ok(Ndi { instance, runtime })
    }
}

impl FrameSink for Ndi {
    fn send(&mut self, grab: &Grab) -> Result<(), String> {
        let (width, height) = grab.size;
        if grab.rgba.len() < (width * height * 4) as usize {
            return Err("a frame came short".into());
        }
        let frame = VideoFrame {
            xres: width as c_int,
            yres: height as c_int,
            four_cc: RGBX,
            // shortcut: the show's rate isn't handed to sinks; unclocked, receivers time by arrival
            frame_rate_n: 60,
            frame_rate_d: 1,
            picture_aspect_ratio: 0.0, // square pixels
            frame_format_type: PROGRESSIVE,
            timecode: SYNTHESIZE,
            data: grab.rgba.as_ptr(),
            line_stride_in_bytes: (width * 4) as c_int,
            metadata: std::ptr::null(),
            timestamp: 0,
        };
        // SAFETY: the synchronous send copies the frame before it returns, so `grab` may go after
        unsafe { (self.runtime.send)(self.instance, &frame) };
        Ok(())
    }
}

impl Drop for Ndi {
    fn drop(&mut self) {
        // SAFETY: made by `open`, destroyed once; the library stays loaded (`Runtime`)
        unsafe { (self.runtime.send_destroy)(self.instance) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The structs as NDI's header lays them out on a 64-bit machine (`Processing.NDI.structs.h`).
    #[test]
    fn the_structs_match_ndis_layout() {
        assert_eq!(std::mem::size_of::<SendCreate>(), 24);
        assert_eq!(std::mem::size_of::<VideoFrame>(), 72);
        assert_eq!(std::mem::offset_of!(VideoFrame, timecode), 32);
        assert_eq!(std::mem::offset_of!(VideoFrame, data), 40);
        assert_eq!(std::mem::offset_of!(VideoFrame, line_stride_in_bytes), 48);
        assert_eq!(std::mem::offset_of!(VideoFrame, timestamp), 64);
        // NDI_LIB_FOURCC('R', 'G', 'B', 'X')
        assert_eq!(RGBX, b'R' as u32 | (b'G' as u32) << 8 | (b'B' as u32) << 16 | (b'X' as u32) << 24);
    }

    /// Without the runtime (as on CI and this repo's dev machines) the screen says where to get it.
    #[test]
    fn without_the_runtime_it_says_where_to_get_it() {
        if candidates().iter().any(|path| unsafe { libloading::Library::new(path) }.is_ok()) {
            return; // installed here: `an_ndi_source_sends_frames` covers it
        }
        let Err(why) = Ndi::open("Test") else { panic!("no runtime, no source") };
        assert!(why.contains("isn't installed") && why.contains("ndi"), "{why}");
    }

    /// `NDIlib_source_t`.
    #[repr(C)]
    struct Source {
        name: *const c_char,
        address: *const c_char,
    }

    /// `NDIlib_find_create_t`.
    #[repr(C)]
    struct FindCreate {
        show_local_sources: bool,
        groups: *const c_char,
        extra_ips: *const c_char,
    }

    /// `NDIlib_recv_create_v3_t`.
    #[repr(C)]
    struct RecvCreate {
        source: Source,
        colour_format: c_int,
        bandwidth: c_int,
        allow_video_fields: bool,
        name: *const c_char,
    }

    /// With NDI installed: a receiver on this computer finds the source by name and gets its
    /// frames at their size, opaque, colours within NDI's compression. Ignored: needs the runtime.
    #[test]
    #[ignore]
    fn an_ndi_receiver_sees_the_frames() {
        type FindNew = unsafe extern "C" fn(*const FindCreate) -> *mut c_void;
        type FindWait = unsafe extern "C" fn(*mut c_void, u32) -> bool;
        type FindSources = unsafe extern "C" fn(*mut c_void, *mut u32) -> *const Source;
        type RecvNew = unsafe extern "C" fn(*const RecvCreate) -> *mut c_void;
        type Capture = unsafe extern "C" fn(*mut c_void, *mut VideoFrame, *mut c_void, *mut c_void, u32) -> c_int;
        type FreeVideo = unsafe extern "C" fn(*mut c_void, *const VideoFrame);
        type Destroy = unsafe extern "C" fn(*mut c_void);
        const VIDEO: c_int = 1;
        const RGBX_RGBA: c_int = 2;
        const HIGHEST: c_int = 100;

        let name = format!("Fraktvlizer loop {}", std::process::id());
        let mut ndi = Ndi::open(&name).expect("the NDI runtime");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sending = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let grab = Grab { at: std::time::Instant::now(), size: (320, 180), rgba: [200, 100, 50, 7].repeat(320 * 180) };
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    ndi.send(&grab).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }
            })
        };
        let path = candidates().into_iter().find(|path| path.exists()).expect("the runtime's file");
        // SAFETY: the runtime `Ndi::open` loaded; each symbol declared as NDI's header has it
        let (size, centre) = unsafe {
            let library = libloading::Library::new(path).unwrap();
            let find_new = *library.get::<FindNew>(b"NDIlib_find_create_v2\0").unwrap();
            let find_wait = *library.get::<FindWait>(b"NDIlib_find_wait_for_sources\0").unwrap();
            let find_sources = *library.get::<FindSources>(b"NDIlib_find_get_current_sources\0").unwrap();
            let find_destroy = *library.get::<Destroy>(b"NDIlib_find_destroy\0").unwrap();
            let recv_new = *library.get::<RecvNew>(b"NDIlib_recv_create_v3\0").unwrap();
            let capture = *library.get::<Capture>(b"NDIlib_recv_capture_v2\0").unwrap();
            let free_video = *library.get::<FreeVideo>(b"NDIlib_recv_free_video_v2\0").unwrap();
            let recv_destroy = *library.get::<Destroy>(b"NDIlib_recv_destroy\0").unwrap();
            let finder = find_new(&FindCreate { show_local_sources: true, groups: std::ptr::null(), extra_ips: std::ptr::null() });
            let started = std::time::Instant::now();
            let source = loop {
                assert!(started.elapsed().as_secs() < 15, "the source never showed up");
                find_wait(finder, 1000);
                let mut count = 0;
                let sources = find_sources(finder, &mut count);
                let found = (0..count as usize)
                    .map(|i| &*sources.add(i))
                    .find(|source| std::ffi::CStr::from_ptr(source.name).to_string_lossy().ends_with(&format!("({name})")));
                if let Some(found) = found {
                    break Source { name: found.name, address: found.address };
                }
            };
            let receiver = recv_new(&RecvCreate {
                source,
                colour_format: RGBX_RGBA,
                bandwidth: HIGHEST,
                allow_video_fields: false,
                name: std::ptr::null(),
            });
            assert!(!receiver.is_null());
            let started = std::time::Instant::now();
            let got = loop {
                assert!(started.elapsed().as_secs() < 15, "no frame came");
                let mut frame: VideoFrame = std::mem::zeroed();
                if capture(receiver, &mut frame, std::ptr::null_mut(), std::ptr::null_mut(), 1000) == VIDEO {
                    let at = (frame.yres / 2 * frame.line_stride_in_bytes + frame.xres / 2 * 4) as usize;
                    let pixel = std::slice::from_raw_parts(frame.data.add(at), 4);
                    let got = ((frame.xres, frame.yres), [pixel[0], pixel[1], pixel[2], pixel[3]]);
                    free_video(receiver, &frame);
                    break got;
                }
            };
            recv_destroy(receiver);
            find_destroy(finder);
            // the runtime stays loaded for the process (`Runtime`), so this handle may go
            got
        };
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        sending.join().unwrap();
        assert_eq!(size, (320, 180));
        let near = |a: u8, b: u8| a.abs_diff(b) <= 6;
        assert!(near(centre[0], 200) && near(centre[1], 100) && near(centre[2], 50) && centre[3] == 255, "{centre:?}");
    }

    /// With NDI installed: a source sends a few frames (watch for it in NDI Studio Monitor while it
    /// runs, as "<computer> (Fraktvlizer test)"). Ignored: needs the NDI runtime.
    #[test]
    #[ignore]
    fn an_ndi_source_sends_frames() {
        let mut ndi = Ndi::open("Fraktvlizer test").expect("the NDI runtime");
        let grab = Grab { at: std::time::Instant::now(), size: (320, 180), rgba: vec![200; 320 * 180 * 4] };
        for _ in 0..300 {
            ndi.send(&grab).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
}
