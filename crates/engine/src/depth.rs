//! The Azure Kinect's depth, through the `kinect` crate: no driver, no SDK, the depth decoded in
//! the app. Run the way the camera is (`camera.rs`): one stream per Kinect for the whole process,
//! each on a "kinect" worker, started when a clip first draws it and stopped `IDLE` after the last
//! one did, its newest frame read by every engine. A clip names its Kinect by serial number
//! (`Clip::device`); None is the first plugged in, resolved to its serial (`stream_key`), so a clip on
//! the first and one naming it share one stream: a Kinect opens once.
//!
//! The worker decodes each frame on the GPU (`GpuDecode`, the `kinect` crate's shader) into two
//! pictures, the depth and the infrared, `packed` RGBA, that every engine binds; a mode the shader
//! does not decode goes through the CPU decode and is uploaded as that RGBA. `DEPTH_FRAGMENT` draws
//! the depth grey (or through colours) between the clip's Near (white) and Far (black),
//! `INFRARED_FRAGMENT` the infrared.
//!
//! A stream runs one mode at a time: narrow while a clip asked for Narrow within `IDLE`, else wide
//! (`wanted_mode`), so two clips wanting each never make it switch back and forth.
use crate::camera::{Frame, Pixels};
use kinect::Mode;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const WIDE: Mode = Mode::WfovBinned;
const NARROW: Mode = Mode::NfovUnbinned;
const FPS: u32 = 30;
/// The distance the packed depth and Near / Far reach, in metres: past the farthest mode's 5.46 m.
pub const DEPTH_RANGE_M: f32 = 6.0;
/// The infrared the packed picture reaches: about the brightest a frame holds (16354 seen on a
/// lamp); brighter is packed as this.
const INFRARED_RANGE: f32 = 16384.0;

/// A depth clip's parameters: the camera's Fill and Mirror, Near and Far as shares of
/// `DEPTH_RANGE_M` (at the wide mode's own reach, 0.25 to 2.88 m), Colour (0 grey, else a run of
/// colours from Near to Far), View (Wide or Narrow) and People (on: only the people the people finder found).
pub const DEPTH_PARAMS: [(&str, f32); 7] = [
    ("Fill", 1.0),
    ("Mirror", 1.0),
    ("Near", 0.25 / DEPTH_RANGE_M),
    ("Far", 2.88 / DEPTH_RANGE_M),
    ("Colour", 0.0),
    ("View", 0.0),
    ("People", 0.0),
];
/// Where People sits in a depth clip's parameters.
pub(crate) const DEPTH_PEOPLE: usize = 6;

pub const DEPTH_ABOUT: &str = "An Azure Kinect's depth, from *Near* (bright) to *Far* (dark), grey or in \
    colours; nothing measured is black. Needs USB 3.";

/// An infrared clip's parameters: Fill, Mirror, Gain (how bright), View (Wide or Narrow).
pub const INFRARED_PARAMS: [(&str, f32); 4] = [("Fill", 1.0), ("Mirror", 1.0), ("Gain", 0.5), ("View", 0.0)];

pub const INFRARED_ABOUT: &str = "An Azure Kinect's infrared picture: it sees in the dark by its own \
    light. *Gain* sets how bright. Needs USB 3.";

/// Where the View value sits in each clip's parameters.
const DEPTH_VIEW: usize = 5;
const INFRARED_VIEW: usize = 3;
const VIEWS: &[&str] = &["Wide", "Narrow"];

/// How a depth clip's value at `index` reads: Near and Far in metres, View by name.
pub fn depth_reading(index: usize) -> crate::Reading {
    match index {
        2 | 3 => crate::Reading::Range { min: 0.0, max: DEPTH_RANGE_M },
        DEPTH_VIEW => crate::Reading::Steps(crate::Steps::names(VIEWS)),
        DEPTH_PEOPLE => crate::Reading::Steps(crate::Steps::names(&["Off", "On"])),
        _ => crate::Reading::Plain,
    }
}

/// How an infrared clip's value at `index` reads.
pub fn infrared_reading(index: usize) -> crate::Reading {
    match index {
        INFRARED_VIEW => crate::Reading::Steps(crate::Steps::names(VIEWS)),
        _ => crate::Reading::Plain,
    }
}

/// The mode a clip of `feed` asks for with `params` (its values at the frame, by position).
pub(crate) fn mode_asked(feed: crate::Feed, params: &[f32]) -> Option<Mode> {
    let view = match feed {
        crate::Feed::Camera => return None,
        crate::Feed::Depth => DEPTH_VIEW,
        crate::Feed::Infrared => INFRARED_VIEW,
    };
    Some(if params.get(view).is_some_and(|v| *v >= 0.5) { NARROW } else { WIDE })
}

/// The view the Kinect `device` (None: the first) runs in ("Wide" or "Narrow") when it is not the one a
/// clip of `feed` with `params` asks for: a Kinect sends one view at a time, and Narrow wins while any
/// layer plays a Narrow clip of it (`Stream::wanted_mode`). None while it runs the clip's own view, or not
/// at all.
pub fn depth_view_elsewhere(feed: crate::Feed, params: &[f32], device: Option<&str>) -> Option<&'static str> {
    let key = stream_key(device);
    let running = crate::lock(&STATE).streams.get(&key)?.streaming?;
    (mode_asked(feed, params)? != running).then_some(if running == NARROW { VIEWS[1] } else { VIEWS[0] })
}

