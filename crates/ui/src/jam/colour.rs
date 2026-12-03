//! Colour: each tile's own hue round the wheel, its palette, and draining colour when the Colour slider is below 0.

use super::*;

/// The named colour directions round the wheel, by hue (0..1, red at 0), for the tiles' labels.
pub(crate) const HUES: [(f32, &str); 12] = [
    (0.0, "Red"),
    (0.06, "Orange"),
    (0.12, "Amber"),
    (0.17, "Yellow"),
    (0.25, "Lime"),
    (0.33, "Green"),
    (0.45, "Mint"),
    (0.5, "Cyan"),
    (0.6, "Blue"),
    (0.72, "Violet"),
    (0.82, "Magenta"),
    (0.92, "Pink"),
];

pub(crate) fn hue_name(hue: f32) -> &'static str {
    let hue = hue.rem_euclid(1.0);
    let near = |at: f32| (at - hue).abs().min(1.0 - (at - hue).abs());
    HUES.iter().min_by(|a, b| near(a.0).total_cmp(&near(b.0))).map_or("Red", |(_, name)| name)
}

/// HSV (each 0..1) to RGB 0..1.
pub(crate) fn hsv(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    let channel = |offset: f32| {
        let k = (offset + hue.rem_euclid(1.0) * 6.0) % 6.0;
        value - value * saturation * (k.min(4.0 - k)).clamp(0.0, 1.0)
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

/// The hue of an RGB colour, 0..1; None for a grey.
pub(crate) fn hue_of([r, g, b]: [f32; 3]) -> Option<f32> {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let span = high - low;
    if span < 0.05 {
        return None;
    }
    let sixth = if high == r {
        (g - b) / span
    } else if high == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    Some((sixth / 6.0).rem_euclid(1.0))
}

/// The hue the tiles' colours spread round: the live look's own (its last, the one a palette by
/// brightness gives its lights), else its Colourise's, else one per seed.
pub(crate) fn anchor(base: &Clip, seed: u64) -> f32 {
    let mut rng = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
    (0..4).for_each(|_| _ = rng.next());
    let tint = base.effects.iter().find(|effect| effect.kind == TINT).map(|effect| &effect.colours);
    (base.colours.last().or(tint.and_then(|colours| colours.last())).and_then(|colour| hue_of(colour.rgb()))).unwrap_or_else(|| rng.next())
}

/// The effect a source that takes no colours of its own (white line art) gets its colour from:
/// its own colours run dark to bright over the picture's brightness, black kept black.
pub(crate) const TINT: &str = "Colourise";

/// Send `clip` in a colour direction of its own: tile `tile` of eight gets a hue `variety` of the
/// way round the wheel from `anchor` (the tiles spread evenly, in an order the seed turns). The
/// hue becomes the own colours of the source and of the effects that take colours, with the colour
/// sliders turned up so it shows; a source that takes none (white line art) gets a Colourise on
/// its chain instead. The vibe sets the harmony (`palette`): a Drop pairs two hues, a Build rises
/// through neighbours into the hue, Chill stays close and soft, a Breakdown goes to one colour or to
/// white. None when it keeps its colours: at 0, or by chance below 1.
///
/// With a `scheme` (section 12), each colour made so moves towards the scheme's palette for the
/// vibe (`scheme_palettes`) by `variety` in OKLab, so at 1 a coloured tile is made of scheme
/// colours only; tiles take colours more often, and from `SCHEME_WINS` up the Breakdown's white
/// gives way. Every random number is drawn as without one, so an empty scheme changes nothing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn colour(
    clip: &mut Clip,
    tile: usize,
    seed: u64,
    anchor: f32,
    variety: f32,
    vibe: Vibe,
    scheme: &[scheme::Rgb],
    rng: &mut Rng,
) -> Option<String> {
    let def = generator(clip)?;
    let pulls = !scheme.is_empty();
    let chance = if pulls { (0.3 + variety).min(1.0) } else { (variety * 1.5).min(1.0) };
    if variety <= 0.0 || rng.next() >= chance {
        return None;
    }
    for (_, default) in def.params.iter().skip(clip.params.len()) {
        clip.params.push(Param::new(*default));
    }
    let colour_param =
        (def.params.iter().position(|(name, _)| matches!(*name, "Colour" | "Palette"))).filter(|at| clip.params[*at].modulation.is_none());
    let tinted = clip.effects.iter().position(|effect| effect.kind == TINT);
    // a breakdown sometimes drops the colour altogether, once there is colour to drop
    let wins = ((variety - scheme::SCHEME_WINS) / (1.0 - scheme::SCHEME_WINS)).clamp(0.0, 1.0);
    let white = if pulls { 0.4 * (1.0 - wins) } else { 0.4 };
    if vibe == Vibe::Breakdown && rng.next() < white {
        if def.takes_colours()
            && let Some(at) = colour_param.filter(|at| clip.params[*at].value > 0.3)
        {
            // the own colours stay: at Colour 0 they show nowhere, and a palette that changed size would jump in a Morph
            clip.params[at].value = 0.0;
            return Some("White".into());
        }
        if let Some(at) = tinted {
            clip.effects.remove(at);
            return Some("White".into());
        }
    }
    let place = ((tile as u64 * 3 + seed) % 8) as f32;
    let hue = clean((anchor + ((place + rng.next() * 0.6) / 8.0 - 0.5) * variety).rem_euclid(1.0), 1.0);
    // a source that lights most of the frame gets a dark in its loop, or one hue floods the picture
    let full = LOOKS.iter().any(|(name, light, _)| *name == def.name && *light >= FULL);
    let (ramp, round) = palette(hue, vibe, full, rng);
    // the scheme is the user's: mixed in after `clean` and `harsh`, so they never move its colours
    let (ramp, round) = if pulls {
        let (to_ramp, to_round) = scheme::scheme_palettes(scheme, vibe, tile, seed, full);
        let towards =
            |made: Vec<[f32; 3]>, to: Vec<[f32; 3]>| made.into_iter().zip(to).map(|(made, to)| scheme::mix(made, to, variety)).collect();
        (towards(ramp, to_ramp), towards(round, to_round))
    } else {
        (ramp, round)
    };
    // each reader gets the shape it reads: a palette by brightness the ramp, one round its items the lit loop
    let palette = |rgb: &[[f32; 3]]| -> Vec<engine::Colour> { rgb.iter().map(|&colour| colour.into()).collect() };
    let colours = |wgsl: &str| if wgsl.contains("own_ramp(") { palette(&ramp) } else { palette(&round) };
    let mut took = false;
    if def.takes_colours() {
        clip.colours = colours(def.wgsl);
        if let Some(at) = colour_param {
            let low = if vibe.energy() > 2 { 0.7 } else { 0.5 };
            clip.params[at].value = clip.params[at].value.max(low + (1.0 - low) * rng.next());
        }
        if let Some(at) = def.params.iter().position(|(name, _)| *name == "Hue")
            && clip.params[at].modulation.is_none()
        {
            clip.params[at].value = hue;
        }
        // under FM's grey the source's own colours show nowhere: a Colourise after it does
        took = !greyed(clip);
    }
    for effect in &mut clip.effects {
        if let Some(def) = EFFECTS.iter().find(|def| def.name == effect.kind && def.takes_colours()) {
            effect.colours = colours(def.wgsl);
            took = true;
        }
    }
    if !took {
        // the Colourise takes the place of what coloured the chain before: one colour job per chain
        clip.effects.retain(|effect| job(&effect.kind) != Job::Colour);
        let mut tint = Effect::new(TINT)?;
        tint.colours = palette(&ramp);
        insert(&mut clip.effects, tint);
    }
    Some(if pulls && variety >= scheme::SCHEME_WINS { "Scheme".into() } else { hue_name(hue).into() })
}

/// A source measured this light (`LOOKS`) or lighter fills most of the frame with colour.
pub(crate) const FULL: f32 = 0.3;

/// Whether two hues make a harsh pair: across the wheel from each other with a yellow or green in
/// it (green / magenta, yellow / violet, the red / green Christmas pair; user's marks, 2026-11-15).
/// Pairs across the wheel without them (orange / blue, pink / cyan) are kept.
pub(crate) fn harsh(a: f32, b: f32) -> bool {
    let apart = (a - b).rem_euclid(1.0).min((b - a).rem_euclid(1.0));
    let yellow_green = |h: f32| (0.1..0.45).contains(&h.rem_euclid(1.0));
    apart > 0.3 && (yellow_green(a) || yellow_green(b))
}

/// The two shapes of a palette around `hue` for `vibe`, always `OWN_COLOURS` long so a Morph glides
/// from one to the next (it jumps between sizes), the hue last: a palette read by brightness
/// (Colourise) gives white line art the last one.
/// - The ramp, for a palette read by brightness, starts near black and runs to lit, so the darks
///   stay black and the picture keeps its contrast: all colours at full value washed the looks flat,
///   and darks of a colour turned the shaded 3D sources brown and murky (user's marks, 2026-11-15).
/// - The loop, for colours handed round items (`vivid`, `wheel`), keeps every colour lit, the hue
///   with at most one partner and a near-white accent; on a `full` source (one that fills the frame)
///   its third colour (the accent) goes deep instead, so one hue cannot flood the picture.
pub(crate) fn palette(hue: f32, vibe: Vibe, full: bool, rng: &mut Rng) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let hue = clean(hue, 1.0);
    // the partner sits across the wheel, or round to the side where across would be a harsh pair
    let partner = {
        let offsets = [0.5, 0.42, 0.58];
        let first = (rng.next() * 3.0) as usize;
        let across = (0..3).map(|at| offsets[(first + at) % 3]);
        // a hue at the edge of the yellows and greens counts as one: the palette's colours stray a little round it
        let fine = |offset: &f32| [-0.03, 0.0, 0.03].iter().all(|near| !harsh(hue + near, hue + offset));
        across.chain([0.25, -0.25, 0.2, -0.2]).find(fine).unwrap_or(0.0)
    };
    // which way round the neighbours of a Build or Chill lie
    let side = if rng.next() < 0.5 { 1.0 } else { -1.0 };
    let s = match vibe {
        Vibe::Drop | Vibe::Build => 0.85 + 0.15 * rng.next(),
        // soft is a calmer pairing, not a greyer colour: muted ones read "too grey", "muddy" (user's marks, 2026-11-16)
        Vibe::Chill => 0.75 + 0.15 * rng.next(),
        Vibe::Breakdown => 0.7 + 0.2 * rng.next(),
    };
    // (hue step, saturation, value), dark to light
    type Steps = [(f32, f32, f32); engine::OWN_COLOURS];
    let (ramp, round): (Steps, Steps) = match vibe {
        // two hues: the partner in the darks, the hue in the lights
        Vibe::Drop => (
            [(partner, 1.0, 0.1), (partner, 0.95, 0.7), (0.0, 0.95, 0.95), (0.0, s, 1.0)],
            [(0.0, s, 1.0), (partner, s, 1.0), (0.0, 0.2, 1.0), (0.0, s, 1.0)],
        ),
        // rising through its neighbours into the hue
        Vibe::Build => (
            [(-0.12 * side, 1.0, 0.1), (-0.06 * side, 1.0, 0.65), (0.0, 0.95, 0.95), (0.0, s, 1.0)],
            [(-0.1 * side, s, 1.0), (-0.05 * side, s, 1.0), (0.0, 0.3, 1.0), (0.0, s, 1.0)],
        ),
        // close and soft
        Vibe::Chill => (
            [(0.08 * side, 0.8, 0.1), (0.04 * side, 0.7, 0.6), (0.0, s, 0.9), (0.0, s, 1.0)],
            [(0.08 * side, s, 0.9), (0.04 * side, s, 1.0), (-0.04 * side, s, 0.9), (0.0, s, 1.0)],
        ),
        // one hue, deep in the darks and paler in the lights
        Vibe::Breakdown => (
            [(0.0, 1.0, 0.1), (0.0, 0.95, 0.55), (0.0, 0.75, 0.85), (0.0, s, 1.0)],
            [(0.0, s, 0.6), (0.0, s * 0.6, 1.0), (0.0, s, 0.8), (0.0, s, 1.0)],
        ),
    };
    let mut round = round;
    if full {
        round[2].2 = 0.12;
    }
    let make = |steps: Steps| {
        (steps.iter()).map(|(step, saturation, value)| hsv(clean(deep(hue + step, *value), *saturation), *saturation, *value)).collect()
    };
    (make(ramp), make(round))
}

