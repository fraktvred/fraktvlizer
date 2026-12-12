//! Jam's log: one line per thing done in Jam, in `jam-log.jsonl` in the settings folder, for the
//! taste profile to learn from and to be rebuilt from. A round's
//! line holds the eight tiles; the lines after it name the round by its seed. Every look is kept
//! whole beside its features, so the features can be worked out again after `features` changes
//! (the first evening's lines, 2026-11-16, have the features alone). It stays on this computer:
//! nothing is sent anywhere.

use super::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "jam-log.jsonl";
/// The one name a roll-over had before 2026-11-17, which each roll-over overwrote; read as the
/// oldest part, since it is `jam-log.<n>.jsonl` with n 1.
#[cfg(test)]
pub const OLD: &str = "jam-log.1.jsonl";
/// The log rolls over to a part of its own past this size.
const CAP: u64 = 20 << 20;
/// Rolled parts are gzipped (`pack`): a 20 MB part of the first show night came to 1.4 MB, the
/// tiles' whole looks repeating the same names. Every part is kept (user, 2026-11-22: no cap).
const GZ: &str = ".gz";

/// The name of a part rolled over at `at` (Unix milliseconds), so the parts sort oldest first.
fn part_name(at: u64) -> String {
    format!("jam-log.{at}.jsonl")
}

/// The number in a rolled part's name, `jam-log.<n>.jsonl` or gzipped `jam-log.<n>.jsonl.gz`;
/// None for any other file.
pub fn part(name: &str) -> Option<u64> {
    name.strip_suffix(GZ).unwrap_or(name).strip_prefix("jam-log.")?.strip_suffix(".jsonl")?.parse().ok()
}

/// The names of the parts rolled over in `dir`, oldest first. A part both plain and gzipped (a
/// `pack` under way) is named once, gzipped: that file is whole once it has its name.
pub fn parts(dir: &Path) -> Vec<String> {
    let mut parts: Vec<(u64, bool, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some((part(&name)?, !name.ends_with(GZ), name))
        })
        .collect();
    parts.sort();
    parts.dedup_by_key(|(at, ..)| *at);
    parts.into_iter().map(|(.., name)| name).collect()
}

/// A part's name without its `.gz`: what it is carried to another computer as.
pub fn plain(name: &str) -> &str {
    name.strip_suffix(GZ).unwrap_or(name)
}

/// The lines of the log file or part `name` in `dir`, unzipped. A plain part gone meanwhile is
/// read gzipped, as a `pack` running beside leaves it.
pub fn text(dir: &Path, name: &str) -> Option<String> {
    use std::io::Read;
    let unzipped = |name: &str| {
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join(name)).ok()?).read_to_string(&mut text).ok()?;
        Some(text)
    };
    if name.ends_with(GZ) {
        return unzipped(name);
    }
    std::fs::read_to_string(dir.join(name)).ok().or_else(|| part(name).and_then(|_| unzipped(&format!("{name}{GZ}"))))
}