/// How long a people mask stands for the frames after it: one from a finder that stalled is dropped, so People
/// falls back to Near / Far (which the status bar says) instead of a body frozen on the wall. A guess: 15 frames.
const PEOPLE_KEPT: Duration = Duration::from_millis(500);
/// A depth pixel's alpha for the people mask (`person_in`, `people_wgsl`): `NO_MASK` where none stands, 0 for
/// nobody, else 1 + its person's middle depth as a share of `DEPTH_RANGE_M` in `MIDDLE_STEPS` (24 mm a step).
const NO_MASK: u8 = 255;
const MIDDLE_STEPS: f32 = 253.0;
/// How far a pixel's depth may lie from its person's middle and still be that person: a dancer's reach. The mask
/// comes a frame or more late, and this keeps the wall a person just left from passing for them. A guess.
const PERSON_REACH_M: f32 = 0.5;

const IDLE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(5);
/// The Kinects plugged in are listed again this often, to know which is the first.
const RELIST: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    /// By the Kinect's serial number ("" for none found, which opens the first).
    streams: HashMap<String, Stream>,
    /// The frames' serial, one over every Kinect: an engine's slot and a cloud tell frames apart by it.
    serial: u64,
    /// The serial numbers `Kinect::serials` gave, and when.
    plugged: Option<(Instant, Vec<String>)>,
}

/// One Kinect's stream.
#[derive(Default)]
struct Stream {
    running: bool,
    wanted: Option<Instant>,
    narrow_wanted: Option<Instant>,
    failed: Option<Instant>,
    error: Option<String>,
    depth: Option<Frame>,
    infrared: Option<Frame>,
    /// When a 3D clip last drew the cloud: the worker builds one only while it is drawn.
    cloud_wanted: Option<Instant>,
    /// When one last drew it with its Colours above 0: the worker colours it only meanwhile.
    colours_wanted: Option<Instant>,
    /// The newest cloud (`cloud.rs`) and the frame's serial it was built from.
    cloud: Option<(u64, Arc<crate::mesh::Mesh>)>,
    /// The mode the stream runs in, while it does.
    streaming: Option<Mode>,
    /// When its frames came in that mode, for Settings › Kinect (`kinect_states`).
    arrivals: crate::camera::Arrivals,
    /// When a source with People on last drew it: frames go to the people finder only meanwhile.
    people_wanted: Option<Instant>,
    /// The newest people mask.
    people: Option<PeopleMask>,
    /// When a 3D clip with People on last drew the cloud, and the newest cloud of only the people (`people_only`).
    people_cloud_wanted: Option<Instant>,
    people_cloud: Option<(u64, Arc<crate::mesh::Mesh>)>,
}

/// The people finder's answer for a stream: when it came, its size, and each pixel's alpha (`person_alpha`).
struct PeopleMask {
    at: Instant,
    size: (usize, usize),
    alpha: Arc<Vec<u8>>,
}

