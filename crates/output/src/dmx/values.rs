//! From sampled colours to channel values: colour match, the Curve, Trim, Smooth, white from the
//! part common to red, green and blue, and each channel's driver (Picture, Fixed, a Modulator, or a
//! mapped input holding it) or its home. Pan and tilt go through swap, invert and the light's limits
//! last, whatever drives them, so a beam never leaves them.
use super::pads::{CellPads, LightPads, Tint};
use super::*;
use crate::{Curve, Driver, Feature, Fixture, Mode};

/// What the sender keeps from one frame to the next: each light's smoothed cell colours, the colour
/// wheel slot it holds (slot index, beat it was taken), and for a definition with `colour_hold` each
/// cell's held hue (scaled to its brightest) with the seconds since it was taken.
#[derive(Default)]
pub struct Values {
    smoothed: Vec<Vec<[f32; 3]>>,
    wheels: Vec<Option<(usize, f32)>>,
    hues: Vec<Vec<HeldHue>>,
}

/// A cell's held hue (scaled to its brightest) and the seconds since it was taken; None before the first.
type HeldHue = Option<([f32; 3], f32)>;

/// How far a hue (each channel scaled to the brightest) must move before a held colour takes it: a
/// moving picture's sampling noise stays under it (guess, untried on the Lightboks).
const HUE_STEP: f32 = 0.08;
/// Below this brightness a cell's hue is noise: the held one stays (the dimmer is near 0 anyway).
const HUE_DARK: f32 = 0.03;

/// `held` for this frame: the live colour's hue once `hold` seconds have passed and it moved past
/// `HUE_STEP`; the first frame takes it at once. `lead`: the brightest cell's level, for a light whose
/// one dimmer serves several cells: each is then held relative to it, keeping its share of the level.
fn hold_hue(held: &mut HeldHue, live: [f32; 3], lead: Option<f32>, hold: f32, dt: f32) -> [f32; 3] {
    let top = lead.unwrap_or_else(|| level(&live));
    let hue = if top > 0.0 { live.map(|c| c / top) } else { [0.0; 3] };
    *held = match *held {
        Some((kept, age)) if top < HUE_DARK => Some((kept, age + dt)),
        Some((kept, age)) if age + dt < hold || (0..3).all(|i| (kept[i] - hue[i]).abs() < HUE_STEP) => Some((kept, age + dt)),
        _ => Some((hue, 0.0)),
    };
    held.map_or(hue, |(kept, _)| kept)
}

/// One frame's input to `universes`: the cells' colours (`cells` order), each light's shape effects
/// (`fixture_lights`; empty is none), the frame's signals, and the features mapped inputs hold.
#[derive(Clone, Copy, Default)]
pub struct Frame<'a> {
    pub colours: &'a [[u8; 3]],
    pub shapes: &'a [crate::Light],
    pub signals: engine::Signals,
    pub held: &'a [Held],
    /// What the pads set on each light this send (`pads::layer`, by fixture place; empty is none).
    pub pads: &'a [LightPads],
}

/// A feature a mapped input holds at a value, over its driver (Control's mappings, M7). Live: never
/// saved, dropped when its light goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub light: usize,
    pub feature: Feature,
    pub value: f32,
}

pub type SharedHeld = Arc<Mutex<Vec<Held>>>;

/// Seconds a change takes to come about two thirds of the way at Smooth 1.
const SLOWEST: f32 = 0.5;

