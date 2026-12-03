//! The sender's last stage: what the live controls do to the channels just before they go out. It reads
//! the newest show and live state, never a queued frame's, so Blackout, Dark, the Lights master, Full
//! white and the rest act at once, whatever the offset holds back. Order: strobe cap, Full white,
//! House, Movers off / Strobes off, Dark / Blackout, Lights master.
use super::*;
use crate::{Feature, Fixture, LightKind, Mode};

/// The lights' live controls: never saved, never an undo step (they are not in `Setup`). The UI writes
/// them, the "dmx" thread reads them each send.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightsLive {
    /// Every light dark (⇧B); the screens stay.
    pub dark: bool,
    /// Every light full white, held while pressed.
    pub full_white: bool,
    /// Every colour light warm white under the Lights master, the picture ignored.
    pub house: bool,
    /// Moving heads dark, left pointing where they were.
    pub movers_off: bool,
    /// Strobe lights dark and every other light's strobe channel at its home.
    pub strobes_off: bool,
    /// This light's pan and tilt sweep slowly round the edges of its limits (the inspector's Test
    /// limits), whatever drives them.
    pub test_limits: Option<usize>,
    /// The Bridge view's Test, over the picture as the test pattern is over the screens.
    pub test: Option<LightTest>,
}

/// What the Bridge view's Test does to every light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightTest {
    /// Each light full white in turn, `CHASE_STEP` each, the rest dark: finds which light is which.
    Chase,
    /// This light flashing white once a second, the rest dark.
    Flash(usize),
}

/// Seconds each light is lit in a Chase.
const CHASE_STEP: f64 = 0.5;

/// Seconds Test limits takes to go once round a light's limits.
const SWEEP: f64 = 8.0;

/// Every channel of `into` that makes no light (pan, tilt, gobos…) set to what `from` held there, so
/// a send without a picture leaves movers where they were.
pub(super) fn keep_still(rig: &Rig, from: &[(u16, [u8; 512])], into: &mut [(u16, [u8; 512])]) {
    for fixture in &rig.fixtures {
        let Some((_, mode)) = rig.mode_of(fixture) else { continue };
        let (Some((_, before)), Some((_, now))) =
            (from.iter().find(|(n, _)| *n == fixture.universe), into.iter_mut().find(|(n, _)| *n == fixture.universe))
        else {
            continue;
        };
        for (offset, channel) in mode.channels.iter().enumerate() {
            let at = fixture.address as usize - 1 + offset;
            // fog is never kept: a send without a picture, a close or a crash must not leave it on
            let fog = matches!(channel.feature, Feature::Fog | Feature::Fan);
            if !shines(&channel.feature) && !fog && at < 512 {
                now[at] = before[at];
            }
        }
    }
}

/// Where Test limits has pan and tilt at `now` seconds: once round the square 0..1 × 0..1 every
/// `SWEEP` seconds, so the head traces the edges of its limits.
fn sweep(now: f64) -> [f32; 2] {
    let t = (now / SWEEP).rem_euclid(1.0) as f32 * 4.0;
    let along = t.fract();
    match t as u32 {
        0 => [along, 0.0],
        1 => [1.0, along],
        2 => [1.0 - along, 1.0],
        _ => [0.0, 1.0 - along],
    }
}

pub type SharedLightsLive = Arc<Mutex<LightsLive>>;

/// The house light's colour, about 3000 K in display values.
const WARM_WHITE: [f32; 3] = [1.0, 0.72, 0.42];
/// A light's level counts as down under this and up over `UP` (of its range), for the strobe cap.
const DOWN: f32 = 0.25;
const UP: f32 = 0.75;

/// What the strobe cap remembers per light: whether it has been down since it last rose, and when.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flash {
    down: bool,
    rose: Option<f64>,
}

/// What the last stage needs besides the channels.
pub struct Stage<'a> {
    pub live: LightsLive,
    pub master: f32,
    pub blackout: bool,
    /// Seconds on the sender's clock, for the strobe cap.
    pub now: f64,
    /// Flashes a second the bridge allows.
    pub cap: f32,
    pub flashes: &'a mut Vec<Flash>,
}