impl Stream {
    fn wanted_mode(&self) -> Mode {
        if self.narrow_wanted.is_some_and(|at| at.elapsed() <= IDLE) { NARROW } else { WIDE }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// The Kinects plugged in, by serial number, listed at most every `RELIST`. Cheap: nothing is opened.
pub fn kinects() -> Vec<String> {
    let listed = crate::lock(&STATE).plugged.as_ref().filter(|(at, _)| at.elapsed() < RELIST).map(|(_, list)| list.clone());
    listed.unwrap_or_else(|| {
        // listed outside the lock: the frame's engines wait on it
        let list = kinect::Kinect::serials();
        crate::lock(&STATE).plugged = Some((Instant::now(), list.clone()));
        list
    })
}

/// The stream a clip naming `device` reads: its own, or for None the first Kinect's ("" while none is
/// plugged in). A Kinect named but not plugged in (a show from a gig with another Kinect) is the first
/// too, so the clip still shows a picture (user, 2026-12-04: two Kinects are rare); a stream that runs
/// (a test's frames) keeps its name.
fn stream_key(device: Option<&str>) -> String {
    let first = || kinects().into_iter().next().unwrap_or_default();
    match device {
        Some(device) if kinects().iter().any(|serial| serial == device) => device.to_string(),
        Some(device) if crate::lock(&STATE).streams.get(device).is_some_and(|stream| stream.running) => device.to_string(),
        _ => first(),
    }
}

/// Whether a clip naming the Kinect `device` shows the first one instead, its own not being plugged in.
pub fn kinect_stands_in(device: Option<&str>) -> bool {
    device.is_some_and(|device| stream_key(Some(device)) != device)
}

/// What a plugged-in Kinect does, for Settings › Kinect.
#[derive(Clone, Debug, PartialEq)]
pub struct KinectState {
    pub serial: String,
    /// How its depth frames come.
    pub depth: crate::Flow,
    /// The view its depth streams in ("Wide" or "Narrow"), while it does.
    pub view: Option<&'static str>,
    /// How its colour camera's frames come.
    pub colour: crate::Flow,
}

/// Every Kinect plugged in, by serial number, with how its depth and colour camera come. Opens and starts nothing.
pub fn kinect_states() -> Vec<KinectState> {
    // listed before the lock: `kinects` takes it itself
    let plugged = kinects();
    let mut states: Vec<KinectState> = {
        let state = crate::lock(&STATE);
        plugged
            .into_iter()
            .map(|serial| {
                let stream = state.streams.get(&serial);
                let depth = match stream {
                    Some(Stream { streaming: Some(_), arrivals, .. }) => arrivals.flow(),
                    Some(Stream { running: true, .. }) => crate::Flow::Starting,
                    Some(Stream { error: Some(error), .. }) => crate::Flow::Failed(error.clone()),
                    _ => crate::Flow::Idle,
                };
                let view = stream.and_then(|stream| stream.streaming).map(|mode| if mode == NARROW { VIEWS[1] } else { VIEWS[0] });
                KinectState { serial, depth, view, colour: crate::Flow::Idle }
            })
            .collect()
    };
    // the camera's lock is taken after the stream's is let go
    for state in &mut states {
        state.colour = crate::camera::kinect_colour_flow(&state.serial);
    }
    states
}

/// Keep the depth (decoded on `device`) and the colour camera of the Kinect `serial` going, as clips drawing
/// them would: Settings › Kinect's test. Call it every frame while the test runs; both stop `IDLE` after.
pub fn keep_kinect_going(device: &wgpu::Device, queue: &wgpu::Queue, serial: &str) {
    newest(device, queue, false, None, Some(serial));
    crate::camera::kinect_colour(serial);
}

/// Why the Kinect `device` (None: the first) gives no picture, when it tried and failed.
pub fn depth_error(device: Option<&str>) -> Option<String> {
    let key = stream_key(device);
    crate::lock(&STATE).streams.get(&key)?.error.clone()
}

/// The newest depth (or, with `infrared`, infrared) picture of the Kinect `which` (None: the first),
/// starting its stream, decoding on `device`, when it is not running. `mode` is the one the clip asks
/// for; None takes whichever runs (the Depth mask). Never waits.
pub(crate) fn newest(device: &wgpu::Device, queue: &wgpu::Queue, infrared: bool, mode: Option<Mode>, which: Option<&str>) -> Option<Frame> {
    let key = stream_key(which);
    let mut state = crate::lock(&STATE);
    let stream = state.streams.entry(key.clone()).or_default();
    stream.wanted = Some(Instant::now());
    if mode == Some(NARROW) {
        stream.narrow_wanted = stream.wanted;
    }
    if !stream.running && stream.failed.is_none_or(|at| at.elapsed() > RETRY) {
        stream.running = start_stream(key, device.clone(), queue.clone());
    }
    if infrared { stream.infrared.clone() } else { stream.depth.clone() }
}

/// The newest cloud of the Kinect `which`'s points (None: the first; `cloud.rs`) with its frame's
/// serial, starting the stream (in whichever mode runs) and the clouds' building when they are not;
/// with `colours`, in the colour camera's colours too (`colour_of`); with `people`, of only the people the
/// people finder found (`people_only`), running it. Never waits.
pub(crate) fn newest_cloud(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (colours, people): (bool, bool),
    which: Option<&str>,
) -> Option<(u64, Arc<crate::mesh::Mesh>)> {
    let key = stream_key(which);
    {
        let mut state = crate::lock(&STATE);
        let stream = state.streams.entry(key.clone()).or_default();
        let now = Some(Instant::now());
        if people {
            (stream.people_cloud_wanted, stream.people_wanted) = (now, now);
            crate::people::ask();
        } else {
            stream.cloud_wanted = now;
        }
        if colours {
            stream.colours_wanted = now;
        }
    }
    newest(device, queue, false, None, Some(&key));
    let state = crate::lock(&STATE);
    let stream = state.streams.get(&key)?;
    if people { stream.people_cloud.clone() } else { stream.cloud.clone() }
}

/// `depth` with every pixel the people mask `alpha` gives to nobody (as `person_in` reads it) taken out, so the
/// cloud built from it holds only the people; all of it while no mask stands.
fn people_only(depth: &[u16], alpha: Option<&[u8]>) -> Vec<u16> {
    let Some(alpha) = alpha else { return depth.to_vec() };
    let reach_mm = PERSON_REACH_M * 1000.0;
    let middle_mm = |a: u8| (a as f32 - 1.0) / MIDDLE_STEPS * DEPTH_RANGE_M * 1000.0;
    (depth.iter().zip(alpha))
        .map(|(&mm, &a)| if a == NO_MASK || (a > 0 && (mm as f32 - middle_mm(a)).abs() < reach_mm) { mm } else { 0 })
        .collect()
}

/// A source with People on draws the Kinect `which` (None: the first): its frames go to the people finder.
pub(crate) fn want_people(which: Option<&str>) {
    crate::people::ask();
    with_stream(&stream_key(which), |stream, _| stream.people_wanted = Some(Instant::now()));
}

/// The people finder's answer for the stream `key`: each pixel's person by its middle depth (`people::Found`).
pub(crate) fn put_people(key: &str, size: (usize, usize), middles: Vec<u16>) {
    let alpha = Arc::new(middles.into_iter().map(person_alpha).collect());
    with_stream(key, |stream, _| stream.people = Some(PeopleMask { at: Instant::now(), size, alpha }));
}

/// The stream's people mask for a frame of `size` (when it came, each pixel's alpha), while it is fresh (`PEOPLE_KEPT`).
fn fresh_people(stream: &Stream, size: (usize, usize)) -> Option<(Instant, Arc<Vec<u8>>)> {
    let mask = stream.people.as_ref()?;
    (mask.at.elapsed() <= PEOPLE_KEPT && mask.size == size).then(|| (mask.at, mask.alpha.clone()))
}

fn person_alpha(middle_mm: u16) -> u8 {
    if middle_mm == 0 {
        return 0;
    }
    1 + (middle_mm as f32 / (DEPTH_RANGE_M * 1000.0) * MIDDLE_STEPS).round().min(MIDDLE_STEPS) as u8
}

/// `person_in(c, depth)`: whether the packed depth texel `c`, its depth `depth` (a share of `DEPTH_RANGE_M`), is a
/// person's, by the mask in its alpha (`person_alpha`); everywhere while no mask stands, so People falls back to
/// Near / Far. Filtered alpha between a person and nobody reads as a nearer middle, which the depth check drops.
pub(crate) fn people_wgsl() -> String {
    format!(
        "
fn person_in(c: vec4f, depth: f32) -> bool {{
    let a = c.a * 255.0;
    if a > {no_mask:?} - 0.5 {{
        return true;
    }}
    return a > 0.5 && abs(depth - (a - 1.0) / {MIDDLE_STEPS:?}) < {reach:?};
}}",
        no_mask = NO_MASK as f32,
        reach = PERSON_REACH_M / DEPTH_RANGE_M,
    )
}

/// How the colour camera sees a point of the depth camera (millimetres, x right, y down, z ahead): its
/// colour in the camera's newest frame, linear as a mesh's paint is, or None outside the picture.
/// `lens` is kept for the frame's size, made again when it changes.
fn colour_of<'a>(
    json: &str,
    frame: &'a Frame,
    lens: &'a mut Option<((u32, u32), kinect::ColourCamera)>,
) -> Option<impl Fn([f32; 3]) -> Option<[f32; 3]> + 'a> {
    let Pixels::Rgba(rgba) = &frame.pixels else { return None };
    if lens.as_ref().is_none_or(|(size, _)| *size != frame.size) {
        let made = kinect::ColourCamera::from_json(json, (frame.size.0 as usize, frame.size.1 as usize));
        *lens = Some((frame.size, made.ok()?));
    }
    let (_, camera) = lens.as_ref()?;
    let (width, height) = (frame.size.0 as usize, frame.size.1 as usize);
    Some(move |point: [f32; 3]| {
        let [u, v] = camera.pixel_of(point)?;
        let (x, y) = (u.round(), v.round());
        if x < 0.0 || y < 0.0 || x as usize >= width || y as usize >= height {
            return None;
        }
        let at = (y as usize * width + x as usize) * 4;
        Some(std::array::from_fn(|k| (rgba[at + k] as f32 / 255.0).powf(2.2)))
    })
}

