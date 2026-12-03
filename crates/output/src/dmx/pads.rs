//! The pads' layer (lights desk D2): what the pads that are on set on each light, a pure function of
//! the beat, the rig and `PadsLive`, so a chase or a move plays alike on every send whatever came before
//! (as `Param::at` does). `values` puts it between a mapped input and the light's own driver, in the
//! order held input, pads, driver, picture, home; then the last stage, so Blackout, Dark, the master and
//! the strobe cap still win.
//!
//! Merging (Decided 5): brightness highest wins (each pad's level against the others), everything else
//! the pad pressed last wins. A pad that fades in is a weight over what is below it, folded in press
//! order, so a fade needs no memory of where it started.
use crate::desk::{Between, ChaseColour, ChaseShape, Direction, Does, HoldAction, Look, MoveShape, PadOn, PadsLive, Reach, WayRound};
use crate::{Chase, Feature, Move, Rig};

/// A press waiting further ahead than this is a beat that jumped back (Downbeat, a tempo change): it
/// starts at once rather than wait for a beat that won't come soon.
const LONGEST_WAIT: f32 = 64.0;

/// What the pads set on one light.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightPads {
    /// Features other than light (pan, tilt, beam, wheel, strobe, fog), each a stack of (value, weight)
    /// in press order, folded over what is below.
    pub features: Vec<(Feature, Vec<(f32, f32)>)>,
    /// Each cell's light: levels (highest wins) and colours (last wins).
    pub cells: Vec<CellPads>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellPads {
    /// (level 0..1, weight): each a lerp from the level below to its own; the highest wins.
    pub levels: Vec<(f32, f32)>,
    /// (colour, weight), last wins over what is below.
    pub colours: Vec<(Tint, f32)>,
}

/// A colour a pad gives a cell: red, green, blue and, when set by hand, white, amber and UV.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    Rgb([f32; 3], Option<[f32; 3]>),
    /// The picture's colour under the cell (a chase coloured by the picture).
    Picture,
}

impl LightPads {
    pub fn is_empty(&self) -> bool {
        self.features.is_empty() && self.cells.iter().all(|c| c.levels.is_empty() && c.colours.is_empty())
    }

    fn feature(&mut self, feature: Feature, value: f32, weight: f32) {
        match self.features.iter_mut().find(|(f, _)| *f == feature) {
            Some((_, stack)) => stack.push((value, weight)),
            None => self.features.push((feature, vec![(value, weight)])),
        }
    }

    fn cell(&mut self, cell: usize) -> &mut CellPads {
        if self.cells.len() <= cell {
            self.cells.resize(cell + 1, CellPads::default());
        }
        &mut self.cells[cell]
    }

    /// `below` with this light's stack for `feature` folded over it; None when no pad sets it.
    pub fn over(&self, feature: &Feature, below: f32) -> Option<f32> {
        let (_, stack) = self.features.iter().find(|(f, _)| f == feature)?;
        Some(stack.iter().fold(below, |value, &(to, weight)| value + (to - value) * weight))
    }
}