/// Gzip the plain parts in `dir` on a thread of its own: a part takes about a second. One runs at a time.
pub fn pack_in_background(dir: &Path) {
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let dir = dir.to_path_buf();
    let started = std::thread::Builder::new().name("log pack".into()).spawn(move || {
        if let Err(problem) = pack(&dir) {
            engine::trail::warn(format!("Jam's log could not be packed: {problem}"));
        }
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
    if started.is_err() {
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

fn pack(dir: &Path) -> std::io::Result<()> {
    use std::io::Write;
    for name in parts(dir).into_iter().filter(|name| !name.ends_with(GZ)) {
        let (from, to, half) = (dir.join(&name), dir.join(format!("{name}{GZ}")), dir.join(format!("{name}{GZ}.part")));
        let mut zipped = flate2::write::GzEncoder::new(std::fs::File::create(&half)?, flate2::Compression::default());
        zipped.write_all(&std::fs::read(&from)?)?;
        zipped.finish()?.sync_all()?;
        // whole under its name before the plain part goes, so a reader always finds one of them
        std::fs::rename(&half, &to)?;
        std::fs::remove_file(&from)?;
    }
    Ok(())
}

/// A tile as the log keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub kind: String,
    pub vibe: String,
    pub label: String,
    pub features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Clip>,
    /// What the tile looked like, `engine::Look::measures` in order, where it was measured before
    /// the round was written (lines before 2026-11-17 have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Vec<f32>>,
    /// What the tile showed, `engine::Picture::values` in order, measured with `look` (lines
    /// before 2026-11-18's evening have none): what `jam::shape` learns from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Vec<f32>>,
    /// In a steered round (`tiles::steer`), the other draw of this tile, which steering passed
    /// over, and the chance the tile shown had: what judging steering itself needs, beside the
    /// choices made among the tiles shown. None for a tile held, dropped on or redrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passed: Option<Clip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chance: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The app started, written before its first line: the taste profile forgets the rounds,
    /// votes, last pick and pace of the run before, as the live one does on starting (seeds begin
    /// again at each start). Lines from before 2026-11-16's evening have none.
    Start,
    /// Settings › Learn from Jam turned off (`on` false) or on again: while off, the profile
    /// learns from nothing but these lines, for a guest at the laptop.
    Learning {
        on: bool,
    },
    /// Settings › Jam › House taste turned off (`on` false) or on again: whether what a look shows
    /// is liked starting from the house taste (`jam::shape::SHAPE`) or from the user's picks alone.
    /// Lines from before 2026-11-18's evening have none: it was on.
    House {
        on: bool,
    },
    /// Settings › Taste profile › Forget: the profile starts again from the favourites marked by
    /// then (`Learner::forgot`); the log and the favourites stay.
    Forget,
    /// Settings › Jam › Unlearn on one lesson: `feature` taken out of every choice remembered
    /// (`Profile::unlearn`); later choices may teach it again.
    Unlearn {
        feature: String,
    },
    /// The eight tiles on offer, written before the first thing done with them, and again if a
    /// slider, a lock or the look under them changed them since.
    Round {
        seed: u64,
        heat: f32,
        colour: f32,
        light: f32,
        focus: Option<String>,
        locks: [bool; 4],
        /// The generator of the look the tiles start from, and the look itself.
        base: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look: Option<Box<Clip>>,
        tiles: Vec<Tile>,
        /// Some for a round the profile chose (`tiles::steer`): the milliseconds it waited for its
        /// tiles' looks, 0 since steering stopped going by them (2026-11-16, night).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        steered: Option<u64>,
        /// The music when the tiles were offered; lines from before 2026-11-16 have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        music: Option<Music>,
        /// The colour scheme Colour pulled towards (from 2026-11-17); empty, none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scheme: Vec<[f32; 3]>,
    },
    /// A look went live from round `seed`: tile 0..8, or 8 for the middle one (a drop on it, a
    /// favourite opened in Jam). Its features are its own, since a held or dropped-on tile is not the round's.
    Pick {
        seed: u64,
        tile: usize,
        label: String,
        features: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
    },
    /// A generator or an effect dragged from the browser onto tile `tile` of round `seed` (8 is
    /// the middle one, where it goes live and a `Pick` follows): what the user went and got by
    /// hand, as the features of adding it to the look that was there.
    Drop {
        seed: u64,
        tile: usize,
        label: String,
        features: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
    },
    /// A vote on tile `tile` of round `seed`, which uses the tile up no more than looking at it:
    /// `vote` is what the tile's vote is now, 1 (more like this), -1 (less) or 0 (taken back).
    Vote {
        seed: u64,
        tile: usize,
        vote: i8,
        label: String,
        features: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
    },
    /// The user says tile `tile` of round `seed`, offered as a `from`, feels like a `to`: of the
    /// generator and the effects of its look (`names`). The same tile again takes the one before back.
    Retag {
        seed: u64,
        tile: usize,
        from: String,
        to: String,
        names: Vec<String>,
    },
    /// Autopilot put tile `tile` of round `seed` live, written in
    /// place of a `Pick`: not the user's taste, so never a choice. `section` is the music it
    /// was planned for, `chance` the draw's among the candidates.
    Auto {
        seed: u64,
        tile: usize,
        label: String,
        features: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
        section: String,
        chance: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        music: Option<Music>,
        /// How it was chosen, from 2026-11-24's build on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<Why>,
    },
    /// Skip on the tile Autopilot had planned from round `seed`: a no to that tile.
    Skip {
        seed: u64,
        tile: usize,
    },
    /// Autopilot turned on or off.
    Autopilot {
        on: bool,
    },
    /// Autopilot rerolled round `seed` because every candidate failed: each candidate's tile and
    /// the checks it failed. Not the user's Reroll, so nothing learns from it.
    AutoReroll {
        seed: u64,
        failed: Vec<(usize, Vec<String>)>,
    },
    /// Steal took the colour scheme from the picture on the output. Nothing learns from it yet.
    Steal {
        scheme: Vec<[f32; 3]>,
    },
    /// ↑ / ↓ on the last pick, the user's or Autopilot's, while it is live (user, 2026-11-18: "good
    /// pick, I'd have picked that as well" or "bad pick"): `vote` 1, -1, or 0 taken back. `clip` is the live look.
    Rate {
        seed: u64,
        vote: i8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
    },
    /// Shift+↓ on the last pick: not ugly, wrong for the energy of `vibe` (the music's section, else
    /// the pick's tile's). None takes it back. Learnt for that vibe alone (`profile::in_vibe`).
    Misfit {
        seed: u64,
        vibe: Option<String>,
    },
    /// Keep, on the look that plays while round `seed` is on offer.
    Keep {
        seed: u64,
    },
    /// Back from round `seed` to the look and tiles of round `to`.
    Back {
        seed: u64,
        to: u64,
    },
    Forward {
        seed: u64,
        to: u64,
    },
    /// New tiles in place of round `seed`'s.
    Reroll {
        seed: u64,
    },
    /// A look became a favourite (`on`) or no longer one, from "Jam" or "Classic": the change of
    /// the pick behind it, where it is still that pick, and what the look carries (`traits`).
    Favourite {
        seed: u64,
        on: bool,
        from: String,
        change: Option<Vec<String>>,
        look: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
        /// The look its pick was made from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Box<Clip>>,
    },
    // What the user did beside Jam's tiles (`night.rs`, 2026-11-22), for tuning Jam and Autopilot
    // from a night: nothing learns from these yet. `autopilot` is whether it was on (in the mode
    // shown) when the hand reached in: a no to it that no Skip or Back says. Each is stamped when
    // the hand change began, so lines may come a little out of order.
    /// The live look of `layer` changed by hand (inspector, a controller, a key, undo, the Agent):
    /// `changes` in words ("Tunnel › Speed 0.40 → 0.20", "+ Bloom", "opacity 1.00 → 0.50"), `clip`
    /// the look after. A drag or a fader sweep is one line.
    Edit {
        layer: String,
        changes: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        autopilot: bool,
    },
    /// `layer` was set playing column `column` by hand (a slot, a column, a mapping), or stopped
    /// (None): how a look of Jam's or Autopilot's ended when no pick replaced it.
    Launch {
        layer: String,
        column: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<Box<Clip>>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        autopilot: bool,
    },
    /// A live control moved: Blackout, Strobe, Dark (1 on, 0 off), Master, Speed, Lights, Strobe
    /// rate (the value after), Deck (the deck shown).
    Live {
        control: String,
        value: f32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        autopilot: bool,
    },
    /// The music's section changed (`control::Sections`), whether or not anything was picked:
    /// the reader's thresholds can be checked against a whole night.
    Section {
        music: Music,
    },
    /// The app was quit, so the last look's time on screen is known.
    Quit,
}

impl Event {
    /// Whether the line moves the show as a Jam pick does, so `night.rs` doesn't take that frame's change for a hand's.
    fn moves_the_show(&self) -> bool {
        matches!(self, Event::Pick { .. } | Event::Auto { .. } | Event::Back { .. } | Event::Forward { .. } | Event::Drop { .. })
    }

    /// Whether the taste profile learns from the line; the others are only kept for tuning.
    fn teaches(&self) -> bool {
        !matches!(self, Event::Edit { .. } | Event::Launch { .. } | Event::Live { .. } | Event::Section { .. } | Event::Quit)
    }
}

/// Why Autopilot planned a look (2026-11-24): every number in `autopilot/jam.rs` is a guess to tune
/// from the log, and the `Auto` line held only the draw's chance, which read 1.0 for a lone
/// candidate and for a fallback alike, so nothing showed how near a pick came to any check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Why {
    /// "drawn" (the soft draw among the candidates that passed), "best" (the best of the phrase's
    /// rounds, failing only Taste or Too close) or "safe" (after two phrases with nothing landed).
    pub how: String,
    /// Candidates judged in the round it was planned from, and how many passed every check.
    pub pool: usize,
    pub passing: usize,
    /// Its rank's parts: the profile's steering score (0 while it doesn't steer), what its look shows
    /// against the live one's (`Shape`, 0 unmeasured), and ln of its vibe's share in the section.
    pub steer: f32,
    pub shape: f32,
    pub lean: f32,
    /// Its chance of beating the live look (the Taste check), and the checks it failed.
    pub taste: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fails: Vec<String>,
    /// Measured against the live look: its light minus the live light, the print distance (Too
    /// close), its flicker and jitter. None where either look was not measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<[f32; 4]>,
}

/// What was playing, for finding out whether taste follows the music: the tempo and the bands
/// averaged over a few seconds (`control::Levels::heard`), so all 0 means no input. Before gain
/// since 2026-11-17; after gain before that, where `heard` / `gain` is the level before gain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Music {
    pub bpm: f32,
    pub heard: [f32; 3],
    /// The input gain then (by hand or Auto's); None in lines from before it was logged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f32>,
    /// The section `control::Sections` read, and the numbers it read it from, for tuning its
    /// thresholds against a night (Autopilot, 2026-11-17 on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<Read>,
    /// The section the user pinned (Autopilot's bar), which Autopilot played to in place of
    /// `section`: hand picks under a pin count for it (`Profile::section_vibes`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<String>,
}

/// `control::Reading` as the log keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Read {
    pub kicks: u32,
    pub without: u32,
    pub rise: f32,
    pub bass: f32,
    /// `Reading::loud`; logs of 2026-11-17 before it held the bass's median instead.
    #[serde(alias = "median")]
    pub loud: f32,
}

