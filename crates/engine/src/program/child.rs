//! A running child program (`Child`): its error output always read on a thread of its own, killed
//! and reaped when dropped, killable from another thread while one reads it, and one message when
//! it could not start. Before 2026-11-25 the video decoder, the camera, the recorder and the Agent
//! each did this their own way: the decoder threw ffmpeg's errors away and could not be woken from
//! a read of a stalled ffmpeg, the recorder slept 50 ms hoping the errors had been read.

use super::*;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{ChildStdin, ChildStdout, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Weak};
use std::time::Duration;

/// How much of a child's error output is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// The last this many lines: for a message from its end, however much it printed.
    Last(usize),
    /// Every line: for a program whose whole complaint is the message (the Agent's).
    All,
    /// Nothing, and no thread to read it: the error output goes nowhere. For runs started often
    /// whose words nobody shows (the video decoder's, a run per seek and loop).
    Nothing,
}

/// A program that did not start.
#[derive(Debug)]
pub struct Unstarted {
    pub program: Program,
    pub error: std::io::Error,
}

impl Unstarted {
    /// Whether the program was not found (neither beside the app nor on the PATH).
    pub fn missing(&self) -> bool {
        self.error.kind() == std::io::ErrorKind::NotFound
    }

    /// What to tell the person: `missing`'s words when it was not found, else "`doing`: the error".
    pub fn say(&self, doing: &str) -> String {
        if self.missing() { missing(self.program) } else { format!("{doing}: {}", self.error) }
    }
}

/// The child's error output as read so far, whether it has ended, and how many lines it has said in all.
struct Said {
    keep: Keep,
    lines: Mutex<(VecDeque<String>, bool, u64)>,
    ended: Condvar,
}

impl Said {
    fn new(keep: Keep) -> Said {
        Said { keep, lines: Mutex::new((VecDeque::new(), false, 0)), ended: Condvar::new() }
    }

    /// Read `said` to its end, keeping what `keep` says; a full pipe would stall the child.
    fn read(&self, said: impl Read) {
        let mut said = BufReader::new(said);
        let mut line = Vec::new();
        while said.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            let mut lines = crate::lock(&self.lines);
            if let Keep::Last(most) = self.keep
                && lines.0.len() >= most
            {
                lines.0.pop_front();
            }
            lines.0.push_back(String::from_utf8_lossy(&line).into_owned());
            lines.2 += 1;
            drop(lines);
            line.clear();
        }
        self.end();
    }

    fn end(&self) {
        crate::lock(&self.lines).1 = true;
        self.ended.notify_all();
    }

    fn text(&self) -> String {
        crate::lock(&self.lines).0.iter().map(String::as_str).collect()
    }

    /// The lines kept that came after the first `seen` it said, and moves `seen` to all of them; counted, so a
    /// line said again is new where comparing the text would miss it.
    fn since(&self, seen: &mut u64) -> String {
        let lines = crate::lock(&self.lines);
        let new = (lines.2 - *seen).min(lines.0.len() as u64) as usize;
        *seen = lines.2;
        lines.0.iter().skip(lines.0.len() - new).map(String::as_str).collect()
    }

    /// Wait at most `longest` for the error output to end (it closes as the child exits, unless a
    /// program the child started holds it), then what it said.
    fn text_at_end(&self, longest: Duration) -> String {
        let lines = crate::lock(&self.lines);
        let lines =
            self.ended.wait_timeout_while(lines, longest, |(_, ended, _)| !*ended).unwrap_or_else(std::sync::PoisonError::into_inner).0;
        lines.0.iter().map(String::as_str).collect()
    }
}

/// How long `wait` waits for the error output to end after the child has exited.
const SAID_LAST: Duration = Duration::from_secs(1);

/// How often `wait` asks whether the child has exited: it holds the process's lock only to ask, so
/// a `Killer` on another thread is never held up by a wait.
const EXITED_EVERY: Duration = Duration::from_millis(10);

/// The process, shared by its `Child` and its `Killer`s. It is held only to take a pipe, ask
/// whether it exited or kill it; the reaping wait after a kill runs with the process taken out
/// (`Child::drop`), so a `Killer` on the render thread never waits for a reap.
struct Process {
    child: Mutex<Option<std::process::Child>>,
    /// A `Killer` found the lock held: its holder kills (`holding`, and `Child::wait` each turn).
    kill_asked: AtomicBool,
}

impl Process {
    fn kill(&self) {
        if let Some(child) = crate::lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }

    /// Runs `work` under the lock, then kills if a `Killer` asked meanwhile. Looked at after the
    /// lock is let go: a `Killer` that found it held had set the flag before it tried, so it is seen.
    fn holding<T>(&self, work: impl FnOnce(&mut Option<std::process::Child>) -> T) -> T {
        let done = work(&mut crate::lock(&self.child));
        if self.kill_asked.load(Ordering::SeqCst) {
            self.kill();
        }
        done
    }
}

/// A running child program, started by `Child::spawn`. Dropped, it is killed and reaped.
pub struct Child {
    process: Arc<Process>,
    said: Arc<Said>,
}

