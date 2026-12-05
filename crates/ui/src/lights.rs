//! The Lights tab (boards Main and Narrow): the rig
//! tree on the left (`tree`), the composition with every light drawn on it and the channel grid of a
//! universe in the middle (`canvas`, `grid`), the picked light on the right (`inspector`). Everything
//! here edits `Setup::rig`, so its undo steps are Output's (`OutputEditor::history`). Also the lights'
//! live controls, applied from mappings, keys and buttons; the sending is `output`'s.
//!
//! The canvas works as Output's, gesture for gesture: drag empty space to box select, ⇧ / ⌘ add,
//! drag a picked light to move the selection (snapping within `arrange::SNAP` to the slices' inputs,
//! the other lights and the composition's edges; Alt turns that off), arrows nudge, ↵ types the place,
//! Space-drag / two fingers pan, ⌘ scroll / pinch zoom, F fits, S snaps, ⌘D copies, ⌫ removes. A line
//! of lights acts like a pixel bar: a click picks the whole line, a double-click or ⌘-click one light,
//! and dragging that one alone takes it out of the line.
use crate::App;
use crate::controls::LightsControl;
use crate::info::{Hint, Info};
use crate::mapping::View;
use crate::style::*;
use crate::widgets::{Button, Value, reachable};
use eframe::egui::{self, Align2, Color32, Key, Modifiers, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};
use engine::Show;
use output::{Feature, Fixture, LightKind, Rig, Sample, Setup};

mod add;
mod aim;
mod bridge;
pub(crate) mod build;
mod canvas;
#[cfg(test)]
mod desk_tests;
mod features;
mod grid;
mod groups;
mod inspector;
mod own;
mod play;
mod sheet;
#[cfg(test)]
mod tests;
mod tree;

/// The Lights tab's own state: never saved. The rig itself is in the setup.
pub struct Rigging {
    /// What the sender last sent (`output::Sent`), for the grid and the lights drawn live.
    pub sent: output::SharedSent,
    /// What the network side did last (`control::Dmx`): its error turns the DMX lamp red.
    pub dmx: control::SharedDmxStatus,
    /// The live controls (`App::lights`, for Test limits) and the features mapped inputs hold, both
    /// shared with the "dmx" thread.
    pub live: output::SharedLightsLive,
    pub held: output::SharedHeld,
    /// The pads that are on, the reach and the masters, shared with the "dmx" thread (lights desk).
    pub pads: output::SharedPadsLive,
    /// Handed in each frame: the beat and tempo now, for playheads, starts and the strobe check.
    beat: f32,
    bpm: f32,
    /// Seconds since the app started (`App::start`), for the reach's flash.
    now: f64,
    /// The beat `App::lights_tend` saw last frame, to see the count go back.
    last_beat: f32,
    /// The show's `lights_on` is to be put back into `pads` (at start and after a show is loaded).
    pub restore_pads: bool,
    /// Each desk control's last input as pressed or not (`App::desk_control`), so a press acts once.
    desk_inputs: std::collections::HashMap<u16, bool>,
    /// Rig, Build or Play live (lights desk Decided 1).
    pub desk: Desk,
    /// The lights desk's own state in Build and Play live.
    pub(crate) building: build::Building,
    /// A group being renamed in the tree: its id and the name typed.
    renaming_group: Option<(u32, String)>,
    /// The feature the inspector shows under the Features list.
    feature: Option<Feature>,
    /// The rig's lights last frame (`App::lights_tend`).
    lights_seen: usize,
    /// The ready controller layout laid onto the mappings, if one is (handed in each frame), for Play
    /// live's pad grid.
    controller: Option<&'static str>,
    /// Map mode's spots this frame (the feature rows), drawn by `App::lighting`, which has the show.
    spots: Vec<(egui::Rect, crate::controls::Target)>,
    /// The bridge the inspector shows (the Bridge view) while no light is picked.
    pub bridge: Option<usize>,
    /// The light picked before the bridge, for Test's Flash picked.
    last_light: Option<usize>,
    /// When Full white was clicked once: a second click within `bridge::ARMED` sends it.
    armed: Option<f64>,
    /// DMX in's port (Control), handed in each frame: a universe sent there is refused.
    desk_port: Option<control::DeskPort>,
    /// This app turned Sync flash on (`output::SYNC_FLASH`), so `App::lights_tend` may end it.
    flashing: bool,
    /// The picked lights; the first is the one the inspector shows.
    pub picked: Vec<usize>,
    /// The universe the channel grid shows.
    pub universe: u16,
    pub view: View,
    pub snap: bool,
    /// The canvas shows outlines only, not the picture.
    pub outlines: bool,
    /// Draw group (D): a drag on the canvas draws a line, and the lights it crosses are picked in that
    /// order, for G to make a group of (board EasyRig).
    pub drawing: bool,
    /// The slices' inputs drawn on the canvas.
    pub slices: bool,
    /// Folded sections, by name (`mapping::section`).
    folded: Vec<&'static str>,
    /// Clashes in the grid's universe last frame, so a new one unfolds the grid.
    clashes_seen: usize,
    /// The grid's first fold was set by the window's width (`grid_height`).
    fold_checked: bool,
    drag: Option<Drag>,
    /// The picked light's place typed in (↵), in composition fractions.
    typing: Option<[f32; 2]>,
    /// Where the composition was drawn last frame, so a test can find a light on the canvas.
    pub drawn: Rect,
    /// Handed in each frame: the program monitor's texture and whether the keyboard overview is open.
    /// Handed back: the frame's last message for the status bar.
    monitor: Option<egui::TextureId>,
    keyboard: bool,
    said: Option<Result<String, String>>,
    /// Add lights, while its dialog is open.
    adding: Option<add::Adding>,
    /// The patch sheet dialog is open; the output setup's file name for its title.
    sheet_open: bool,
    setup_name: String,
}

