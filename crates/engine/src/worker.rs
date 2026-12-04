//! Worker threads that survive their own panics, and say how they are. Every thread's panic is
//! written to `crash.log` by the app's panic hook; what this adds is that the thread's owner hears
//! of it, in one way for every thread:
//!
//! - `spawn` (or `named(..).spawn`, with options) starts a named thread and hands back a `Worker`,
//!   whose `health` says whether it runs, starts again after a panic, has ended, has stopped for
//!   good (and why), or is stuck;
//! - a body that loops calls `beat` each turn, and a worker started with `stuck_after` is watched
//!   by the one "watchdog" thread, which writes a warning with the trail when it stops beating;
//! - `stopped` lists the workers gone for good, for the status bar, except those whose owner says
//!   so in its own place (`says_itself`: the Lights tab, a screen's status, the camera's error);
//! - `caught` runs one job of a worker that goes on (a pipeline build, a look measured).
//!
//! Before 2026-11-24 the pipelines and looks threads died silently, the pipelines one leaving every
//! key it had not built "building" for the rest of the session; until 2026-11-25 each thread had
//! its own flag for it (the render and picture threads in `Previews`, the dmx sender a static), only
//! the render thread was watched, and a video player's panic was said nowhere but `crash.log`.

use std::cell::RefCell;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What a worker does when its body panics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum After {
    /// Ends, and is listed by `stopped`.
    Stop,
    /// Runs its body again after `REST`, at most `MOST_RESTARTS` times, then is let go as `Stop`.
    Restart,
}

/// A body that panics each time it starts would fill `crash.log` (the hook writes each panic): let go after this many.
const MOST_RESTARTS: u32 = 5;
const REST: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_secs(1) };

/// How a worker is, as its owner or the status bar asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    /// Running its body, and beating in time where it is watched.
    Running,
    /// Watched (`stuck_after`), and has not beaten for this long, past its limit.
    Stuck(Duration),
    /// Its body panicked this many times and starts again after a rest.
    Restarting(u32),
    /// Its body returned: done, nothing went wrong.
    Ended,
    /// Let go after a panic, with the panic's message: it does nothing more.
    Stopped(String),
}

/// What the worker's own thread last said of itself; `Health` adds whether it is stuck.
enum State {
    Running,
    Restarting(u32),
    Ended,
    Stopped(String),
}

/// One worker, shared by its thread, its handles and the registry.
struct Entry {
    name: String,
    state: Mutex<State>,
    /// Ms of `CLOCK` when the body last beat (or started).
    beat: AtomicU64,
    stuck_after: Option<Duration>,
    /// Listed by `stopped` once let go; false where the owner says it itself.
    listed: bool,
    /// The beat the watchdog last warned about, while the worker stands still at it.
    stuck_at: Mutex<Option<u64>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Entry {
    fn set(&self, state: State) {
        *crate::lock(&self.state) = state;
    }
}

/// The time every beat is measured in.
static CLOCK: LazyLock<Instant> = LazyLock::new(Instant::now);

fn now_ms() -> u64 {
    CLOCK.elapsed().as_millis() as u64
}

/// Every worker that runs or starts again, and those let go that `stopped` lists. One that ended,
/// or stopped and says so itself, is dropped from it, so the video players that come and go all
/// night never pile up.
static WORKERS: Mutex<Vec<Arc<Entry>>> = Mutex::new(Vec::new());

fn unregister(entry: &Arc<Entry>) {
    crate::lock(&WORKERS).retain(|kept| !Arc::ptr_eq(kept, entry));
}

thread_local! {
    /// The worker this thread runs, for `beat`.
    static CURRENT: RefCell<Option<Arc<Entry>>> = const { RefCell::new(None) };
}

/// Say that this worker's loop has begun another turn. Watched workers (`stuck_after`) that stop
/// doing so are warned about; on a thread that is no worker it does nothing. Costs an atomic store.
pub fn beat() {
    CURRENT.with(|current| {
        if let Some(entry) = &*current.borrow() {
            entry.beat.store(now_ms(), Ordering::Relaxed);
        }
    });
}

/// A worker's handle: its name and health. Cloned freely; the thread runs on when every handle is dropped.
#[derive(Clone)]
pub struct Worker(Arc<Entry>);

impl Worker {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn health(&self) -> Health {
        health(&self.0, now_ms())
    }

    /// Whether it was let go after a panic.
    pub fn stopped(&self) -> bool {
        matches!(self.health(), Health::Stopped(_))
    }

    /// Its owner is gone (a video player dropped with its clip): a worker that stopped is no longer
    /// listed by `stopped`, so one bad file's panic doesn't warn for the rest of the night.
    pub fn forget(&self) {
        if self.stopped() {
            unregister(&self.0);
        }
    }