/// Each light's pads (by its place in `rig.fixtures`), at `beat`, the last kick `kick_ago` seconds back
/// (`engine::Signals::kick_ago`).
pub fn layer(rig: &Rig, live: &PadsLive, beat: f32, kick_ago: f32) -> Vec<LightPads> {
    let tried;
    let rig = match &live.trial {
        Some(trial) => {
            tried = trial.in_rig(rig);
            &tried
        }
        None => rig,
    };
    let mut lights = vec![LightPads::default(); rig.fixtures.len()];
    let mut on: Vec<&PadOn> = live.on.iter().collect();
    on.sort_by_key(|p| p.order);
    on.extend(live.building.as_ref());
    for pad in on {
        let Some(since) = started(pad, beat) else { continue };
        match pad.does {
            Does::Preset(id) => {
                let Some(preset) = rig.preset(id) else { continue };
                let weight = match preset.arrive.beats() {
                    beats if beats > 0.0 => (since / beats).clamp(0.0, 1.0),
                    _ => 1.0,
                };
                let targets: Vec<usize> = pad.lights.iter().filter_map(|id| rig.light(*id)).collect();
                apply_look(rig, &preset.look, &targets, weight, &mut lights);
            }
            Does::Chase(id) => {
                if let Some(chase) = rig.chase(id) {
                    play_chase(rig, chase, since * live.speed, kick_ago, &mut lights);
                }
            }
            Does::Move(id) => {
                if let Some(movement) = rig.moves_by_id(id) {
                    play_move(rig, movement, since * live.speed, live.size, &mut lights);
                }
            }
            Does::Hold(hold) => {
                let targets: Vec<usize> = match hold.group {
                    Some(group) => rig.group_lights(group),
                    None => (0..rig.fixtures.len()).collect(),
                };
                for i in targets {
                    let cells = cell_count(rig, i);
                    let light = &mut lights[i];
                    match hold.action {
                        HoldAction::Full | HoldAction::Strobe => {
                            for c in 0..cells {
                                light.cell(c).levels.push((1.0, 1.0));
                                light.cell(c).colours.push((Tint::Rgb([1.0; 3], None), 1.0));
                            }
                            if hold.action == HoldAction::Strobe {
                                // the fastest a strobe channel goes; the last stage holds it to the cap
                                light.feature(Feature::Strobe, fastest_strobe(rig, i), 1.0);
                            }
                        }
                        HoldAction::Fog => {
                            light.feature(Feature::Fog, 1.0, 1.0);
                            light.feature(Feature::Fan, 1.0, 1.0);
                        }
                        // dark is the last stage's (`scales`), Dark is the UI's switch
                        HoldAction::Out | HoldAction::Dark => {}
                    }
                }
            }
            Does::Stop => {}
        }
    }
    lights
}

/// Beats since `pad` started at `beat`, None while it waits; a wait past `LONGEST_WAIT` (the beat jumped
/// back) counts as started. A pad swapped out plays until its `until`.
fn started(pad: &PadOn, beat: f32) -> Option<f32> {
    if pad.until.is_some_and(|until| beat >= until) {
        return None;
    }
    match beat - pad.start {
        since if since >= 0.0 => Some(since),
        since if -since > LONGEST_WAIT => Some(0.0),
        _ => None,
    }
}

/// Each light's brightness scale for the last stage: its groups' levels (the lowest of them) and
/// hold Out pads that are on. 1 for a light no pad touches.
pub fn scales(rig: &Rig, live: &PadsLive, beat: f32) -> Vec<f32> {
    let mut scales = vec![1.0f32; rig.fixtures.len()];
    for &(group, level) in &live.levels {
        for i in rig.group_lights(group) {
            scales[i] = scales[i].min(level);
        }
    }
    for pad in live.on.iter().filter(|p| started(p, beat).is_some()) {
        if let Does::Hold(hold) = pad.does
            && hold.action == HoldAction::Out
        {
            let lights = hold.group.map_or_else(|| (0..rig.fixtures.len()).collect(), |g| rig.group_lights(g));
            lights.into_iter().for_each(|i| scales[i] = 0.0);
        }
    }
    scales
}

fn cell_count(rig: &Rig, light: usize) -> usize {
    rig.mode_of(&rig.fixtures[light]).map_or(1, |(_, mode)| super::cells::cell_count(mode))
}

fn has(rig: &Rig, light: usize, feature: &Feature) -> bool {
    rig.mode_of(&rig.fixtures[light]).is_some_and(|(_, mode)| mode.channels.iter().any(|c| &c.feature == feature))
}

/// A strobe channel's fastest value, 0..1: the end of its flashing slot with the most flashes a second.
fn fastest_strobe(rig: &Rig, light: usize) -> f32 {
    let Some((_, mode)) = rig.mode_of(&rig.fixtures[light]) else { return 0.0 };
    let slots = mode.channels.iter().filter(|c| c.feature == Feature::Strobe).flat_map(|c| &c.slots);
    let fastest = slots.filter_map(|s| Some((s, s.hz?))).max_by(|(_, a), (_, b)| a[0].max(a[1]).total_cmp(&b[0].max(b[1])));
    fastest.map_or(1.0, |(slot, [low, high])| if high >= low { slot.to } else { slot.from } as f32 / 255.0)
}