impl Default for Rigging {
    fn default() -> Rigging {
        Rigging {
            sent: Default::default(),
            dmx: Default::default(),
            live: Default::default(),
            held: Default::default(),
            pads: Default::default(),
            restore_pads: true,
            beat: 0.0,
            bpm: 120.0,
            now: 0.0,
            last_beat: 0.0,
            desk_inputs: Default::default(),
            desk: Desk::Rig,
            building: Default::default(),
            renaming_group: None,
            feature: None,
            lights_seen: 0,
            controller: None,
            spots: Vec::new(),
            bridge: None,
            last_light: None,
            armed: None,
            desk_port: None,
            flashing: false,
            picked: Vec::new(),
            universe: 1,
            view: View::default(),
            snap: true,
            outlines: false,
            drawing: false,
            slices: false,
            folded: Vec::new(),
            clashes_seen: 0,
            fold_checked: false,
            drag: None,
            typing: None,
            drawn: Rect::NOTHING,
            monitor: None,
            keyboard: false,
            said: None,
            adding: None,
            sheet_open: false,
            setup_name: String::new(),
        }
    }
}

/// The Lights tab's views, in the order a venue is set up (lights desk Decided 1; Aim added by the user,
/// 2026-12-01): the rig, the movers aimed at spots, Build (presets, chases, moves), Play live (the pads).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Desk {
    #[default]
    Rig,
    Aim,
    Build,
    Play,
}

impl Desk {
    const ALL: [Desk; 4] = [Desk::Rig, Desk::Aim, Desk::Build, Desk::Play];
    const NAMES: [&'static str; 4] = ["Rig", "Aim", "Build", "Play live"];
}

/// A top-bar chip of the lights: a live control, Test limits, or features mapped inputs hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightsChip {
    Control(LightsControl),
    TestLimits,
    Test,
    SyncFlash,
    Held,
}

/// What a drag on the canvas moves. Each holds the rig as the drag began and works out the frame's
/// rig from it, so snapping never drifts and the whole drag is one undo step.
#[derive(Clone)]
enum Drag {
    /// The picked lights, led by `lead` (the place of the light grabbed).
    Lights {
        from: Rig,
        lead: [f32; 2],
    },
    /// An end (0 first, 1 last) of a line of lights, by its id.
    LineEnd {
        from: Rig,
        line: u32,
        end: usize,
    },
    /// An end of a pixel bar's line.
    BarEnd {
        from: Rig,
        fixture: usize,
        end: usize,
    },
    /// A corner of an area (0 top left, clockwise).
    Corner {
        from: Rig,
        fixture: usize,
        corner: usize,
    },
    /// A selection box from this point.
    Box {
        start: Pos2,
        adding: Vec<usize>,
    },
    /// A line drawn with Draw group: its points so far and the lights it crossed, in the order crossed.
    Stroke {
        points: Vec<Pos2>,
        crossed: Vec<usize>,
    },
    Pan,
}

/// The colour of a light's kind (`style::LIGHT_*`); faint where its definition is missing.
pub fn swatch(rig: &Rig, fixture: &Fixture) -> Color32 {
    match rig.mode_of(fixture).map(|(definition, _)| definition.kind) {
        Some(LightKind::Par) => LIGHT_PAR,
        Some(LightKind::PixelBar) => LIGHT_BAR,
        Some(LightKind::Strobe) => LIGHT_STROBE,
        Some(LightKind::Mover) => LIGHT_MOVER,
        Some(LightKind::Fog) => LIGHT_FOG,
        Some(LightKind::Panel) => LIGHT_PANEL,
        None => FAINT,
    }
}

/// A feature as the user reads it.
pub fn feature_name(feature: &Feature) -> String {
    match feature {
        Feature::Dimmer => "Dimmer",
        Feature::Red => "Red",
        Feature::Green => "Green",
        Feature::Blue => "Blue",
        Feature::White => "White",
        Feature::Amber => "Amber",
        Feature::Uv => "UV",
        Feature::Strobe => "Strobe",
        Feature::Shutter => "Shutter",
        Feature::Pan => "Pan",
        Feature::Tilt => "Tilt",
        Feature::ColourWheel => "Colour wheel",
        Feature::Gobo => "Gobo",
        Feature::GoboSpin => "Gobo spin",
        Feature::Focus => "Focus",
        Feature::Speed => "Speed",
        Feature::Zoom => "Zoom",
        Feature::Iris => "Iris",
        Feature::Frost => "Frost",
        Feature::Prism => "Prism",
        Feature::PrismSpin => "Prism spin",
        Feature::Fog => "Fog",
        Feature::Fan => "Fan",
        Feature::Other(name) => return name.clone(),
    }
    .into()
}