impl Child {
    /// Start `command` (from `command(program)`, with its arguments, standard input and output set)
    /// with its error output piped and read on a thread named `reader`, keeping what `keep` says.
    pub fn spawn(program: Program, command: &mut Command, keep: Keep, reader: &str) -> Result<Child, Unstarted> {
        let errors = if keep == Keep::Nothing { Stdio::null() } else { Stdio::piped() };
        let mut process = command.stderr(errors).spawn().map_err(|error| Unstarted { program, error })?;
        let said = Arc::new(Said::new(keep));
        let errors = process.stderr.take();
        let reading = errors.and_then(|errors| {
            let said = said.clone();
            std::thread::Builder::new().name(reader.into()).spawn(move || said.read(errors)).ok()
        });
        if reading.is_none() {
            // nothing to read, or no thread to read it on (the pipe then closes and the child's errors go nowhere)
            said.end();
        }
        let process = Process { child: Mutex::new(Some(process)), kill_asked: AtomicBool::new(false) };
        Ok(Child { process: Arc::new(process), said })
    }

    /// Its standard input, when it was piped; once.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.process.holding(|child| child.as_mut()?.stdin.take())
    }

    /// Its standard output, when it was piped; once. A read of it that waits on a stalled child is
    /// ended by a `Killer` from another thread.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.process.holding(|child| child.as_mut()?.stdout.take())
    }

    /// Its process id, until it is reaped (an FFGL helper's, to hand it handles on Windows).
    pub fn id(&self) -> Option<u32> {
        self.process.holding(|child| child.as_ref().map(std::process::Child::id))
    }

    /// A handle that kills it from any thread, as long as it is not dropped.
    pub fn killer(&self) -> Killer {
        Killer(Arc::downgrade(&self.process))
    }

    pub fn kill(&self) {
        self.process.kill();
    }

    /// What it has said on its error output so far.
    pub fn said(&self) -> String {
        self.said.text()
    }

    /// What it has said on its error output since the first `seen` lines (start at 0), of what is kept.
    pub fn said_since(&self, seen: &mut u64) -> String {
        self.said.since(seen)
    }

    /// Wait for it to exit, then (at most `SAID_LAST`) for the rest of its error output: how it
    /// exited and what it said.
    pub fn wait(self) -> (std::io::Result<ExitStatus>, String) {
        let status = loop {
            let asked = self.process.kill_asked.load(Ordering::SeqCst);
            match crate::lock(&self.process.child).as_mut().map(|child| {
                if asked {
                    let _ = child.kill();
                }
                child.try_wait()
            }) {
                Some(Ok(Some(status))) => break Ok(status),
                Some(Ok(None)) => {}
                Some(Err(e)) => break Err(e),
                None => break Err(std::io::Error::other("the process was already reaped")),
            }
            std::thread::sleep(EXITED_EVERY);
        };
        (status, self.said.text_at_end(SAID_LAST))
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        // killed under the lock, reaped outside it: a reap can take tens of ms (a GPU decoder's
        // ffmpeg on Windows), which a `Killer` must never wait for
        let taken = {
            let mut child = crate::lock(&self.process.child);
            // a child that has exited and been waited for is not signalled again: std keeps its status
            if let Some(child) = child.as_mut() {
                let _ = child.kill();
            }
            child.take()
        };
        if let Some(mut child) = taken {
            let _ = child.wait(); // or the dead process stays in the process table
        }
    }
}

/// Kills a `Child` from another thread, so a read of a stalled program (an ffmpeg that stopped
/// writing) ends. Does nothing once the child is dropped. Never waits: called from the render
/// thread (a video `Player` dropped), it skips a process whose lock is held, since the holder only
/// takes a pipe, kills it, or asks whether it exited and then kills it (`kill_asked`).
#[derive(Clone)]
pub struct Killer(Weak<Process>);