/// A preset's look on `targets` at `weight`.
fn apply_look(rig: &Rig, look: &Look, targets: &[usize], weight: f32, lights: &mut [LightPads]) {
    match look {
        Look::Colour { colour, more, extras, wheel } => {
            // the palette in blocks along every target's cells, in order: one colour alone fills them all
            let palette: Vec<[f32; 3]> = std::iter::once(colour.rgb()).chain(more.iter().map(|c| c.rgb())).collect();
            let cells: usize = targets.iter().map(|&i| cell_count(rig, i)).sum::<usize>().max(1);
            let mut k = 0;
            for &i in targets {
                let by_hand = wheel.iter().find(|(l, _)| *l == rig.fixtures[i].id).map(|(_, slot)| *slot as usize);
                let first = palette[(k * palette.len() / cells).min(palette.len() - 1)];
                if let Some(value) = wheel_value(rig, i, first, by_hand) {
                    lights[i].feature(Feature::ColourWheel, value, weight);
                }
                for c in 0..cell_count(rig, i) {
                    let rgb = palette[(k * palette.len() / cells).min(palette.len() - 1)];
                    k += 1;
                    // A1: a colour pad lights its lights at full (the picture would leave them dark)
                    lights[i].cell(c).levels.push((1.0, weight));
                    lights[i].cell(c).colours.push((Tint::Rgb(rgb, *extras), weight));
                }
            }
        }
        Look::Position { aims, .. } => {
            for &i in targets {
                if let Some(aim) = aims.iter().find(|a| a.light == rig.fixtures[i].id) {
                    lights[i].feature(Feature::Pan, aim.pan, weight);
                    lights[i].feature(Feature::Tilt, aim.tilt, weight);
                }
            }
        }
        Look::Beam { values } => {
            for &i in targets {
                for (feature, value) in values.iter().filter(|(f, _)| has(rig, i, f)) {
                    lights[i].feature(feature.clone(), *value, weight);
                }
            }
        }
    }
}

/// A colour wheel's value for `rgb`: the slot picked by hand, else the coloured slot nearest by hue.
/// None for a light without a coloured wheel.
fn wheel_value(rig: &Rig, light: usize, rgb: [f32; 3], by_hand: Option<usize>) -> Option<f32> {
    let (_, mode) = rig.mode_of(&rig.fixtures[light])?;
    let channel = mode.channels.iter().find(|c| c.feature == Feature::ColourWheel && !c.fine)?;
    let at = by_hand.filter(|at| *at < channel.slots.len()).or_else(|| super::values::nearest_slot(channel, rgb))?;
    let slot = &channel.slots[at];
    Some((slot.from as f32 + slot.to as f32) / 510.0)
}

/// The cells a group runs along, in its order: (light, cell).
fn group_cells(rig: &Rig, group: u32) -> Vec<(usize, usize)> {
    rig.group_lights(group).into_iter().flat_map(|i| (0..cell_count(rig, i)).map(move |c| (i, c))).collect()
}

/// How long a Kick hit chase's flash takes to fall to a third, in seconds (a guess).
const KICK_FADE: f32 = 0.15;