    /// Wait until the thread has ended (tests, orderly ends); at once on a second call.
    pub fn join(&self) {
        let thread = crate::lock(&self.0.thread).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

fn health(entry: &Entry, now: u64) -> Health {
    match &*crate::lock(&entry.state) {
        State::Running => {
            let still = Duration::from_millis(now.saturating_sub(entry.beat.load(Ordering::Relaxed)));
            match entry.stuck_after {
                Some(limit) if still > limit => Health::Stuck(still),
                _ => Health::Running,
            }
        }
        State::Restarting(panics) => Health::Restarting(*panics),
        State::Ended => Health::Ended,
        State::Stopped(why) => Health::Stopped(why.clone()),
    }
}

/// `body`'s answer, or None when it panicked: then a warning says which thread caught it (the panic
/// hook has already written the panic). For one job of a worker that goes on.
pub fn caught<T>(name: &str, body: impl FnOnce() -> T) -> Option<T> {
    catch(name, body).ok()
}

/// `body`'s answer, or the panic's message.
fn catch<T>(name: &str, body: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(AssertUnwindSafe(body)).map_err(|payload| {
        crate::trail::warn(format!("a panic in the {name} thread was caught"));
        payload
            .downcast_ref::<&str>()
            .map(|text| text.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic".to_string())
    })
}

/// How a worker is started; `named` makes one, `spawn` starts it.
pub struct Options {
    name: String,
    after: After,
    stuck_after: Option<Duration>,
    listed: bool,
    on_stop: Option<Told>,
}

/// What the owner does once its worker is let go (`Options::on_stop`).
type Told = Box<dyn FnOnce(&str) + Send>;

/// A worker `name` that does `after` when its body panics; start it with `Options::spawn`.
pub fn named(name: &str, after: After) -> Options {
    Options { name: name.to_string(), after, stuck_after: None, listed: true, on_stop: None }
}

/// Start the thread `name` running `body` until it returns. A panic is caught, and `after` says
/// whether the body starts again; a worker let go is listed by `stopped`.
pub fn spawn(name: &str, after: After, body: impl FnMut() + Send + 'static) -> std::io::Result<Worker> {
    named(name, after).spawn(body)
}

impl Options {
    /// Watch it: a body that has not called `beat` for longer than `limit` is stuck, and the
    /// watchdog writes a warning (with the trail) once a stall, and a note when it goes on.
    pub fn stuck_after(mut self, limit: Duration) -> Self {
        self.stuck_after = Some(limit);
        self
    }

    /// Its owner says in its own place that it stopped, so `stopped` leaves it out.
    pub fn says_itself(mut self) -> Self {
        self.listed = false;
        self
    }

    /// Run `told` on the worker's thread once it is let go, with the panic's message: for what the
    /// owner must do then (clear what would show a dead thread as alive, wake the window).
    pub fn on_stop(mut self, told: impl FnOnce(&str) + Send + 'static) -> Self {
        self.on_stop = Some(Box::new(told));
        self
    }

    pub fn spawn(self, mut body: impl FnMut() + Send + 'static) -> std::io::Result<Worker> {
        let Options { name, after, stuck_after, listed, mut on_stop } = self;
        let entry = Arc::new(Entry {
            name: name.clone(),
            state: Mutex::new(State::Running),
            beat: AtomicU64::new(now_ms()),
            stuck_after,
            listed,
            stuck_at: Mutex::new(None),
            thread: Mutex::new(None),
        });
        crate::lock(&WORKERS).push(entry.clone());
        if stuck_after.is_some() {
            start_the_watchdog();
        }
        let ours = entry.clone();
        let started = std::thread::Builder::new().name(name.clone()).spawn(move || {
            CURRENT.with(|current| *current.borrow_mut() = Some(ours.clone()));
            let mut panics = 0;
            loop {
                let why = match catch(&name, &mut body) {
                    Ok(()) => {
                        ours.set(State::Ended);
                        return unregister(&ours);
                    }
                    Err(why) => why,
                };
                panics += 1;
                if after == After::Stop || panics > MOST_RESTARTS {
                    crate::trail::warn(format!("the {name} thread has stopped"));
                    let why = if panics > 1 { format!("{why} (panicked {panics} times)") } else { why };
                    ours.set(State::Stopped(why.clone()));
                    if !listed {
                        unregister(&ours);
                    }
                    if let Some(told) = on_stop.take() {
                        caught(&name, || told(&why));
                    }
                    return;
                }
                ours.set(State::Restarting(panics));
                std::thread::sleep(REST);
                crate::trail::note(format!("the {name} thread starts again"));
                ours.beat.store(now_ms(), Ordering::Relaxed);
                ours.set(State::Running);
            }
        });
        match started {
            Ok(thread) => {
                *crate::lock(&entry.thread) = Some(thread);
                Ok(Worker(entry))
            }
            Err(e) => {
                unregister(&entry);
                Err(e)
            }
        }
    }
}

/// The listed workers that have stopped for good, by thread name, each name once, for the status bar.
pub fn stopped() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for entry in crate::lock(&WORKERS).iter().filter(|entry| entry.listed) {
        if matches!(*crate::lock(&entry.state), State::Stopped(_)) && !names.contains(&entry.name) {
            names.push(entry.name.clone());
        }
    }
    names
}

/// How often the watchdog looks.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The "watchdog" thread, once a process: each second it looks at every watched worker that runs.
fn start_the_watchdog() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("watchdog".into()).spawn(|| {
            let mut memory = crate::memory::Guard::default();
            loop {
                let slept = Instant::now();
                std::thread::sleep(LOOK_EVERY);
                let held = slept.elapsed().saturating_sub(LOOK_EVERY);
                match crate::memory::held().and_then(|bytes| memory.look(bytes)) {
                    Some(crate::memory::Said::Warn(warning)) => crate::trail::warn_with_trail(warning),
                    Some(crate::memory::Said::Note(note)) => crate::trail::note(note),
                    None => {}
                }
                let watched: Vec<Arc<Entry>> = crate::lock(&WORKERS).iter().filter(|entry| entry.stuck_after.is_some()).cloned().collect();
                for entry in watched {
                    let running = matches!(*crate::lock(&entry.state), State::Running);
                    let Some(limit) = entry.stuck_after.filter(|_| running) else { continue };
                    let beat = entry.beat.load(Ordering::Relaxed);
                    match watch(&entry.name, limit, &mut crate::lock(&entry.stuck_at), now_ms(), beat, held) {
                        Some(Watched::Stuck(warning)) => crate::trail::warn_with_trail(warning),
                        Some(Watched::GoesOn(note)) => crate::trail::note(note),
                        None => {}
                    }
                }
            }
        });
    });
}