/// A dark colour's hue moved off the yellows, which go olive and brown when dark: deep amber goes
/// red, deep lime goes green.
pub(crate) fn deep(hue: f32, value: f32) -> f32 {
    let hue = hue.rem_euclid(1.0);
    match hue {
        _ if value >= 0.6 => hue,
        _ if (0.1..0.2).contains(&hue) => 0.02,
        _ if (0.2..0.3).contains(&hue) => 0.36,
        _ => hue,
    }
}

/// The olive band, where a coloured hue reads as mud however lit: ambers, yellows and limes were
/// the palettes most marked ugly (user's marks, 2026-11-16: "poop strudel", orange and lime ramps).
pub(crate) const MUD: std::ops::Range<f32> = 0.1..0.28;

/// A coloured hue moved out of `MUD` to its nearer edge: orange or green. A pale one (a near-white
/// accent) keeps its hue: there it is only a warm or cool white.
pub(crate) fn clean(hue: f32, saturation: f32) -> f32 {
    let hue = hue.rem_euclid(1.0);
    match hue {
        _ if saturation < 0.4 || !MUD.contains(&hue) => hue,
        _ if hue < 0.19 => 0.06,
        _ => 0.33,
    }
}

/// Take the colour out of `clip` by `amount` (0..1) of the way to black and white: the source's
/// Colour or Palette down, the effects that colour the picture gone, the effects whose Colour keeps
/// the picture's own colour turned to white. None where it had no colour to lose.
pub(crate) fn drain(clip: &mut Clip, amount: f32, rng: &mut Rng) -> Option<String> {
    let def = generator(clip)?;
    if amount <= 0.0 || rng.next() >= (amount * 1.5).min(1.0) {
        return None;
    }
    pad(clip, def);
    let before = clip.clone();
    for (param, (name, _)) in clip.params.iter_mut().zip(def.params) {
        if matches!(*name, "Colour" | "Palette") && param.modulation.is_none() {
            param.value *= 1.0 - amount;
        }
    }
    let mut kept = Vec::new();
    for effect in clip.effects.drain(..) {
        let colours = COLOURFUL.contains(&effect.kind.as_str()) || COLOURS.contains(&effect.kind.as_str());
        if !colours || rng.next() >= amount * 1.2 {
            kept.push(effect);
        }
    }
    clip.effects = kept;
    for effect in &mut clip.effects {
        if MONO.contains(&effect.kind.as_str()) {
            nudge(effect, "Colour", -amount);
        }
    }
    (*clip != before).then(|| if amount > 0.6 { "Black and white" } else { "Paler" }.into())
}