/// A chase `t` beats in (speed applied).
fn play_chase(rig: &Rig, chase: &Chase, t: f32, kick_ago: f32, lights: &mut [LightPads]) {
    let cells = group_cells(rig, chase.group);
    if cells.is_empty() {
        return;
    }
    let steps = chase.steps();
    let at = (t * chase.steps_a_beat()).max(0.0);
    let (step, frac) = ((at.floor() as usize) % steps, at.fract());
    let lit = match &chase.colour {
        ChaseColour::Own(colour) => Tint::Rgb(colour.rgb(), None),
        ChaseColour::Preset(id) => match rig.preset(*id).map(|p| &p.look) {
            Some(Look::Colour { colour, extras, .. }) => Tint::Rgb(colour.rgb(), *extras),
            _ => Tint::Picture,
        },
        ChaseColour::Picture => Tint::Picture,
    };
    let unlit = chase.unlit.rgb();
    let unlit = (unlit.iter().any(|c| *c > 0.0)).then_some(unlit);
    let kick = (-kick_ago.max(0.0) / KICK_FADE).exp();
    for (n, &(light, cell)) in cells.iter().enumerate() {
        let mut level = if chase.shape == ChaseShape::Kick { kick } else { chase_level(chase, n, cells.len(), step, steps) };
        if chase.fade && chase.shape != ChaseShape::Kick {
            let next = chase_level(chase, n, cells.len(), (step + 1) % steps, steps);
            level += (next - level) * frac;
        }
        let pads = lights[light].cell(cell);
        match (unlit, lit) {
            // a lit colour over an unlit one: the cell always shows, its colour between the two
            (Some(unlit), Tint::Rgb(rgb, extras)) => {
                let mixed = std::array::from_fn(|i| unlit[i] + (rgb[i] - unlit[i]) * level);
                pads.levels.push((1.0, 1.0));
                pads.colours.push((Tint::Rgb(mixed, extras), 1.0));
            }
            _ => {
                pads.levels.push((level, 1.0));
                pads.colours.push((lit, 1.0));
            }
        }
    }
}

/// Cell `n` of `count` at `step` of `steps`, 0..1.
pub fn chase_level(chase: &Chase, n: usize, count: usize, step: usize, steps: usize) -> f32 {
    if chase.shape == ChaseShape::Own {
        // the painting stretches to fit a group of another size (Q7) and a length of another count
        let rows = chase.own.len();
        let Some(row) = (rows > 0).then(|| &chase.own[n * rows / count.max(1)]) else { return 0.0 };
        return if row.is_empty() { 0.0 } else { row[step * row.len() / steps.max(1)] };
    }
    let blocks = chase.blocks.max(1) as usize;
    let (mut j, mut cells) = (n / blocks, count.div_ceil(blocks));
    if chase.mirror {
        let half = cells.div_ceil(2);
        (j, cells) = (j.min(cells - 1 - j), half);
    }
    let k = match chase.direction {
        Direction::Forward => step,
        Direction::Back => steps - 1 - step,
        Direction::Bounce if step < steps.div_ceil(2) => step * 2,
        Direction::Bounce => (steps - 1 - step) * 2 + 1,
    }
    .min(steps - 1);
    let head = |cells: usize| (k * cells / steps) as i64;
    let lit = |on: bool| if on { 1.0 } else { 0.0 };
    match chase.shape {
        ChaseShape::Sweep => lit(head(cells) == j as i64),
        ChaseShape::Comet => {
            let behind = (head(cells) - j as i64).rem_euclid(cells as i64) as f32;
            if behind <= chase.tail { 1.0 - behind / (chase.tail + 1.0) } else { 0.0 }
        }
        ChaseShape::Bounce => {
            // there and back within one time round, whatever Direction says
            let span = (2 * cells).saturating_sub(2).max(1);
            let at = step * span / steps;
            lit((if at < cells { at } else { span - at }) == j)
        }
        ChaseShape::Centre => {
            let rings = cells.div_ceil(2);
            let ring = k * rings / steps;
            lit(j.min(cells - 1 - j) == rings - 1 - ring)
        }
        ChaseShape::Build => lit(j as i64 <= head(cells)),
        ChaseShape::OddEven => lit((j + k) % 2 == 0),
        ChaseShape::Sparkle => lit(hash(j as u32, k as u32) < 0.25),
        // without the kick (pictures): every cell flashes on every fourth step, as a beat stands in for it
        ChaseShape::Kick => [1.0, 0.45, 0.15, 0.0][k % 4],
        ChaseShape::Own => unreachable!("handled above"),
    }
}

/// A number 0..1 for a cell and a step, the same on every send.
fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65536.0
}

