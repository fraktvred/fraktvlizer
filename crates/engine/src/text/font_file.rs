//! Font files of the user's (`Text::font_file`): each is read on a thread of its own, as a file on a stalled network
//! drive must not stall the render thread, and kept for every engine of the app.
use ab_glyph::{Font as _, FontArc};
use std::collections::BTreeMap;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// How long after a file could not be read it is tried again, so one put back where it was is found.
const RETRY: Duration = Duration::from_secs(2);

/// What there is of a font file.
pub(crate) enum FontFile {
    Loading,
    Ready(FontArc),
    /// Gone, or no font.
    Failed,
}

#[derive(Default)]
struct Entry {
    font: Option<FontArc>,
    reading: Option<mpsc::Receiver<Result<FontArc, String>>>,
    failed: Option<Instant>,
}

// shortcut: a file replaced by another under the same name plays as the old one until the app restarts; compare its
// time on the disk (on the thread) if fonts are ever edited while the app runs
static FILES: Mutex<BTreeMap<String, Entry>> = Mutex::new(BTreeMap::new());

/// The font file at `path` as far as it is read; asking the first time starts reading it. Never waits.
pub(crate) fn font_file(path: &str) -> FontFile {
    let mut files = crate::lock(&FILES);
    let entry = files.entry(path.to_string()).or_default();
    if let Some(font) = &entry.font {
        return FontFile::Ready(font.clone());
    }
    match entry.reading.as_ref().map(mpsc::Receiver::try_recv) {
        Some(Ok(Ok(font))) => {
            (entry.font, entry.reading) = (Some(font.clone()), None);
            return FontFile::Ready(font);
        }
        Some(Ok(Err(why))) => {
            // once, not at every try
            if entry.failed.is_none() {
                crate::trail::note(format!("font file {path}: {why}"));
            }
            (entry.failed, entry.reading) = (Some(Instant::now()), None);
        }
        // its thread did not start, or died
        Some(Err(mpsc::TryRecvError::Disconnected)) => (entry.failed, entry.reading) = (Some(Instant::now()), None),
        Some(Err(mpsc::TryRecvError::Empty)) => {}
        None if entry.failed.is_none_or(|at| at.elapsed() > RETRY) => entry.reading = Some(read_in_background(path)),
        None => {}
    }
    if entry.failed.is_some() { FontFile::Failed } else { FontFile::Loading }
}

/// Whether the font file at `path` could not be read, so its text draws in a bundled font.
pub fn font_file_failed(path: &str) -> bool {
    matches!(font_file(path), FontFile::Failed)
}

fn read_in_background(path: &str) -> mpsc::Receiver<Result<FontArc, String>> {
    let (send, receive) = mpsc::channel();
    let path = path.to_string();
    // not started: the receiver hangs up, which reads as a failed file
    let _ = std::thread::Builder::new().name("font file".into()).spawn(move || {
        let _ = send.send(read(&path));
    });
    receive
}

fn read(path: &str) -> Result<FontArc, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let font = FontArc::try_from_vec(bytes).map_err(|_| "not a font file")?;
    // a line's height divides by this: 0 would make a texture without a size
    let height = font.height_unscaled();
    if height.is_finite() && height > 0.0 { Ok(font) } else { Err("a font without a height".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settled(path: &str) -> FontFile {
        let start = Instant::now();
        loop {
            match font_file(path) {
                FontFile::Loading if start.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(5)),
                state => return state,
            }
        }
    }

    #[test]
    fn a_font_file_is_read_and_one_that_is_none_fails_until_it_is_there() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-font-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        std::fs::write(path("mine.ttf"), crate::Font::Anton.bytes()).unwrap();
        assert!(matches!(settled(&path("mine.ttf")), FontFile::Ready(_)));
        std::fs::write(path("words.ttf"), "no font").unwrap();
        assert!(matches!(settled(&path("words.ttf")), FontFile::Failed));
        assert!(matches!(settled(&path("late.ttf")), FontFile::Failed));
        std::fs::write(path("late.ttf"), crate::Font::Anton.bytes()).unwrap();
        // past the wait before the next try
        crate::lock(&FILES).get_mut(&path("late.ttf")).unwrap().failed = Instant::now().checked_sub(RETRY * 2);
        let start = Instant::now();
        while !matches!(font_file(&path("late.ttf")), FontFile::Ready(_)) {
            assert!(start.elapsed() < Duration::from_secs(10), "put back, it is found");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
