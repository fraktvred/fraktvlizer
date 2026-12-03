//! The Syphon sender (V2, macOS): a Send screen's frames as a `SyphonMetalServer` named as the
//! screen. Syphon is BSD-3 (Copyright 2010-2023 bangnoise (Tom Butterworth) & vade (Anton Marini);
//! its Metal part Maxime Touroute & Philippe Chaurand); releases bundle `Syphon.framework`, built
//! from source, in the app's `Contents/Frameworks` (`.github/workflows/build.yml`).
//!
//! The framework is loaded at run time and spoken to through the Objective-C runtime, so the app
//! builds and runs without it (a dev build says where it's missing). The CPU path (decided): each
//! frame is turned into BGRA, copied into a Metal texture on a device of its own, and published;
//! Syphon copies it into its shared surface on that command buffer.
use super::FrameSink;
use crate::capture::Grab;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{Encode, Encoding, msg_send};
use std::ffi::{CString, c_char};

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
}

/// Where `Syphon.framework`'s binary is: beside the app in a release, or where a developer or
/// another app installed it.
fn candidates() -> Vec<std::path::PathBuf> {
    const INSIDE: &str = "Syphon.framework/Versions/A/Syphon";
    let mut found = Vec::new();
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SYPHON") {
        found.push(std::path::PathBuf::from(dir).join(INSIDE));
    }
    if let Some(exe) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) {
        found.push(exe.join("../Frameworks").join(INSIDE));
        found.push(exe.join(INSIDE));
    }
    found.push(std::path::Path::new("/Library/Frameworks").join(INSIDE));
    found
}

/// `MTLOrigin` / `MTLSize`: three `NSUInteger`s.
#[repr(C)]
#[derive(Clone, Copy)]
struct Three {
    a: usize,
    b: usize,
    c: usize,
}

/// `MTLRegion`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Region {
    origin: Three,
    size: Three,
}

// SAFETY: as the Metal runtime encodes `MTLRegion`: unnamed structs (objc2 checks it in debug builds)
unsafe impl Encode for Region {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            Encoding::Struct("?", &[usize::ENCODING, usize::ENCODING, usize::ENCODING]),
            Encoding::Struct("?", &[usize::ENCODING, usize::ENCODING, usize::ENCODING]),
        ],
    );
}

/// `NSRect` (`CGRect`).
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

// SAFETY: the encoding AppKit gives `NSRect`
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]), Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING])],
    );
}

/// `MTLPixelFormatBGRA8Unorm`: what Syphon's surfaces hold.
const BGRA8: usize = 80;

/// One Syphon server, alive as long as the Send screen's thread. Every pointer is owned (+1).
pub(super) struct Syphon {
    device: *mut AnyObject,
    queue: *mut AnyObject,
    server: *mut AnyObject,
    /// The texture frames are copied into, and its size; made anew when the size changes.
    texture: Option<(*mut AnyObject, (u32, u32))>,
    /// The frame as BGRA, kept to be refilled.
    bgra: Vec<u8>,
    _library: libloading::Library,
}

// SAFETY: Metal objects and a Syphon server may be used from any one thread at a time; the Send
// screen's thread owns these alone from open to drop.
unsafe impl Send for Syphon {}

/// `-release` on an owned object.
///
/// SAFETY: `object` is null or owned by the caller, and not used after.
unsafe fn release(object: *mut AnyObject) {
    if !object.is_null() {
        let _: () = unsafe { msg_send![object, release] };
    }
}

impl Syphon {
    pub(super) fn open(name: &str) -> Result<Syphon, String> {
        let mut failed = None;
        let library = candidates().into_iter().find_map(|path| {
            // SAFETY: loading the framework runs its Objective-C class registration, nothing else
            let loaded = unsafe { libloading::Library::new(&path) };
            // one that is there but won't load (signature, architecture) says why, not "isn't there"
            if let Err(e) = &loaded
                && path.exists()
            {
                failed = Some(format!("Syphon.framework at {} won't load: {e}", path.display()));
            }
            loaded.ok()
        });
        let library =
            library.ok_or_else(|| failed.unwrap_or_else(|| "Syphon.framework isn't beside the app (a release build has it)".into()))?;
        let server_class = AnyClass::get("SyphonMetalServer").ok_or("This Syphon.framework has no Metal server: update it")?;
        let string_class = AnyClass::get("NSString").ok_or("No Foundation")?;
        let name = CString::new(name.replace('\0', " ")).map_err(|e| e.to_string())?;
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: each message is as Metal's, Foundation's and Syphon's headers declare it;
            // `new…`, `alloc` + `init…` and the C function return owned objects
            unsafe {
                let device = MTLCreateSystemDefaultDevice();
                if device.is_null() {
                    return Err("No Metal device".to_string());
                }
                let queue: *mut AnyObject = msg_send![device, newCommandQueue];
                let title: *mut AnyObject = msg_send![string_class, stringWithUTF8String: name.as_ptr() as *const c_char];
                let blank: *mut AnyObject = msg_send![server_class, alloc];
                let nothing: *mut AnyObject = std::ptr::null_mut();
                let server: *mut AnyObject = msg_send![blank, initWithName: title, device: device, options: nothing];
                if server.is_null() || queue.is_null() {
                    // a server that started has announced itself: release it, or it lingers as a dead source
                    release(server);
                    release(queue);
                    release(device);
                    return Err("Syphon couldn't make a server of this name".to_string());
                }
                Ok(Syphon { device, queue, server, texture: None, bgra: Vec::new(), _library: library })
            }
        })
    }

    /// The texture for a frame of `size`, made the first time and when the size changes.
    fn texture(&mut self, (width, height): (u32, u32)) -> Result<*mut AnyObject, String> {
        if let Some((texture, at)) = self.texture
            && at == (width, height)
        {
            return Ok(texture);
        }
        // SAFETY: as `open`; the old texture is ours and goes before the new one is kept
        unsafe {
            let descriptors = AnyClass::get("MTLTextureDescriptor").ok_or("No Metal")?;
            let descriptor: *mut AnyObject = msg_send![
                descriptors,
                texture2DDescriptorWithPixelFormat: BGRA8,
                width: width as usize,
                height: height as usize,
                mipmapped: Bool::NO
            ];
            let texture: *mut AnyObject = msg_send![self.device, newTextureWithDescriptor: descriptor];
            if texture.is_null() {
                return Err("Metal couldn't make a texture of this size".into());
            }
            if let Some((old, _)) = self.texture.take() {
                release(old);
            }
            self.texture = Some((texture, (width, height)));
            Ok(texture)
        }
    }
}