/// A line of the log: when (Unix milliseconds) and what.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub at: u64,
    #[serde(flatten)]
    pub event: Event,
}

pub(super) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// Add a line to the log in `dir`, rolling the file over when it is full and packing the parts.
pub fn append(dir: &Path, line: &Line) -> std::io::Result<()> {
    if append_capped(dir, line, CAP)? {
        pack_in_background(dir);
    }
    Ok(())
}

/// `append` without packing; true when the file rolled over.
fn append_capped(dir: &Path, line: &Line, cap: u64) -> std::io::Result<bool> {
    use std::io::Write;
    let file = dir.join(FILE);
    let full = std::fs::metadata(&file).is_ok_and(|file| file.len() > cap);
    if full {
        // a part of its own per roll-over: one fixed name lost everything but the last evening
        let mut at = now();
        while dir.join(part_name(at)).exists() || dir.join(format!("{}{GZ}", part_name(at))).exists() {
            at += 1;
        }
        std::fs::rename(&file, dir.join(part_name(at)))?;
    }
    let mut text = serde_json::to_string(line)?;
    text.push('\n');
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes())?;
    Ok(full)
}

/// The whole log in `dir`, oldest first: the parts rolled over, then the current file; a line
/// that does not read is left out.
pub fn read(dir: &Path) -> Vec<Line> {
    let texts: Vec<String> = parts(dir).iter().map(String::as_str).chain([FILE]).map(|name| text(dir, name).unwrap_or_default()).collect();
    texts.iter().flat_map(|text| text.lines()).filter_map(|line| serde_json::from_str(line).ok()).collect()
}