/// The lights of a group a move aims: those with pan or tilt, in the group's order.
pub fn movers(rig: &Rig, group: u32) -> Vec<usize> {
    rig.group_lights(group).into_iter().filter(|&i| has(rig, i, &Feature::Pan) || has(rig, i, &Feature::Tilt)).collect()
}

/// A move `t` beats in (speed applied), scaled by the Size master.
fn play_move(rig: &Rig, movement: &Move, t: f32, size: f32, lights: &mut [LightPads]) {
    for (_, light, [pan, tilt]) in move_aims(rig, movement, t, size) {
        lights[light].feature(Feature::Pan, pan, 1.0);
        lights[light].feature(Feature::Tilt, tilt, 1.0);
    }
}

/// Where each mover of a move points `t` beats in: (its place among the movers, light, [pan, tilt]).
/// A light with no aim for any point of an Own move is left out.
pub fn move_aims(rig: &Rig, movement: &Move, t: f32, size: f32) -> Vec<(usize, usize, [f32; 2])> {
    let movers = movers(rig, movement.group);
    let length = movement.length();
    if movers.is_empty() || length <= 0.0 {
        return Vec::new();
    }
    let count = movers.len();
    let mut out = Vec::new();
    for (n, &light) in movers.iter().enumerate() {
        let place = if movement.mirror { n.min(count - 1 - n) } else { n };
        let own = (t - place as f32 * movement.spread_degrees / 360.0 * length).rem_euclid(length);
        let id = rig.fixtures[light].id;
        let aim_of = |preset: u32| match rig.preset(preset).map(|p| &p.look) {
            Some(Look::Position { aims, .. }) => aims.iter().find(|a| a.light == id).map(|a| [a.pan, a.tilt]),
            _ => None,
        };
        let size = movement.size * size;
        let aim = match movement.shape {
            MoveShape::Own => own_points(rig, movement, light, own, &aim_of).map(|(at, centre)| scaled(at, centre, size)),
            shape => {
                let centre = movement.points.first().and_then(|p| aim_of(p.preset)).unwrap_or([0.5, 0.5]);
                let (pan_range, tilt_range) = rig
                    .mode_of(&rig.fixtures[light])
                    .map_or((540.0, 270.0), |(d, _)| (d.pan_degrees.unwrap_or(540.0), d.tilt_degrees.unwrap_or(270.0)));
                let [dx, dy] = shape_offset(shape, own / length, place, count);
                let reach = movement.reach_degrees * size;
                Some([centre[0] + dx * reach / pan_range, centre[1] + dy * reach / tilt_range])
            }
        };
        if let Some(aim) = aim {
            out.push((n, light, aim.map(|v| v.clamp(0.0, 1.0))));
        }
    }
    out
}

/// `at` moved towards or away from `centre` by `size`.
fn scaled(at: [f32; 2], centre: [f32; 2], size: f32) -> [f32; 2] {
    [centre[0] + (at[0] - centre[0]) * size, centre[1] + (at[1] - centre[1]) * size]
}

/// An Own move's aim for `light` at `t` beats into its loop, and the light's centre (the mean of its
/// aims, which Size scales about). A point the light has no aim for holds the last one it has (Mover 6
/// joined after Crowd right was focused: it holds Crowd left there).
fn own_points(rig: &Rig, movement: &Move, light: usize, t: f32, aim_of: &dyn Fn(u32) -> Option<[f32; 2]>) -> Option<([f32; 2], [f32; 2])> {
    let points = &movement.points;
    let aims: Vec<Option<[f32; 2]>> = points.iter().map(|p| aim_of(p.preset)).collect();
    let known: Vec<[f32; 2]> = aims.iter().flatten().copied().collect();
    if known.is_empty() {
        return None;
    }
    let centre =
        [known.iter().map(|a| a[0]).sum::<f32>() / known.len() as f32, known.iter().map(|a| a[1]).sum::<f32>() / known.len() as f32];
    // a point without an aim holds the nearest one before it (round the loop)
    let held = |j: usize| (0..points.len()).find_map(|back| aims[(j + points.len() - back) % points.len()]).expect("one is known");
    let mut from = 0.0;
    for (j, point) in points.iter().enumerate() {
        let here = held(j);
        if t < from + point.hold_beats {
            return Some((here, centre));
        }
        from += point.hold_beats;
        if t < from + point.glide_beats {
            let next = held((j + 1) % points.len());
            let share = ((t - from) / point.glide_beats.max(1e-6)).clamp(0.0, 1.0);
            let share = match movement.between {
                Between::Snap => 1.0,
                Between::Glide => share,
                Between::Curve => share * share * (3.0 - 2.0 * share),
            };
            let pan_range = rig.mode_of(&rig.fixtures[light]).and_then(|(d, _)| d.pan_degrees).unwrap_or(540.0);
            let to_pan = way_round(here[0], next[0], point.way_round, pan_range);
            return Some(([here[0] + (to_pan - here[0]) * share, here[1] + (next[1] - here[1]) * share], centre));
        }
        from += point.glide_beats;
    }
    Some((held(points.len() - 1), centre))
}

