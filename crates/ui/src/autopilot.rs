//! Autopilot: Perform plays the set by itself on the musical phrase. In Jam
//! it picks a tile whose vibe fits the music (`autopilot/jam.rs`), in Classic it fires whole
//! columns by their energy (`autopilot/classic.rs`). The music is read by `control::Sections`
//! once a beat, whether Autopilot is on or not, so turning it on mid-track knows the section.
//!
//! Everything here is live state, never in the show file; its settings are this computer's
//! (`Prefs`, in `files::Settings`). Its changes skip the undo history (`Autopilot::landed`).
use crate::App;
use crate::jam::{Kind, Vibe};
use control::Section;
use engine::{Clip, Show};
use serde::{Deserialize, Serialize};

mod bar;
mod classic;
mod jam;
mod judge;
mod own;
mod run;
#[cfg(test)]
mod tests;

pub use bar::{BAR, length_row};
pub use classic::{Energies, playing_column};
pub use judge::Night;
pub use own::own_rows;
pub use run::Run;

/// A read of Autopilot's last night from Jam's log, set by its thread when done (None: no night).
type NightRead = std::sync::Arc<std::sync::OnceLock<Option<Night>>>;
/// Seconds before Settings › Autopilot reads the night again, so a page left open follows a night under way.
const NIGHT_AGAIN: f64 = 60.0;

/// The bars a phrase may last (Every); its mapped fader walks the powers of two in `FADER`.
pub const EVERY: std::ops::RangeInclusive<u32> = 1..=128;
/// The seconds a phrase may last when it is counted in time (user, 2026-12-18: 6, 24 or 25 bars, or seconds).
pub const EVERY_SECONDS: std::ops::RangeInclusive<u32> = 1..=600;
const FADER: std::ops::RangeInclusive<u32> = 4..=32;
/// Seconds after a hand action in Jam during which Autopilot never rerolls.
const HANDS_OFF: f64 = 4.0;

/// Autopilot's settings, this computer's (`files::Settings::autopilot`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// A phrase in bars, in Jam and in Classic, or in seconds where its seconds flag is set (kept
    /// beside the number, so settings files from before still load).
    pub every_jam: u32,
    pub every_classic: u32,
    pub seconds_jam: bool,
    pub seconds_classic: bool,
    /// A Breakdown waits for the bass to come back and lands the drop on it (section 7).
    pub catch_drops: bool,
    /// A drop caught strobes the output for `STROBE_BARS` from the bar its look lands on (user, 2026-12-07).
    pub strobe_drops: bool,
    /// Jam's Heat, Colour, Light and the layer's transition Time follow the music; moving one by hand
    /// turns its own off, and the Jam bar's From music puts it back.
    pub heat_from_music: bool,
    pub colour_from_music: bool,
    pub light_from_music: bool,
    pub time_from_music: bool,
    /// How Classic chooses the next column.
    pub order: Order,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            every_jam: 8,
            every_classic: 16,
            seconds_jam: false,
            seconds_classic: false,
            catch_drops: true,
            strobe_drops: true,
            heat_from_music: true,
            colour_from_music: true,
            light_from_music: true,
            time_from_music: true,
            order: Order::ByEnergy,
        }
    }
}

/// Classic's Order (Settings › Autopilot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    #[default]
    ByEnergy,
    LeftToRight,
    Shuffle,
}

impl Order {
    pub const ALL: [Order; 3] = [Order::ByEnergy, Order::LeftToRight, Order::Shuffle];

    pub fn name(self) -> &'static str {
        match self {
            Order::ByEnergy => "By energy",
            Order::LeftToRight => "In order",
            Order::Shuffle => "Shuffle",
        }
    }
}

/// A length in words: "8 bars", "1 bar", "25 s".
pub fn every_words((every, seconds): (u32, bool)) -> String {
    match (seconds, every) {
        (true, _) => format!("{every} s"),
        (false, 1) => "1 bar".into(),
        _ => format!("{every} bars"),
    }
}

/// The vibe a section of the music asks for; None for no input.
pub fn vibe_of(section: Section) -> Option<Vibe> {
    match section {
        Section::None => None,
        Section::Drop => Some(Vibe::Drop),
        Section::Build => Some(Vibe::Build),
        Section::Chill => Some(Vibe::Chill),
        Section::Breakdown => Some(Vibe::Breakdown),
    }
}

