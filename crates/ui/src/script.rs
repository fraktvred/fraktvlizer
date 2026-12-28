//! `--script <file>`: the running app driven by a file of commands, one a line, so an agent (or a person) can
//! click through a change and look at it without a hand on the mouse. A maintainer's tool, as `--dev` is: it
//! reaches the app only as input events and reads it only as the accessibility tree egui builds each frame,
//! the show as published and screenshots, so it needs nothing from the workspaces' code.
//!
//! ```text
//! # a comment
//! wait 30              frames (60 a second while scripted), or `wait 2s` of wall time
//! labels [text]        prints every labelled widget of the last frame (role, label, rect), those holding text
//! click <label> [@n]   clicks the widget labelled so: the exact label (any case) first, else one containing it;
//!                      @2 the second match. rclick and hover likewise; dclick double-clicks.
//! click-at <x> <y>     clicks a point of the window, in points (rclick-at, hover-at)
//! drag <label> [@n] <dx> <dy>  presses on the widget, moves by dx, dy points over 10 frames, lets go
//! key <combo>          e.g. `key Space`, `key cmd+Z`, `key shift+ArrowDown` (egui's key names; cmd is ⌘ on
//!                      macOS, Ctrl elsewhere); held only for one frame
//! drop <file>          drops a file from the desktop where the pointer is (`hover-at` first)
//! type <text>          types the text into whatever has the keyboard focus
//! shot <file.png>      saves the window as it is now
//! show <file.json>     writes the show as published, as Save writes it (with what plays): read it with
//!                      `cargo show-file dump`
//! timeout <seconds>    the run's hard cut-off (120 s by default): past it the app quits with code 2
//! quit                 quits (the run also quits two frames after its last line)
//! ```
//!
//! Each command is echoed with what it did. A label not found prints the labels that come nearest and quits
//! with code 1, so a broken script never stands waiting. The run is a screenshot run in every other way: no
//! screen is sent to a display and the benchmark is not offered.

use eframe::egui;
use engine::{SharedShow, lock};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// How many frames a drag moves over.
const DRAG_FRAMES: u32 = 10;
/// The run's cut-off unless the script sets one.
const TIMEOUT: Duration = Duration::from_secs(120);
/// How long a screenshot may take to come back.
const SHOT_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Left,
    Right,
    /// Two left clicks in a row.
    Double,
    /// No click, the pointer only.
    Hover,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Wait(u32),
    Sleep(Duration),
    Labels(Option<String>),
    Click(Button, String, usize),
    ClickAt(Button, egui::Pos2),
    Drag(String, usize, egui::Vec2),
    Key(egui::Modifiers, egui::Key),
    Type(String),
    Drop(PathBuf),
    Shot(PathBuf),
    Show(PathBuf),
    Timeout(Duration),
    Quit,
}

/// One labelled widget of the last frame.
#[derive(Clone, Debug)]
struct Seen {
    label: String,
    role: String,
    rect: egui::Rect,
}

/// What runs between commands.
#[derive(Debug)]
enum Doing {
    Nothing,
    Frames(u32),
    Until(Instant),
    /// Events to send, one batch a frame.
    Sending(Vec<Vec<egui::Event>>),
    /// A screenshot asked for, and when it was.
    Shooting(PathBuf, Instant),
}

/// A file as egui hands a drop over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

/// The screenshot's way back from egui's callback: 0 nothing yet, 1 saved, 2 failed.
type ShotDone = Arc<AtomicU8>;

pub struct Script {
    lines: Vec<(usize, Command)>,
    next: usize,
    doing: Doing,
    seen: Vec<Seen>,
    show: SharedShow,
    bpm: Arc<dyn Fn() -> f32 + Send + Sync>,
    started: Instant,
    timeout: Duration,
    /// A screenshot to ask for at the end of this pass, and whether it came back.
    shoot: Option<PathBuf>,
    shot: ShotDone,
    /// A file to drop in this frame.
    dropping: Option<PathBuf>,
    /// Frames since the last line ran out.
    ending: u32,
}

/// Reads a script, or says what is wrong with which line.
pub fn read(path: &std::path::Path) -> Result<Vec<(usize, Command)>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut lines = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let command = parse(line).map_err(|error| format!("{}:{}: {error}: {line}", path.display(), n + 1))?;
        lines.push((n + 1, command));
    }
    Ok(lines)
}

fn number<T: std::str::FromStr>(word: Option<&str>, what: &str) -> Result<T, String> {
    word.and_then(|word| word.parse().ok()).ok_or_else(|| format!("{what} wanted"))
}

/// A label and an optional `@n` at its end.
fn label_and_nth(rest: &str) -> Result<(String, usize), String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Err("a label wanted".into());
    }
    if let Some((label, nth)) = rest.rsplit_once(" @")
        && let Ok(nth) = nth.trim().parse::<usize>()
    {
        return Ok((label.trim().to_string(), nth.max(1)));
    }
    Ok((rest.to_string(), 1))
}