/// Where pan aims for to reach `to` from `from` the way asked: the same spot a whole turn further
/// round the head's range where that is the way (and the head has the room).
pub fn way_round(from: f32, to: f32, way: WayRound, pan_degrees: f32) -> f32 {
    let turn = 360.0 / pan_degrees.max(1.0);
    let options = [to - turn, to, to + turn].into_iter().filter(|p| (0.0..=1.0).contains(p));
    let pick = match way {
        WayRound::Shortest => return to,
        WayRound::Clockwise | WayRound::KeepTurning => options.filter(|p| *p >= from).min_by(|a, b| a.total_cmp(b)),
        WayRound::Anticlockwise => options.filter(|p| *p <= from).max_by(|a, b| a.total_cmp(b)),
    };
    pick.unwrap_or(to)
}

/// A formula shape's offset from its centre, each -1..1, at `phase` 0..1 of the loop, for the light at
/// `place` of `count`. The Build inspector draws its shape tiles from it, so they show what plays.
pub fn shape_offset(shape: MoveShape, phase: f32, place: usize, count: usize) -> [f32; 2] {
    use std::f32::consts::TAU;
    let a = phase * TAU;
    // there and back, -1..1
    let tri = |p: f32| 1.0 - 4.0 * (p.rem_euclid(1.0) - 0.5).abs();
    let across = if count > 1 { place as f32 / (count - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
    match shape {
        MoveShape::Circle => [a.cos(), a.sin()],
        MoveShape::Figure8 => [a.sin(), (2.0 * a).sin()],
        MoveShape::Sweep => [tri(phase), 0.0],
        MoveShape::Fan => [across * (0.5 + 0.5 * a.sin()), 0.0],
        MoveShape::Ballyhoo => [(a.sin() + (3.0 * a + place as f32).sin()) / 2.0, ((2.0 * a + 1.3).sin() + (5.0 * a).sin()) / 2.0],
        MoveShape::Bounce => [0.0, tri(phase)],
        MoveShape::Cross => [tri(phase), tri(phase) * if place.is_multiple_of(2) { 1.0 } else { -1.0 }],
        MoveShape::Own => [0.0, 0.0],
    }
}

/// The lights a preset pad pressed now would play on: the reach's groups among the preset's own (all of
/// the preset's groups for All), in group order. Empty when nothing in the reach is the preset's.
pub fn reached(rig: &Rig, reach: &Reach, groups: &[u32]) -> Vec<u32> {
    let mut lights: Vec<u32> = Vec::new();
    let picked: Vec<u32> = match reach {
        Reach::All => groups.to_vec(),
        Reach::Groups(picked) if groups.is_empty() => picked.clone(),
        Reach::Groups(picked) => groups.iter().copied().filter(|g| picked.contains(g)).collect(),
    };
    for group in picked {
        for id in rig.group(group).map(|g| g.lights.clone()).unwrap_or_default() {
            if !lights.contains(&id) {
                lights.push(id);
            }
        }
    }
    lights
}