/// Why a Jam tile was not good enough to land (section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    Taste,
    TooClose,
    LightJump,
    Dark,
    Flicker,
    Jitter,
    Morph,
}

impl Fail {
    pub fn name(self) -> &'static str {
        match self {
            Fail::Taste => "taste",
            Fail::TooClose => "too close",
            Fail::LightJump => "light jump",
            Fail::Dark => "too dark",
            Fail::Flicker => "flicker",
            Fail::Jitter => "jitter",
            Fail::Morph => "bad through Morph",
        }
    }
}

/// A Jam tile planned to land.
#[derive(Clone, Debug, PartialEq)]
pub struct TilePlan {
    /// The round it is from, and its place there.
    pub seed: u64,
    pub tile: usize,
    /// The look as planned: what lands, whatever the tiles show by then.
    pub clip: Clip,
    pub label: String,
    pub kind: Kind,
    pub vibe: Vibe,
    /// The chance the draw gave it among the candidates.
    pub chance: f32,
    /// Its taste against the live look, 0..1, for the inspector.
    pub taste: f32,
    /// Planned from an earlier round of this phrase (step 3 of section 5): it no longer shows.
    pub older: bool,
    /// How it was chosen, for its `Auto` line.
    pub why: crate::jam::log::Why,
}

/// A Classic column planned to fire.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnPlan {
    pub column: usize,
    /// The deck it was planned in: another deck shown plans again.
    pub deck: usize,
    /// The energy (1..4) the music asked for, and the one the column has.
    pub wanted: u8,
    pub energy: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Planned {
    Tile(Box<TilePlan>),
    Column(ColumnPlan),
}

/// What lands next, made two bars before the phrase ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The beat it lands on: the phrase's last bar line, or the next bar for Next now and a caught drop.
    pub at: f64,
    pub section: Section,
    pub what: Planned,
    /// A caught drop (section 7).
    pub caught: bool,
}

/// What Jam's bar and slider values were when Autopilot last set them, to tell a hand change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hands {
    seed: u64,
    heat: f32,
    colour: f32,
    light: f32,
    locks: [bool; 4],
    focus: Option<Vibe>,
    votes: usize,
}

/// Autopilot's live state (`App::autopilot`).
#[derive(Default)]
pub struct Autopilot {
    /// On in Classic, on in Jam, each its own button (`App::autopilot_on`).
    pub on: [bool; 2],
    /// Each mode's phrase and plan.
    pub classic: Run,
    pub jam: Run,
    pub sections: control::Sections,
    /// The section the user said it is (the bar's section chip), in place of the reader's until a
    /// drop is caught or they put it back (user, 2026-11-24: the reader said Drop on 85% of the
    /// first show night's rounds). The log's `Music::section` stays the reader's, so each auto
    /// pick's line holds both.
    pub pinned: Option<Section>,
    /// The last whole beat fed to `sections`.
    fed: Option<i64>,
    /// Looks the user said no to (Skip, ↓, Back off Autopilot's own look), as `plain` clips: Autopilot
    /// plans none of them again while the app runs. Before 2026-11-24 a Skip held for its phrase
    /// alone and a Back for nothing, so a look turned down came back a phrase later.
    pub refused: Vec<Clip>,
    /// The look Autopilot landed last (`plain`), so a Back off it is told from a Back off a hand pick.
    landed_look: Option<Clip>,
    /// The sources Autopilot landed, with when (seconds on the app's clock), newest last: one played
    /// within `RECENT` is passed over while another passes (2026-11-23's night: 53 of 201 source
    /// changes went back to one of the last dozen picks, Tunnel bend and Tunnel in turn).
    pub played: Vec<(String, f64)>,
    /// The kinds of the last auto picks, newest last (no kind three times in a row).
    kinds: Vec<Kind>,
    /// The strobe burst a caught drop asked for (`Master::strobe_auto`).
    strobe_burst: Option<Burst>,
    /// What Autopilot set Heat, Colour, Light and the layer's transition Time to last, to tell a hand change.
    heat_set: Option<f32>,
    colour_set: Option<f32>,
    light_set: Option<f32>,
    /// While a climb out of the dark holds Light up for a plan whose Light the user took over: theirs to put back.
    light_was: Option<f32>,
    time_set: Option<(usize, f32)>,
    /// A Build's Heat, which climbs each phrase.
    build_heat: Option<f32>,
    /// An auto change reached the show this frame: the undo history takes it as its new start.
    pub landed: bool,
    /// The own Autopilots' counts, a layer's or group's each (`own.rs`).
    own: Vec<own::Timer>,
    /// Said once that Jam can't play the layer's clip.
    said_cannot: bool,
    hands: Option<Hands>,
    /// When the user last acted in Jam (seconds on the app's clock), and whether the pointer is over the tiles.
    hand_at: Option<f64>,
    pub pointer_on_tiles: bool,
    /// Classic: phrases counted, and each column's last firing (column, phrase, seconds).
    pub phrase: u64,
    pub fired: Vec<(usize, u64, f64)>,
    /// Classic with no input: where the walk up and down the energies is, and which way it goes.
    walk: (u8, bool),
    /// Classic: each clip's measured look, by clip.
    pub energies: Energies,
    /// The settings as last written, so a change is written once.
    prefs_seen: Option<Prefs>,
    /// Settings › Autopilot's last night: when it was asked for (seconds on the app's clock), the
    /// read under way on its thread, and the one before to show meanwhile.
    night: Option<(f64, NightRead, Option<Option<Night>>)>,
    /// Tests run on this beat clock, and the music is what they set (`Sections::force`).
    #[cfg(test)]
    pub clock: Option<f64>,
}