/// Apply the live controls to `universes` (as `values::universes` laid them out for `rig`).
pub fn last_stage(rig: &Rig, universes: &mut [(u16, [u8; 512])], stage: Stage) {
    stage.flashes.resize(rig.fixtures.len(), Flash::default());
    for (index, fixture) in rig.fixtures.iter().enumerate() {
        let Some((definition, mode)) = rig.mode_of(fixture) else { continue };
        let Some((_, channels)) = universes.iter_mut().find(|(number, _)| *number == fixture.universe) else { continue };
        let mut light = Light { fixture, mode, channels };
        // Sync flash must reach the lights on every beat, which the cap would thin out
        if !super::SYNC_FLASH.load(Ordering::Relaxed) {
            cap_strobes(&mut light, &mut stage.flashes[index], stage.now, stage.cap);
        }
        // Full white and House before Test, so a Chase still tells the lights apart while House is on
        let mover = definition.kind == LightKind::Mover;
        if stage.live.full_white {
            light.colour([1.0; 3]);
        } else if stage.live.house && definition.kind != LightKind::Strobe {
            // House is the colour lights warm white; a strobe would burn steady at full
            light.colour(WARM_WHITE);
        }
        if let Some(test) = stage.live.test {
            let lit = match test {
                LightTest::Chase => index == (stage.now / CHASE_STEP) as usize % rig.fixtures.len().max(1),
                LightTest::Flash(picked) => index == picked && stage.now.rem_euclid(1.0) < 0.5,
            };
            light.colour([1.0; 3]);
            if !lit {
                light.scale(0.0);
            }
        }
        if stage.live.test_limits == Some(index) {
            let [pan, tilt] = sweep(stage.now);
            light.set(&Feature::Pan, 0, super::values::aim_in(fixture, &Feature::Pan, pan));
            light.set(&Feature::Tilt, 0, super::values::aim_in(fixture, &Feature::Tilt, tilt));
        }
        if stage.live.strobes_off {
            light.home(&Feature::Strobe);
        }
        let out = stage.blackout
            || stage.live.dark
            || (stage.live.movers_off && mover)
            || (stage.live.strobes_off && definition.kind == LightKind::Strobe);
        light.scale(if out { 0.0 } else { stage.master.clamp(0.0, 1.0) });
        // Blackout and Dark take fog off too (Decided 14); the master is for light only
        if stage.blackout || stage.live.dark {
            light.zero(&Feature::Fog);
            light.zero(&Feature::Fan);
        }
    }
}

/// Each light's brightness times its scale (`pads::scales`: group levels, hold Out pads); a missing
/// scale is 1.
pub fn scale_lights(rig: &Rig, universes: &mut [(u16, [u8; 512])], scales: &[f32]) {
    for (index, fixture) in rig.fixtures.iter().enumerate() {
        let scale = scales.get(index).copied().unwrap_or(1.0);
        let Some((_, mode)) = rig.mode_of(fixture) else { continue };
        let Some((_, channels)) = universes.iter_mut().find(|(number, _)| *number == fixture.universe) else { continue };
        if scale < 1.0 {
            Light { fixture, mode, channels }.scale(scale.max(0.0));
        }
    }
}

/// How long each fog machine has been on without a pause (by `Fixture::id`), and whether it is held off.
#[derive(Clone, Debug, Default)]
pub struct FogClock {
    on: Vec<(u32, f32, bool)>,
}

/// Fog cut after `most` seconds on (Decided 14): a machine on longer is held at 0 until its value
/// drops to 0 (the pad let go), so a stuck pad or controller can't fill the room. Returns the ids held.
pub fn cut_fog(rig: &Rig, universes: &mut [(u16, [u8; 512])], clock: &mut FogClock, dt: f32, most: f32) -> Vec<u32> {
    let mut held = Vec::new();
    for fixture in &rig.fixtures {
        let Some((_, mode)) = rig.mode_of(fixture) else { continue };
        if !mode.channels.iter().any(|c| c.feature == Feature::Fog) {
            continue;
        }
        let Some((_, channels)) = universes.iter_mut().find(|(number, _)| *number == fixture.universe) else { continue };
        let mut light = Light { fixture, mode, channels };
        let firing = light.get(&Feature::Fog, 0).is_some_and(|v| v > 0.0);
        let at = match clock.on.iter().position(|(id, ..)| *id == fixture.id) {
            Some(at) => at,
            None => {
                clock.on.push((fixture.id, 0.0, false));
                clock.on.len() - 1
            }
        };
        let (_, seconds, cut) = &mut clock.on[at];
        if firing {
            *seconds += dt.max(0.0);
            *cut |= *seconds > most;
        } else {
            (*seconds, *cut) = (0.0, false);
        }
        if *cut {
            light.zero(&Feature::Fog);
            held.push(fixture.id);
        }
    }
    held
}

/// The features that make light; pan, tilt, gobos and the rest are left where they are, so a mover
/// never swings when the lights go out.
fn shines(feature: &Feature) -> bool {
    matches!(feature, Feature::Dimmer | Feature::Red | Feature::Green | Feature::Blue | Feature::White | Feature::Amber | Feature::Uv)
}

/// One light's channels in its universe.
struct Light<'a> {
    fixture: &'a Fixture,
    mode: &'a Mode,
    channels: &'a mut [u8; 512],
}

