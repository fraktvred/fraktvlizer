//! The Azure Kinect's depth, through the `kinect` crate: no driver, no SDK, the depth decoded in
//! the app. Run the way the camera is (`camera.rs`): one stream for the whole process on the
//! "kinect" worker, started when a clip first draws it and stopped `IDLE` after the last one did,
//! its newest frame read by every engine.
//!
//! A frame reaches the GPU as `packed` RGBA, and `DEPTH_FRAGMENT` draws it grey between the clip's
//! Near (white) and Far (black).
//!
//! shortcut: the wide binned mode only, decoded on the CPU; the other modes and the decode in WGSL
//! come when the depth is in use.
use crate::camera::Frame;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const MODE: kinect::Mode = kinect::Mode::WfovBinned;
const FPS: u32 = 30;
/// The distance the packed depth and Near / Far reach, in metres: past the farthest mode's 5.46 m.
pub const DEPTH_RANGE_M: f32 = 6.0;

/// A depth clip's parameters: the camera's Fill and Mirror, then Near and Far as shares of
/// `DEPTH_RANGE_M`, at the wide binned mode's own reach, 0.25 to 2.88 m.
pub const DEPTH_PARAMS: [(&str, f32); 4] = [("Fill", 1.0), ("Mirror", 1.0), ("Near", 0.25 / DEPTH_RANGE_M), ("Far", 2.88 / DEPTH_RANGE_M)];

pub const DEPTH_ABOUT: &str = "An Azure Kinect's depth, grey from *Near* (white) to *Far* (black); \
    nothing measured is black. Needs USB 3.";

/// How a depth clip's value at `index` reads: Near and Far in metres.
pub fn depth_reading(index: usize) -> crate::Reading {
    match index {
        2 | 3 => crate::Reading::Range { min: 0.0, max: DEPTH_RANGE_M },
        _ => crate::Reading::Plain,
    }
}
const IDLE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    running: bool,
    wanted: Option<Instant>,
    failed: Option<Instant>,
    error: Option<String>,
    frame: Option<Frame>,
    serial: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// Why the depth camera gives no picture, when it tried and failed.
pub fn depth_error() -> Option<String> {
    crate::lock(&STATE).error.clone()
}

/// The newest depth picture, starting the stream when it is not running. Never waits.
pub(crate) fn newest() -> Option<Frame> {
    let mut state = crate::lock(&STATE);
    state.wanted = Some(Instant::now());
    if !state.running && state.failed.is_none_or(|at| at.elapsed() > RETRY) {
        state.running = stream();
    }
    state.frame.clone()
}

/// Put `depth` (millimetres, 0 = no reading) of `size` in as the newest depth frame and hold off a
/// real stream: for tests, which must never open a Kinect.
#[doc(hidden)]
pub fn put_test_depth(size: (u32, u32), depth: &[u16]) {
    let mut state = crate::lock(&STATE);
    state.running = true;
    state.serial += 1;
    state.frame = Some(Frame { serial: state.serial, size, rgba: Arc::new(packed(depth)) });
}

/// Start the "kinect" worker; whether it started.
fn stream() -> bool {
    let mut once = Some(|| ended(read_frames()));
    crate::worker::named("kinect", crate::worker::After::Stop)
        // the depth clip's inspector says it (`depth_error`)
        .says_itself()
        .on_stop(|_| ended(Err("The depth camera stopped (crash.log in the settings folder has why)".into())))
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .is_ok()
}

fn ended(result: Result<(), String>) {
    let mut state = crate::lock(&STATE);
    (state.running, state.frame) = (false, None);
    if let Err(error) = result {
        (state.failed, state.error) = (Some(Instant::now()), Some(error));
    }
}

/// Stream until nothing has drawn the depth for `IDLE`; the device is stopped when `kinect` drops.
fn read_frames() -> Result<(), String> {
    let mut device = kinect::Kinect::open().map_err(|e| format!("The depth camera did not start: {e}"))?;
    let json = device.calibration_json().map_err(|e| format!("The depth camera did not start: {e}"))?;
    let block = device.start(MODE, FPS).map_err(|e| format!("The depth camera did not start: {e}"))?;
    let mut decoder = kinect::Decoder::new(MODE, &block, &json).map_err(|e| format!("The depth camera's calibration: {e}"))?;
    crate::trail::note("kinect: streaming");
    let (width, height) = MODE.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    loop {
        if crate::lock(&STATE).wanted.is_none_or(|at| at.elapsed() > IDLE) {
            return Ok(());
        }
        let decoded = device.next_frame(Duration::from_millis(500), |raw| decoder.decode(raw, &mut depth, &mut ir));
        match decoded.map_err(|e| format!("The depth camera stopped: {e}"))? {
            Some(Ok(())) => {}
            Some(Err(e)) => return Err(format!("A depth frame did not decode: {e}")),
            None => continue,
        }
        let rgba = Arc::new(packed(&depth));
        let mut state = crate::lock(&STATE);
        state.serial += 1;
        state.frame = Some(Frame { serial: state.serial, size: (width as u32, height as u32), rgba });
        state.error = None;
    }
}

/// Millimetres into the 8-bit texture without losing them: the share `v` of `DEPTH_RANGE_M` in 255ths
/// is red's whole part plus green's 255ths of it, and blue is 1 where there is a reading. Each channel is
/// a sum the sampler's linear filter keeps, so `(r + g / 255) / b` in the shader is the depth averaged
/// over the readings around, never pulled toward the 0 of a pixel without one.
fn packed(depth: &[u16]) -> Vec<u8> {
    depth
        .iter()
        .flat_map(|&mm| {
            if mm == 0 {
                return [0, 0, 0, 255];
            }
            let v = (mm as f32 / (DEPTH_RANGE_M * 1000.0) * 255.0).min(255.0);
            let whole = v.floor();
            [whole as u8, ((v - whole) * 255.0).round() as u8, 255, 255]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// The millimetres the shader reads back from one packed pixel, alone.
    fn unpacked(pixel: &[u8]) -> f32 {
        (pixel[0] as f32 / 255.0 + pixel[1] as f32 / 255.0 / 255.0) / (pixel[2] as f32 / 255.0) * super::DEPTH_RANGE_M * 1000.0
    }

    #[test]
    fn packed_depth_comes_back_within_a_tenth_of_a_millimetre() {
        let picture = super::packed(&[250, 1234, 2880, 5460]);
        for (pixel, mm) in picture.chunks(4).zip([250.0, 1234.0, 2880.0, 5460.0]) {
            assert!((unpacked(pixel) - mm).abs() < 0.1, "{mm} mm came back as {}", unpacked(pixel));
        }
    }

    #[test]
    fn no_reading_has_no_weight_and_is_opaque() {
        assert_eq!(super::packed(&[0]), [0, 0, 0, 255]);
    }
}
