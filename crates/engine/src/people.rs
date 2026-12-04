//! The people finder (the `people` crate) on a worker of its own: the "kinect" worker hands it a frame's infrared
//! and depth whenever it is free (`offer`), and its answer, each depth pixel's person by that person's middle depth,
//! goes back to the stream (`depth::put_people`), which packs it into the depth picture's alpha for every shader
//! that asks for people (`person_in`, `depth_read`). One worker for every Kinect: the model is loaded once.
//!
//! The model is a file in the settings folder's `models` (`set_folder`); without it, or while it loads or after it
//! failed, the stream packs "no mask" and People falls back to Near / Far, which the inspector and the status bar
//! say (`state`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{LazyLock, Mutex};

/// The model's file in the models folder.
pub const MODEL_FILE: &str = "rfdetr-seg-nano.onnx";

/// Where the people finder is.
#[derive(Clone, Debug, PartialEq)]
pub enum PeopleState {
    /// No model file yet.
    NoModel,
    /// Loading it (on a Mac the first load compiles it for CoreML, 30 to 50 s).
    Loading,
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
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| Mutex::new(Shared { folder: None, state: PeopleState::NoModel, jobs: None }));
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

/// Where the people finder is, for the inspector and the status bar.
pub fn state() -> PeopleState {
    crate::lock(&SHARED).state.clone()
}

/// Whether the worker would take a frame now: the "kinect" worker reads one back only then.
pub(crate) fn free() -> bool {
    !BUSY.load(Ordering::Acquire)
}

/// Hand a frame to the worker, starting it (and loading the model) when it is not running. Never waits: a frame
/// that comes while it is busy is not offered (`free`).
pub(crate) fn offer(key: &str, size: (usize, usize), ir: Vec<u16>, depth: Vec<u16>) {
    let mut shared = crate::lock(&SHARED);
    if shared.jobs.is_none() {
        let Some(folder) = shared.folder.clone() else { return };
        let model = folder.join(MODEL_FILE);
        if !model.exists() {
            shared.state = PeopleState::NoModel;
            return;
        }
        // one that failed stays failed until the app starts again: a model that does not load would retry every frame
        if matches!(shared.state, PeopleState::Failed(_)) {
            return;
        }
        let (jobs, taken) = sync_channel(1);
        if start(model, folder.join("rfdetr-seg-nano.coreml-cache"), taken) {
            (shared.jobs, shared.state) = (Some(jobs), PeopleState::Loading);
        }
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
                crate::lock(&SHARED).state = PeopleState::Running(found.people);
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