/// What the watchdog has to say of one worker.
#[derive(Debug, PartialEq)]
enum Watched {
    Stuck(String),
    GoesOn(String),
}

/// One look of the watchdog at `now` (ms of `CLOCK`) at the worker `name`, stuck after `limit`: it
/// last began a loop at `beat`, and the watchdog's own second took `held` longer than it should.
/// Warns once a stall, then says when it goes on.
fn watch(name: &str, limit: Duration, stuck_at: &mut Option<u64>, now: u64, beat: u64, held: Duration) -> Option<Watched> {
    match *stuck_at {
        None if now.saturating_sub(beat) > limit.as_millis() as u64 => {
            // 2026-11-22's first warning came at 101 s: the watchdog itself had not woken, so the
            // whole process was held, not the render thread alone
            let whole = if held > limit { format!("; the watchdog itself was held {:.1} s", held.as_secs_f64()) } else { String::new() };
            *stuck_at = Some(beat);
            Some(Watched::Stuck(format!("the {name} thread has not begun a loop for {:.1} s{whole}", (now - beat) as f64 / 1000.0)))
        }
        Some(since) if beat != since => {
            *stuck_at = None;
            Some(Watched::GoesOn(format!("the {name} thread goes on after {:.1} s", beat.saturating_sub(since) as f64 / 1000.0)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    // the registry is the process's: each test names its own workers and asks only of them

    /// Whether the registry still holds a worker named `name`.
    fn registered(name: &str) -> bool {
        crate::lock(&WORKERS).iter().any(|entry| entry.name == name)
    }

    /// Wait (at most 10 s, for a loaded machine) until `worker` is as `wanted` says.
    fn wait_for(worker: &Worker, wanted: impl Fn(&Health) -> bool) -> Health {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let health = worker.health();
            if wanted(&health) || Instant::now() > deadline {
                return health;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_restarting_worker_runs_its_body_again_after_a_panic() {
        let runs = Arc::new(AtomicU32::new(0));
        let counted = runs.clone();
        let worker = spawn("test restarts", After::Restart, move || {
            if counted.fetch_add(1, Ordering::Relaxed) < 2 {
                panic!("a test panic");
            }
        })
        .unwrap();
        worker.join();
        assert_eq!(runs.load(Ordering::Relaxed), 3, "two panics, then a run that returned");
        assert_eq!(worker.health(), Health::Ended);
        assert!(!registered("test restarts"), "an ended worker leaves the registry");
    }

    #[test]
    fn a_worker_that_stops_or_keeps_panicking_is_listed_once_with_why() {
        let (tell, told) = std::sync::mpsc::channel();
        let stops =
            named("test stops", After::Stop).on_stop(move |why| tell.send(why.to_string()).unwrap()).spawn(|| panic!("a test panic"));
        let stops = stops.unwrap();
        stops.join();
        assert_eq!(stops.health(), Health::Stopped("a test panic".into()));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)).unwrap(), "a test panic", "the owner is told");
        let runs = Arc::new(AtomicU32::new(0));
        let counted = runs.clone();
        let gives_up = spawn("test gives up", After::Restart, move || {
            counted.fetch_add(1, Ordering::Relaxed);
            panic!("a test panic {}", 7)
        })
        .unwrap();
        gives_up.join();
        assert_eq!(runs.load(Ordering::Relaxed), MOST_RESTARTS + 1);
        assert_eq!(gives_up.health(), Health::Stopped(format!("a test panic 7 (panicked {} times)", MOST_RESTARTS + 1)));
        let stopped = stopped();
        for name in ["test stops", "test gives up"] {
            assert_eq!(stopped.iter().filter(|stopped| *stopped == name).count(), 1, "{name}: {stopped:?}");
        }
        assert_eq!(caught("test", || 7), Some(7));
    }

    #[test]
    fn a_worker_that_says_itself_is_not_listed() {
        let worker = named("test says itself", After::Stop).says_itself().spawn(|| panic!("a test panic")).unwrap();
        worker.join();
        assert!(worker.stopped());
        assert!(!stopped().contains(&"test says itself".to_string()));
        assert!(!registered("test says itself"));
    }

    /// A stopped worker is listed until its owner forgets it (a video player dropped with its clip).
    #[test]
    fn a_stopped_worker_forgotten_is_no_longer_listed() {
        let worker = spawn("test forgotten", After::Stop, || panic!("a test panic")).unwrap();
        worker.join();
        assert!(stopped().contains(&"test forgotten".to_string()));
        worker.forget();
        assert!(!stopped().contains(&"test forgotten".to_string()));
        assert!(!registered("test forgotten"));
    }

    /// A watched worker that stops beating is stuck, goes on running once it beats again, and
    /// leaves the registry when it ends.
    #[test]
    fn a_worker_that_stops_beating_is_stuck_until_it_beats_again() {
        let (go_on, waits) = std::sync::mpsc::channel::<()>();
        let worker = named("test hangs", After::Stop)
            .stuck_after(Duration::from_millis(50))
            .spawn(move || {
                beat();
                // hangs here until the test lets it go on, then beats until it is let go
                let _ = waits.recv();
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = waits.recv_timeout(Duration::from_millis(5)) {
                    beat();
                }
            })
            .unwrap();
        let stuck = wait_for(&worker, |health| matches!(health, Health::Stuck(_)));
        assert!(matches!(stuck, Health::Stuck(still) if still > Duration::from_millis(50)), "{stuck:?}");
        assert!(registered("test hangs"));
        go_on.send(()).unwrap();
        assert_eq!(wait_for(&worker, |health| *health == Health::Running), Health::Running, "beats end the stall");
        drop(go_on);
        worker.join();
        assert_eq!(worker.health(), Health::Ended);
        assert!(!registered("test hangs"));
        assert!(!stopped().contains(&"test hangs".to_string()));
    }

    /// A worker stuck past its limit is warned about once, a process held whole says so, and the
    /// next loop it begins is noted with how long it stood.
    #[test]
    fn the_watchdog_warns_once_a_stall_and_notes_the_way_on() {
        let (mut stuck, limit) = (None, Duration::from_secs(3));
        let still = Duration::ZERO;
        let look = |stuck: &mut Option<u64>, now, beat, held| watch("render", limit, stuck, now, beat, held);
        assert_eq!(look(&mut stuck, 2_900, 0, still), None, "under three seconds is no stall");
        let Some(Watched::Stuck(warning)) = look(&mut stuck, 3_500, 0, still) else { panic!("no warning") };
        assert_eq!(warning, "the render thread has not begun a loop for 3.5 s");
        assert_eq!(look(&mut stuck, 9_000, 0, still), None, "one warning a stall");
        assert_eq!(look(&mut stuck, 10_000, 9_500, still), Some(Watched::GoesOn("the render thread goes on after 9.5 s".into())));
        assert_eq!(stuck, None);
        let Some(Watched::Stuck(warning)) = look(&mut stuck, 120_000, 10_000, Duration::from_secs(100)) else { panic!("no warning") };
        assert!(warning.ends_with("; the watchdog itself was held 100.0 s"), "{warning}");
    }
}