/// Beats in a bar.
pub fn bar() -> f64 {
    engine::beats_per_bar().max(1.0) as f64
}

/// The bar line at or before `beat`.
pub fn bar_line(beat: f64) -> f64 {
    (beat / bar()).floor() * bar()
}

impl Autopilot {
    /// The section Autopilot plays to: the user's pin, else the music reader's.
    pub fn section(&self) -> Section {
        self.pinned.unwrap_or_else(|| self.sections.section())
    }

    /// The section this frame, for the phrase loop: a drop caught ends a pin, since the music has
    /// clearly moved on, and the reader knows the drop.
    fn heard_now(&mut self) -> Section {
        if self.sections.caught() {
            self.pinned = None;
        }
        self.section()
    }

    /// Jam's run (`jam`) or Classic's.
    pub fn run(&self, jam: bool) -> &Run {
        if jam { &self.jam } else { &self.classic }
    }

    pub fn run_mut(&mut self, jam: bool) -> &mut Run {
        if jam { &mut self.jam } else { &mut self.classic }
    }
}

/// Bars between two of Autopilot's own looks at least, whatever asks for the next one (the end of
/// a drop, a drop caught, ↓): at the first show night (2026-11-22) the section reader flipping
/// Drop → Breakdown → Drop over a fill, and ↓ pressed three times, landed three looks in 4 s.
/// Next now (N, the bar's button) is the user's and lands at the next bar. A guess.
pub const SETTLE: u32 = 2;
/// Bars a caught drop strobes for. A guess.
const STROBE_BARS: f64 = 1.0;

/// A strobe burst on a drop: from and until which beat, and whether it has switched the strobe on.
#[derive(Clone, Copy, Debug)]
struct Burst {
    from: f64,
    until: f64,
    started: bool,
}

/// Seconds a source Autopilot landed is passed over for (`Autopilot::played`). A guess.
const RECENT: f64 = 600.0;
/// Looks `Autopilot::refused` remembers at most, the oldest let go first.
const REFUSED_MOST: usize = 64;

impl App {
    /// Whether Autopilot is on in the mode shown (Classic or Jam).
    pub(crate) fn autopilot_on(&self) -> bool {
        self.autopilot.on[self.jam.on as usize]
    }

    /// A phrase of Jam's (`jam`) or Classic's: how many, and whether they are seconds (else bars).
    pub(crate) fn autopilot_every(&self, jam: bool) -> (u32, bool) {
        let prefs = &self.prefs.autopilot;
        let (every, seconds) = if jam { (prefs.every_jam, prefs.seconds_jam) } else { (prefs.every_classic, prefs.seconds_classic) };
        let range = if seconds { EVERY_SECONDS } else { EVERY };
        (every.clamp(*range.start(), *range.end()), seconds)
    }