/// An Art-Net port address as the user reads it on a node: net:sub-net:universe.
pub fn port_name(port: u16) -> String {
    format!("{}:{}:{}", port >> 8, (port >> 4) & 0xf, port & 0xf)
}

/// An address as the user reads it: universe.address, the address padded to three digits.
pub fn address(universe: u16, address: u16) -> String {
    format!("{universe}.{address:03}")
}

/// What the light shows now, one colour per cell, from the channels last sent.
fn shown(rig: &Rig, fixture: &Fixture, sent: &output::Sent) -> Vec<Color32> {
    let Some((_, mode)) = rig.mode_of(fixture) else { return Vec::new() };
    let channels = sent.universe(fixture.universe);
    let value = |feature: &Feature, cell: u16| {
        mode.channels
            .iter()
            .position(|c| c.feature == *feature && c.cell == cell && !c.fine)
            .and_then(|at| channels.get(fixture.address as usize - 1 + at).copied())
    };
    let cells = mode.channels.iter().map(|c| c.cell + 1).max().unwrap_or(1);
    let dimmer = value(&Feature::Dimmer, 0).map_or(1.0, |d| d as f32 / 255.0);
    (0..cells)
        .map(|cell| {
            let [r, g, b] = [Feature::Red, Feature::Green, Feature::Blue].map(|f| value(&f, cell));
            let white = value(&Feature::White, cell).unwrap_or(0);
            let rgb = match (r, g, b) {
                (None, None, None) => [white.max((dimmer * 255.0) as u8); 3],
                _ => [r, g, b].map(|v| v.unwrap_or(0).saturating_add(white)),
            };
            let rgb = rgb.map(|v| (v as f32 * if r.is_some() || g.is_some() || b.is_some() { dimmer } else { 1.0 }) as u8);
            Color32::from_rgb(rgb[0], rgb[1], rgb[2])
        })
        .collect()
}

/// The lights picked together when light `i` is clicked: its whole line, or itself.
fn line_of(rig: &Rig, i: usize) -> Vec<usize> {
    match rig.fixtures.get(i).and_then(|f| f.line) {
        Some(id) => rig.on_line(id),
        None => vec![i],
    }
}

/// Move the picked lights by `by` (composition fractions). A line all of whose lights are picked moves
/// by its ends; a light picked out of a line leaves it (the user moved that one alone).
fn shift_picked(rig: &mut Rig, picked: &[usize], by: [f32; 2]) {
    for line in rig.lines.clone() {
        let members = rig.on_line(line.id);
        if members.iter().all(|i| picked.contains(i)) {
            let line = rig.lines.iter_mut().find(|l| l.id == line.id).expect("listed above");
            for end in [&mut line.from, &mut line.to] {
                *end = [end[0] + by[0], end[1] + by[1]];
            }
        } else {
            for i in members.into_iter().filter(|i| picked.contains(i)) {
                rig.fixtures[i].line = None;
            }
        }
    }
    for &i in picked {
        if rig.fixtures.get(i).is_some_and(|f| f.line.is_none()) {
            rig.fixtures[i].sample.shift(by);
        }
    }
    rig.space();
}

/// Copies of the picked lights beside them at the next free addresses, a picked line as a new line;
/// returns the copies' indices.
fn duplicate(rig: &mut Rig, picked: &[usize]) -> Vec<usize> {
    let mut copies = Vec::new();
    let mut new_lines: Vec<(u32, u32)> = Vec::new();
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    for &i in &picked {
        let Some(original) = rig.fixtures.get(i) else { continue };
        let mut copy = original.clone();
        copy.name = format!("{} copy", original.name);
        copy.sample.shift([0.03, 0.03]);
        copy.line = original.line.and_then(|id| {
            // a line copies as a line only when all of it is copied; a part of one copies as lights placed by hand
            let whole = rig.on_line(id).iter().all(|j| picked.contains(j));
            whole.then(|| match new_lines.iter().find(|(old, _)| *old == id) {
                Some((_, new)) => *new,
                None => {
                    let new = rig.fresh_line_id().max(new_lines.iter().map(|(_, n)| n.saturating_add(1)).max().unwrap_or(0));
                    new_lines.push((id, new));
                    new
                }
            })
        });
        let footprint = rig.footprint(&copy);
        (copy.universe, copy.address) = free_from(rig, copy.universe, footprint);
        rig.fixtures.push(copy);
        copies.push(rig.fixtures.len() - 1);
    }
    for (old, new) in new_lines {
        if let Some(line) = rig.lines.iter().find(|l| l.id == old).copied() {
            let shifted = |p: [f32; 2]| [p[0] + 0.03, p[1] + 0.03];
            rig.lines.push(output::LightLine { id: new, from: shifted(line.from), to: shifted(line.to) });
        }
    }
    // a copied light whose line copy got one member is placed by hand, as `mend` would leave it
    rig.mend();
    copies
}