impl Killer {
    pub fn kill(&self) {
        let Some(process) = self.0.upgrade() else { return };
        process.kill_asked.store(true, Ordering::SeqCst);
        let mut child = match process.child.try_lock() {
            Ok(child) => child,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        if let Some(child) = child.as_mut() {
            let _ = child.kill();
        }
    }

    /// Whether its child is gone (dropped).
    pub fn gone(&self) -> bool {
        self.0.strong_count() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Wait (at most 10 s, for a loaded machine) until `done` says yes; whether it did.
    fn within(done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// The variable that makes this test program a child for the tests below, and what it does.
    const AS_CHILD: &str = "FRAKTVLIZER_TEST_CHILD";

    /// Not a test: what the test program does when a test below starts it as a child (`AS_CHILD`).
    /// Run as an ordinary test it does nothing.
    #[test]
    fn a_child_for_the_tests() {
        use std::io::Write;
        let Ok(what) = std::env::var(AS_CHILD) else { return };
        let mut errors = std::io::stderr().lock();
        match what.as_str() {
            // far more than a pipe holds, so a parent that did not read it would stall the child
            "flood" => {
                for n in 0..200_000 {
                    let _ = writeln!(errors, "error {n}");
                }
                let _ = writeln!(errors, "the last word");
                drop(errors);
                std::process::exit(3);
            }
            // says something, then writes nothing for a minute, as a stalled ffmpeg
            "stall" => {
                let _ = writeln!(errors, "stalling");
                let _ = errors.flush();
                std::thread::sleep(Duration::from_secs(60));
                std::process::exit(0);
            }
            _ => {}
        }
    }

    /// This test program, started as a child that does `what`, its standard output piped.
    fn child(what: &str, keep: Keep) -> Child {
        let mut command = new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "program::child::tests::a_child_for_the_tests", "--nocapture", "--test-threads=1"])
            .env(AS_CHILD, what)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        Child::spawn(Program::Ffmpeg, &mut command, keep, "test child errors").unwrap()
    }

    #[test]
    fn a_child_that_floods_its_errors_never_stalls_and_its_last_lines_are_kept() {
        let mut flood = child("flood", Keep::Last(4));
        // read its output as a caller does; it would never end if the errors were not read
        let mut out = String::new();
        flood.take_stdout().unwrap().read_to_string(&mut out).unwrap();
        let (status, said) = flood.wait();
        assert_eq!(status.unwrap().code(), Some(3));
        assert_eq!(said.lines().collect::<Vec<_>>(), ["error 199997", "error 199998", "error 199999", "the last word"]);
    }

    #[test]
    fn a_stalled_child_is_ended_by_a_kill_from_another_thread_and_by_a_drop() {
        let stalled = child("stall", Keep::All);
        assert!(within(|| stalled.said().contains("stalling")), "said: {:?}", stalled.said());
        let mut stalled = stalled;
        let mut out = stalled.take_stdout().unwrap();
        let (killer, reading) = (stalled.killer(), Instant::now());
        let read = std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        std::thread::sleep(Duration::from_millis(50));
        killer.kill();
        // the read ends once the child is gone, long before its minute
        let _ = read.join().unwrap();
        assert!(reading.elapsed() < Duration::from_secs(30));
        let (status, said) = stalled.wait();
        assert!(!status.unwrap().success());
        assert!(said.contains("stalling"));
        assert!(killer.gone());
        killer.kill(); // a child gone is not killed again

        // dropped, it is killed and reaped: its output closes at once
        let mut dropped = child("stall", Keep::All);
        let mut out = dropped.take_stdout().unwrap();
        let dropping = Instant::now();
        drop(dropped);
        std::io::copy(&mut out, &mut std::io::sink()).unwrap();
        assert!(dropping.elapsed() < Duration::from_secs(30));
    }

    /// A kill from another thread never waits on the process's lock (the render thread dropping a
    /// video player while its thread reaps a decoder); the holder kills it instead.
    #[test]
    fn a_killer_never_waits_for_the_process_s_lock() {
        let stalled = child("stall", Keep::Nothing);
        let killer = stalled.killer();
        let held = crate::lock(&stalled.process.child);
        let killing = std::thread::spawn(move || killer.kill());
        let started = Instant::now();
        killing.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5), "the kill waited for the lock");
        drop(held);
        // asked while the lock was held, the wait kills it, long before its minute
        let waiting = Instant::now();
        let (status, said) = stalled.wait();
        assert!(!status.unwrap().success());
        assert!(waiting.elapsed() < Duration::from_secs(30));
        assert_eq!(said, "", "Nothing keeps nothing");
    }

    #[test]
    fn a_program_that_is_not_there_says_so_in_the_one_message() {
        let mut command = new("fraktvlizer-no-such-program");
        let not = Child::spawn(Program::Ffmpeg, &mut command, Keep::All, "none").err().unwrap();
        assert!(not.missing());
        assert_eq!(not.say("ffmpeg did not start"), missing(Program::Ffmpeg));
    }

    /// Errors are read to the end, however many, and the last ones kept for the message.
    #[test]
    fn errors_are_read_to_the_end_and_the_last_kept() {
        let printed: String = (0..20_000).map(|n| format!("error {n}\n")).collect();
        let said = Said::new(Keep::Last(8));
        said.read(printed.as_bytes());
        let kept = said.text_at_end(Duration::ZERO);
        assert_eq!(kept.lines().count(), 8);
        assert_eq!(kept.lines().last(), Some("error 19999"));
        let all = Said::new(Keep::All);
        all.read(printed.as_bytes());
        assert_eq!(all.text(), printed);
    }

    /// Only lines said since the last look come back, a line said again among them, and never more than is kept.
    #[test]
    fn what_was_said_since_counts_lines_said_again() {
        let said = Said::new(Keep::Last(2));
        let mut seen = 0;
        said.read("jpeg cut\njpeg cut\n".as_bytes());
        assert_eq!(said.since(&mut seen), "jpeg cut\njpeg cut\n");
        assert_eq!(said.since(&mut seen), "");
        said.read("jpeg cut\n".as_bytes());
        assert_eq!(said.since(&mut seen), "jpeg cut\n", "the same text again is new");
        said.read("a\nb\nc\n".as_bytes());
        assert_eq!(said.since(&mut seen), "b\nc\n");
    }
}