    /// A phrase of Jam's (`jam`) or Classic's, in beats. shortcut: seconds become beats at the tempo
    /// now, so a tempo change mid-phrase moves its end; count the phrase on the clock if that is ever off by much.
    pub(crate) fn autopilot_phrase(&self, jam: bool) -> f64 {
        let (every, seconds) = self.autopilot_every(jam);
        if seconds { every as f64 * engine::lock(&self.tempo).bpm as f64 / 60.0 } else { every as f64 * bar() }
    }

    /// A phrase in words: "8 bars", "1 bar", "25 s".
    pub(crate) fn autopilot_every_words(&self, jam: bool) -> String {
        every_words(self.autopilot_every(jam))
    }

    /// Feed the music reader each whole beat that passed. Runs whether Autopilot is on or not.
    /// In Auto tempo a caught drop's first beat becomes a bar's first, as a tap there does (user,
    /// 2026-11-17: a drop is where the bars of the rest of the track start); returns the beats the
    /// count went back by for that.
    fn autopilot_listen(&mut self, beat: f64) -> f64 {
        #[cfg(test)]
        if self.autopilot.clock.is_some() {
            return 0.0;
        }
        let whole = beat.floor() as i64;
        let ap = &mut self.autopilot;
        if let Some(fed) = ap.fed
            && whole > fed
        {
            let seconds = self.start.elapsed().as_secs_f64();
            let per_bar = bar().round().max(1.0) as i64;
            // a long stall (a tempo change backwards, a sleep) is not a run of empty beats
            for next in (fed + 1).max(whole - 4)..=whole {
                let (kick, heard, bass, level) =
                    (self.levels.take_kick(), self.levels.heard(), self.levels.take_bass(), self.levels.take_level());
                let caught = ap.sections.beat(seconds, kick, heard, bass, level, next.rem_euclid(per_bar) == 0);
                if !caught {
                    continue;
                }
                let mut tempo = engine::lock(&self.tempo);
                if tempo.auto {
                    let back = tempo.bar_on((next - control::CATCH_BEATS as i64) as f64);
                    // the beats left in this frame are fed on the next, counted the new way
                    ap.fed = Some(next - back as i64);
                    return back;
                }
            }
        }
        if ap.fed.is_none_or(|fed| whole > fed || whole < fed - 4) {
            ap.fed = Some(whole);
        }
        0.0
    }

    /// Once a frame, at its start: read the music, then plan or land. `beat` is now on the beat clock.
    pub(crate) fn autopilot_step(&mut self, show: &mut Show, beat: f64) {
        let beat = beat - self.autopilot_listen(beat);
        self.autopilot_strobe(show, beat);
        // Classic's energies are measured while its Autopilot is on or Perform shows the column heads
        if self.autopilot.on[0] || (!self.jam.on && self.workspace == crate::Workspace::Perform) {
            self.autopilot_measure(show);
        }
        if self.jam.on {
            self.jam.layer = show.layers.get(self.selected).map(|layer| layer.id);
        }
        // the bar, the keys, Settings and a hand on Heat, Light or Time change these: written once each
        if self.autopilot.prefs_seen.as_ref() != Some(&self.prefs.autopilot) {
            if self.autopilot.prefs_seen.is_some() {
                self.save_settings();
            }
            self.autopilot.prefs_seen = Some(self.prefs.autopilot.clone());
        }
        // clips', layers' and groups' own run whether the mode's Autopilot is on or not
        self.autopilot_own(show, beat);
        // Classic's and Jam's each play while on, whichever mode is shown (user, 2026-12-18)
        for jam in [false, true] {
            if !self.autopilot.on[jam as usize] {
                continue;
            }
            let layer = if jam {
                let Some(layer) = self.jam_last_layer(show) else {
                    // the layer Jam played on is gone: nothing to play on until Jam is shown again
                    self.autopilot_switch(true, show);
                    self.refuse("Jam autopilot off: the layer it played on is gone");
                    continue;
                };
                layer
            } else {
                0
            };
            if self.autopilot.run(jam).mode != Some(layer) {
                self.autopilot_unplan(jam, show);
                self.autopilot_restart_on_line(jam, beat);
                let run = self.autopilot.run_mut(jam);
                (run.mode, run.waiting) = (Some(layer), false);
                if jam {
                    self.autopilot.time_set = None;
                }
            }
            if jam {
                self.autopilot_jam(show, beat);
            } else {
                self.autopilot_classic(show, beat);
            }
        }
    }