/// The first room for `footprint` channels from `universe` on: that universe, else the next.
fn free_from(rig: &Rig, universe: u16, footprint: u16) -> (u16, u16) {
    (universe..universe.saturating_add(64)).find_map(|u| Some((u, rig.next_free(u, footprint)?))).unwrap_or((universe, 1))
}

/// The address light `index` would move to so it clashes with nothing: the nearest free room at or
/// after where it is (the least surprising move), else the first free room in its universe.
fn clash_fix(rig: &Rig, index: usize) -> Option<u16> {
    let fixture = rig.fixtures.get(index)?;
    let footprint = rig.footprint(fixture);
    let mut without = rig.clone();
    without.fixtures.remove(index);
    let free = |first: u16| {
        without.fixtures.iter().filter(|f| f.universe == fixture.universe).all(|f| {
            let last = f.address + without.footprint(f) - 1;
            first + footprint - 1 < f.address || first > last
        })
    };
    (fixture.address..=output::UNIVERSE + 1 - footprint).find(|a| free(*a)).or_else(|| without.next_free(fixture.universe, footprint))
}

impl App {
    /// The Lights tab.
    pub(crate) fn lighting(&mut self, ui: &mut Ui, show: &Show, setup: &mut Setup) {
        self.rigging.monitor = self.monitor();
        self.rigging.keyboard = self.keyboard;
        self.rigging.desk_port = self.dmx_in;
        self.rigging.beat = self.beat_now() as f32;
        self.rigging.bpm = engine::lock(&self.tempo).bpm as f32;
        self.rigging.now = self.start.elapsed().as_secs_f64();
        self.rigging.setup_name = self.setup_path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        use crate::controls::layouts::{Layout, laid_on};
        self.rigging.controller = [Layout::Launchpad, Layout::ApcMini, Layout::Apc40Mk2, Layout::Apc40]
            .into_iter()
            .find(|layout| laid_on(&self.mappings, *layout))
            .map(Layout::name);
        let history = &mut self.out.history;
        self.rigging.spots.clear();
        self.rigging.ui(ui, show, setup, history);
        // handed on to the mapper of spots, which needs the whole App
        for (rect, target) in std::mem::take(&mut self.rigging.spots) {
            self.map_spot(ui, rect, target, show);
        }
        if let Some(status) = self.rigging.said.take() {
            self.say(status);
        }
    }

    /// The DMX lamp (top bar, the dock's Lights row): None without lights; red when the sender has
    /// stopped or the network refused the last send (`dmx_trouble`), orange while Dark or Blackout hold
    /// the lights back, else violet (sending).
    pub(crate) fn lights_lamp(&self, show: &Show, setup: &Setup) -> Option<Color32> {
        if setup.rig.fixtures.is_empty() {
            return None;
        }
        Some(if self.dmx_trouble().is_some() {
            RED
        } else if engine::lock(&self.lights).dark || show.master.blackout {
            ORANGE
        } else {
            focus()
        })
    }

    /// What keeps the lights from getting anything, in words: the sender stopped, or the network's last
    /// error (cleared by the next send that works).
    pub(crate) fn dmx_trouble(&self) -> Option<String> {
        if output::sender_stopped() {
            return Some("The DMX sender has stopped: the lights get nothing more. crash.log says why.".into());
        }
        engine::lock(&self.rigging.dmx).error.clone().map(|error| format!("Sending failed: {error}."))
    }

    /// The live controls that make the lights differ from the show, as top-bar chips: the words and
    /// the control a click turns off. Ordered by how much of the room they change.
    pub(crate) fn lights_chips(&self) -> Vec<(&'static str, LightsChip)> {
        let live = *engine::lock(&self.lights);
        let held = !engine::lock(&self.rigging.held).is_empty();
        [
            (live.dark, "LIGHTS DARK", LightsChip::Control(LightsControl::Dark)),
            (live.house, "HOUSE", LightsChip::Control(LightsControl::House)),
            (live.movers_off, "MOVERS OFF", LightsChip::Control(LightsControl::MoversOff)),
            (live.strobes_off, "STROBES OFF", LightsChip::Control(LightsControl::StrobesOff)),
            (live.full_white, "FULL WHITE", LightsChip::Control(LightsControl::FullWhite)),
            (live.test_limits.is_some(), "TEST LIMITS", LightsChip::TestLimits),
            (live.test.is_some(), "LIGHT TEST", LightsChip::Test),
            (output::SYNC_FLASH.load(std::sync::atomic::Ordering::Relaxed), "SYNC FLASH", LightsChip::SyncFlash),
            (held, "LIGHTS HELD", LightsChip::Held),
        ]
        .into_iter()
        .filter(|(on, ..)| *on)
        .map(|(_, words, chip)| (words, chip))
        .collect()
    }