/// Put the cloud of `depth` (millimetres, 0 = no reading) of `size`, seen through a pinhole a
/// `size.0` wide field across, in as the newest cloud: for tests, which must never open a Kinect.
#[doc(hidden)]
pub fn put_test_cloud(size: (usize, usize), depth: &[u16]) {
    let rays: Vec<[f32; 2]> = (0..size.0 * size.1)
        .map(|at| {
            [((at % size.0) as f32 - size.0 as f32 / 2.0) / size.0 as f32, ((at / size.0) as f32 - size.1 as f32 / 2.0) / size.0 as f32]
        })
        .collect();
    with_stream(&stream_key(None), |stream, serial| {
        stream.running = true;
        *serial += 1;
        stream.cloud = Some((*serial, Arc::new(crate::cloud::mesh(depth, size, &rays, None))));
    });
}

/// Put `depth` (millimetres, 0 = no reading) of `size` in as the newest depth frame of the Kinect
/// `device` (None: the first) and hold off a real stream: for tests, which must never open a Kinect.
#[doc(hidden)]
pub fn put_test_depth(size: (u32, u32), depth: &[u16], device: Option<&str>) {
    // a made-up name as it is: none is plugged in, and the stream it makes runs from here on
    with_stream(&device.map_or_else(|| stream_key(None), String::from), |stream, serial| {
        stream.running = true;
        *serial += 1;
        let people = fresh_people(stream, (size.0 as usize, size.1 as usize));
        let pixels = packed(depth, people.as_ref().map(|(_, alpha)| alpha.as_slice()));
        stream.depth = Some(Frame { serial: *serial, size, pixels: Pixels::Rgba(Arc::new(pixels)) });
    });
}

/// Put a people mask (`middles`, as the finder answers) of `size` in for the Kinect `device` (None: the first), for
/// the next `put_test_depth` to pack: for tests, which never run the model.
#[doc(hidden)]
pub fn put_test_people(size: (usize, usize), middles: &[u16], device: Option<&str>) {
    put_people(&device.map_or_else(|| stream_key(None), String::from), size, middles.to_vec());
}

/// Put `infrared` of `size` in as the newest infrared frame, as `put_test_depth` does the depth.
#[doc(hidden)]
pub fn put_test_infrared(size: (u32, u32), infrared: &[u16], device: Option<&str>) {
    with_stream(&device.map_or_else(|| stream_key(None), String::from), |stream, serial| {
        stream.running = true;
        *serial += 1;
        stream.infrared = Some(Frame { serial: *serial, size, pixels: Pixels::Rgba(Arc::new(packed_infrared(infrared))) });
    });
}

/// `change` the stream of `key` (made when there is none), with the frames' serial.
fn with_stream<T>(key: &str, change: impl FnOnce(&mut Stream, &mut u64) -> T) -> T {
    let mut state = crate::lock(&STATE);
    let state = &mut *state;
    change(state.streams.entry(key.to_string()).or_default(), &mut state.serial)
}

/// Start a "kinect" worker for the Kinect `key`; whether it started.
fn start_stream(key: String, device: wgpu::Device, queue: wgpu::Queue) -> bool {
    let stopped = key.clone();
    let mut once = Some(move || ended(&key, read_frames(&key, &device, &queue)));
    crate::worker::named("kinect", crate::worker::After::Stop)
        // the depth clip's inspector says it (`depth_error`)
        .says_itself()
        .on_stop(move |_| ended(&stopped, Err("The depth camera stopped (crash.log in the settings folder has why)".into())))
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .is_ok()
}