    /// Whether Jam's Autopilot plays on its layer while Classic is shown: Classic's column fires and
    /// the own Autopilots leave that layer to it.
    pub(crate) fn jam_plays_unseen(&self) -> bool {
        self.autopilot.on[1] && !self.jam.on
    }

    /// A drop caught out of another section, whose look lands at `at`: strobe from there for
    /// `STROBE_BARS`. Not for a fill (the drop back before the look for its end landed).
    fn autopilot_strobe_on_drop(&mut self, jam: bool, was: Section, at: f64) {
        let ap = &mut self.autopilot;
        // a fill as Jam's run tells it (Classic's never does) strobes neither, while both run
        let fill = ap.run(jam).drop_ended || (ap.on[1] && ap.jam.drop_ended);
        if self.prefs.autopilot.strobe_drops && ap.sections.caught() && was != Section::Drop && !fill {
            ap.strobe_burst = Some(Burst { from: at, until: at + STROBE_BARS * bar(), started: false });
        }
    }

    /// Once a frame, before anything else of Autopilot's: start or end the burst. It ends at its last
    /// beat, with both Autopilots off or held, its setting off, or the STROBE chip clicked off.
    fn autopilot_strobe(&mut self, show: &mut Show, beat: f64) {
        let ap = &self.autopilot;
        let running = (ap.on[0] && !ap.classic.hold) || (ap.on[1] && !ap.jam.hold);
        let on = running && self.prefs.autopilot.strobe_drops;
        let Some(burst) = &mut self.autopilot.strobe_burst else { return };
        if !on || beat >= burst.until || (burst.started && !show.master.strobe_auto) {
            show.master.strobe_auto = false;
            self.autopilot.strobe_burst = None;
        } else if beat >= burst.from && !burst.started {
            burst.started = true;
            show.master.strobe_auto = true;
        }
    }

    /// Turn Autopilot on or off in the mode shown; it starts counting from the bar it is turned on in.
    pub(crate) fn autopilot_toggle(&mut self, show: &mut Show) {
        self.autopilot_switch(self.jam.on, show);
    }

    /// Turn Jam's Autopilot (`jam`) or Classic's on or off; it starts counting from the bar it is
    /// turned on in, and plays whichever mode is shown. Jam's switched on from Classic plays on the
    /// layer Jam showed last, else the one selected there.
    pub(crate) fn autopilot_switch(&mut self, jam: bool, show: &mut Show) {
        let name = if jam { "Jam autopilot" } else { "Autopilot" };
        let beat = self.beat_now();
        self.autopilot_unplan(jam, show);
        // the layer Jam showed last, else the one selected here
        if jam && !self.jam.on && !self.autopilot.on[1] && self.jam_last_layer(show).is_none() {
            self.jam.layer = show.layers.get(self.selected).map(|layer| layer.id);
        }
        let ap = &mut self.autopilot;
        ap.on[jam as usize] = !ap.on[jam as usize];
        let on = ap.on[jam as usize];
        self.autopilot_restart_on_line(jam, beat);
        let run = self.autopilot.run_mut(jam);
        (run.hold, run.waiting, run.stayed, run.streak, run.note, run.mode) = (false, false, 0, 0, None, None);
        self.jam_log(crate::jam::log::Event::Autopilot { on });
        let does = if jam {
            let layer = show.layers.get(self.jam_layer(show)).map_or(String::new(), |layer| format!(" on {}", layer.name));
            format!("picks a tile{layer}")
        } else {
            "fires a column".into()
        };
        self.say(Ok(if on { format!("{name} on: it {does} every {}", self.autopilot_every_words(jam)) } else { format!("{name} off") }));
    }

    /// The Autopilot button of Jam (`jam`) or Classic, lit while that one is on; the mode shown's carries ⇧A.
    pub(crate) fn autopilot_button(&self, ui: &mut eframe::egui::Ui, jam: bool) -> eframe::egui::Response {
        let (label, hint) = if jam { ("Jam autopilot", "autopilot-jam") } else { ("Autopilot", "autopilot") };
        let button = crate::widgets::Button::new(label).toggle(self.autopilot.on[jam as usize]);
        let button = if jam == self.jam.on { button.key("⇧A") } else { button };
        crate::info::Hint::hint(button.show(ui), ui, hint)
    }