    /// A chip's click: the control turned off (Full white let go), Test limits ended, held features let go.
    pub(crate) fn lights_chip_off(&mut self, chip: LightsChip) {
        match chip {
            LightsChip::Control(LightsControl::FullWhite) => self.lights_control(LightsControl::FullWhite, 0.0),
            LightsChip::Control(control) => self.lights_control(control, 1.0),
            LightsChip::TestLimits => engine::lock(&self.lights).test_limits = None,
            LightsChip::Test => engine::lock(&self.lights).test = None,
            LightsChip::SyncFlash => {
                output::SYNC_FLASH.store(false, std::sync::atomic::Ordering::Relaxed);
                self.rigging.flashing = false;
            }
            LightsChip::Held => engine::lock(&self.rigging.held).clear(),
        }
    }

    /// A mapped input on one feature of one light (`Target::LightFeature`, by position: the light in
    /// the rig, the feature in its mode's list): held at the input's value over its driver until let go.
    pub(crate) fn light_feature(&mut self, light: usize, feature: usize, value: f32) {
        let setup = engine::lock(&self.setup).clone();
        let Some(feature) =
            setup.rig.fixtures.get(light).and_then(|f| setup.rig.mode_of(f)).and_then(|(_, m)| features::listed(m).get(feature).cloned())
        else {
            return;
        };
        let mut held = engine::lock(&self.rigging.held);
        held.retain(|h| !(h.light == light && h.feature == feature));
        held.push(output::Held { light, feature, value: value.clamp(0.0, 1.0) });
    }

    /// Once a frame: Test limits ends when the Lights tab is left or the pick moves off its light (it
    /// moves heads away from the show), and held features are let go when the rig loses a light, since
    /// they name lights by place. The pads that are on are mirrored into the show's `lights_on` (live,
    /// so the autosave keeps them) and put back from it after a load.
    pub(crate) fn lights_tend(&mut self, show: &mut Show, beat: f32) {
        let picked = self.rigging.picked.first().copied();
        let on_tab = self.workspace == crate::Workspace::Lights;
        let mut restored = 0;
        let (count, show_mode) = {
            let setup = engine::lock(&self.setup);
            let mut pads = engine::lock(&self.rigging.pads);
            // a count that went back (Tap, Downbeat) takes the pads with it; a frame moves on by far less
            let back = beat - self.rigging.last_beat;
            if back < -0.5 {
                pads.shift(back);
            }
            self.rigging.last_beat = beat;
            // a show that carries pads brings them; one that doesn't (a new show mid-set) keeps what plays,
            // since the pads are the venue's, not the show's
            if std::mem::take(&mut self.rigging.restore_pads) && !show.lights_on.is_empty() {
                pads.release_all();
                pads.restore(&setup.rig, &show.lights_on, beat);
                restored = pads.on.len();
            }
            // a hold pad the pointer held when Play live went away must not stay on
            if !(on_tab && self.rigging.desk == Desk::Play) {
                for id in self.rigging.building.held.drain(..) {
                    pads.release(id);
                }
            }
            pads.tend(beat);
            pads.mend(&setup.rig);
            // Send while building plays only while Build shows
            if !(on_tab && self.rigging.desk == Desk::Build) {
                (pads.building, pads.trial) = (None, None);
            }
            let saved = pads.saved();
            if show.lights_on != saved {
                show.lights_on = saved;
            }
            (setup.rig.fixtures.len(), setup.show_mode)
        };
        {
            let mut live = engine::lock(&self.lights);
            if live.test_limits.is_some_and(|i| !on_tab || picked != Some(i)) {
                live.test_limits = None;
            }
            if live.test.is_some() && !on_tab {
                live.test = None;
            }
        }
        // Sync flash shows only while the Bridge view does, and never in Show mode (it flashes the audience)
        let bridge_shows = on_tab && self.rigging.bridge.is_some() && picked.is_none();
        // only the flash this app started: the flag is process-wide, and tests run several apps at once
        if (!bridge_shows || show_mode) && self.rigging.flashing {
            output::SYNC_FLASH.store(false, std::sync::atomic::Ordering::Relaxed);
            self.rigging.flashing = false;
        }
        if restored > 0 {
            // Decided 9: pads come back as playing clips do, and say so (EdgeCases board)
            let pads = if restored == 1 { "1 pad that was on is".to_string() } else { format!("{restored} pads that were on are") };
            self.say(Ok(format!("{pads} on again.")));
        }
        // aims not stored in Build or Aim let go of the heads once those are left, and so do Aim's lit heads
        let aiming = on_tab && matches!(self.rigging.desk, Desk::Build | Desk::Aim);
        if !aiming && !self.rigging.building.draft.is_empty() {
            let setup = engine::lock(&self.setup).clone();
            self.rigging.drop_drafts(&setup.rig);
        }
        if !(on_tab && self.rigging.desk == Desk::Aim) {
            self.rigging.drop_solo();
        }
        if count < self.rigging.lights_seen {
            engine::lock(&self.rigging.held).clear();
            self.rigging.building.solo.clear();
            // Flash picked names a light by place too: after a removal it would flash another one
            self.rigging.last_light = None;
        }
        self.rigging.lights_seen = count;
    }

