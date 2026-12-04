//! The people finder (the `people` crate) on a worker of its own: the "kinect" worker hands it a frame's infrared
//! and depth whenever it is free (`offer`), and its answer, each depth pixel's person by that person's middle depth,
//! goes back to the stream (`depth::put_people`), which packs it into the depth picture's alpha for every shader
//! that asks for people (`person_in`, `depth_read`). One worker for every Kinect: the model is loaded once.
//!
//! The model is a file in the settings folder's `models` (`set_folder`), downloaded once when the person agrees
//! (`download`, the UI's people dialog); without it, or while it loads or after it failed, the stream packs "no mask"
//! and People falls back to Near / Far, which the status bar says (`state`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The model's file in the models folder.
pub const MODEL_FILE: &str = "rfdetr-seg-nano.onnx";
/// Where it is downloaded from: RF-DETR-Seg Nano's COCO weights (Roboflow, Apache-2.0) as ONNX, exported with
/// Roboflow's own exporter (rf-detr 1.9.4), on the app's own releases with its LICENSE and NOTICE. Roboflow publishes
/// no ONNX file, and third parties' copies come and go (AnnotateIt's was gone by 2026-10), so the app keeps its own
/// (user, 2026-12-04). The file is byte for byte the copy on Hugging Face, imagingforgood/rfdetr-seg-nano-coco-onnx,
/// whose card gives the same SHA-256.
pub const MODEL_URL: &str = "https://github.com/fraktvred/fraktvlizer/releases/download/people-model-1/rfdetr-seg-nano.onnx";
/// Its size and SHA-256 as downloaded, checked before it is used: a cut-off or replaced download is thrown away.
pub const MODEL_BYTES: u64 = 122_833_543;
const MODEL_SHA256: &str = "c03620923d319de71fc756c8585e2585a5ecc6e3d4398cf298c8d2991ceb37c6";
/// CoreML's cache key, written into the model's metadata once it checks out (`with_cache_key`): without one CoreML
/// compiled the model again at every load (30 s) into a new 270 MB cache entry; with it a later load takes 9 s.
/// Letters and digits only. A new model gets a new key.
const CACHE_KEY: &str = "rfdetrsegnanoc0362092";

/// Where the people finder is.
#[derive(Clone, Debug, PartialEq)]
pub enum PeopleState {
    /// No model file yet.
    NoModel,
    /// The model is there, not loaded: it loads when a Kinect with a source on People streams (`offer`), or `load`.
    Idle,
    /// Downloading it: the share that has come.
    Downloading(f32),
    /// The download did not finish, or the file was not the model: why.
    DownloadFailed(String),
    /// Loading it (on a Mac the first load compiles it for CoreML, 30 to 50 s): how far, guessed from the time it
    /// takes (`LOAD_TAKES`), since ONNX Runtime says nothing until it is done.
    Loading(f32),
    /// Finding people: how many in the newest frame.
    Running(usize),
    /// It did not load, or stopped: why.
    Failed(String),
}

/// One frame for the finder: the stream it came from, its size, its infrared and depth.
struct Job {
    key: String,
    size: (usize, usize),
    ir: Vec<u16>,
    depth: Vec<u16>,
}

struct Shared {
    folder: Option<PathBuf>,
    state: PeopleState,
    jobs: Option<SyncSender<Job>>,
    /// When a source with People on last drew (`asked`).
    asked: Option<Instant>,
    /// While it loads: when the load began and how long it should take (`LOAD_TAKES`).
    loading: Option<(Instant, Duration)>,
}

static SHARED: LazyLock<Mutex<Shared>> =
    LazyLock::new(|| Mutex::new(Shared { folder: None, state: PeopleState::NoModel, jobs: None, asked: None, loading: None }));