    /// A mapped input or key on an Autopilot control: Every takes `value` (0..1 over `FADER`, in bars),
    /// the rest act on a press. N and H are built-in keys, so they do nothing while Autopilot is off.
    pub(crate) fn autopilot_control(&mut self, control: crate::controls::AutopilotControl, value: f32, show: &mut Show) {
        use crate::controls::AutopilotControl as C;
        match control {
            C::Every => {
                let (low, high) = (*FADER.start() as f32, *FADER.end() as f32);
                // the fader walks the powers of two, the lengths a phrase has
                let bars = 2f32.powf(low.log2() + value.clamp(0.0, 1.0) * (high.log2() - low.log2())).round() as u32;
                self.autopilot_set_every(bars.next_power_of_two().min(*FADER.end()), false);
            }
            _ if value <= 0.5 => {}
            C::Toggle => self.autopilot_toggle(show),
            // keys and mappings act on the mode shown (user, 2026-12-18); the chips reach the other
            C::Next => self.autopilot_next(self.jam.on, show, false),
            C::Skip => self.autopilot_skip(self.jam.on, show),
            C::Hold => self.autopilot_hold(self.jam.on, show),
            C::CatchDrops => self.prefs.autopilot.catch_drops = !self.prefs.autopilot.catch_drops,
        }
    }

    /// Hold Jam's (`jam`) or Classic's: nothing lands and the count stands still; letting go starts a new phrase.
    pub(crate) fn autopilot_hold(&mut self, jam: bool, show: &mut Show) {
        if !self.autopilot.on[jam as usize] {
            return;
        }
        let beat = self.beat_now();
        self.autopilot_unplan(jam, show);
        let run = self.autopilot.run_mut(jam);
        let held = run.bar_of(beat) + 1;
        run.hold = !run.hold;
        if run.hold {
            run.forget_phrase();
            run.held_bar = held;
            run.note = Some(format!("Held at bar {held}"));
        } else {
            run.note = None;
            self.autopilot_restart_on_line(jam, beat);
        }
    }

    /// Next now for Jam's (`jam`) or Classic's: plan at once and land on the next bar line; the phrase
    /// restarts there. With `settle` (a ↓ on the live look), never within `SETTLE` bars of its last look.
    pub(crate) fn autopilot_next(&mut self, jam: bool, show: &mut Show, settle: bool) {
        if !self.autopilot.on[jam as usize] {
            return;
        }
        let beat = self.beat_now();
        self.autopilot_unplan(jam, show);
        let run = self.autopilot.run_mut(jam);
        (run.hold, run.waiting) = (false, false);
        run.forget_phrase();
        let next = bar_line(beat) + bar();
        let at = if settle { run.settled(next) } else { next };
        if jam {
            self.autopilot_plan_tile(show, at, false);
        } else {
            self.autopilot_plan_column(show, at, false);
        }
        // nothing fit and it rerolled: the phrase loop plans soon, once the new tiles are measured
        // (2026-11-22: "nothing to play next" was said over a Reroll, and the look came a phrase later)
        let run = self.autopilot.run_mut(jam);
        if jam && run.plan.is_none() && run.rerolled {
            run.soon = true;
            return;
        }
        if run.plan.is_none() {
            let next = if jam { "Reroll for new tiles" } else { "fill another column on this deck" };
            self.say(Err(format!("Autopilot has nothing to play next: {next}")));
        }
    }

    /// Autopilot's last night in Jam, for Settings › Autopilot: None until the first read is done
    /// (on a thread: every part of the log takes a second or more), then the night, or Some(None)
    /// when Autopilot never played Jam here.
    pub(crate) fn autopilot_night(&mut self, ctx: &eframe::egui::Context) -> Option<Option<Night>> {
        let now = self.start.elapsed().as_secs_f64();
        let ap = &mut self.autopilot;
        let again = ap.night.as_ref().is_none_or(|(asked, read, _)| read.get().is_some() && now - asked > NIGHT_AGAIN);
        if again {
            let Some(dir) = self.settings.clone() else { return Some(None) };
            let shown = ap.night.as_ref().and_then(|(_, read, _)| read.get().cloned());
            let read = NightRead::default();
            let (into, ctx) = (read.clone(), ctx.clone());
            let started = std::thread::Builder::new().name("autopilot night".into()).spawn(move || {
                // a panic reads as no night, rather than "Reading…" for good
                let night = engine::worker::caught("autopilot night", || judge::last_night(&crate::jam::log::read(&dir))).flatten();
                let _ = into.set(night);
                ctx.request_repaint();
            });
            if started.is_err() {
                return Some(None);
            }
            ap.night = Some((now, read, shown));
        }
        let (_, read, shown) = ap.night.as_ref()?;
        read.get().cloned().or_else(|| shown.clone())
    }