fn ended(key: &str, result: Result<(), String>) {
    with_stream(key, |stream, _| {
        (stream.running, stream.depth, stream.infrared, stream.cloud, stream.streaming) = (false, None, None, None, None);
        (stream.people, stream.people_cloud) = (None, None);
        stream.arrivals.closed();
        if let Err(error) = result {
            (stream.failed, stream.error) = (Some(Instant::now()), Some(error));
        }
    });
}

/// Stream the Kinect `key` ("": the first) until nothing has drawn its depth for `IDLE`, starting again
/// in the other mode when the clips ask for it; the camera is stopped when `kinect` drops.
fn read_frames(key: &str, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
    let serial = Some(key).filter(|key| !key.is_empty());
    let mut kinect = kinect::Kinect::open(serial).map_err(|e| format!("The depth camera did not start: {e}"))?;
    let json = kinect.calibration_json().map_err(|e| format!("The depth camera did not start: {e}"))?;
    let mut mode = with_stream(key, |stream, _| stream.wanted_mode());
    while let Some(next) = stream_mode(key, &mut kinect, &json, mode, device, queue)? {
        mode = next;
    }
    Ok(())
}

/// Stream in `mode` until nothing has drawn the depth for `IDLE` (None) or the clips ask for
/// another mode (that mode).
fn stream_mode(
    key: &str,
    kinect: &mut kinect::Kinect,
    json: &str,
    mode: Mode,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Result<Option<Mode>, String> {
    let block = kinect.start(mode, FPS).map_err(|e| format!("The depth camera did not start: {e}"))?;
    let mut decoder = kinect::Decoder::new(mode, &block, json).map_err(|e| format!("The depth camera's calibration: {e}"))?;
    let mut gpu = decoder.gpu_tables().map(|tables| GpuDecode::new(device, queue, &tables));
    crate::trail::note(format!("kinect {key}: streaming {mode:?}, decoded on the {}", if gpu.is_some() { "GPU" } else { "CPU" }));
    with_stream(key, |stream, _| {
        stream.streaming = Some(mode);
        stream.arrivals.opened();
    });
    let (width, height) = mode.size();
    let size = (width as u32, height as u32);
    // the colour camera's lens for the size of the pictures it sends (`colour_of`)
    let mut lens = None;
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    loop {
        let (idle, wanted) = with_stream(key, |stream, _| (stream.wanted.is_none_or(|at| at.elapsed() > IDLE), stream.wanted_mode()));
        if idle {
            return Ok(None);
        }
        if wanted != mode {
            return Ok(Some(wanted));
        }
        let people = with_stream(key, |stream, _| fresh_people(stream, (width, height)));
        let alpha = people.as_ref().map(|(_, alpha)| alpha.as_slice());
        let decoded = kinect.next_frame(Duration::from_millis(500), |raw| match &mut gpu {
            Some(gpu) => {
                let params = decoder.follow(raw)?;
                gpu.show_people(queue, people.as_ref().map(|(at, alpha)| (*at, alpha.as_slice())));
                gpu.decode(device, queue, raw, &params);
                Ok((Pixels::Texture(gpu.picture.clone()), Pixels::Texture(gpu.infrared.clone())))
            }
            None => decoder
                .decode(raw, &mut depth, &mut ir)
                .map(|()| (Pixels::Rgba(Arc::new(packed(&depth, alpha))), Pixels::Rgba(Arc::new(packed_infrared(&ir))))),
        });
        let (depth_pixels, infrared_pixels) = match decoded.map_err(|e| format!("The depth camera stopped: {e}"))? {
            Some(Ok(pixels)) => pixels,
            Some(Err(e)) => return Err(format!("A depth frame did not decode: {e}")),
            None => continue,
        };
        let (serial, cloud_wanted, colours_wanted, people_wanted, people_cloud_wanted) = with_stream(key, |stream, serial| {
            *serial += 1;
            stream.depth = Some(Frame { serial: *serial, size, pixels: depth_pixels });
            stream.infrared = Some(Frame { serial: *serial, size, pixels: infrared_pixels });
            stream.error = None;
            stream.arrivals.arrived();
            let recent = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() <= IDLE);
            let wanted = [stream.cloud_wanted, stream.colours_wanted, stream.people_wanted, stream.people_cloud_wanted].map(recent);
            (*serial, wanted[0], wanted[1], wanted[2], wanted[3])
        });
        // the people finder takes a frame whenever it is free: about one in two at 30 ms a find
        let offer_people = people_wanted && crate::people::free();
        let cloud_rays = decoder.rays().filter(|_| cloud_wanted || people_cloud_wanted);
        if offer_people || cloud_rays.is_some() {
            // the GPU's depth and infrared read back (a megabyte or two); the CPU decode's are here already
            let read = gpu.as_ref().map(|gpu| gpu.read(device, queue));
            let Some((depth, ir)) = read.unwrap_or_else(|| Some((depth.clone(), ir.clone()))) else {
                return Err("The depth camera's frames could not be read back from the GPU".into());
            };
            if offer_people {
                crate::people::offer(key, (width, height), ir, depth.clone());
            }
            let Some(rays) = cloud_rays else { continue };
            // this Kinect's own colour camera's newest picture (`kinect_colour`)
            let colour_frame = colours_wanted.then(|| crate::camera::kinect_colour(key)).flatten();
            let colours = colour_frame.as_ref().and_then(|frame| colour_of(json, frame, &mut lens));
            let colours = colours.as_ref().map(|colour| colour as &dyn Fn([f32; 3]) -> Option<[f32; 3]>);
            if cloud_wanted {
                let cloud = Arc::new(crate::cloud::mesh(&depth, (width, height), rays, colours));
                with_stream(key, |stream, _| stream.cloud = Some((serial, cloud)));
            }
            if people_cloud_wanted {
                let only = people_only(&depth, alpha);
                let cloud = Arc::new(crate::cloud::mesh(&only, (width, height), rays, colours));
                with_stream(key, |stream, _| stream.people_cloud = Some((serial, cloud)));
            }
        }
    }
}