fn parse(line: &str) -> Result<Command, String> {
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    let mut words = rest.split_whitespace();
    let point = |words: &mut std::str::SplitWhitespace| -> Result<egui::Pos2, String> {
        Ok(egui::pos2(number(words.next(), "x")?, number(words.next(), "y")?))
    };
    let click = |button| -> Result<Command, String> {
        let (label, nth) = label_and_nth(rest)?;
        Ok(Command::Click(button, label, nth))
    };
    Ok(match word {
        "wait" => match rest.strip_suffix('s') {
            Some(seconds) => Command::Sleep(Duration::from_secs_f32(number(Some(seconds), "seconds")?)),
            None => Command::Wait(number(Some(rest), "frames")?),
        },
        "labels" => Command::Labels((!rest.is_empty()).then(|| rest.to_string())),
        "click" => click(Button::Left)?,
        "rclick" => click(Button::Right)?,
        "dclick" => click(Button::Double)?,
        "hover" => click(Button::Hover)?,
        "click-at" => Command::ClickAt(Button::Left, point(&mut words)?),
        "rclick-at" => Command::ClickAt(Button::Right, point(&mut words)?),
        "hover-at" => Command::ClickAt(Button::Hover, point(&mut words)?),
        "drag" => {
            // the last two words are the move, the rest the label
            let parts: Vec<&str> = rest.rsplitn(3, char::is_whitespace).collect();
            let [dy, dx, label] = parts[..] else { return Err("drag <label> [@n] <dx> <dy>".into()) };
            let (label, nth) = label_and_nth(label)?;
            Command::Drag(label, nth, egui::vec2(number(Some(dx), "dx")?, number(Some(dy), "dy")?))
        }
        "key" => {
            let mut modifiers = egui::Modifiers::NONE;
            let mut parts: Vec<&str> = rest.split('+').map(str::trim).collect();
            let key = parts.pop().filter(|key| !key.is_empty()).ok_or("a key wanted")?;
            for part in parts {
                match part.to_lowercase().as_str() {
                    "cmd" | "command" => {
                        modifiers.command = true;
                        if cfg!(target_os = "macos") {
                            modifiers.mac_cmd = true;
                        } else {
                            modifiers.ctrl = true;
                        }
                    }
                    "ctrl" => {
                        modifiers.ctrl = true;
                        modifiers.command |= !cfg!(target_os = "macos");
                    }
                    "shift" => modifiers.shift = true,
                    "alt" | "option" => modifiers.alt = true,
                    other => return Err(format!("no modifier {other}")),
                }
            }
            let key = egui::Key::from_name(key).ok_or_else(|| format!("no key named {key}"))?;
            Command::Key(modifiers, key)
        }
        "type" => Command::Type(rest.to_string()),
        "drop" => Command::Drop(PathBuf::from(rest)),
        "shot" => Command::Shot(PathBuf::from(if rest.is_empty() { "shot.png" } else { rest })),
        "show" => Command::Show(PathBuf::from(if rest.is_empty() { "show.json" } else { rest })),
        "timeout" => Command::Timeout(Duration::from_secs_f32(number(Some(rest), "seconds")?)),
        "quit" => Command::Quit,
        other => return Err(format!("no command {other}")),
    })
}

impl Script {
    pub fn new(lines: Vec<(usize, Command)>, show: SharedShow, bpm: Arc<dyn Fn() -> f32 + Send + Sync>) -> Script {
        Script {
            lines,
            next: 0,
            doing: Doing::Nothing,
            seen: Vec::new(),
            show,
            bpm,
            started: Instant::now(),
            timeout: TIMEOUT,
            shoot: None,
            shot: Arc::new(AtomicU8::new(0)),
            dropping: None,
            ending: 0,
        }
    }

    /// The `nth` widget labelled `label`: exact matches (any case) first, then those containing it.
    fn find(&self, label: &str, nth: usize) -> Result<egui::Rect, String> {
        let wanted = label.to_lowercase();
        let exact = self.seen.iter().filter(|seen| seen.label.to_lowercase() == wanted);
        let within = self.seen.iter().filter(|seen| seen.label.to_lowercase() != wanted && seen.label.to_lowercase().contains(&wanted));
        let found: Vec<&Seen> = exact.chain(within).collect();
        if let Some(seen) = found.get(nth - 1) {
            if found.len() > 1 {
                println!("    {} widgets match \"{label}\"; took number {nth}: {} {:?}", found.len(), seen.role, seen.label);
            }
            return Ok(seen.rect);
        }
        // the labels sharing most letters with it, to say what was meant
        let mut near: Vec<(usize, &Seen)> = self
            .seen
            .iter()
            .map(|seen| {
                let label = seen.label.to_lowercase();
                (label.split_whitespace().filter(|word| word.chars().count() > 2 && wanted.contains(word)).count(), seen)
            })
            .filter(|(shared, _)| *shared > 0)
            .collect();
        near.sort_by_key(|(shared, _)| std::cmp::Reverse(*shared));
        let near: Vec<String> = near.iter().take(8).map(|(_, seen)| format!("{:?}", seen.label)).collect();
        Err(format!(
            "no widget labelled \"{label}\"{} among {} labelled ones{}",
            if nth > 1 { format!(" (number {nth})") } else { String::new() },
            self.seen.len(),
            if near.is_empty() { String::new() } else { format!("; nearest: {}", near.join(", ")) }
        ))
    }