    /// Say what section the music is in (None: read it from the music again). What was planned for
    /// the old one goes; the phrase counts on and plans for the new one.
    pub(crate) fn autopilot_pin(&mut self, pinned: Option<Section>, show: &mut Show) {
        if self.autopilot.pinned == pinned {
            return;
        }
        for jam in [false, true] {
            self.autopilot_unplan(jam, show);
            self.autopilot.run_mut(jam).forget_phrase();
        }
        self.autopilot.pinned = pinned;
        self.say(Ok(match pinned {
            Some(section) => format!("Autopilot plays to a {} until a drop is caught", section.name()),
            None => "Autopilot reads the section from the music again".into(),
        }));
    }

    /// Skip the planned tile (`jam`) or column: plan again without it.
    pub(crate) fn autopilot_skip(&mut self, jam: bool, show: &mut Show) {
        let Some(plan) = self.autopilot.run(jam).plan.clone() else { return };
        self.autopilot_unplan(jam, show);
        match &plan.what {
            Planned::Tile(tile) => {
                self.autopilot.refuse(&tile.clip);
                self.jam_log(crate::jam::log::Event::Skip { seed: tile.seed, tile: tile.tile });
                self.autopilot_plan_tile(show, plan.at, plan.caught);
                let learnt = if self.taste.profile.paused { "" } else { ": Jam offers less like it" };
                self.say(Ok(format!("Skipped tile {}{learnt}", tile.tile + 1)));
            }
            Planned::Column(column) => {
                self.autopilot.classic.skipped.push(column.column);
                self.autopilot_plan_column(show, plan.at, plan.caught);
            }
        }
    }

    /// The user played something by hand in Jam (`jam`: a tile, Back) or Classic (a column, a clip):
    /// that run's plan goes and its phrase starts again from that bar, so Autopilot never fights them.
    pub(crate) fn autopilot_hand(&mut self, jam: bool, show: &mut Show) {
        if !self.autopilot.on[jam as usize] {
            return;
        }
        let beat = self.beat_now();
        self.autopilot_unplan(jam, show);
        let run = self.autopilot.run_mut(jam);
        run.restart(beat);
        // a pick made while waiting for the drop is the user's drop
        (run.waiting, run.stayed, run.hold) = (false, 0, false);
        run.note = Some("Counting from yours".into());
    }

    /// Where Jam's (`jam`) or Classic's phrase starting at bar line `at` starts on the other run's line,
    /// so with lengths in step both land on the same bars (user, 2026-12-18: a look and a column a bar
    /// apart read as two changes), its line counted in the shorter length. After a landing (`soon` false)
    /// the phrase ends on the grid point nearest its own length, so it is half a step shorter or longer
    /// and may start ahead of the beat; a run starting (`soon`) ends on the first grid point at least
    /// `SETTLE` bars on, its first phrase shorter. `at` itself while the other is off, held or waiting, or a
    /// length is in seconds or not a whole multiple of the other (16 and 25 bars stay apart, else a
    /// phrase would be cut every time).
    pub(crate) fn autopilot_line(&self, jam: bool, at: f64, soon: bool) -> f64 {
        let other = self.autopilot.run(!jam);
        if !self.autopilot.on[!jam as usize] || other.hold || other.waiting {
            return at;
        }
        let prefs = &self.prefs.autopilot;
        let (classic, jams) = ((prefs.every_classic, prefs.seconds_classic), (prefs.every_jam, prefs.seconds_jam));
        if classic.1 || jams.1 {
            return at;
        }
        let (shorter, longer) = (classic.0.min(jams.0).max(1), classic.0.max(jams.0));
        if !longer.is_multiple_of(shorter) {
            return at;
        }
        // the phrase's end goes on the grid; its own length is a whole number of steps, so its start does too
        let (step, mine) = (shorter as f64 * bar(), if jam { jams.0 } else { classic.0 } as f64 * bar());
        let steps = |beat: f64| (beat - other.phrase_from) / step;
        let end = if soon { steps(at + SETTLE as f64 * bar()).ceil() } else { steps(at + mine).round() };
        other.phrase_from + end * step - mine
    }