/// RGBA rows as opaque BGRA, into `into` (kept between frames, so no allocation once warm). Alpha
/// goes to full: a mask leaves it under 1, which a window never shows but a Syphon client may keep.
fn to_bgra(rgba: &[u8], into: &mut Vec<u8>) {
    into.clear();
    into.extend(rgba.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*b, *g, *r, 255]));
}

impl FrameSink for Syphon {
    fn send(&mut self, grab: &Grab) -> Result<(), String> {
        let (width, height) = grab.size;
        if grab.rgba.len() < (width * height * 4) as usize {
            return Err("a frame came short".into());
        }
        // nobody watching: skip the copy and the GPU work, as Syphon's header suggests
        // SAFETY: as `open`
        let watched: Bool = unsafe { msg_send![self.server, hasClients] };
        if watched.as_bool() { self.publish(grab) } else { Ok(()) }
    }
}

impl Syphon {
    /// Copy a whole frame into the texture and publish it.
    fn publish(&mut self, grab: &Grab) -> Result<(), String> {
        let (width, height) = grab.size;
        to_bgra(&grab.rgba, &mut self.bgra);
        let whole = Region { origin: Three { a: 0, b: 0, c: 0 }, size: Three { a: width as usize, b: height as usize, c: 1 } };
        // the texture's descriptor is autoreleased too: made inside the pool
        objc2::rc::autoreleasepool(|_| {
            let texture = self.texture(grab.size)?;
            // SAFETY: as `open`; the texture is ours and `bgra` holds a whole frame of rows
            // `width * 4` long; Syphon copies the texture on the command buffer before it commits
            unsafe {
                let _: () = msg_send![texture, replaceRegion: whole, mipmapLevel: 0usize, withBytes: self.bgra.as_ptr() as *const std::ffi::c_void, bytesPerRow: width as usize * 4];
                let commands: *mut AnyObject = msg_send![self.queue, commandBuffer];
                if commands.is_null() {
                    return Err("Metal gave no command buffer".to_string());
                }
                let region = Rect { x: 0.0, y: 0.0, width: width as f64, height: height as f64 };
                let _: () =
                    msg_send![self.server, publishFrameTexture: texture, onCommandBuffer: commands, imageRegion: region, flipped: Bool::NO];
                let _: () = msg_send![commands, commit];
            }
            Ok(())
        })
    }
}

impl Drop for Syphon {
    fn drop(&mut self) {
        // SAFETY: owned by `open` / `texture`, released once, before the framework is unloaded
        unsafe {
            let _: () = msg_send![self.server, stop];
            release(self.server);
            if let Some((texture, _)) = self.texture.take() {
                release(texture);
            }
            release(self.queue);
            release(self.device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_turns_bgra() {
        let mut into = Vec::new();
        to_bgra(&[1, 2, 3, 4, 5, 6, 7, 8], &mut into);
        assert_eq!(into, [3, 2, 1, 255, 7, 6, 5, 255]);
    }

    /// Without the framework (a dev build) the screen says it's missing.
    #[test]
    fn without_the_framework_it_says_so() {
        if candidates().iter().any(|path| path.exists()) {
            return; // installed here: `a_syphon_server_publishes_frames` covers it
        }
        let Err(why) = Syphon::open("Test") else { panic!("no framework, no server") };
        assert!(why.contains("Syphon.framework"), "{why}");
    }

    /// With `FRAKTVLIZER_SYPHON` naming the folder holding a built `Syphon.framework`: a server
    /// opens and publishes, whether watched or not (watch for it in Syphon Simple Client while it
    /// runs), and a size change makes a new texture. Ignored: needs the framework.
    #[test]
    #[ignore]
    fn a_syphon_server_publishes_frames() {
        let mut syphon = Syphon::open("Fraktvlizer test").expect("Syphon.framework");
        let grab = Grab { at: std::time::Instant::now(), size: (320, 180), rgba: vec![200; 320 * 180 * 4] };
        for _ in 0..300 {
            syphon.publish(&grab).unwrap();
            syphon.send(&grab).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let small = Grab { size: (160, 90), rgba: vec![100; 160 * 90 * 4], ..grab };
        syphon.publish(&small).unwrap();
        assert_eq!(syphon.texture.map(|(_, size)| size), Some((160, 90)));
    }
}