    /// Runs commands until one takes frames; quits on a failure.
    fn run(&mut self) {
        while matches!(self.doing, Doing::Nothing) {
            let Some((line, command)) = self.lines.get(self.next).cloned() else { return };
            self.next += 1;
            println!("{line:>4}  {command:?}");
            if let Err(error) = self.start(command) {
                println!("      failed: {error}");
                std::process::exit(1);
            }
        }
    }

    fn start(&mut self, command: Command) -> Result<(), String> {
        let pointer = |pos: egui::Pos2, button: egui::PointerButton, pressed: bool| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let clicks = |button: Button, at: egui::Pos2| -> Vec<Vec<egui::Event>> {
            let moved = vec![egui::Event::PointerMoved(at)];
            let press = |button| vec![pointer(at, button, true)];
            let release = |button| vec![pointer(at, button, false)];
            match button {
                Button::Hover => vec![moved],
                Button::Left => vec![moved, press(egui::PointerButton::Primary), release(egui::PointerButton::Primary)],
                Button::Right => vec![moved, press(egui::PointerButton::Secondary), release(egui::PointerButton::Secondary)],
                Button::Double => vec![
                    moved,
                    press(egui::PointerButton::Primary),
                    release(egui::PointerButton::Primary),
                    press(egui::PointerButton::Primary),
                    release(egui::PointerButton::Primary),
                ],
            }
        };
        match command {
            Command::Wait(frames) => self.doing = Doing::Frames(frames),
            Command::Sleep(time) => self.doing = Doing::Until(Instant::now() + time),
            Command::Labels(only) => {
                let only = only.map(|only| only.to_lowercase());
                for seen in self.seen.iter().filter(|seen| only.as_ref().is_none_or(|only| seen.label.to_lowercase().contains(only))) {
                    let r = seen.rect;
                    println!(
                        "      {:<14} {:?} at {:.0},{:.0} {:.0}×{:.0}",
                        seen.role,
                        seen.label,
                        r.min.x,
                        r.min.y,
                        r.width(),
                        r.height()
                    );
                }
            }
            Command::Click(button, label, nth) => {
                let at = self.find(&label, nth)?.center();
                println!("      at {:.0},{:.0}", at.x, at.y);
                self.doing = Doing::Sending(clicks(button, at));
            }
            Command::ClickAt(button, at) => self.doing = Doing::Sending(clicks(button, at)),
            Command::Drag(label, nth, by) => {
                let from = self.find(&label, nth)?.center();
                let mut frames = vec![vec![egui::Event::PointerMoved(from)], vec![pointer(from, egui::PointerButton::Primary, true)]];
                for step in 1..=DRAG_FRAMES {
                    frames.push(vec![egui::Event::PointerMoved(from + by * step as f32 / DRAG_FRAMES as f32)]);
                }
                frames.push(vec![pointer(from + by, egui::PointerButton::Primary, false)]);
                self.doing = Doing::Sending(frames);
            }
            Command::Key(modifiers, key) => {
                let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
                let mut press = vec![event(true)];
                // a typed character comes as text too, as a keyboard gives it
                let name = key.name();
                if name.chars().count() == 1 && !(modifiers.command || modifiers.ctrl || modifiers.alt) {
                    let text = if modifiers.shift { name.to_string() } else { name.to_lowercase() };
                    press.push(egui::Event::Text(text));
                } else if key == egui::Key::Space && modifiers.is_none() {
                    press.push(egui::Event::Text(" ".into()));
                }
                self.doing = Doing::Sending(vec![press, vec![event(false)]]);
            }
            Command::Type(text) => self.doing = Doing::Sending(vec![vec![egui::Event::Text(text)]]),
            Command::Drop(path) => self.dropping = Some(path),
            Command::Shot(path) => {
                self.shot.store(0, Ordering::SeqCst);
                self.shoot = Some(path.clone());
                self.doing = Doing::Shooting(path, Instant::now());
            }
            Command::Show(path) => {
                let show = lock(&self.show).clone();
                let json = serde_json::to_string_pretty(&engine::ShowFile { bpm: Some((self.bpm)()), ..engine::ShowFile::from(&*show) })
                    .map_err(|error| error.to_string())?;
                engine::write_whole(&path, &json).map_err(|error| format!("{}: {error}", path.display()))?;
                println!("      wrote {}", path.display());
            }
            Command::Timeout(time) => self.timeout = time,
            Command::Quit => std::process::exit(0),
        }
        Ok(())
    }
}