/// The 512 channels of every universe a bridge of `rig` sends, by universe number. `dt` is the time
/// since the last call, for Smooth.
pub fn universes(rig: &Rig, frame: Frame, values: &mut Values, dt: f32) -> Vec<(u16, [u8; 512])> {
    let mut out: Vec<(u16, [u8; 512])> =
        rig.bridges.iter().flat_map(|bridge| &bridge.universes).map(|universe| (universe.number, [0; 512])).collect();
    values.smoothed.resize(rig.fixtures.len(), Vec::new());
    values.wheels.resize(rig.fixtures.len(), None);
    values.hues.resize(rig.fixtures.len(), Vec::new());
    let mut next = 0;
    for (index, fixture) in rig.fixtures.iter().enumerate() {
        let Some((definition, mode)) = rig.mode_of(fixture) else { continue };
        let count = cells::cell_count(mode);
        let mine = frame.colours.get(next..next + count);
        next += count;
        let smoothed = &mut values.smoothed[index];
        let target = |i: usize| mine.map_or([0.0; 3], |cells| cells[i].map(|c| c as f32 / 255.0));
        if smoothed.len() != count {
            *smoothed = (0..count).map(target).collect();
        }
        let tau = fixture.smooth * SLOWEST;
        let follow = if tau <= 0.0 { 1.0 } else { 1.0 - (-dt.max(0.0) / tau).exp() };
        for (i, colour) in smoothed.iter_mut().enumerate() {
            let want = target(i);
            for c in 0..3 {
                colour[c] += (want[c] - colour[c]) * follow;
            }
        }
        let Some((_, channels)) = out.iter_mut().find(|(number, _)| *number == fixture.universe) else { continue };
        // shape effects after Smooth, so a chase steps as sharply as on the slices
        let shape = frame.shapes.get(index).copied().unwrap_or(crate::UNTOUCHED);
        let shaped: Vec<[f32; 3]> = smoothed.iter().map(|c| c.map(|v| (v * shape.picture).max(shape.fill))).collect();
        let tints: Option<Vec<[f32; 3]>> = definition.colour_hold.map(|hold| {
            let kept = &mut values.hues[index];
            if kept.len() != count {
                *kept = vec![None; count];
            }
            let lead = shares_its_dimmer(mode, count).then(|| level(&brightest(&shaped)));
            shaped.iter().zip(kept.iter_mut()).map(|(live, kept)| hold_hue(kept, *live, lead, hold, dt)).collect()
        });
        let held: Vec<&Held> = frame.held.iter().filter(|h| h.light == index).collect();
        let pads = frame.pads.get(index).filter(|p| !p.is_empty());
        let light = Lit { fixture, mode, held: &held, signals: &frame.signals, pads };
        light.write(&shaped, tints.as_deref(), &mut values.wheels[index], channels);
    }
    out
}

/// One dimmer for several cells (the Lightboks' four colours): it follows the brightest cell, or a dark
/// first cell would put out the whole light, and every cell's colour is measured against that one, or a
/// near-black cell would go out at full colour. A dimmer per pixel keeps its own cell.
fn shares_its_dimmer(mode: &Mode, cells: usize) -> bool {
    cells > 1 && mode.channels.iter().filter(|c| c.feature == Feature::Dimmer).count() == 1
}

fn level(c: &[f32; 3]) -> f32 {
    c.iter().copied().fold(0.0, f32::max)
}

fn brightest(cells: &[[f32; 3]]) -> [f32; 3] {
    cells.iter().copied().fold([0.0; 3], |a, b| if level(&b) > level(&a) { b } else { a })
}

/// One light being worked out.
struct Lit<'a> {
    fixture: &'a Fixture,
    mode: &'a Mode,
    held: &'a [&'a Held],
    signals: &'a engine::Signals,
    pads: Option<&'a LightPads>,
}

/// The features that make light, which the pads set per cell (`CellPads`) rather than per feature.
fn lights_up(feature: &Feature) -> bool {
    matches!(feature, Feature::Dimmer | Feature::Red | Feature::Green | Feature::Blue | Feature::White | Feature::Amber | Feature::Uv)
}