impl App {
    /// Write `event` to the log and let the taste profile learn from it. Without a settings
    /// folder neither is kept beyond the session.
    pub(crate) fn jam_log(&mut self, event: Event) {
        self.jam_log_at(now(), event);
    }

    /// `jam_log` for a line stamped `at` (Unix milliseconds).
    pub(crate) fn jam_log_at(&mut self, at: u64, event: Event) {
        if !std::mem::replace(&mut self.jam.started, true) {
            self.jam_log(Event::Start);
        }
        self.jam.night.not_by_hand |= event.moves_the_show();
        let teaches = event.teaches();
        let line = Line { at, event };
        if teaches {
            self.taste.learn(&line);
            if let Some((_, since)) = &mut self.taste_remaking {
                since.push(line.clone());
            }
        }
        if let Ok(value) = serde_json::to_value(&line.event)
            && value["event"] != "round"
        {
            let label = value.get("label").and_then(|label| label.as_str()).map(|label| format!(": {label}"));
            engine::trail::note(format!("jam {}{}", value["event"].as_str().unwrap_or("?"), label.unwrap_or_default()));
        }
        // a script run (`cargo drive`) keeps the user's log as it was
        let Some(dir) = self.settings.clone().filter(|_| !self.scripted) else { return };
        // a round teaches nothing by itself, so the profile is as it was
        if teaches && !matches!(line.event, Event::Round { .. }) {
            self.keep_taste();
        }
        if let Err(problem) = append(&dir, &line)
            && !std::mem::replace(&mut self.jam.log_failed, true)
        {
            self.say(Err(format!("Jam’s taste is not kept: could not write {}: {problem}", dir.join(FILE).display())));
        }
    }

