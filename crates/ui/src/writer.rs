//! The settings folder's files (Jam's taste, the favourites, `settings.json`, the autosaves) written
//! on a thread of their own: `taste.json` is megabytes, fsynced, and changes on every Jam event, a
//! settings slider saves every frame of a drag, and an autosave serialized the whole show and
//! rotated its kept copies in the frame that controller inputs land in, which made frames wait on
//! the disk. Each write holds the whole file, so a newer write of a file replaces one still waiting.
//! A failure is told by the next frame (`App::tell_failed_writes`); quitting waits for the last.

use crate::App;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// Writes one file, on the writer's thread, so the serializing stays off the UI too.
type Job = Box<dyn FnOnce() -> std::io::Result<()> + Send>;

#[derive(Default)]
struct Queue {
    waiting: Vec<(PathBuf, Job)>,
    /// The writer is writing what it took from `waiting`.
    busy: bool,
    /// Writes that failed, by file, with why; taken by the UI each frame.
    failed: Vec<(PathBuf, String)>,
}

#[derive(Default)]
pub struct Writer {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    /// Whether the thread runs, started at the first write: tests make many apps that never write.
    started: OnceLock<bool>,
    /// Write nothing: a `cargo drive` run clicks through the app and must leave the user's
    /// settings, taste, favourites, mappings and autosaves as they were.
    off: bool,
}

impl Writer {
    /// A writer that drops every write.
    pub fn off() -> Self {
        Writer { off: true, ..Default::default() }
    }

    /// Write the text `text` makes to `file`, in place of a write of it still waiting.
    pub fn write(&self, file: PathBuf, text: impl FnOnce() -> serde_json::Result<String> + Send + 'static) {
        let to = file.clone();
        self.run(file, move || engine::write_whole(&to, &text()?));
    }

    /// Run `job`, which writes `file` its own way (the autosave writes aside and rotates), in place
    /// of a job for `file` still waiting.
    pub fn run(&self, file: PathBuf, job: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
        if self.off {
            return;
        }
        let started = *self.started.get_or_init(|| {
            let queue = self.queue.clone();
            std::thread::Builder::new().name("settings writer".into()).spawn(move || write_on(&queue)).is_ok()
        });
        let (lock, wake) = &*self.queue;
        let mut queue = engine::lock(lock);
        if !started {
            // no thread to be had: written here, late but not lost
            queue.failed.extend(write(file, Box::new(job)));
            return;
        }
        queue.waiting.retain(|(waiting, _)| *waiting != file);
        queue.waiting.push((file, Box::new(job)));
        wake.notify_all();
    }

    /// Wait until everything handed over is written (on quitting, and in tests).
    pub fn flush(&self) {
        if self.started.get() != Some(&true) {
            return;
        }
        let (lock, done) = &*self.queue;
        let mut queue = engine::lock(lock);
        while !queue.waiting.is_empty() || queue.busy {
            queue = done.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn failed(&self) -> Vec<(PathBuf, String)> {
        std::mem::take(&mut engine::lock(&self.queue.0).failed)
    }
}

fn write_on(queue: &(Mutex<Queue>, Condvar)) {
    let (lock, wake) = queue;
    loop {
        let jobs = {
            let mut queue = engine::lock(lock);
            while queue.waiting.is_empty() {
                queue = wake.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            queue.busy = true;
            std::mem::take(&mut queue.waiting)
        };
        let failed: Vec<(PathBuf, String)> = jobs.into_iter().filter_map(|(file, job)| write(file, job)).collect();
        let mut queue = engine::lock(lock);
        queue.failed.extend(failed);
        queue.busy = false;
        wake.notify_all();
    }
}

/// Run the job writing `file`; the file and why, if that failed.
fn write(file: PathBuf, job: Job) -> Option<(PathBuf, String)> {
    job().err().map(|problem| (file, problem.to_string()))
}

impl App {
    /// Say what the writer could not write since the last frame.
    pub(crate) fn tell_failed_writes(&mut self) {
        for unread in crate::files::take_unread() {
            self.say(Err(unread));
        }
        for (file, problem) in self.writer.failed() {
            let named = |name: &str| file.file_name().is_some_and(|file| Path::new(file) == Path::new(name));
            if named(crate::jam::profile::FILE) {
                // once: Jam writes on every event, and the status bar would show nothing else
                if !std::mem::replace(&mut self.jam.log_failed, true) {
                    self.say(Err(format!("Jam’s taste is not kept: could not write {}: {problem}", file.display())));
                }
            } else if named(crate::files::SETTINGS_FILE) {
                self.say(Err(format!("The setting holds for this session only: could not write {}: {problem}", file.display())));
            } else if file.file_name().is_some_and(|name| name.to_string_lossy().starts_with(crate::files::AUTOSAVE_PREFIX)) {
                // said at every failed try: the status bar would otherwise keep the time of the last good one
                self.say(Err(format!("Autosave failed: {problem}. Save with ⌘S to keep your changes.")));
            } else if named(crate::favourites::FILE) {
                self.say(Err(format!("The favourites hold for this session only: could not write {}: {problem}", file.display())));
            } else if named(crate::folders::FILE) {
                self.say(Err(format!("Your folders hold for this session only: could not write {}: {problem}", file.display())));
            } else {
                self.say(Err(format!("Could not write {}: {problem}", file.display())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_write_of_a_file_lands_and_a_failure_is_told() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-writer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let writer = Writer::default();
        for at in 0..50 {
            writer.write(dir.join("a.json"), move || Ok(format!("{at}")));
        }
        writer.write(dir.join("missing").join("b.json"), || Ok(String::new()));
        writer.flush();
        assert_eq!(std::fs::read_to_string(dir.join("a.json")).unwrap(), "49");
        let failed = writer.failed();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].0.ends_with("b.json"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