/// Packs the decode's millimetres and infrared into their pictures as `packed` and
/// `packed_infrared` do.
fn pack_shader() -> String {
    format!(
        "
@group(0) @binding(0) var<storage, read> depth: array<u32>;
@group(0) @binding(1) var picture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> ir: array<u32>;
@group(0) @binding(3) var infrared: texture_storage_2d<rgba8unorm, write>;
// each pixel's people mask alpha (`person_alpha`), one a word
@group(0) @binding(4) var<storage, read> people: array<u32>;

// a share of the range in 255ths as a whole part (red) and its 255ths (green), blue 1 where measured, and `alpha`
fn packed(value: f32, range: f32, measured: bool, alpha: f32) -> vec4f {{
    if !measured {{
        return vec4f(0.0, 0.0, 0.0, alpha);
    }}
    let v = min(value / range * 255.0, 255.0);
    let whole = floor(v);
    return vec4f(whole / 255.0, round((v - whole) * 255.0) / 255.0, 1.0, alpha);
}}

@compute @workgroup_size({side}, {side})
fn pack(@builtin(global_invocation_id) id: vec3u) {{
    let size = textureDimensions(picture);
    if id.x >= size.x || id.y >= size.y {{
        return;
    }}
    let at = id.y * size.x + id.x;
    textureStore(picture, id.xy, packed(f32(depth[at]), {range_mm:?}f, depth[at] != 0u, f32(people[at]) / 255.0));
    textureStore(infrared, id.xy, packed(f32(ir[at]), {infrared_range:?}f, true, 1.0));
}}",
        side = kinect::gpu::WORKGROUP_SIDE,
        range_mm = DEPTH_RANGE_M * 1000.0,
        infrared_range = INFRARED_RANGE,
    )
}

/// The depth decode on the GPU, for one mode: the raw frame in, the depth and IR as buffers and the depth
/// packed into `picture`, which every engine binds and which is filled in place frame by frame. Everything
/// is queued on the one queue, so a draw submitted after a decode sees its picture whole.
#[doc(hidden)]
pub struct GpuDecode {
    project: wgpu::ComputePipeline,
    conclude: wgpu::ComputePipeline,
    pack: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    pack_bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    raw: wgpu::Buffer,
    rotate: wgpu::Buffer,
    depth: wgpu::Buffer,
    ir: wgpu::Buffer,
    /// The depth then the IR, mapped for `read`.
    readback: wgpu::Buffer,
    /// The rotation table uploaded last (`FrameParams::rotation_built`).
    rotation_built: Option<u64>,
    /// Each pixel's people mask alpha, one a word, which the pack puts in the picture's alpha (`show_people`).
    people: wgpu::Buffer,
    /// When the mask in `people` came; None for `NO_MASK` everywhere.
    people_shown: Option<Instant>,
    size: (u32, u32),
    pub picture: wgpu::Texture,
    /// The infrared, packed as `packed_infrared` packs it.
    pub infrared: wgpu::Texture,
}