    /// Jam's taste from the settings folder. Where the file is missing or of another format it is
    /// made again from the log on a thread (over a second the window would not draw in); until
    /// `taste_remade` puts it in, Jam goes by the favourites alone.
    pub(crate) fn read_taste(&mut self) {
        self.taste_remaking = None;
        let dir = self.settings.clone();
        // parts left plain by a version before packing, or a quit while one was packed
        if let Some(dir) = &dir {
            pack_in_background(dir);
        }
        if let Some(kept) = dir.as_deref().and_then(profile::Learner::kept) {
            self.taste = kept;
            return;
        }
        self.taste = profile::Learner::rebuilt(&self.favourites, &[]);
        let Some(dir) = dir else { return };
        let (favourites, before, (send, made)) = (self.favourites.clone(), now(), std::sync::mpsc::channel());
        let started = std::thread::Builder::new().name("taste".into()).spawn(move || {
            let _ = send.send(profile::Learner::remade(&dir, &favourites, before));
        });
        match started {
            Ok(_) => self.taste_remaking = Some((made, Vec::new())),
            Err(_) => {
                let dir = self.settings.clone().unwrap_or_default();
                self.taste = profile::Learner::remade(&dir, &self.favourites, before);
                self.keep_taste();
            }
        }
    }

    /// Once a frame: the taste made again from the log, when its thread is done, with what was
    /// done in Jam meanwhile learnt on top. The round on offer stays as it is (`Jam::steered`,
    /// `Jam::homes`). A thread that died leaves the stand-in, unwritten, and the next start tries again.
    pub(crate) fn taste_remade(&mut self) {
        let Some(mut learner) = self.taste_remaking.as_ref().and_then(|(made, _)| made.try_recv().ok()) else { return };
        let (_, since) = self.taste_remaking.take().expect("checked above");
        for line in &since {
            learner.take(&self.favourites, line);
        }
        // Steer is no line of the log
        learner.profile.off = self.taste.profile.off;
        self.taste = learner;
        self.keep_taste();
    }

    /// Hand the taste profile to the writer (`writer.rs`): megabytes, so never written in the frame.
    pub(crate) fn keep_taste(&self) {
        let Some(dir) = &self.settings else { return };
        // not the stand-in: quitting now would leave it as a profile of this format, read as the taste from then on
        if self.taste_remaking.is_some() {
            return;
        }
        let profile = self.taste.profile.clone();
        // compact: the choices are thousands of short lists, four times the size laid out
        self.writer.write(dir.join(profile::FILE), move || serde_json::to_string(&profile));
    }

    /// Settings › Learn from Jam: off, the profile learns nothing until it is on again.
    pub(crate) fn jam_learning(&mut self, on: bool) {
        self.jam_log(Event::Learning { on });
    }

    /// Settings › House taste: whether what a look shows is liked starting from the house taste.
    pub(crate) fn jam_house(&mut self, on: bool) {
        self.jam_log(Event::House { on });
    }

