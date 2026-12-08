//! The status bar's messages (`App::say`, `App::refuse`): the last one in the bar, and the session's
//! last `KEPT` behind a click on it, so an error a later message replaced can still be read.
use std::collections::VecDeque;
use std::path::PathBuf;

/// How many messages the list keeps.
const KEPT: usize = 50;
/// Seconds a message that is no failure stays in the bar.
pub const SHOWN_FOR: f64 = 10.0;
/// From this age in seconds a failure still in the bar says how old it is.
const AGE_FROM: f64 = 60.0;

/// What a message reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Something the app did.
    Done,
    /// The app declined what was asked, nothing broke ("Pick a clip first"): orange, gone after `SHOWN_FOR`, kept out of crash.log.
    Refused,
    /// Something went wrong: red, and it stays in the bar until the next message.
    Failed,
}

/// Where a click on a message or a status bar problem goes.
#[derive(Clone, PartialEq, Debug)]
pub enum Open {
    /// A folder in the system's file browser.
    Folder(PathBuf),
    /// The settings folder, which holds crash.log.
    SettingsFolder,
    Settings(crate::settings::Category),
    Workspace(crate::Workspace),
    MediaManager,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub kind: Kind,
    pub text: String,
    /// When it was said last, on `App::start`'s clock.
    pub at: f64,
    /// The same, as seconds since local midnight, for the list's times.
    pub clock: f32,
    /// How many times in a row it was said.
    pub times: u32,
    pub open: Option<Open>,
}

impl Message {
    /// The time of day it was said, as "22:14:05".
    pub fn time(&self) -> String {
        let seconds = self.clock as u32;
        format!("{:02}:{:02}:{:02}", seconds / 3600 % 24, seconds / 60 % 60, seconds % 60)
    }

    /// How old a failure still in the bar is, once that is worth saying ("42 min ago").
    pub fn age(&self, now: f64) -> Option<String> {
        let age = now - self.at;
        (self.kind == Kind::Failed && age >= AGE_FROM).then(|| {
            let minutes = (age / 60.0).floor();
            if minutes < 60.0 { format!("{minutes:.0} min ago") } else { format!("{:.0} h ago", (minutes / 60.0).floor()) }
        })
    }
}

#[derive(Default)]
pub struct Messages {
    /// Oldest first.
    list: VecDeque<Message>,
    /// Failures said since the list was last opened.
    unseen: usize,
    /// The list is open: its count stays until it closes, since the list hangs from the count in the bar.
    reading: bool,
}

impl Messages {
    /// A message said again right after itself counts up instead of filling the list.
    pub fn add(&mut self, kind: Kind, text: String, at: f64, clock: f32, open: Option<Open>) {
        match self.list.back_mut() {
            Some(last) if last.kind == kind && last.text == text => {
                (last.at, last.clock, last.open) = (at, clock, open);
                last.times += 1;
            }
            _ => {
                if kind == Kind::Failed {
                    self.unseen += 1;
                }
                self.list.push_back(Message { kind, text, at, clock, times: 1, open });
                if self.list.len() > KEPT {
                    self.list.pop_front();
                }
            }
        }
    }

    pub fn last(&self) -> Option<&Message> {
        self.list.back()
    }

    /// What the bar shows at `now`: the last message while it is a failure or new.
    pub fn shown(&self, now: f64) -> Option<&Message> {
        self.last().filter(|last| last.kind == Kind::Failed || now - last.at < SHOWN_FOR)
    }

    /// Failures said since the list was opened that the bar does not show now.
    pub fn unseen(&self, now: f64) -> usize {
        let showing = self.shown(now).is_some_and(|shown| shown.kind == Kind::Failed);
        self.unseen.saturating_sub(usize::from(showing))
    }

    /// Newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &Message> {
        self.list.iter().rev()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The list showed this frame.
    pub fn opened(&mut self) {
        self.reading = true;
    }

    /// The list did not show this frame: what was in it has been read.
    pub fn closed(&mut self) {
        if self.reading {
            (self.unseen, self.reading) = (0, false);
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.unseen = 0;
    }

    /// Keeps the last message in the bar a while longer if it still starts with `start`: a message
    /// that waits on something ("Importing …") stays until what it waits for is done.
    pub fn keep_up(&mut self, start: &str, at: f64) {
        if let Some(last) = self.list.back_mut().filter(|last| last.text.starts_with(start)) {
            last.at = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_outlives_the_message_after_it_in_the_list() {
        let mut messages = Messages::default();
        messages.add(Kind::Failed, "The replay buffer stopped".into(), 0.0, 0.0, None);
        assert_eq!(messages.unseen(1.0), 0, "the bar shows it");
        messages.add(Kind::Done, "Dice changed 12 values".into(), 2.0, 2.0, None);
        assert_eq!(messages.unseen(3.0), 1, "replaced in the bar, so counted");
        assert_eq!(messages.shown(20.0).map(|m| m.kind), None, "the Done fades");
        assert_eq!(messages.newest_first().map(|m| m.kind).collect::<Vec<_>>(), [Kind::Done, Kind::Failed]);
        messages.opened();
        assert_eq!(messages.unseen(3.0), 1, "kept while the list is open");
        messages.closed();
        assert_eq!(messages.unseen(3.0), 0);
    }

    #[test]
    fn a_refusal_fades_and_a_repeat_counts_up() {
        let mut messages = Messages::default();
        messages.add(Kind::Refused, "Pick a clip first".into(), 0.0, 0.0, None);
        messages.add(Kind::Refused, "Pick a clip first".into(), 1.0, 1.0, None);
        assert_eq!((messages.newest_first().count(), messages.last().unwrap().times), (1, 2));
        assert!(messages.shown(5.0).is_some() && messages.shown(12.0).is_none());
        assert_eq!(messages.unseen(0.0), 0, "a refusal is no error");
    }

    #[test]
    fn a_failure_says_its_age_after_a_minute() {
        let mut messages = Messages::default();
        messages.add(Kind::Failed, "Could not open".into(), 0.0, 22.0 * 3600.0 + 14.0 * 60.0 + 5.0, None);
        let last = messages.last().unwrap();
        assert_eq!((last.age(30.0), last.age(42.0 * 60.0 + 3.0), last.time()), (None, Some("42 min ago".into()), "22:14:05".into()));
    }
}