/// How long a load takes on an M3 Pro (2026-12-04): from CoreML's cache, and the first one that compiles it. The
/// loading bar fills against these and waits at `LOAD_SHOWN_MOST` until the load ends.
const LOAD_TAKES: [Duration; 2] = [Duration::from_secs(9), Duration::from_secs(40)];
const LOAD_SHOWN_MOST: f32 = 0.95;
/// A source asked for people this lately: the UI offers the download, the status bar says where the finder is.
const ASKED: Duration = Duration::from_secs(2);
/// How long a mask with people stands through frames that find nobody. Under the stream's `PEOPLE_KEPT`, so a held
/// mask never expires into "no mask" (everything) first. A guess.
const HOLD: std::time::Duration = std::time::Duration::from_millis(300);

/// A job is with the worker: the "kinect" worker reads no frame back for it meanwhile.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The folder the model lives in (the settings folder's `models`), set once at start.
pub fn set_folder(folder: PathBuf) {
    crate::lock(&SHARED).folder = Some(folder);
}

/// The model's path, where it is or will be put; None before `set_folder`.
pub fn model_path() -> Option<PathBuf> {
    crate::lock(&SHARED).folder.as_ref().map(|folder| folder.join(MODEL_FILE))
}

/// Where the people finder is, for the status bar; a download's share from its file's size so far.
pub fn state() -> PeopleState {
    let shared = crate::lock(&SHARED);
    match (&shared.state, &shared.folder) {
        // the one place that says whether there is a model: its file, there or not (put in by hand, or downloaded)
        (PeopleState::NoModel, Some(folder)) if folder.join(MODEL_FILE).exists() => PeopleState::Idle,
        (PeopleState::Downloading(stored), Some(folder)) => match std::fs::metadata(part(folder)) {
            Ok(file) => PeopleState::Downloading((file.len() as f32 / MODEL_BYTES as f32).min(1.0)),
            Err(_) => PeopleState::Downloading(*stored),
        },
        (PeopleState::Loading(_), _) => PeopleState::Loading(
            shared.loading.map_or(0.0, |(at, takes)| (at.elapsed().as_secs_f32() / takes.as_secs_f32()).min(LOAD_SHOWN_MOST)),
        ),
        (state, _) => state.clone(),
    }
}

/// Put `state` in, for tests that show what the status bar says of it.
#[doc(hidden)]
pub fn put_test_state(state: PeopleState) {
    crate::lock(&SHARED).state = state;
}

/// Whether a source with People on was drawn lately (within `ASKED`).
pub fn asked() -> bool {
    crate::lock(&SHARED).asked.is_some_and(|at| at.elapsed() < ASKED)
}

/// A source with People on is drawn (`depth::want_people`; public for the UI's tests).
#[doc(hidden)]
pub fn ask() {
    crate::lock(&SHARED).asked = Some(Instant::now());
}

/// Download the model (`MODEL_URL`) into the models folder on a "download" worker, through curl, and check it;
/// the status bar follows it (`state`). Does nothing while one runs or before `set_folder`.
pub fn download() {
    let folder = {
        let mut shared = crate::lock(&SHARED);
        let Some(folder) = shared.folder.clone() else { return };
        if matches!(shared.state, PeopleState::Downloading(_)) {
            return;
        }
        shared.state = PeopleState::Downloading(0.0);
        folder
    };
    let started = crate::worker::named("download", crate::worker::After::Stop)
        .says_itself()
        .on_stop(|_| downloaded(Err("The download stopped (crash.log in the settings folder has why)".into())))
        .spawn(move || downloaded(fetch(MODEL_URL, &folder)));
    if let Err(error) = started {
        downloaded(Err(format!("The download did not start: {error}")));
    }
}

/// The file a download writes into, renamed to `MODEL_FILE` once it checks out.
fn part(folder: &Path) -> PathBuf {
    folder.join(format!("{MODEL_FILE}.part"))
}