impl GpuDecode {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, tables: &kinect::gpu::Tables) -> GpuDecode {
        let (width, height) = tables.mode.size();
        let pixels = (width * height) as u64;
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = |binding| entry(binding, wgpu::BufferBindingType::Storage { read_only: true });
        let written = |binding| entry(binding, wgpu::BufferBindingType::Storage { read_only: false });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("depth decode"),
            entries: &[entry(0, wgpu::BufferBindingType::Uniform), read(1), read(2), read(3), read(4), written(5), written(6), written(7)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("depth decode"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth decode"),
            source: wgpu::ShaderSource::Wgsl(kinect::gpu::shader().into()),
        });
        let pipeline = |layout: Option<&wgpu::PipelineLayout>, module: &wgpu::ShaderModule, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout,
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let project = pipeline(Some(&pipeline_layout), &module, "project");
        let conclude = pipeline(Some(&pipeline_layout), &module, "conclude");
        let pack_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth pack"),
            source: wgpu::ShaderSource::Wgsl(pack_shader().into()),
        });
        let pack = pipeline(None, &pack_module, "pack");

        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let (upload, read_back) = (storage | wgpu::BufferUsages::COPY_DST, storage | wgpu::BufferUsages::COPY_SRC);
        let uniform =
            buffer("depth uniform", kinect::gpu::UNIFORM_BYTES as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let raw = buffer("depth raw", tables.mode.frame_bytes() as u64, upload);
        let rotate = buffer("depth rotate", pixels * 6 * 4, upload);
        let per_pixel = buffer("depth per pixel", pixels * 16, upload);
        let lookup = buffer("depth lookup", tables.lookup.len() as u64 * 4, upload);
        let proj = buffer("depth proj", pixels * kinect::gpu::PROJ_FLOATS as u64 * 4, storage);
        let depth = buffer("depth", pixels * 4, read_back);
        let ir = buffer("depth ir", pixels * 4, read_back);
        let people = buffer("depth people", pixels * 4, upload);
        queue.write_buffer(&people, 0, &mask_words(&vec![NO_MASK; pixels as usize]));
        queue.write_buffer(&per_pixel, 0, &floats(tables.per_pixel.as_flattened()));
        queue.write_buffer(&lookup, 0, &floats(&tables.lookup));
        let entries: Vec<_> = [&uniform, &raw, &rotate, &per_pixel, &lookup, &proj, &depth, &ir]
            .into_iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry { binding: binding as u32, resource: buffer.as_entire_binding() })
            .collect();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("depth decode"), layout: &layout, entries: &entries });

        let size = (width as u32, height as u32);
        let texture = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: crate::PREVIEW_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };
        let (picture, infrared) = (texture("depth picture"), texture("infrared picture"));
        let (view, infrared_view) = (picture.create_view(&Default::default()), infrared.create_view(&Default::default()));
        let pack_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("depth pack"),
            layout: &pack.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: depth.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: ir.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&infrared_view) },
                wgpu::BindGroupEntry { binding: 4, resource: people.as_entire_binding() },
            ],
        });
        let readback = buffer("depth readback", pixels * 8, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        GpuDecode {
            project,
            conclude,
            pack,
            bind,
            pack_bind,
            uniform,
            raw,
            rotate,
            depth,
            ir,
            readback,
            rotation_built: None,
            people,
            people_shown: None,
            size,
            picture,
            infrared,
        }
    }

    /// The people mask the next decodes pack (`people`: when it came, each pixel's alpha), or `NO_MASK` for None;
    /// uploaded only when it changed.
    pub(crate) fn show_people(&mut self, queue: &wgpu::Queue, people: Option<(Instant, &[u8])>) {
        if self.people_shown == people.map(|(at, _)| at) {
            return;
        }
        let pixels = (self.size.0 * self.size.1) as usize;
        let none = vec![NO_MASK; pixels];
        queue.write_buffer(&self.people, 0, &mask_words(people.map_or(none.as_slice(), |(_, alpha)| alpha)));
        self.people_shown = people.map(|(at, _)| at);
    }

    /// Decodes one frame; `params` from `Decoder::follow` for this frame.
    pub fn decode(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, raw: &[u8], params: &kinect::gpu::FrameParams) {
        if self.rotation_built != Some(params.rotation_built) {
            queue.write_buffer(&self.rotate, 0, &floats(&params.rotate));
            self.rotation_built = Some(params.rotation_built);
        }
        queue.write_buffer(&self.uniform, 0, &params.uniform);
        queue.write_buffer(&self.raw, 0, raw);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("depth decode") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("depth decode"), timestamp_writes: None });
            let side = kinect::gpu::WORKGROUP_SIDE;
            let groups = (self.size.0.div_ceil(side), self.size.1.div_ceil(side));
            pass.set_bind_group(0, &self.bind, &[]);
            for pipeline in [&self.project, &self.conclude] {
                pass.set_pipeline(pipeline);
                pass.dispatch_workgroups(groups.0, groups.1, 1);
            }
            pass.set_pipeline(&self.pack);
            pass.set_bind_group(0, &self.pack_bind, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        crate::submit(queue, [encoder.finish()]);
    }

    /// The last frame's depth in millimetres and IR, read back: for the test that holds it to the CPU decode.
    /// None when the GPU did not hand it over within a second (a lost device).
    pub fn read(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(Vec<u16>, Vec<u16>)> {
        let bytes = self.depth.size();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("depth readback") });
        encoder.copy_buffer_to_buffer(&self.depth, 0, &self.readback, 0, bytes);
        encoder.copy_buffer_to_buffer(&self.ir, 0, &self.readback, bytes, bytes);
        let read = crate::completion::Read::on_submit(&encoder, &self.readback);
        crate::submit(queue, [encoder.finish()]);
        let mapped = read.wait(device, Duration::from_secs(1))?;
        let words: Vec<u16> = mapped.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w) as u16).collect();
        let (depth, ir) = words.split_at(words.len() / 2);
        Some((depth.to_vec(), ir.to_vec()))
    }
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A people mask's alpha as the pack shader reads it, one word a pixel.
fn mask_words(alpha: &[u8]) -> Vec<u8> {
    alpha.iter().flat_map(|a| (*a as u32).to_le_bytes()).collect()
}

/// Millimetres into the 8-bit texture without losing them: the share `v` of `DEPTH_RANGE_M` in 255ths
/// is red's whole part plus green's 255ths of it, and blue is 1 where there is a reading. Each channel is
/// a sum the sampler's linear filter keeps, so `(r + g / 255) / b` in the shader is the depth averaged
/// over the readings around, never pulled toward the 0 of a pixel without one. Alpha is the people mask
/// (`person_alpha`; `NO_MASK` without `people`).
fn packed(depth: &[u16], people: Option<&[u8]>) -> Vec<u8> {
    let alpha = |at: usize| people.map_or(NO_MASK, |people| people[at]);
    (depth.iter().enumerate())
        .flat_map(|(at, &mm)| {
            let [r, g, b, _] = packed_one(mm as f32 / (DEPTH_RANGE_M * 1000.0), mm != 0);
            [r, g, b, alpha(at)]
        })
        .collect()
}

/// The infrared packed as the depth is, as a share of `INFRARED_RANGE`; every pixel is measured.
fn packed_infrared(ir: &[u16]) -> Vec<u8> {
    ir.iter().flat_map(|&value| packed_one(value as f32 / INFRARED_RANGE, true)).collect()
}

fn packed_one(share: f32, measured: bool) -> [u8; 4] {
    if !measured {
        return [0, 0, 0, 255];
    }
    let v = (share * 255.0).min(255.0);
    let whole = v.floor();
    [whole as u8, ((v - whole) * 255.0).round() as u8, 255, 255]
}