    /// A mapped input or key on a lights control: Full white follows the input (held while up), the
    /// others flip on a press. The master is a show value and goes through `Target::apply`.
    pub(crate) fn lights_control(&mut self, control: LightsControl, value: f32) {
        let pressed = value > 0.5;
        let mut live = engine::lock(&self.lights);
        let switch = match control {
            LightsControl::FullWhite => {
                live.full_white = pressed;
                return;
            }
            LightsControl::Dark => &mut live.dark,
            LightsControl::House => &mut live.house,
            LightsControl::MoversOff => &mut live.movers_off,
            LightsControl::StrobesOff => &mut live.strobes_off,
            LightsControl::Master => return,
            LightsControl::Desk(code) => {
                drop(live);
                return self.desk_control(code, value);
            }
        };
        if pressed {
            *switch = !*switch;
            let (name, on) = (control.name(), *switch);
            engine::trail::note(format!("lights {name} {}", if on { "on" } else { "off" }));
        }
    }
}

impl App {
    /// A mapped input on a lights desk control (`DeskControl`, D9): a pad pressed and let go on the
    /// input's crossing of half (a held input presses once), a reach toggle on a press, a level or a
    /// master following the input. Pads and groups by position, as mapping files are.
    pub(crate) fn desk_control(&mut self, code: u16, value: f32) {
        use crate::controls::DeskControl;
        let Some(control) = DeskControl::of(code) else { return };
        let setup = engine::lock(&self.setup).clone();
        let rig = &setup.rig;
        let pressed = value > 0.5;
        let was = self.rigging.desk_inputs.insert(code, pressed).unwrap_or(false);
        let edge = pressed != was;
        match control {
            DeskControl::Pad { row, slot } => {
                let Some(row) = output::PadRow::ALL.get(row) else { return };
                if let Some(pad) = rig.pads.iter().find(|p| p.row == *row && p.slot as usize == slot)
                    && edge
                {
                    self.rigging.beat = self.beat_now() as f32;
                    self.rigging.press_pad(rig, pad.id, pressed);
                    if let Some(status) = self.rigging.said.take() {
                        self.say(status);
                    }
                }
            }
            DeskControl::Reach(group) if edge && pressed => {
                let mut pads = engine::lock(&self.rigging.pads);
                let id = group.and_then(|g| rig.groups.get(g)).map(|g| g.id);
                pads.reach = match (id, &pads.reach) {
                    (None, output::Reach::All) => output::Reach::Groups(Vec::new()),
                    (None, _) => output::Reach::All,
                    (Some(id), output::Reach::All) => output::Reach::Groups(vec![id]),
                    (Some(id), output::Reach::Groups(picked)) => {
                        let mut picked = picked.clone();
                        match picked.iter().position(|g| *g == id) {
                            Some(at) => _ = picked.remove(at),
                            None => picked.push(id),
                        }
                        output::Reach::Groups(picked)
                    }
                };
            }
            DeskControl::Level(group) => {
                let Some(id) = rig.groups.get(group).map(|g| g.id) else { return };
                let mut pads = engine::lock(&self.rigging.pads);
                pads.levels.retain(|(g, _)| *g != id);
                if value < 1.0 {
                    pads.levels.push((id, value.clamp(0.0, 1.0)));
                }
            }
            DeskControl::Speed => {
                let beat = self.beat_now() as f32;
                engine::lock(&self.rigging.pads).set_speed(speed_of(value), beat);
            }
            DeskControl::Size => engine::lock(&self.rigging.pads).size = value.clamp(0.0, 1.0) * 2.0,
            DeskControl::ReleaseAll if edge && pressed => engine::lock(&self.rigging.pads).release_all(),
            _ => {}
        }
    }

    /// What a desk control shows, for a controller's lights (`echo_mappings`): a pad lit while on, a
    /// reach toggle while picked, a fader's place. None where nothing is there to show.
    pub(crate) fn desk_shown(&self, code: u16) -> Option<f32> {
        use crate::controls::DeskControl;
        let setup = engine::lock(&self.setup);
        let pads = engine::lock(&self.rigging.pads);
        Some(match DeskControl::of(code)? {
            DeskControl::Pad { row, slot } => {
                let row = *output::PadRow::ALL.get(row)?;
                let pad = setup.rig.pads.iter().find(|p| p.row == row && p.slot as usize == slot)?;
                if pads.on.iter().any(|o| o.pad == Some(pad.id) && o.until.is_none()) { 1.0 } else { 0.0 }
            }
            DeskControl::Reach(None) => (pads.reach == output::Reach::All) as u8 as f32,
            DeskControl::Reach(Some(group)) => {
                let id = setup.rig.groups.get(group)?.id;
                matches!(&pads.reach, output::Reach::Groups(g) if g.contains(&id)) as u8 as f32
            }
            DeskControl::Level(group) => pads.level(setup.rig.groups.get(group)?.id),
            DeskControl::Speed => (pads.speed / 0.25).log(16.0).clamp(0.0, 1.0),
            DeskControl::Size => pads.size / 2.0,
            DeskControl::ReleaseAll => return None,
        })
    }
}