/// Download `url` into `folder` as the model, checked (`check`).
fn fetch(url: &str, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("The models folder could not be made: {e}"))?;
    let part = part(folder);
    crate::trail::note("people: downloading the model");
    let mut command = crate::program::command(crate::program::Program::Curl);
    command.args(["--fail", "--location", "--silent", "--show-error", "--output"]).arg(&part).arg(url);
    let child = crate::program::Child::spawn(crate::program::Program::Curl, &mut command, crate::program::Keep::Last(4), "curl")
        .map_err(|unstarted| unstarted.say("The download did not start"))?;
    let (status, said) = child.wait();
    if !status.is_ok_and(|status| status.success()) {
        std::fs::remove_file(&part).ok();
        // curl's own words for a missing file read as a bug; it means the release asset is not up (yet)
        if said.contains("error: 404") {
            return Err("The model is not on the download server (404)".into());
        }
        return Err(format!("The download failed: {}", said.trim()));
    }
    let checked = check(&part).and_then(|()| with_cache_key(&part));
    if let Err(error) = checked {
        std::fs::remove_file(&part).ok();
        return Err(error);
    }
    std::fs::rename(&part, folder.join(MODEL_FILE)).map_err(|e| format!("The model could not be put in place: {e}"))
}

/// Whether the file at `path` is the model: its size, then its SHA-256.
fn check(path: &Path) -> Result<(), String> {
    use sha2::Digest;
    let bytes = std::fs::read(path).map_err(|e| format!("The download could not be read: {e}"))?;
    if bytes.len() as u64 != MODEL_BYTES {
        return Err(format!("The download was {} bytes, not the model's {MODEL_BYTES}", bytes.len()));
    }
    let sum: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if sum != MODEL_SHA256 {
        return Err("The download is not the model (its checksum differs)".into());
    }
    Ok(())
}

/// Add `CACHE_KEY` to the ONNX file at `path` as its `COREML_CACHE_KEY` metadata. An ONNX file is one protobuf
/// `ModelProto`, and a parser merges a field appended to a message's end into it, so the entry (metadata_props,
/// field 14: a key, field 1, and a value, field 2) is appended without an ONNX library.
fn with_cache_key(path: &Path) -> Result<(), String> {
    use std::io::Write;
    let entry = [field(1, b"COREML_CACHE_KEY"), field(2, CACHE_KEY.as_bytes())].concat();
    let mut file = std::fs::OpenOptions::new().append(true).open(path).map_err(|e| format!("The model could not be opened: {e}"))?;
    file.write_all(&field(14, &entry)).map_err(|e| format!("The model could not be written: {e}"))
}

/// A protobuf field of length-delimited bytes: its tag, its length as a varint, the bytes.
fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![number << 3 | 2];
    let mut length = bytes.len();
    while length >= 0x80 {
        out.push((length & 0x7f) as u8 | 0x80);
        length >>= 7;
    }
    out.push(length as u8);
    out.extend_from_slice(bytes);
    out
}

fn downloaded(result: Result<(), String>) {
    let mut shared = crate::lock(&SHARED);
    shared.state = match result {
        // loaded the next time a source asks for people (`offer`)
        Ok(()) => PeopleState::NoModel,
        Err(error) => {
            crate::trail::warn(format!("people: {error}"));
            PeopleState::DownloadFailed(error)
        }
    };
}

/// Whether the worker would take a frame now: the "kinect" worker reads one back only then.
pub(crate) fn free() -> bool {
    !BUSY.load(Ordering::Acquire)
}

/// Load the model now, before a Kinect frame asks for it: at start (Settings › Kinect › Load at start) and from
/// Settings' Load now, which also tries again after it failed. Does nothing without the model or while it runs.
pub fn load() {
    let mut shared = crate::lock(&SHARED);
    if matches!(shared.state, PeopleState::Failed(_)) {
        shared.state = PeopleState::NoModel;
    }
    started(&mut shared);
}