impl Lit<'_> {
    /// The light's channels into its universe. `tints`: each cell's held hue, for a definition with
    /// `colour_hold`.
    fn write(&self, cells: &[[f32; 3]], tints: Option<&[[f32; 3]]>, wheel: &mut Option<(usize, f32)>, channels: &mut [u8; 512]) {
        let start = self.fixture.address as usize - 1;
        let shared = shares_its_dimmer(self.mode, cells.len());
        let lead = shared.then(|| brightest(cells));
        // held tints are relative to the brightest cell when held, so they are measured against the brightest tint
        let tint_lead = tints.filter(|_| shared).map(brightest);
        for (offset, channel) in self.mode.channels.iter().enumerate() {
            let Some(slot) = channels.get_mut(start + offset) else { break };
            let mut cell = cells[(channel.cell as usize).min(cells.len() - 1)];
            if let (Feature::Dimmer, Some(lead)) = (&channel.feature, lead) {
                cell = lead;
            }
            let cell_pads =
                self.pads.and_then(|p| p.cells.get(channel.cell as usize)).filter(|c| !c.levels.is_empty() || !c.colours.is_empty());
            let value = match &channel.feature {
                Feature::Pan | Feature::Tilt => Some(self.aim(&channel.feature)),
                // a pad's light per cell, unless a mapped input holds the feature
                feature if lights_up(feature) && cell_pads.is_some() && self.held_value(feature).is_none() => {
                    Some(pad_light(self.fixture, self.mode, channel.cell, feature, cell, cell_pads.expect("matched above")))
                }
                feature if self.padded(feature).is_some() => self.padded(feature),
                Feature::ColourWheel if self.driven(&channel.feature).is_none() => {
                    self.wheel(channel, cell, wheel).map(|at| (channel.slots[at].from as f32 + channel.slots[at].to as f32) / 510.0)
                }
                feature => self.driven(feature).or_else(|| {
                    let dimmed = self.driven(&Feature::Dimmer).is_none();
                    // the held hue only where the dimmer carries the brightness, or holding it would hold that too
                    let (colour, lead) = match tints {
                        Some(tints) if dimmed && *feature != Feature::Dimmer => {
                            (tints[(channel.cell as usize).min(tints.len() - 1)], tint_lead)
                        }
                        _ => (cell, lead),
                    };
                    picture(self.fixture, self.mode, channel.cell, feature, colour, lead, dimmed)
                }),
            };
            *slot = match value {
                Some(value) => {
                    let word = (value.clamp(0.0, 1.0) * 65535.0).round() as u16;
                    if channel.fine { word as u8 } else { (word >> 8) as u8 }
                }
                None => channel.home,
            };
        }
    }

    fn held_value(&self, feature: &Feature) -> Option<f32> {
        self.held.iter().rev().find(|h| &h.feature == feature).map(|h| h.value)
    }

    /// A mapped input holding the feature, else the pads' stack for it folded over its driver (or its
    /// home); None where neither sets it.
    fn padded(&self, feature: &Feature) -> Option<f32> {
        if let Some(held) = self.held_value(feature) {
            return Some(held);
        }
        let pads = self.pads?;
        pads.over(feature, self.driven(feature).unwrap_or_else(|| home(self.mode, feature)))
    }

    /// What sets a feature other than the picture: a mapped input holding it, Fixed or a Modulator,
    /// turned round when mirrored. None leaves it to the picture or its home.
    fn driven(&self, feature: &Feature) -> Option<f32> {
        if let Some(held) = self.held_value(feature) {
            return Some(held);
        }
        let driver = self.fixture.drivers.iter().find(|d| &d.feature == feature)?;
        let value = match &driver.driver {
            Driver::Fixed(value) => *value,
            Driver::Modulator(param) => param.at(self.signals),
            Driver::Picture => return None,
        };
        Some(if driver.mirrored { 1.0 - value } else { value })
    }

    /// Pan or tilt, 0..1 of the fixture's range: what drives the feature it comes from (the other one
    /// when swapped), else its home; inverted; squeezed into this channel's limits.
    fn aim(&self, written: &Feature) -> f32 {
        let from = match (self.fixture.swap, written) {
            (true, Feature::Pan) => Feature::Tilt,
            (true, _) => Feature::Pan,
            (false, _) => written.clone(),
        };
        let value = self.padded(&from).or_else(|| self.driven(&from)).unwrap_or_else(|| home(self.mode, &from));
        aim_in(self.fixture, written, value)
    }

    /// The colour wheel slot for this frame: the slot nearest the picture's colour, kept at least
    /// `wheel_hold` beats, and held as it is below `wheel_dark`. None without coloured slots.
    fn wheel(&self, channel: &crate::Channel, colour: [f32; 3], held: &mut Option<(usize, f32)>) -> Option<usize> {
        let matched: [f32; 3] = std::array::from_fn(|i| colour[i] * self.fixture.colour_match[i]);
        let nearest = nearest_slot(channel, matched)?;
        let beat = self.signals.beat;
        let bright = matched.iter().copied().fold(0.0, f32::max);
        *held = match *held {
            Some(kept) if bright < self.fixture.wheel_dark => Some(kept),
            Some((at, taken)) if at != nearest && (beat - taken).abs() < self.fixture.wheel_hold => Some((at, taken)),
            Some((at, taken)) if at == nearest => Some((at, taken)),
            _ => Some((nearest, beat)),
        };
        held.map(|(at, _)| at)
    }
}