#[cfg(test)]
mod tests {
    /// With a Kinect plugged in: what its colour camera sees at each
    /// depth pixel, with the depth's edges (a jump of 5% to a neighbour, or a reading beside none) in red,
    /// written as `registered.png` to `FRAKTVLIZER_SHOT`, beside the colour frame (`colour.png`). The red
    /// lines must hug the outlines in the colours, near and far: an offset the same everywhere is the 16:9
    /// crop, one that grows with distance the extrinsics. Run alone, by name, with `--ignored --nocapture`.
    #[test]
    #[ignore = "needs an Azure Kinect on USB 3"]
    fn the_colours_line_up_with_the_depth() {
        let dir = std::path::PathBuf::from(std::env::var("FRAKTVLIZER_SHOT").expect("FRAKTVLIZER_SHOT"));
        let mode = super::WIDE;
        let serial = super::stream_key(None);
        let mut kinect = kinect::Kinect::open(Some(&serial)).unwrap();
        let json = kinect.calibration_json().unwrap();
        let block = kinect.start(mode, super::FPS).unwrap();
        let mut decoder = kinect::Decoder::new(mode, &block, &json).unwrap();
        let (width, height) = mode.size();
        let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
        // its own colour camera, as the cloud takes it
        let start = std::time::Instant::now();
        let colour_frame = loop {
            if let Some(frame) = crate::camera::kinect_colour(&serial) {
                break frame;
            }
            let name = format!("Azure Kinect 4K Camera ({serial})");
            assert!(start.elapsed().as_secs() < 15, "no colour frame: {:?}", crate::camera::camera_error(Some(&name)));
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        // a few frames in, so the temperature has settled
        for _ in 0..5 {
            let decoded = kinect.next_frame(std::time::Duration::from_secs(1), |raw| decoder.decode(raw, &mut depth, &mut ir));
            decoded.unwrap().unwrap().unwrap();
        }
        let mut lens = None;
        let colour = super::colour_of(&json, &colour_frame, &mut lens).expect("a lens for the colour frame");
        let rays = decoder.rays().unwrap();
        let edge = |at: usize| {
            let (x, y) = (at % width, at / width);
            let z = depth[at] as f32;
            [(x + 1 < width).then(|| at + 1), (y + 1 < height).then(|| at + width)]
                .into_iter()
                .flatten()
                .any(|other| (depth[other] == 0) != (z == 0.0) || (z > 0.0 && (depth[other] as f32 - z).abs() > 0.05 * z))
        };
        let mut seen = 0;
        let registered: Vec<u8> = (0..width * height)
            .flat_map(|at| {
                if edge(at) && depth[at] != 0 {
                    return [255, 0, 0, 255];
                }
                let [x, y] = rays[at];
                let mm = depth[at] as f32;
                let found = (mm > 0.0 && !x.is_nan()).then(|| colour([x * mm, y * mm, mm])).flatten();
                seen += found.is_some() as usize;
                let [r, g, b] = found.map_or([0.0; 3], |c| c.map(|v| v.powf(1.0 / 2.2) * 255.0));
                [r as u8, g as u8, b as u8, 255]
            })
            .collect();
        println!("{seen} of {} measured pixels seen by the colour camera", depth.iter().filter(|d| **d != 0).count());
        crate::save_picture(&dir.join("registered.png"), (width as u32, height as u32), &registered).unwrap();
        let super::Pixels::Rgba(rgba) = &colour_frame.pixels else { panic!("the camera's frames are RGBA") };
        crate::save_picture(&dir.join("colour.png"), colour_frame.size, rgba).unwrap();
    }

    /// The millimetres the shader reads back from one packed pixel, alone.
    fn unpacked(pixel: &[u8]) -> f32 {
        (pixel[0] as f32 / 255.0 + pixel[1] as f32 / 255.0 / 255.0) / (pixel[2] as f32 / 255.0) * super::DEPTH_RANGE_M * 1000.0
    }

    #[test]
    fn packed_depth_comes_back_within_a_tenth_of_a_millimetre() {
        let picture = super::packed(&[250, 1234, 2880, 5460], None);
        for (pixel, mm) in picture.chunks(4).zip([250.0, 1234.0, 2880.0, 5460.0]) {
            assert!((unpacked(pixel) - mm).abs() < 0.1, "{mm} mm came back as {}", unpacked(pixel));
        }
    }

    #[test]
    fn no_reading_has_no_weight_and_is_opaque() {
        assert_eq!(super::packed(&[0], None), [0, 0, 0, 255]);
    }

    // nobody 0, no mask 255, a person 1 + their middle in 253 steps of the reach: 1.5 m is a quarter of 6 m
    #[test]
    fn a_person_packs_their_middle_depth_in_alpha() {
        assert_eq!([super::person_alpha(0), super::person_alpha(1500), super::person_alpha(6000)], [0, 64, 254]);
        assert_eq!(super::packed(&[1500, 0], Some(&[64, 0])).chunks(4).map(|p| p[3]).collect::<Vec<_>>(), [64, 0]);
    }

    // the cloud's people as `person_in` reads them: near the person's middle kept, a wall a metre behind and nobody's
    // pixels taken out, everything kept while no mask stands
    #[test]
    fn the_people_cloud_keeps_what_person_in_keeps() {
        let person = super::person_alpha(1500);
        let alpha = [person, person, 0, super::NO_MASK];
        assert_eq!(super::people_only(&[1600, 2600, 1500, 3000], Some(&alpha)), [1600, 0, 0, 3000]);
        assert_eq!(super::people_only(&[1600, 2600], None), [1600, 2600]);
    }
}