    /// A new phrase for Jam's (`jam`) or Classic's from the bar `beat` is in, on the other's line.
    pub(crate) fn autopilot_restart_on_line(&mut self, jam: bool, beat: f64) {
        let from = self.autopilot_line(jam, bar_line(beat), true);
        let run = self.autopilot.run_mut(jam);
        run.restart(beat);
        run.phrase_from = from;
    }

    /// Before the inspector draws layer `selected`: the clip Jam autopilot plays there, to tell a hand edit
    /// by (`jam_clip_edited`). Only the inspector's edits count (user, 2026-12-18: a value or effect of its
    /// clip, never the layer's own settings or a mapped controller, which change it outside the inspector).
    pub(crate) fn jam_clip_edited_from(&self, show: &Show, selected: usize) -> Option<engine::Clip> {
        if !self.autopilot.on[1] || self.autopilot.jam.hold || self.jam_layer(show) != selected {
            return None;
        }
        let layer = show.layers.get(selected)?;
        let column = self.inspected_column(show, selected).filter(|column| layer.playing == Some(*column))?;
        layer.clips.get(column)?.clone()
    }

    /// After the inspector drew: a value or effect of Jam autopilot's clip changed by hand counts as a pick
    /// of the user's, so it plays a whole phrase before Autopilot's next look replaces it.
    pub(crate) fn jam_clip_edited(&mut self, before: Option<engine::Clip>, show: &mut Show, selected: usize) {
        let Some(before) = before else { return };
        let now = show.layers.get(selected).and_then(|layer| layer.clips.get(layer.playing?)?.as_ref());
        if now.is_some_and(|now| now.params != before.params || now.effects != before.effects || now.colours != before.colours) {
            self.autopilot_hand(true, show);
        }
    }

    /// The plan of Jam's run (`jam`) or Classic's goes, and with it whatever it queued.
    pub(crate) fn autopilot_unplan(&mut self, jam: bool, show: &mut Show) {
        let Some(plan) = self.autopilot.run_mut(jam).plan.take() else { return };
        match plan.what {
            Planned::Tile(tile) => {
                if self
                    .jam
                    .queued
                    .as_ref()
                    .is_some_and(|(at, queued, clip, ..)| *at == plan.at && *queued == tile.tile && *clip == tile.clip)
                {
                    self.jam.queued = None;
                }
                self.autopilot_light_back();
            }
            Planned::Column(column) => self.queued.retain(|queued| *queued != (plan.at, crate::clips::Fire::Column(column.column))),
        }
        let _ = show;
    }

    /// The column Autopilot plans to fire, in Classic.
    pub(crate) fn autopilot_column(&self) -> Option<usize> {
        match &self.autopilot.classic.plan {
            Some(Plan { what: Planned::Column(column), .. }) if !self.jam.on => Some(column.column),
            _ => None,
        }
    }

    /// The top bar's readout while Jam's (`jam`) or Classic's Autopilot is on: what comes when.
    pub(crate) fn autopilot_readout(&self, jam: bool, beat: f64) -> String {
        let run = self.autopilot.run(jam);
        if run.hold {
            return "held".into();
        }
        if run.waiting {
            return "waits".into();
        }
        match run.bars_left(beat) {
            Some(1) => "next bar".into(),
            Some(bars) => format!("{bars} bars"),
            None => {
                let left = (run.phrase_end(self.autopilot_phrase(jam)) - beat) / bar();
                format!("{} bars", left.ceil().max(1.0) as u32)
            }
        }
    }
}

/// The transition Time a section asks for, in beats (section 6); None leaves it.
pub fn time_for(section: Section) -> Option<f32> {
    let bar = bar() as f32;
    match section {
        Section::Drop => Some(1.0),
        Section::Build => Some(2.0 * bar),
        Section::Chill => Some(4.0),
        Section::Breakdown => Some(4.0 * bar),
        Section::None => None,
    }
}
