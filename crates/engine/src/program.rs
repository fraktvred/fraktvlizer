//! The other programs the app starts: ffmpeg (video, camera), claude (the Agent) and the system's
//! file browser. Every child process starts here; clippy's `disallowed-methods` (`clippy.toml`)
//! refuses `Command::new` anywhere else, so none can miss the rules:
//!
//! - a copy beside the app's own binary is used before the PATH, so a release that bundles ffmpeg
//!   plays every video with that one;
//! - no console window on Windows: the release build has no console of its own
//!   (`windows_subsystem`), so every console program would open one (user, 2026-11-14);
//! - Windows' npm install of Claude Code is only `claude.cmd`, a batch file no program can start
//!   without a shell, so `missing` says to install the native `claude.exe`.
//!
//! A program the app talks to while it runs (ffmpeg decoding, capturing or encoding, claude
//! answering) is a `Child` (`child.rs`): its errors read on a thread of its own, killed on drop,
//! and one message when it is missing. A run to its end that only needs the output may use
//! `Command::output` as it is.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

mod child;
pub use child::{Child, Keep, Killer, Unstarted};

/// The ffmpeg program Settings › ffmpeg program chose (`choose_ffmpeg`); None = beside the app, else the PATH.
static FFMPEG: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Start ffmpeg from `path` from now on; None = the copy beside the app, else the PATH's.
pub fn choose_ffmpeg(path: Option<PathBuf>) {
    *crate::lock(&FFMPEG) = path;
}

/// A program the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Ffmpeg,
    Claude,
    /// Downloads the people finder's model (`people::download`): part of macOS, Windows 10 and later, and
    /// nearly every Linux, so the app carries no HTTP client of its own.
    Curl,
    /// This program again, as an FFGL plugin's helper (`ffgl::HOST_FLAG`).
    Itself,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Program::Ffmpeg => "ffmpeg",
            Program::Claude => "claude",
            Program::Curl => "curl",
            Program::Itself => "fraktvlizer",
        }
    }

    fn version_flag(self) -> &'static str {
        match self {
            Program::Ffmpeg => "-version",
            Program::Claude | Program::Curl | Program::Itself => "--version",
        }
    }
}

/// A command for `program`, ready for its arguments: the copy beside the app if there is one,
/// else the one the PATH finds, started without a console window.
pub fn command(program: Program) -> Command {
    if program == Program::Ffmpeg
        && let Some(chosen) = crate::lock(&FFMPEG).clone()
    {
        return new(chosen);
    }
    if program == Program::Itself {
        return new(std::env::current_exe().unwrap_or_else(|_| program.name().into()));
    }
    let beside_app = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    new(located(program.name(), beside_app.as_deref()))
}

/// Whether `program` runs on this machine. It waits for the program: call it off the UI thread.
pub fn available(program: Program) -> bool {
    command(program)
        .arg(program.version_flag())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// What to tell the person when `program` could not be started because it was not found.
pub fn missing(program: Program) -> String {
    let path = std::env::var_os("PATH");
    match program {
        Program::Claude if cfg!(windows) && only_a_batch_file(program.name(), path.as_deref()) => {
            "Claude Code is installed through npm here (claude.cmd), which the app cannot start: install the native \
             Claude Code for Windows (claude.exe) and keep it on the PATH"
                .to_string()
        }
        Program::Claude => "The agent needs Claude Code installed, signed in and on the PATH (the `claude` program)".to_string(),
        Program::Ffmpeg => "This needs ffmpeg, which is neither beside the app nor on the PATH".to_string(),
        Program::Curl => "The download needs curl, which is not on the PATH".to_string(),
        Program::Itself => "The app could not start itself again to run a plugin".to_string(),
    }
}

/// Open `folder` in the system's file browser (Finder, Explorer, or whatever xdg-open picks).
pub fn reveal(folder: &Path) -> std::io::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    new(opener).arg(folder).spawn().map(drop)
}