impl App {
    /// The new-venue offer (Decided 10, EdgeCases board): an output setup opened with lights but no desk
    /// of its own, after one that had one. Start empty, or Bring them (the default).
    pub(crate) fn venue_dialog(&mut self, ctx: &egui::Context, setup: &mut Setup) {
        let Some((from, name)) = &self.venue_offer else { return };
        let brought = setup.rig.groups_matching(from);
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Start empty").default("Bring them", true);
        let shown = crate::dialog::Dialog::modal("new venue", "New venue", &self.lit).show(ctx, footer, |ui| {
            crate::dialog::says(ui, &format!("Bring chases, moves and pads from {name}?"), "");
            ui.add_space(6.0);
            let words = format!("{} of {} groups match by name. Points need focusing again.", brought.matched, brought.groups);
            crate::widgets::note(ui, words);
            if !brought.unmatched.is_empty() {
                crate::widgets::note(ui, format!("Not here: {}.", brought.unmatched.join(", ")));
            }
        });
        let answer = if shown.cancelled { Some(false) } else { shown.picked };
        let Some(bring) = answer else { return };
        let Some((from, name)) = self.venue_offer.take() else { return };
        if bring {
            if setup.show_mode {
                return self.say(Err("Show mode is on: the lights are locked until you turn it off in Output".into()));
            }
            let brought = setup.rig.bring_desk(&from);
            self.say(Ok(format!(
                "Brought the desk from {name}: {} of {} groups matched. ⌘Z in Lights undoes it.",
                brought.matched, brought.groups
            )));
        }
    }
}

/// The Speed master's fader: ¼× at 0, 1× at the middle, 4× at the top.
fn speed_of(value: f32) -> f32 {
    0.25 * 16f32.powf(value.clamp(0.0, 1.0))
}

impl Rigging {
    /// One that shows what the sender leaves in `sent`.
    pub fn new(
        sent: output::SharedSent,
        dmx: control::SharedDmxStatus,
        live: output::SharedLightsLive,
        held: output::SharedHeld,
        pads: output::SharedPadsLive,
    ) -> Rigging {
        Rigging { sent, dmx, live, held, pads, ..Default::default() }
    }

    fn say(&mut self, status: Result<String, String>) {
        self.said = Some(status);
    }

    /// Rig | Build | Play live, first in the middle column's strip of every view.
    pub(super) fn desk_segment(&mut self, bar: &mut crate::toolbar::Toolbar) {
        let at = Desk::ALL.iter().position(|d| *d == self.desk).unwrap_or(0);
        if let Some(Some(picked)) = bar.add("desk view", |ui| crate::widgets::segmented(ui, &Desk::NAMES, at, None)) {
            self.desk = Desk::ALL[picked];
        }
    }

    /// The whole tab. It edits a copy of the rig and keeps it only while Show mode is off.
    pub fn ui(&mut self, ui: &mut Ui, show: &Show, setup: &mut Setup, history: &mut crate::patch::History<Setup>) {
        self.keys(ui, show, setup, history);
        let mut rig = setup.rig.clone();
        if self.desk != Desk::Rig {
            match self.desk {
                Desk::Aim => self.aim(ui, show, setup, &mut rig),
                Desk::Build => self.build(ui, show, setup, &mut rig),
                _ => self.play(ui, show, setup, &mut rig),
            }
            return self.keep(setup, rig);
        }
        self.picked.retain(|i| *i < rig.fixtures.len());
        // a light picked leaves the Bridge view; the Bridge view keeps the light for Flash picked
        if let Some(&first) = self.picked.first() {
            (self.bridge, self.last_light) = (None, Some(first));
        }
        self.bridge = self.bridge.filter(|b| *b < rig.bridges.len());
        crate::shell::columns(
            self,
            ui,
            &mut (show, &*setup, &mut rig),
            crate::shell::Sides::new("Lights", "Light").left_second(),
            |tab, ui, (_, _, rig)| tab.tree(ui, rig),
            |tab, ui, (show, setup, rig)| {
                egui::ScrollArea::vertical().id_salt("light inspector").show(ui, |ui| match tab.bridge {
                    Some(bridge) => tab.bridge_view(ui, show, setup, rig, bridge),
                    None => tab.inspector(ui, setup, rig),
                });
            },
            |tab, ui, (show, setup, rig)| tab.middle(ui, show, setup, rig),
        );
        self.add_dialog(ui.ctx(), setup, &mut rig);
        self.sheet_dialog(ui.ctx(), &rig, &self.setup_name.clone());
        self.keep(setup, rig);
    }

    /// Put the edited rig into the setup, mended, unless Show mode locks it (then say so).
    fn keep(&mut self, setup: &mut Setup, mut rig: Rig) {
        if rig == setup.rig {
            return;
        }
        if setup.show_mode {
            self.drag = None;
            return self.say(Err("Show mode is on: the lights are locked until you turn it off in Output".into()));
        }
        rig.mend();
        setup.rig = rig;
    }

    /// The canvas and, under it, the channel grid.
    fn middle(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig) {
        let (grid, cell) = self.grid_height(ui, rig);
        // the canvas's own heading strip is 24 more
        let canvas_height = (ui.available_height() - grid - 24.0).clamp(240.0, (ui.available_width() * 0.7).max(240.0));
        self.canvas(ui, show, setup, rig, canvas_height);
        self.grid(ui, rig, cell);
    }