impl egui::Plugin for Script {
    fn debug_name(&self) -> &'static str {
        "script"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        ctx.request_repaint();
        if self.started.elapsed() > self.timeout {
            println!("      the run passed its cut-off of {:.0} s", self.timeout.as_secs_f32());
            std::process::exit(2);
        }
        match &mut self.doing {
            Doing::Frames(0) => self.doing = Doing::Nothing,
            Doing::Frames(left) => {
                *left -= 1;
                return;
            }
            Doing::Until(when) if Instant::now() >= *when => self.doing = Doing::Nothing,
            Doing::Until(_) => return,
            Doing::Sending(frames) => {
                // egui takes the modifiers held from the key events themselves
                input.events.extend(frames.remove(0));
                if frames.is_empty() {
                    self.doing = Doing::Nothing;
                }
                return;
            }
            Doing::Shooting(path, asked) => match self.shot.load(Ordering::SeqCst) {
                0 if asked.elapsed() < SHOT_WAIT => return,
                1 => {
                    println!("      saved {}", path.display());
                    self.doing = Doing::Nothing;
                }
                _ => {
                    println!("      failed: no screenshot of {}", path.display());
                    std::process::exit(1);
                }
            },
            Doing::Nothing => {}
        }
        if self.next >= self.lines.len() {
            self.ending += 1;
            if self.ending > 2 {
                std::process::exit(0);
            }
            return;
        }
        self.run();
        if let Some(path) = self.dropping.take() {
            input.dropped_files.push(Arc::new(Dropped(path)));
        }
        // a command that sends events starts in this frame
        if let Doing::Sending(_) = self.doing {
            self.input_hook(ctx, input);
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        if let Some(path) = self.shoot.take() {
            let done = self.shot.clone();
            ui.ctx().request_screenshot(move |image| {
                let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                let saved = engine::save_picture(&path, (image.size[0] as u32, image.size[1] as u32), &rgba);
                done.store(if saved.is_ok() { 1 } else { 2 }, Ordering::SeqCst);
            });
        }
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(update) = &output.platform_output.accesskit_update else { return };
        // a list scrolled past the window's edge still has nodes there; a click on them lands elsewhere
        let window = ctx.content_rect();
        self.seen.clear();
        for (_, node) in &update.nodes {
            let (Some(label), Some(bounds)) = (node.label().or_else(|| node.value()), node.bounds()) else { continue };
            if label.trim().is_empty() {
                continue;
            }
            let rect =
                egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32));
            if !window.contains(rect.center()) {
                continue;
            }
            self.seen.push(Seen { label: label.to_string(), role: format!("{:?}", node.role()), rect });
        }
        // top to bottom, left to right, as a page is read
        self.seen
            .sort_by(|a, b| (a.rect.min.y, a.rect.min.x).partial_cmp(&(b.rect.min.y, b.rect.min.x)).unwrap_or(std::cmp::Ordering::Equal));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_s_lines_read_as_commands() {
        assert_eq!(parse("wait 30"), Ok(Command::Wait(30)));
        assert_eq!(parse("wait 1.5s"), Ok(Command::Sleep(Duration::from_secs_f32(1.5))));
        assert_eq!(parse("click Save as…"), Ok(Command::Click(Button::Left, "Save as…".into(), 1)));
        assert_eq!(parse("rclick Layer 1 @2"), Ok(Command::Click(Button::Right, "Layer 1".into(), 2)));
        assert_eq!(parse("drag Opacity -40 0"), Ok(Command::Drag("Opacity".into(), 1, egui::vec2(-40.0, 0.0))));
        assert_eq!(parse("drag Layer opacity @3 10 5"), Ok(Command::Drag("Layer opacity".into(), 3, egui::vec2(10.0, 5.0))));
        let Ok(Command::Key(modifiers, egui::Key::Z)) = parse("key cmd+shift+Z") else { panic!("a key") };
        assert!(modifiers.command && modifiers.shift);
        assert_eq!(parse("key Space"), Ok(Command::Key(egui::Modifiers::NONE, egui::Key::Space)));
        assert!(parse("key cmd+Nothing").is_err() && parse("frobnicate").is_err() && parse("wait").is_err());
        assert_eq!(parse("drop /a b/c.three.js"), Ok(Command::Drop("/a b/c.three.js".into())));
        assert_eq!(parse("type hello there"), Ok(Command::Type("hello there".into())));
    }
}
