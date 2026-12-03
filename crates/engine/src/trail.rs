//! What the app did last, kept in memory and written out with a crash, and warnings for problems
//! that are no crash. The crash log alone held only the panic: the render-thread crash of
//! 2026-11-17 needed "an output window resized, a configure lost its race" to be pinned down.
//! Any thread may note; a note is a short line, never one per frame.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Notes kept; the oldest go.
const KEPT: usize = 200;

/// The log grows to this, then starts again beside its last part (`<name>.old.log`).
const LOG_MOST: u64 = 1 << 20;

struct Trail {
    notes: VecDeque<String>,
    /// Build, system and GPU, for the head of every entry.
    about: Vec<String>,
    log: Option<PathBuf>,
}

static TRAIL: Mutex<Trail> = Mutex::new(Trail { notes: VecDeque::new(), about: Vec::new(), log: None });

fn stamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}.{:03}", now.as_secs(), now.subsec_millis())
}

fn thread() -> String {
    std::thread::current().name().unwrap_or("unnamed").to_string()
}

/// Remember that something happened.
pub fn note(text: impl AsRef<str>) {
    let line = format!("{} [{}] {}", stamp(), thread(), text.as_ref());
    let mut trail = crate::lock(&TRAIL);
    if trail.notes.len() == KEPT {
        trail.notes.pop_front();
    }
    trail.notes.push_back(line);
}

/// Something went wrong without a crash: noted, and written to the log at once.
pub fn warn(text: impl AsRef<str>) {
    note(format!("warning: {}", text.as_ref()));
    write(&format!("--- warning at {} [{}]\n{}\n", stamp(), thread(), text.as_ref()));
}

/// A warning worth the whole picture: written with the head and the notes before it, as a crash
/// is. 2026-11-22: the output froze for 101 s at a show and the bare warning said nothing of why.
pub fn warn_with_trail(text: impl AsRef<str>) {
    let recent = recent();
    note(format!("warning: {}", text.as_ref()));
    write(&format!(
        "--- warning at {} [{}]\n{}\n{}\nWhat the app did last, oldest first:\n{recent}\n\n",
        stamp(),
        thread(),
        head(),
        text.as_ref()
    ));
}

/// Where entries are written (the app's `crash.log`); none until set.
pub fn set_log(path: PathBuf) {
    crate::lock(&TRAIL).log = Some(path);
}

/// One line of what this run is (build, system, GPU); every entry starts with them.
pub fn about(line: impl Into<String>) {
    let line = line.into();
    note(&line);
    crate::lock(&TRAIL).about.push(line);
}

/// The head of an entry: the `about` lines.
pub fn head() -> String {
    crate::lock(&TRAIL).about.join("\n")
}

/// The notes, oldest first, one a line.
pub fn recent() -> String {
    // a panic while the trail is locked (in `note`) must still write its entry
    match TRAIL.try_lock() {
        Ok(trail) => trail.notes.iter().map(String::as_str).collect::<Vec<_>>().join("\n"),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().notes.iter().cloned().collect::<Vec<_>>().join("\n"),
        Err(std::sync::TryLockError::WouldBlock) => "(the trail was being written)".into(),
    }
}

/// Append `entry` to the log, moving a full log aside first.
pub fn write(entry: &str) {
    let Some(path) = TRAIL.try_lock().ok().and_then(|trail| trail.log.clone()) else {
        return;
    };
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LOG_MOST) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    let _ = log.and_then(|mut log| log.write_all(entry.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_keeps_the_last_notes_with_their_thread() {
        let name = std::thread::Builder::new().name("noting".into());
        name.spawn(|| (0..KEPT + 5).for_each(|n| note(format!("note {n}")))).unwrap().join().unwrap();
        let recent = recent();
        assert!(recent.contains(&format!("[noting] note {}", KEPT + 4)) && !recent.contains("] note 4\n"), "{recent}");
        assert!(recent.lines().count() <= KEPT);
    }

    /// Entries are appended to the log; a full log moves aside whole and a new one starts.
    #[test]
    fn a_full_crash_log_moves_aside_and_a_new_one_starts() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-trail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("crash.log");
        // other tests of this process may warn into it meanwhile: only what this one wrote is checked
        set_log(log.clone());
        write("first entry\n");
        write("second entry\n");
        let read = || std::fs::read_to_string(&log).unwrap();
        assert!(read().contains("first entry\nsecond entry\n"), "{}", read());
        std::fs::write(&log, vec![b'x'; LOG_MOST as usize + 1]).unwrap();
        write("after the move\n");
        assert!(read().contains("after the move") && !read().contains('x'), "a new log");
        assert_eq!(std::fs::metadata(log.with_extension("old.log")).unwrap().len(), LOG_MOST + 1, "the full one kept beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