impl Light<'_> {
    fn start(&self) -> usize {
        self.fixture.address as usize - 1
    }

    fn has(&self, feature: &Feature) -> bool {
        self.mode.channels.iter().any(|c| &c.feature == feature)
    }

    /// A feature's value 0..1 for one cell, its fine byte read along.
    fn get(&self, feature: &Feature, cell: u16) -> Option<f32> {
        let at = |fine: bool| {
            self.mode.channels.iter().position(|c| &c.feature == feature && c.cell == cell && c.fine == fine).map(|i| self.start() + i)
        };
        let coarse = self.channels[at(false)?] as u16;
        let fine = at(true).map_or(coarse, |i| self.channels[i] as u16);
        Some(((coarse << 8) | fine) as f32 / 65535.0)
    }

    fn set(&mut self, feature: &Feature, cell: u16, value: f32) {
        let word = (value.clamp(0.0, 1.0) * 65535.0).round() as u16;
        let start = self.start();
        for (offset, channel) in self.mode.channels.iter().enumerate() {
            if &channel.feature == feature && channel.cell == cell {
                self.channels[start + offset] = if channel.fine { word as u8 } else { (word >> 8) as u8 };
            }
        }
    }

    fn cells(&self) -> Vec<u16> {
        let mut cells: Vec<u16> = self.mode.channels.iter().map(|c| c.cell).collect();
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    /// Every cell this colour, the dimmer full, amber and UV off, white taking the common part.
    fn colour(&mut self, [r, g, b]: [f32; 3]) {
        let white = if self.has(&Feature::White) { r.min(g).min(b) } else { 0.0 };
        for cell in self.cells() {
            for (feature, value) in [
                (Feature::Dimmer, 1.0),
                (Feature::Red, r - white),
                (Feature::Green, g - white),
                (Feature::Blue, b - white),
                (Feature::White, white),
                (Feature::Amber, 0.0),
                (Feature::Uv, 0.0),
            ] {
                self.set(&feature, cell, value);
            }
        }
        self.home(&Feature::Strobe);
    }

    /// A feature at 0, fine byte too.
    fn zero(&mut self, feature: &Feature) {
        let start = self.start();
        for (offset, channel) in self.mode.channels.iter().enumerate() {
            if &channel.feature == feature {
                self.channels[start + offset] = 0;
            }
        }
    }

    /// A feature back at its home value.
    fn home(&mut self, feature: &Feature) {
        let start = self.start();
        for (offset, channel) in self.mode.channels.iter().enumerate() {
            if &channel.feature == feature {
                self.channels[start + offset] = channel.home;
            }
        }
    }

    /// Brightness times `by`: the dimmer where it has one, else every colour.
    fn scale(&mut self, by: f32) {
        let features: Vec<Feature> = if self.has(&Feature::Dimmer) {
            vec![Feature::Dimmer]
        } else {
            self.mode.channels.iter().map(|c| c.feature.clone()).filter(shines).collect()
        };
        for cell in self.cells() {
            for feature in &features {
                if let Some(value) = self.get(feature, cell) {
                    self.set(feature, cell, value * by);
                }
            }
        }
    }

    /// How bright it is now, 0..1: its dimmer, or its brightest colour.
    fn level(&self) -> f32 {
        let cells = self.cells();
        if self.has(&Feature::Dimmer) {
            return cells.iter().filter_map(|&c| self.get(&Feature::Dimmer, c)).fold(0.0, f32::max);
        }
        let colours = [Feature::Red, Feature::Green, Feature::Blue, Feature::White, Feature::Amber, Feature::Uv];
        cells.iter().flat_map(|&c| colours.iter().filter_map(move |f| self.get(f, c))).fold(0.0, f32::max)
    }
}

/// The strobe cap: a light may rise from down to up at most `cap` times a second, whatever drives it
/// (the picture, a modulator, its strobe channel); a rise too soon is held down until its time comes.
fn cap_strobes(light: &mut Light, flash: &mut Flash, now: f64, cap: f32) {
    clamp_strobe_channel(light, cap);
    let level = light.level();
    if level < DOWN {
        flash.down = true;
    }
    if level > UP && flash.down {
        if flash.rose.is_none_or(|rose| now - rose >= 1.0 / cap.max(0.01) as f64) {
            (flash.rose, flash.down) = (Some(now), false);
        } else {
            light.scale(DOWN / level);
        }
    }
}

/// A strobe channel no faster than `cap`: by its slots' flashes a second where the definition has
/// them, else held at its home: a value in no slot too, so a channel with no slots at all (an own
/// fixture's) never flashes (shortcut: a definition without speeds cannot strobe at all; give it
/// slots with `hz` to let it).
fn clamp_strobe_channel(light: &mut Light, cap: f32) {
    let start = light.start();
    for (offset, channel) in light.mode.channels.iter().enumerate() {
        if channel.feature != Feature::Strobe || channel.fine {
            continue;
        }
        let value = light.channels[start + offset];
        let Some(slot) = channel.slots.iter().find(|s| (s.from..=s.to).contains(&value)) else {
            light.channels[start + offset] = channel.home;
            continue;
        };
        let Some([low, high]) = slot.hz else {
            if slot.name.to_lowercase().contains("strobe") {
                light.channels[start + offset] = channel.home;
            }
            continue;
        };
        let span = (slot.to - slot.from).max(1) as f32;
        let hz = low + (high - low) * (value - slot.from) as f32 / span;
        if hz > cap {
            // many definitions run fast to slow (20 Hz at `from`, 1 Hz at `to`): round towards the slow end
            let step = (cap - low) / (high - low) * span;
            light.channels[start + offset] = if low.min(high) > cap || high == low {
                channel.home
            } else {
                slot.from + if high > low { step.floor() } else { step.ceil() } as u8
            };
        }
    }
}