/// Delete the model and CoreML's cache of it, letting the worker go: Settings › Kinect's Remove. Refused while it
/// downloads or loads, which would put a state back over the removal.
pub fn remove() -> Result<(), String> {
    let mut shared = crate::lock(&SHARED);
    if matches!(shared.state, PeopleState::Downloading(_) | PeopleState::Loading(_)) {
        return Err("Not while the people finder downloads or loads".into());
    }
    let Some(folder) = shared.folder.clone() else { return Ok(()) };
    // the worker's `recv` ends with its sender; a job it is on finds no `jobs` and leaves the state alone
    (shared.jobs, shared.state) = (None, PeopleState::NoModel);
    BUSY.store(false, Ordering::Release);
    let cache = folder.join(CACHE_FOLDER);
    if cache.exists() {
        std::fs::remove_dir_all(&cache).map_err(|e| format!("CoreML's cache could not be deleted: {e}"))?;
    }
    match std::fs::remove_file(folder.join(MODEL_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("The model could not be deleted: {e}")),
        _ => Ok(()),
    }
}

/// CoreML's compiled model, beside the model in the models folder (`people::Finder::load`).
const CACHE_FOLDER: &str = "rfdetr-seg-nano.coreml-cache";

/// Start the worker (loading the model) when it is not running and the model is there; whether it runs.
fn started(shared: &mut Shared) -> bool {
    if shared.jobs.is_some() {
        return true;
    }
    let Some(folder) = shared.folder.clone() else { return false };
    let model = folder.join(MODEL_FILE);
    if !model.exists() {
        // a download running or failed says more than "no model"
        if !matches!(shared.state, PeopleState::Downloading(_) | PeopleState::DownloadFailed(_)) {
            shared.state = PeopleState::NoModel;
        }
        return false;
    }
    // one that failed stays failed until the person tries again (`load`): a model that does not load would retry every frame
    if matches!(shared.state, PeopleState::Failed(_)) {
        return false;
    }
    let (jobs, taken) = sync_channel(1);
    let cache = folder.join(CACHE_FOLDER);
    // a compiled model in the cache loads in seconds; without one CoreML compiles it first
    let cached = std::fs::read_dir(&cache).is_ok_and(|mut entries| entries.next().is_some());
    let takes = LOAD_TAKES[usize::from(!cached)];
    if start(model, cache, taken) {
        (shared.jobs, shared.state, shared.loading) = (Some(jobs), PeopleState::Loading(0.0), Some((Instant::now(), takes)));
    }
    shared.jobs.is_some()
}