    /// The tab's own keys, unless a text field is typed in or a menu is open: ⌘Z / ⇧⌘Z undo and redo
    /// the setup, Esc drops the pick, F fits, S snaps, ⌘0 is 100%, ⌘A picks every light, ⌘D copies,
    /// ⌫ removes, the arrows nudge (⇧ a tenth of a pixel), ↵ types the place.
    fn keys(&mut self, ui: &Ui, show: &Show, setup: &mut Setup, history: &mut crate::patch::History<Setup>) {
        if ui.ctx().text_edit_focused()
            || crate::colour_picker::popup_open(ui.ctx())
            || self.keyboard
            || self.adding.is_some()
            || self.sheet_open
        {
            return;
        }
        let pressed = |key: Key, modifiers: Modifiers| ui.input(|input| input.modifiers.matches_exact(modifiers) && input.key_pressed(key));
        let command = Modifiers::COMMAND;
        let undo = pressed(Key::Z, command);
        let redo = pressed(Key::Z, command | Modifiers::SHIFT) || pressed(Key::Y, Modifiers::CTRL);
        if (undo || redo) && setup.show_mode {
            // a step would change the rig, and the screens with it, mid-show
            return self.say(Err("Show mode is on: the lights are locked until you turn it off in Output".into()));
        }
        if undo || redo {
            // a drag still held would put back the rig it began with over the step
            self.drag = None;
            let stepped = history.step(setup, redo);
            self.say(Ok(match (stepped, redo) {
                (false, false) => "Nothing to undo in Lights",
                (false, true) => "Nothing to redo in Lights",
                (true, false) => "Undone",
                (true, true) => "Redone",
            }
            .into()));
            self.picked.retain(|i| *i < setup.rig.fixtures.len());
            return;
        }
        // Build and Play live have keys of their own (build.rs); the canvas's are the Rig view's
        if self.desk != Desk::Rig || self.renaming_group.is_some() {
            return;
        }
        if pressed(Key::Escape, Modifiers::NONE) {
            (self.picked, self.typing) = (Vec::new(), None);
        }
        if pressed(Key::F, Modifiers::NONE) {
            self.view = View::default();
        }
        if pressed(Key::Num0, command) {
            self.view.zoom = 1.0;
        }
        if pressed(Key::S, Modifiers::NONE) {
            self.snap = !self.snap;
        }
        if pressed(Key::D, Modifiers::NONE) {
            self.drawing = !self.drawing;
        }
        if pressed(Key::A, command) {
            self.picked = (0..setup.rig.fixtures.len()).collect();
        }
        if self.picked.is_empty() {
            return;
        }
        if pressed(Key::Enter, Modifiers::NONE) {
            self.typing = match self.typing {
                None => setup.rig.fixtures.get(self.picked[0]).map(|f| f.sample.centre()),
                Some(_) => None,
            };
        }
        let step = if ui.input(|input| input.modifiers.shift) { 0.1 } else { 1.0 };
        let (x, y) = (step / show.width.max(1) as f32, step / show.height.max(1) as f32);
        let nudge = [(Key::ArrowLeft, [-x, 0.0]), (Key::ArrowRight, [x, 0.0]), (Key::ArrowUp, [0.0, -y]), (Key::ArrowDown, [0.0, y])]
            .into_iter()
            .find(|(key, _)| ui.input(|input| input.key_pressed(*key) && !input.modifiers.command && !input.modifiers.alt))
            .map(|(_, by)| by);
        let copy = pressed(Key::D, command);
        let remove = pressed(Key::Backspace, Modifiers::NONE) || pressed(Key::Delete, Modifiers::NONE);
        let group = pressed(Key::G, Modifiers::NONE) && self.picked.len() >= 2;
        if (nudge.is_some() || copy || remove || group) && setup.show_mode {
            return self.say(Err("Show mode is on: the lights are locked until you turn it off in Output".into()));
        }
        if nudge.is_some() || copy || remove {
            self.drag = None;
        }
        if group {
            return self.group_picked(&mut setup.rig);
        }
        let rig = &mut setup.rig;
        if let Some(by) = nudge {
            shift_picked(rig, &self.picked, by);
            rig.mend();
        }
        if copy {
            self.picked = duplicate(rig, &self.picked);
            self.say(Ok(format!("Copied {} at the next free addresses", lights(self.picked.len()))));
        }
        if remove {
            let count = remove_picked(rig, &mut self.picked);
            rig.mend();
            self.say(Ok(format!("Removed {}", lights(count))));
        }
    }
}

/// Take the picked lights out of the rig and drop the pick; returns how many went.
fn remove_picked(rig: &mut Rig, picked: &mut Vec<usize>) -> usize {
    let mut gone = std::mem::take(picked);
    gone.sort_unstable_by(|a, b| b.cmp(a));
    gone.dedup();
    gone.retain(|i| *i < rig.fixtures.len());
    for &i in &gone {
        rig.fixtures.remove(i);
    }
    gone.len()
}

/// "1 light", "3 lights".
fn lights(count: usize) -> String {
    if count == 1 { "1 light".into() } else { format!("{count} lights") }
}
