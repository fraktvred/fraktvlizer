//! The agent: a chat pane where the user says what they want and Claude makes it happen.
//!
//! Claude is reached through the Claude Code program (`claude -p`), which uses the login of the
//! person at the machine, so no API key is involved; like `ffmpeg` for video it must be installed
//! and on the PATH. Each request is one run of that program with no tools: it gets the app's whole
//! state as JSON (the same serde data the files hold, plus what is not saved: playing clips,
//! blackout, tempo) and answers with the parts it changed, whole. So everything the files can
//! express the agent can do, and serde is the check on what comes back.
//!
//! The answer is applied in the control window's frame like every other edit, so still only the UI
//! writes the show.
// shortcut: an answer replaces whole sections, so an edit the user makes by hand to the same section while the agent works is lost; move to
// small tool calls (an MCP server in the app) if that bites
use crate::App;
use crate::controls::{Mapping, Target};
use crate::icons::Icon;
use crate::info::{Hint, Info};
use crate::style::{CONTROL, DIM, FG, FILL, MUTE, RAISED, ROW, SLOT, body, focus, medium};
use crate::widgets::{Button, strip};
use control::{Source as Input, Tempo};
use eframe::egui::{self, RichText, Ui, Vec2};
use eframe::wgpu;
use engine::program::Program;
use engine::{Clip, EFFECTS, GENERATORS, Modulation, Node, OPERATORS, Param, Patch, SHADER, Shape, Show, Source};
use output::{Mask, Screen, Setup};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use engine::MAX_SIDE;

mod brief;
mod changes;
mod chat;
mod claude;
mod looks;
#[cfg(test)]
mod tests;

use brief::*;
use changes::*;
use claude::*;
use looks::*;

pub use changes::{apply, changes};
pub(crate) use chat::working_lamp;
pub use claude::{NodeReply, ask_node, node_ideas};
/// Every screen is a window, so a mistaken answer must not open dozens.
const MAX_SCREENS: usize = 8;
/// How many chat lines go along with a request as context.
const REMEMBERED: usize = 12;

/// What the agent is shown. The field names are also the fields of its `Reply`.
#[derive(Serialize)]
struct State<'a> {
    show: &'a Show,
    /// Per layer, the column playing; not part of the show's JSON.
    playing: Vec<Option<usize>>,
    blackout: bool,
    bpm: f64,
    setup: &'a Setup,
    test_pattern: bool,
    identify: bool,
    mappings: &'a [Mapping],
}

/// What the agent answers: the parts of `State` it changed, a line for the chat and what the
/// person might ask next.
#[derive(Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Reply {
    show: Option<Show>,
    playing: Option<Vec<Option<usize>>>,
    blackout: Option<bool>,
    bpm: Option<f64>,
    setup: Option<Setup>,
    test_pattern: Option<bool>,
    identify: Option<bool>,
    mappings: Option<Vec<Mapping>>,
    /// One short plain sentence for the chat: what you did, why you could not, or your question.
    say: String,
    /// Two to four next requests the person could send as they are, each under eight words.
    suggestions: Vec<String>,
}

impl Reply {
    /// An answer or a question: nothing to keep or discard.
    fn changes_nothing(&self) -> bool {
        self.show.is_none()
            && self.playing.is_none()
            && self.blackout.is_none()
            && self.bpm.is_none()
            && self.setup.is_none()
            && self.test_pattern.is_none()
            && self.identify.is_none()
            && self.mappings.is_none()
    }
}

/// What the shader editor's Ask bar hears back, by the number of the request it answers
/// (`patch::ShaderAsk`): an answer whose number is no longer awaited is dropped (Stop, another node).
pub enum NodeAnswer {
    /// A rewrite of the node's code.
    Reply(u64, Result<NodeReply, String>),
    /// The quick model's first suggestions. A failure is said nowhere: the bar just shows none.
    Ideas(u64, Result<Vec<String>, String>),
}

/// What the request's thread tells the pane, tagged with the request's number.
// one Done per request: its size does not matter
#[allow(clippy::large_enum_variant)]
pub enum Message {
    /// Where the program is: starting, thinking, writing so many kB.
    Status(String),
    Done(Result<Reply, String>),
}