    /// Settings › Taste profile › Forget: the profile starts again from the favourites; the log
    /// says so, so the profile made again from it forgets at the same place.
    pub(crate) fn jam_forget(&mut self) {
        self.jam_log(Event::Forget);
        let favourites = self.favourites.clone();
        self.taste.forgot(&favourites, now());
        self.keep_taste();
        self.say(Ok("Jam forgot your taste; it starts again from your favourites.".into()));
    }

    /// Settings › Jam › Unlearn: one lesson out of the profile, logged so the profile made again
    /// from the log unlearns it at the same place.
    pub(crate) fn jam_unlearn(&mut self, feature: &str) {
        self.jam_log(Event::Unlearn { feature: feature.into() });
        self.say(Ok(format!("Jam unlearnt \u{201c}{}\u{201d}.", super::words::said(feature))));
    }

    /// Write to the log that `label` was dragged onto tile `tile`, which made `after` of `before`.
    pub(crate) fn jam_dropped(&mut self, tile: usize, before: &Clip, after: &Clip, label: &str) {
        let features = features(before, after, None, None, self.jam.heat);
        let clip = Some(Box::new(after.clone()));
        self.jam_log(Event::Drop { seed: self.jam.seed, tile, label: label.into(), features, clip });
    }

    /// The music now, for a line of the log.
    pub(crate) fn music_now(&self) -> Music {
        let read = self.autopilot.sections.reading();
        Music {
            bpm: engine::lock(&self.tempo).bpm as f32,
            heard: self.levels.heard(),
            gain: Some(self.levels.gain()),
            section: Some(self.autopilot.sections.section().name().into()),
            read: Some(Read { kicks: read.kicks, without: read.without, rise: read.rise, bass: read.bass, loud: read.loud }),
            pinned: self.autopilot.pinned.map(|section| section.name().into()),
        }
    }