/// Hand a frame to the worker, starting it (and loading the model) when it is not running. Never waits: a frame
/// that comes while it is busy is not offered (`free`).
pub(crate) fn offer(key: &str, size: (usize, usize), ir: Vec<u16>, depth: Vec<u16>) {
    let mut shared = crate::lock(&SHARED);
    if !started(&mut shared) {
        return;
    }
    let Some(jobs) = &shared.jobs else { return };
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    if jobs.try_send(Job { key: key.to_string(), size, ir, depth }).is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

/// Start the "people" worker: it loads the model, then answers each job until the app quits.
fn start(model: PathBuf, cache: PathBuf, jobs: Receiver<Job>) -> bool {
    let mut once = Some(move || run(&model, &cache, &jobs));
    crate::worker::named("people", crate::worker::After::Stop)
        // the status bar and the inspector say it (`state`)
        .says_itself()
        .on_stop(|_| stopped("The people finder stopped (crash.log in the settings folder has why)".into()))
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .is_ok()
}

fn run(model: &std::path::Path, cache: &std::path::Path, jobs: &Receiver<Job>) {
    crate::trail::note("people: loading the model");
    let mut finder = match people::Finder::load(model, cache) {
        Ok(finder) => finder,
        Err(error) => return stopped(error),
    };
    crate::trail::note("people: model loaded");
    crate::lock(&SHARED).state = PeopleState::Running(0);
    let mut last_seen: Option<std::time::Instant> = None;
    while let Ok(job) = jobs.recv() {
        match finder.find(&job.ir, &job.depth, job.size) {
            // a frame that finds nobody just after one that found someone keeps that mask: in Wide the finder lost a
            // person every few frames (2026-12-04), and each loss let the body's dots go as dust
            Ok(found) if found.people == 0 && last_seen.is_some_and(|at| at.elapsed() < HOLD) => {}
            Ok(found) => {
                if found.people > 0 {
                    last_seen = Some(std::time::Instant::now());
                }
                crate::depth::put_people(&job.key, job.size, found.middles);
                let mut shared = crate::lock(&SHARED);
                // removed meanwhile (`remove`): it says no model
                if shared.jobs.is_some() {
                    shared.state = PeopleState::Running(found.people);
                }
            }
            Err(error) => return stopped(error),
        }
        BUSY.store(false, Ordering::Release);
    }
}

fn stopped(error: String) {
    crate::trail::warn(format!("people: {error}"));
    let mut shared = crate::lock(&SHARED);
    (shared.state, shared.jobs) = (PeopleState::Failed(error), None);
    BUSY.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    // a cut-off download (an error page, a partial file) is not taken for the model
    #[test]
    fn a_file_that_is_not_the_model_is_refused() {
        let path = std::env::temp_dir().join("fraktvlizer-test-not-the-model.onnx");
        std::fs::write(&path, b"<html>404</html>").unwrap();
        let refused = super::check(&path).unwrap_err();
        std::fs::remove_file(&path).ok();
        assert!(refused.contains("bytes, not the model's"), "{refused}");
    }

    // curl's failure comes back as the download's, and nothing is left in the folder
    #[test]
    fn a_download_that_fails_says_so_and_leaves_nothing() {
        if !crate::program::available(crate::program::Program::Curl) {
            return eprintln!("skipped: curl is not installed");
        }
        let folder = std::env::temp_dir().join("fraktvlizer-test-failed-download");
        let failed = super::fetch("file:///nowhere/fraktvlizer-no-model.onnx", &folder).unwrap_err();
        assert!(failed.starts_with("The download failed"), "{failed}");
        assert!(!folder.join(super::MODEL_FILE).exists() && !super::part(&folder).exists());
        std::fs::remove_dir_all(&folder).ok();
    }

    // a field's length past 127 takes two bytes, as protobuf's varints do
    #[test]
    fn a_protobuf_field_carries_its_length() {
        assert_eq!(super::field(1, b"ab"), [0x0a, 2, b'a', b'b']);
        assert_eq!(super::field(14, &[0; 200])[..3], [0x72, 0xc8, 0x01]);
    }

    /// With the model as downloaded (`MODEL_URL`) at `FRAKTVLIZER_MODEL`: a download of it (from a `file://` URL) is
    /// checked and put in place with its cache key, and the finder loads it twice, the second time from CoreML's
    /// cache: run it twice, the second run's second load says how long a load from the cache takes. Run alone, by
    /// name, with `--ignored --nocapture`.
    #[test]
    #[ignore = "needs the people finder's model"]
    fn a_download_of_the_model_is_checked_and_put_in_place() {
        let from = std::path::PathBuf::from(std::env::var("FRAKTVLIZER_MODEL").expect("FRAKTVLIZER_MODEL"));
        let folder = std::env::temp_dir().join("fraktvlizer-test-download");
        std::fs::remove_file(folder.join(super::MODEL_FILE)).ok();
        let url = format!("file://{}", from.display().to_string().replace(' ', "%20"));
        super::fetch(&url, &folder).unwrap();
        assert!(folder.join(super::MODEL_FILE).exists() && !super::part(&folder).exists());
        // the cache folder stays between runs, so a second run loads from it
        for _ in 0..2 {
            let at = std::time::Instant::now();
            people::Finder::load(&folder.join(super::MODEL_FILE), &folder.join(super::CACHE_FOLDER)).unwrap();
            eprintln!("loaded in {:.1} s", at.elapsed().as_secs_f32());
        }
    }
}