/// `value` (0..1 of the logical range) for pan or tilt as written: inverted, then within the limits.
pub(super) fn aim_in(fixture: &Fixture, written: &Feature, value: f32) -> f32 {
    let (invert, [low, high]) = match written {
        Feature::Pan => (fixture.invert[0], fixture.pan_limits),
        _ => (fixture.invert[1], fixture.tilt_limits),
    };
    let value = value.clamp(0.0, 1.0);
    let value = if invert { 1.0 - value } else { value };
    low + value * (high - low)
}

/// A feature's home as 0..1, from its coarse and fine channels.
fn home(mode: &Mode, feature: &Feature) -> f32 {
    let byte = |fine: bool| mode.channels.iter().find(|c| &c.feature == feature && c.fine == fine).map(|c| c.home as u16);
    let coarse = byte(false).unwrap_or(128);
    let fine = byte(true).unwrap_or(coarse);
    ((coarse << 8) | fine) as f32 / 65535.0
}

/// What the pads give one light channel of a cell: their levels (each from the picture's level to its
/// own by its weight, the highest winning) and colours (folded over the picture's hue in press order).
/// A level is the dimmer's value as a desk sets it (linear), a colour is display-encoded like the
/// picture's and takes the Curve. Trim and colour match hold as for the picture.
fn pad_light(fixture: &Fixture, mode: &Mode, cell: u16, feature: &Feature, picture: [f32; 3], pads: &CellPads) -> f32 {
    let has = |f: Feature| mode.channels.iter().any(|c| c.feature == f && (c.cell == cell || f == Feature::Dimmer));
    let below = picture.iter().copied().fold(0.0, f32::max);
    let below_hue = if below > 0.0 { picture.map(|c| c / below) } else { [0.0; 3] };
    let level = pads.levels.iter().map(|&(to, weight)| below + (to - below) * weight).fold(f32::NAN, f32::max);
    let level = if level.is_nan() { below } else { level };
    let (mut hue, mut extras) = (below_hue, None);
    for &(tint, weight) in &pads.colours {
        let (to, set) = match tint {
            Tint::Rgb(rgb, set) => (rgb, set),
            Tint::Picture => (below_hue, None),
        };
        hue = std::array::from_fn(|i| hue[i] + (to[i] - hue[i]) * weight);
        extras = set.or(extras);
    }
    let curve = |v: f32| match fixture.curve {
        Curve::Dimmer => v.powf(2.2),
        Curve::Linear => v,
    };
    let matched: [f32; 3] = std::array::from_fn(|i| curve(hue[i]) * fixture.colour_match[i]);
    // with a dimmer it carries the level and the emitters the colour; without, the emitters carry both
    let (dimmer, scale) = if has(Feature::Dimmer) { (level * fixture.trim, 1.0) } else { (1.0, level * fixture.trim) };
    let rgb = matched.map(|c| c * scale);
    // white, amber and UV set by hand add to the colour; worked out, white takes the part the three share
    let [white, amber, uv] = match extras {
        Some(set) => set.map(|e| e * scale),
        None if has(Feature::White) => [rgb.iter().copied().fold(1.0, f32::min), 0.0, 0.0],
        None => [0.0; 3],
    };
    let shared = if extras.is_none() { white } else { 0.0 };
    match feature {
        Feature::Dimmer => dimmer,
        Feature::Red => rgb[0] - shared,
        Feature::Green => rgb[1] - shared,
        Feature::Blue => rgb[2] - shared,
        Feature::White => white,
        Feature::Amber => amber,
        Feature::Uv => uv,
        _ => 0.0,
    }
}