/// The program to start for `name`: `name` beside the app in `beside_app` when that file exists,
/// else the bare name for the PATH to find.
fn located(name: &str, beside_app: Option<&Path>) -> OsString {
    beside_app
        .map(|dir| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .filter(|path| path.is_file())
        .map_or_else(|| name.into(), PathBuf::into_os_string)
}

/// Whether the folders of `path` (a PATH value) have `name.cmd`, the batch file npm installs on
/// Windows. Asked only after `name` itself was not found, so a `name.exe` there is not looked for.
fn only_a_batch_file(name: &str, path: Option<&OsStr>) -> bool {
    path.is_some_and(|path| std::env::split_paths(path).any(|dir| dir.join(format!("{name}.cmd")).is_file()))
}

/// Where Claude Code's installer, Homebrew and MacPorts put programs on a Mac. An app opened from
/// Finder or the Dock gets only `/usr/bin:/bin:/usr/sbin:/sbin`, so without these the Agent's
/// `claude` (and the `node` an npm install of it runs on) is not found.
const MAC_PROGRAM_FOLDERS: [&str; 4] = ["~/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// `path` (a PATH value) with each of `MAC_PROGRAM_FOLDERS` it lacks added at its end, so a
/// program the PATH already finds stays the one started.
fn widened(path: Option<&OsStr>, home: Option<&OsStr>) -> OsString {
    let mut folders: Vec<PathBuf> = path.map(|path| std::env::split_paths(path).collect()).unwrap_or_default();
    for folder in MAC_PROGRAM_FOLDERS {
        let folder = match (folder.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => Path::new(home).join(rest),
            (Some(_), None) => continue,
            (None, _) => PathBuf::from(folder),
        };
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    std::env::join_paths(folders).unwrap_or_else(|_| path.unwrap_or_default().to_os_string())
}

/// The one `Command::new` of the app.
#[allow(clippy::disallowed_methods)]
#[cfg_attr(not(windows), allow(unused_mut))]
fn new(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    // Command looks a bare name up on the PATH it is given, so this also finds `claude` itself
    if cfg!(target_os = "macos") {
        command.env("PATH", widened(std::env::var_os("PATH").as_deref(), std::env::var_os("HOME").as_deref()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty folder of this test's own.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-program-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_copy_beside_the_app_comes_before_the_path() {
        let dir = folder("beside");
        assert_eq!(located("ffmpeg", Some(&dir)), OsString::from("ffmpeg"));
        assert_eq!(located("ffmpeg", None), OsString::from("ffmpeg"));
        let bundled = dir.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&bundled, b"").unwrap();
        assert_eq!(located("ffmpeg", Some(&dir)), bundled.into_os_string());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_finder_path_is_widened_and_a_shell_path_keeps_its_order() {
        let finder = widened(Some(OsStr::new("/usr/bin:/bin")), Some(OsStr::new("/Users/vj")));
        assert_eq!(finder, OsString::from("/usr/bin:/bin:/Users/vj/.local/bin:/opt/homebrew/bin:/usr/local/bin:/opt/local/bin"));
        let shell = widened(Some(OsStr::new("/opt/homebrew/bin:/usr/bin")), None);
        assert_eq!(shell, OsString::from("/opt/homebrew/bin:/usr/bin:/usr/local/bin:/opt/local/bin"));
    }

    #[test]
    fn an_npm_batch_file_on_the_path_is_found() {
        let (npm, other) = (folder("npm"), folder("other"));
        let path = std::env::join_paths([&other, &npm]).unwrap();
        assert!(!only_a_batch_file("claude", Some(&path)));
        std::fs::write(npm.join("claude.cmd"), b"").unwrap();
        assert!(only_a_batch_file("claude", Some(&path)));
        assert!(!only_a_batch_file("claude", None));
        let _ = std::fs::remove_dir_all(&npm);
        let _ = std::fs::remove_dir_all(&other);
    }
}
