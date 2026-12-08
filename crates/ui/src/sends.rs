//! Each screen's Send to, brought back at the next start (user, 2026-12-08: after a crash or a quit
//! the outputs started sent nowhere). Kept in the settings folder as it changes, since the output
//! setup file is written only by Save, and its record wins over the file while it names the same
//! setup file. Every screen still starts sent nowhere and is sent back once the output has listed
//! the displays: a screen sent to a display that is not there by its name stays nowhere, never
//! falling back to the display at its number, which may be the one the control window is on.
use crate::App;
use output::{Screen, SendTo, Setup};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "sent.json";

/// The screens' Send to as last kept, and the output setup file they belong to.
#[derive(Default, Serialize, Deserialize)]
struct Sends {
    setup: PathBuf,
    screens: Vec<SentTo>,
}

/// One screen's Send to: nowhere (`off`), a program (`send`), a display or a window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SentTo {
    off: bool,
    display: Option<usize>,
    display_name: Option<String>,
    send: Option<SendTo>,
}

impl SentTo {
    fn of(screen: &Screen) -> SentTo {
        SentTo { off: screen.off, display: screen.display, display_name: screen.display_name.clone(), send: screen.send.clone() }
    }

    /// Send `screen` back here, among the connected displays `names`.
    fn restore(&self, screen: &mut Screen, names: &[String]) {
        if self.off {
            return;
        }
        if let Some(send) = &self.send {
            (screen.off, screen.display, screen.display_name, screen.send) = (false, None, None, Some(send.clone()));
            return;
        }
        let Some(display) = self.display else {
            (screen.off, screen.display, screen.display_name, screen.send) = (false, None, None, None);
            return;
        };
        let named = |name: &String| self.display_name.as_ref() == Some(name);
        // a display of that name, the one at its number first when two share the name
        let found = names.get(display).filter(|name| named(name)).map(|_| display).or_else(|| names.iter().position(named));
        if let Some(found) = found {
            (screen.off, screen.display, screen.display_name, screen.send) = (false, Some(found), self.display_name.clone(), None);
        }
    }
}

/// At start, before every screen is set to nowhere: where each is to be sent back to, from the
/// settings folder's record while it is of `setup_path`, else as the setup file says.
pub(crate) fn to_restore(settings: Option<&Path>, setup_path: &Path, setup: &Setup) -> Vec<SentTo> {
    let kept: Sends = crate::files::read_setting(settings, FILE);
    if crate::files::same(&kept.setup, setup_path) { kept.screens } else { setup.screens.iter().map(SentTo::of).collect() }
}

impl App {
    /// Once the output has listed the displays, send every screen back where it was; from then on
    /// keep each change. Before the frame's edit, so the restore is no Output undo step.
    pub(crate) fn tend_sends(&mut self) {
        if let Some(restore) = &self.sends_restore {
            let names = self.output.as_ref().map(|output| output.borrow().display_names().to_vec()).unwrap_or_default();
            if names.is_empty() {
                return;
            }
            let mut setup = (**engine::lock(&self.setup)).clone();
            for (screen, sent) in setup.screens.iter_mut().zip(restore) {
                sent.restore(screen, &names);
            }
            *engine::lock(&self.setup) = std::sync::Arc::new(setup);
            self.sends_restore = None;
        }
        let now: Vec<SentTo> = engine::lock(&self.setup).screens.iter().map(SentTo::of).collect();
        // the first frame's sends are not written: screens kept nowhere at start (Settings › Screens
        // at start, a display not connected) would overwrite where they were sent last time
        let Some(kept) = &self.sends_kept else {
            self.sends_kept = Some(now);
            return;
        };
        if *kept == now {
            return;
        }
        if let Some(file) = self.settings.as_ref().map(|dir| dir.join(FILE)) {
            let sends =
                Sends { setup: std::path::absolute(&self.setup_path).unwrap_or_else(|_| self.setup_path.clone()), screens: now.clone() };
            self.writer.write(file, move || serde_json::to_string_pretty(&sends));
        }
        self.sends_kept = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(screen: impl FnOnce(&mut Screen)) -> SentTo {
        let mut kept = Screen::new("Kept");
        screen(&mut kept);
        SentTo::of(&kept)
    }

    fn restored(to: &SentTo, names: &[&str]) -> Screen {
        let mut screen = Screen { off: true, ..Screen::new("Screen") };
        to.restore(&mut screen, &names.iter().map(|name| name.to_string()).collect::<Vec<_>>());
        screen
    }

    #[test]
    fn a_screen_goes_back_to_its_display_by_name_and_stays_nowhere_without_it() {
        let projector = sent(|screen| (screen.display, screen.display_name) = (Some(1), Some("Projector".into())));
        let back = restored(&projector, &["Built-in", "LG", "Projector"]);
        assert_eq!((back.off, back.display), (false, Some(2)), "found by its name, the order having changed");
        assert!(restored(&projector, &["Built-in", "LG"]).off, "never the display at its number");
        let unnamed = sent(|screen| screen.display = Some(1));
        assert!(restored(&unnamed, &["Built-in", "LG"]).off, "no name, no telling which display it was");
    }

    #[test]
    fn windows_programs_and_nowhere_come_back_as_they_were() {
        let window = restored(&sent(|_| {}), &["Built-in"]);
        assert_eq!((window.off, window.display), (false, None));
        let program = restored(&sent(|screen| screen.send = Some(SendTo::new("NDI", (1920, 1080)))), &["Built-in"]);
        assert!(!program.off && program.send.is_some());
        assert!(restored(&sent(|screen| screen.off = true), &["Built-in"]).off);
    }
}