    /// The tiles on offer, written to the log as a round if they are not the round written last.
    pub(crate) fn jam_round(&mut self, show: &Show) -> Vec<Variant> {
        let (tiles, base) = (self.jam_tiles(show), self.jam_base(show));
        // in a steered round, each tile's other draw and the chance the one shown had
        let steered = self.jam.steered.as_ref().filter(|(seed, _)| *seed == self.jam.seed).map(|(_, chosen)| chosen.clone());
        let draws = steered.as_ref().map(|_| self.jam_draws(show));
        let passed = |at: usize| {
            let ([first, second], (second_shown, chance)) = (draws.as_ref()?, steered.as_ref()?.get(at)?);
            let (shown, passed) = if *second_shown { (second.get(at)?, first.get(at)?) } else { (first.get(at)?, second.get(at)?) };
            (shown.clip == tiles[at].clip).then(|| (passed.clip.clone(), *chance))
        };
        // what each tile looked like and showed, where the looks thread has measured it by now
        let looks: Vec<_> = {
            let previews = engine::lock(&self.preview);
            let measured = |clip: &Clip| {
                let look = previews.looks.iter().find(|(had, _)| had == clip).map(|(_, look)| look);
                let values = |values: &[(&str, f32)]| values.iter().map(|(_, value)| *value).collect::<Vec<f32>>();
                (look.map(|look| values(&look.measures())), look.map(|look| values(&look.picture.values())))
            };
            tiles.iter().map(|tile| measured(&tile.clip)).collect()
        };
        let jam = &self.jam;
        let round = Event::Round {
            seed: jam.seed,
            heat: jam.heat,
            colour: jam.colour,
            light: jam.light,
            focus: jam.focus.map(|vibe| vibe.name().into()),
            locks: jam.locks,
            base: base.generator.clone(),
            look: Some(Box::new(base.clone())),
            tiles: (tiles.iter().zip(looks).enumerate())
                .map(|(at, (tile, (look, picture)))| Tile {
                    kind: tile.kind.name().into(),
                    vibe: tile.vibe.name().into(),
                    label: tile.label.clone(),
                    features: features(&base, &tile.clip, Some(tile.kind), Some(tile.vibe), jam.heat),
                    clip: Some(tile.clip.clone()),
                    look,
                    picture,
                    passed: passed(at).map(|(clip, _)| clip),
                    chance: passed(at).map(|(_, chance)| chance),
                })
                .collect(),
            steered: steered.as_ref().map(|_| 0),
            music: None,
            scheme: jam.scheme.clone(),
        };
        // the music moves every frame, so it is left out of telling whether the round changed
        if self.jam.logged.as_ref() != Some(&round) {
            self.jam.logged = Some(round.clone());
            let mut round = round;
            if let Event::Round { music, .. } = &mut round {
                *music = Some(self.music_now());
            }
            self.jam_log(round);
        }
        tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_back_as_written_and_a_broken_one_is_left_out() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (look, bars) = (Clip::new("Tunnel"), Clip::new("Bars"));
        let changed = features(&look, &bars, Some(Kind::Source), Some(Vibe::Drop), 0.35);
        let tile = Tile {
            kind: "Source".into(),
            vibe: "Drop".into(),
            label: "Tunnel → Bars".into(),
            features: changed.clone(),
            clip: Some(bars.clone()),
            look: Some(vec![0.5; 8]),
            picture: Some(vec![0.25; 13]),
            passed: Some(Clip::new("Rings")),
            chance: Some(0.6),
        };
        let round = Event::Round {
            seed: 3,
            heat: 0.35,
            colour: 0.3,
            light: 0.0,
            focus: None,
            locks: [false; 4],
            base: "Tunnel".into(),
            look: Some(Box::new(look)),
            tiles: vec![tile],
            steered: None,
            music: Some(Music { bpm: 174.0, heard: [0.6, 0.3, 0.1], gain: Some(2.0), section: None, read: None, pinned: None }),
            scheme: Vec::new(),
        };
        let pick = Event::Pick { seed: 3, tile: 0, label: "Tunnel → Bars".into(), features: changed, clip: Some(Box::new(bars)) };
        let favourite =
            Event::Favourite { seed: 4, on: true, from: "Jam".into(), change: None, look: Vec::new(), clip: None, before: None };
        let lines = [Line { at: 1, event: round }, Line { at: 2, event: pick }, Line { at: 3, event: favourite }];
        append(&dir, &lines[0]).unwrap();
        std::fs::write(dir.join(FILE), std::fs::read_to_string(dir.join(FILE)).unwrap() + "{\"at\":1,\"event\":\"pi\n").unwrap();
        append(&dir, &lines[1]).unwrap();
        append(&dir, &lines[2]).unwrap();
        assert_eq!(read(&dir), lines);
        // a line of the first evening, with the features alone, still reads
        let old = r#"{"at":9,"event":"pick","seed":3,"tile":0,"label":"Dice","features":["kind:Shape"]}"#;
        assert!(matches!(serde_json::from_str::<Line>(old).unwrap().event, Event::Pick { clip: None, .. }));
        assert!(std::fs::read_to_string(dir.join(FILE)).unwrap().contains("\"event\":\"pick\",\"seed\":3"));
    }

    #[test]
    fn every_roll_over_keeps_its_lines() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-log-roll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // the fixed name of before is read as the oldest part
        let first = Line { at: 0, event: Event::Start };
        std::fs::write(dir.join(OLD), serde_json::to_string(&first).unwrap() + "\n").unwrap();
        let lines: Vec<Line> = (1..=5).map(|seed| Line { at: seed, event: Event::Reroll { seed } }).collect();
        // a cap of 1 byte rolls the file over before every line but the first
        for line in &lines {
            append_capped(&dir, line, 1).unwrap();
        }
        assert_eq!(parts(&dir).len(), 5, "{:?}", parts(&dir));
        assert_eq!(read(&dir), [vec![first], lines].concat());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parts_are_packed_and_read_as_they_were() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-jam-log-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lines: Vec<Line> = (1..=6).map(|seed| Line { at: seed, event: Event::Reroll { seed } }).collect();
        for line in &lines {
            append_capped(&dir, line, 1).unwrap();
        }
        pack(&dir).unwrap();
        assert!(parts(&dir).iter().all(|name| name.ends_with(GZ)), "{:?}", parts(&dir));
        assert_eq!(read(&dir), lines, "packed parts read as they were");
        // a plain part a reader listed before it was packed is still found
        let packed = &parts(&dir)[0];
        assert!(text(&dir, plain(packed)).is_some_and(|text| text.contains("\"seed\":1")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