/// Sends a `Message` to the pane and wakes it.
type Report = Arc<dyn Fn(Message) + Send + Sync>;

/// What the pane shows while an answer is due.
#[derive(Default)]
pub struct Progress {
    pub(crate) started: Option<Instant>,
    pub(crate) status: String,
}

/// The app's state as the agent sees and changes it.
#[derive(Clone, PartialEq)]
pub struct Snapshot {
    pub show: Show,
    pub setup: Setup,
    pub mappings: Vec<Mapping>,
    pub bpm: f64,
}

impl Snapshot {
    /// This state with `replies` applied in order, and the chat line of the last one.
    fn with(&self, replies: &[Reply]) -> (Snapshot, String) {
        let mut next = self.clone();
        let mut tempo = Tempo::default();
        tempo.bpm = self.bpm;
        let mut line = String::new();
        for reply in replies {
            line = apply(reply.clone(), &mut next.show, &mut next.setup, &mut next.mappings, &mut tempo);
        }
        next.bpm = tempo.bpm;
        (next, line)
    }
}

/// Replies waiting for Keep or Discard, as the state they would make.
pub struct Proposal {
    pub(crate) state: Snapshot,
    /// `changes` from the state now to `state`.
    pub(crate) changes: Vec<(String, String)>,
    /// New or changed clips with their place ("Base › 8"), listed in the pane like the browser's rows.
    pub(crate) clips: Vec<(String, Clip)>,
}

/// The chat pane's state.
pub struct Agent {
    pub open: bool,
    pub(crate) draft: String,
    /// The conversation: whether the line is the user's, and the line.
    pub log: Vec<(bool, String)>,
    /// Number of the request an answer is awaited for. "Stop" clears it, and messages for any
    /// other number are dropped.
    pub(crate) waiting: Option<u32>,
    /// Kills the awaited request's program (Stop, New chat, Keep or Discard during a look check).
    pub(crate) stop: Stop,
    pub(crate) sent: u32,
    /// Set when the pane opens, so the field takes the keys at once.
    pub(crate) focus: bool,
    pub(crate) progress: Progress,
    /// The last answer's next requests, shown as buttons; starters while the chat is empty.
    pub(crate) suggestions: Vec<String>,
    /// What the person pointed at (a clip, layer or column menu's Ask agent about this…); goes with the next request.
    pub(crate) about: Option<String>,
    /// Answers that change the app wait here, oldest first, until Keep or Discard (user, 2026-11-13: a
    /// change made mid-set must not reach the audience unseen). A new request builds on them.
    pub(crate) pending: Vec<Reply>,
    /// The app as it was when the first pending answer was asked for: what the answers changed is
    /// measured against it, so Keep takes only that and leaves the person's edits made meanwhile.
    pub(crate) base: Option<Snapshot>,
    pub(crate) proposal: Option<Proposal>,
    /// The awaited request is the look check of the answer before it (`check_looks`), so its
    /// answer gets no check of its own.
    pub(crate) checking: bool,
    /// After Keep, until the next request: the app as Keep made it and as it was before, so Undo
    /// takes back only what Keep changed.
    pub(crate) undo: Option<(Snapshot, Snapshot)>,
    pub(crate) messages: Receiver<(u32, Message)>,
    pub(crate) message: Sender<(u32, Message)>,
    /// Answers to Ask Agent on a shader node: the clip slot and node they are for.
    pub(crate) node_answers: Receiver<NodeAnswer>,
    pub(crate) node_answer: Sender<NodeAnswer>,
}

impl Default for Agent {
    fn default() -> Agent {
        let (message, messages) = channel();
        let (node_answer, node_answers) = channel();
        Agent {
            open: false,
            draft: String::new(),
            log: Vec::new(),
            waiting: None,
            stop: Stop::default(),
            sent: 0,
            focus: false,
            progress: Progress::default(),
            suggestions: Vec::new(),
            about: None,
            pending: Vec::new(),
            base: None,
            proposal: None,
            checking: false,
            undo: None,
            messages,
            message,
            node_answers,
            node_answer,
        }
    }
}