/// The coloured slot nearest `colour` by hue (both scaled to their brightest), so a dim red still
/// finds red; white slots win for colours with little saturation.
pub(super) fn nearest_slot(channel: &crate::Channel, colour: [f32; 3]) -> Option<usize> {
    let scaled = |c: [f32; 3]| {
        let top = c.iter().copied().fold(0.0, f32::max);
        if top > 0.0 { c.map(|v| v / top) } else { [1.0; 3] }
    };
    let want = scaled(colour);
    let distance = |slot: &crate::Slot| {
        let have = scaled(slot.colour.map(|c| c.map(|v| v as f32 / 255.0)).unwrap_or([1.0; 3]));
        (0..3).map(|i| (have[i] - want[i]).powi(2)).sum::<f32>()
    };
    let slots = channel.slots.iter().enumerate().filter(|(_, s)| s.colour.is_some());
    slots.min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b))).map(|(at, _)| at)
}

/// What the picture gives a channel, 0..1; None for a feature the picture does not drive. `lead`: the
/// brightest cell, for a light whose one dimmer serves several. `dimmed`: the picture drives the light's
/// dimmer too (not Fixed, a Modulator or a mapped input).
fn picture(
    fixture: &Fixture,
    mode: &Mode,
    cell: u16,
    feature: &Feature,
    colour: [f32; 3],
    lead: Option<[f32; 3]>,
    dimmed: bool,
) -> Option<f32> {
    let has = |f: Feature| mode.channels.iter().any(|c| c.feature == f && (c.cell == cell || f == Feature::Dimmer));
    let matched: [f32; 3] = std::array::from_fn(|i| colour[i] * fixture.colour_match[i]);
    let brightest = matched.iter().copied().fold(0.0, f32::max);
    let curve = |v: f32| match fixture.curve {
        // the picture's values are display-encoded; an LED's light is linear in its value
        Curve::Dimmer => v.powf(2.2),
        Curve::Linear => v,
    };
    // a wheel light can't show a dark colour truly: under Dark below it goes dark, its wheel held
    let wheel_dark = has(Feature::ColourWheel) && !has(Feature::Red) && brightest < fixture.wheel_dark;
    // with a dimmer the colour channels carry only the hue, the dimmer the brightness; a dimmer driven
    // otherwise leaves the brightness in the colours, or a near-black picture would go out full colour
    let (dimmer, rgb) = if has(Feature::Dimmer) && dimmed {
        // against the lead cell, a cell darker than it keeps its share of the dimmer's level
        let top = lead.map_or(brightest, |l| (0..3).map(|i| l[i] * fixture.colour_match[i]).fold(brightest, f32::max));
        let hue = if top > 0.0 { matched.map(|c| c / top) } else { [0.0; 3] };
        (if wheel_dark { 0.0 } else { curve(brightest) * fixture.trim }, hue.map(curve))
    } else {
        (1.0, matched.map(|c| curve(c) * fixture.trim))
    };
    let white = if has(Feature::White) { rgb.iter().copied().fold(1.0, f32::min) } else { 0.0 };
    Some(match feature {
        Feature::Dimmer => dimmer,
        Feature::Red => rgb[0] - white,
        Feature::Green => rgb[1] - white,
        Feature::Blue => rgb[2] - white,
        Feature::White => white,
        _ => return None,
    })
}
