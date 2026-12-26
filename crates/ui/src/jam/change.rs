//! What a tile changes: a new source, effect, shape or motion, steered by its vibe, Heat and the mood, and
//! the vibe's pace, kick and tunnel touches.

use engine::random::{Random, RandomKind};

use super::*;

/// Heat above this lets a tile stray: outside its vibe's lists and its source's folder, values
/// thrown further, more effects and modulations at once (user, 2026-11-15: even at full Heat the
/// tiles were samey). `wild` is 0 up to here and 1 at the top.
pub(crate) const STRAY: f32 = 0.5;

pub(crate) fn wild(heat: f32) -> f32 {
    ((heat - STRAY) / (1.0 - STRAY)).clamp(0.0, 1.0)
}

/// From these Heats on a tile changes one kind more: two, three, then all four.
/// Up to 0.85 a tile changes at most two: three stacked read as another set altogether (user's
/// marks at Heat 0.7, 2026-11-16: "too far", "too many effects").
pub(crate) const MORE_CHANGES: [f32; 3] = [0.45, 0.85, 0.95];

/// How far a value may move either way at `heat`: a nudge when cool, most of its range when hot.
pub(crate) fn reach(heat: f32) -> f32 {
    0.05 + 0.55 * heat * heat
}

/// One of `pool` by weight: mostly the vibe's `fits`, one of `near` when there are none or a hot
/// tile strays (`wild`), and with `reach` (the mood's pull, 0..1) any of `pool`; each then weighed
/// by `mood`, so Light and Colour steer the choice towards what has their look. With no mood that
/// is the vibe's lists as before.
pub(crate) fn steered<'a>(
    rng: &mut Rng,
    fits: &[&'a str],
    near: &[&'a str],
    pool: &[&'a str],
    wild: f32,
    reach: f32,
    mood: impl Fn(&str) -> f32,
) -> Option<&'a str> {
    let stray = if fits.is_empty() { 1.0 } else { wild * 0.7 };
    let share = |of: &[&str], name: &str| if of.contains(&name) { 1.0 / of.len() as f32 } else { 0.0 };
    let weights: Vec<f32> = (pool.iter())
        .map(|name| {
            let vibe = (1.0 - stray) * share(fits, name) + stray * share(near, name);
            ((1.0 - reach) * vibe + reach / pool.len() as f32) * mood(name)
        })
        .collect();
    let total: f32 = weights.iter().sum();
    if total.is_nan() || total <= 0.0 {
        return None;
    }
    let mut at = rng.next() * total;
    for (name, weight) in pool.iter().zip(&weights) {
        if at < *weight {
            return Some(name);
        }
        at -= weight;
    }
    pool.iter().zip(&weights).rev().find(|(_, weight)| **weight > 0.0).map(|(name, _)| *name)
}

/// Move every value nothing holds by up to `reach` either way: not a modulated one, nor one
/// `clips::aims` keeps put. How many moved.
pub(crate) fn shake(params: &mut [Param], names: &[(&str, f32)], owner: &str, reach: f32, rng: &mut Rng) -> usize {
    let mut moved = 0;
    for (at, (param, (name, _))) in params.iter_mut().zip(names).enumerate() {
        if param.modulation.is_some() || clips::aims(owner, name) || crate::plugins::fixed(owner, at) {
            continue;
        }
        param.value = (param.value + (rng.next() * 2.0 - 1.0) * reach).clamp(0.0, 1.0);
        moved += 1;
    }
    moved
}

/// A new effect `name`: at its defaults when cool, its values thrown further the hotter and the
/// higher the vibe. Its own Kick, where it has one, goes with the vibe: on for a Drop, off for
/// the low ones.
pub(crate) fn fresh(name: &str, heat: f32, vibe: Vibe, rng: &mut Rng) -> Option<Effect> {
    let mut effect = Effect::new(name)?;
    let def = EFFECTS.iter().find(|def| def.name == name)?;
    let far = [0.5, 0.75, 1.0, 1.25][vibe.energy() - 1];
    shake(&mut effect.params, def.params, name, reach(heat) * heat * far, rng);
    if let Some(at) = def.params.iter().position(|(param, _)| *param == "Kick") {
        let kick = &mut effect.params[at].value;
        *kick = match vibe {
            Vibe::Drop => kick.max(0.6),
            Vibe::Build => *kick,
            Vibe::Chill | Vibe::Breakdown => 0.0,
        };
    }
    Some(effect)
}

/// The generator's and every effect's values filled in to their defaults where a clip from an
/// older show (or a new one) has fewer, so each can be found by position.
pub(crate) fn pad(clip: &mut Clip, def: &GeneratorDef) {
    for (_, default) in def.params.iter().skip(clip.params.len()) {
        clip.params.push(Param::new(*default));
    }
    for effect in &mut clip.effects {
        let Some(def) = EFFECTS.iter().find(|def| def.name == effect.kind) else { continue };
        for (_, default) in def.params.iter().skip(effect.params.len()) {
            effect.params.push(Param::new(*default));
        }
    }
}

/// A source's values that fill the picture as they rise. A Shape tile leans them with its vibe:
/// fuller for a Drop, sparser for a Breakdown.
pub(crate) const FULLER: &[&str] = &[
    "Density",
    "Count",
    "Detail",
    "Lines",
    "Strands",
    "Nodes",
    "Links",
    "Bands",
    "Rows",
    "Columns",
    "Arms",
    "Scatter",
    "Rough",
    "Streak",
    "Fill",
    "Width",
    "Thickness",
    "Glow",
    "Spark",
    "Shimmer",
    "Bolts",
];

/// Lean the `FULLER` values the vibe's way, by part of the room they have left; further when hot.
/// Light leans them too: fuller lights more of the picture.
pub(crate) fn lean(clip: &mut Clip, def: &GeneratorDef, vibe: Vibe, heat: f32, mood: Mood) {
    let by = match vibe {
        Vibe::Drop => 0.35,
        Vibe::Build => 0.15,
        Vibe::Chill => -0.15,
        Vibe::Breakdown => -0.35,
    } * (0.5 + 0.5 * heat);
    let by = (by + mood.light * 0.4).clamp(-0.6, 0.6);
    for (param, (name, _)) in clip.params.iter_mut().zip(def.params) {
        if FULLER.contains(name) && param.modulation.is_none() && !clips::aims(def.name, name) {
            let room = if by > 0.0 { 1.0 - param.value } else { param.value };
            param.value = (param.value + by * room).clamp(0.0, 1.0);
        }
    }
}

/// Change one thing of `kind` in `clip` (more of it when hot); what changed, in a few words. None
/// when there is nothing of that kind to change (every value already moves).
/// A `strict` tile keeps to its vibe however hot, so every energy is on offer in any eight.
#[allow(clippy::too_many_arguments)]
pub(crate) fn change(
    clip: &mut Clip,
    kind: Kind,
    bold: bool,
    vibe: Vibe,
    heat: f32,
    strict: bool,
    mood: Mood,
    homes: &Homes,
    room: &Room,
    media: &[Clip],
    used: &mut Vec<&'static str>,
    rng: &mut Rng,
) -> Option<String> {
    let def = varies(clip)?;
    let wild = wild(heat);
    // how far the vibe's lists may be left: never on a strict tile
    let stray = if strict { 0.0 } else { wild };
    // a media look has no values of its own: Shape and Motion move its chain's, given a form to move first
    let bare_media = |clip: &mut Clip, used: &mut Vec<&'static str>, rng: &mut Rng| {
        let formless = spots(clip, def).iter().all(|(_, owner, _)| !reshapes(owner));
        (plays_media(clip) && formless).then(|| shaped(clip, vibe, heat, room, used, rng)).flatten()
    };
    match kind {
        Kind::Source => {
            // the show's cameras and files: a media look's tile swaps to another now and then, a generator look's
            // comes back to one (user, 2026-12-04); on numbers of their own, so a show without media keeps its tiles
            let mut toss = Rng(rng.0 ^ 0x3c6e_f372_fe94_f82b);
            let chance = if plays_media(clip) { MEDIA_TO_MEDIA } else { TO_MEDIA };
            let others: Vec<&Clip> = media.iter().filter(|other| !same_source(other, clip)).collect();
            if toss.next() < chance
                && let Some(new) = one(&mut toss, &others)
            {
                let was = clip.generator.clone();
                take_source(clip, new);
                return Some(format!("{was} → {}", new.generator));
            }
            // a source keeps to its folder mostly: a jump to an unrelated one read "too far" (user's marks,
            // 2026-11-16); the bold tile leaves it sometimes, the hotter the likelier
            let leave = rng.next() < if bold { 0.35 + 0.65 * wild } else { wild * 0.6 };
            // a source that would clash with the chain it inherits, or is no look alone, is not offered; nor one that
            // draws only what a Kinect sees (Depth dust), black without one
            let fine = |other: &&GeneratorDef| {
                other.name != def.name
                    && !PLAIN.contains(&other.name)
                    && !other.reads_depth()
                    && !TEXTURES.contains(&other.name)
                    && !homes.refuses("source:", other.name)
                    && clip.effects.iter().all(|effect| !clashes(other.name, &effect.kind))
            };
            // the FFGL sources on offer are among them, in a folder of their own (`folder` knows none)
            let all_sources = || GENERATORS.iter().chain(room.sources());
            let others: Vec<&str> = all_sources().filter(fine).map(|other| other.name).collect();
            let others =
                if others.is_empty() { all_sources().map(|other| other.name).filter(|name| *name != def.name).collect() } else { others };
            // what would push the frame over its budget is left out (Settings › Benchmark), else the cheapest stays
            let chain: Vec<&str> = clip.effects.iter().map(|effect| effect.kind.as_str()).collect();
            let others = room.keep(others, &chain);
            let near: Vec<&str> = others.iter().copied().filter(|other| (folder(other) == folder(def.name)) != leave).collect();
            let near = unused(if near.is_empty() { others.clone() } else { near }, used);
            // a plugin no retag gave a home fits every vibe (`any_vibe`), as a plugin effect does
            let of_vibe = |other: &&str| homes.of(other).map_or(any_vibe(other), |home| home == vibe);
            let mut fits: Vec<&str> = near.iter().copied().filter(of_vibe).collect();
            if strict && fits.is_empty() {
                // the folder has none of the vibe: a strict tile leaves it rather than its vibe
                fits = unused(others.iter().copied().filter(of_vibe).collect(), used);
            }
            // a mood reaches past the folder and the vibe to any source that has its look, a strict tile less far
            let all = unused(others.clone(), used);
            // a breakdown goes for calm sources wherever it chooses from, its list and a stray alike; less as
            // the mood is turned, since Light and Colour asked for a look and must get it
            let pull = if vibe == Vibe::Breakdown { CALM_PULL * (1.0 - mood.strength()) } else { 0.0 };
            let calm = |name: &str| (-pull * busy(name)).exp();
            let name = steered(rng, &fits, &near, &all, stray, mood.pull(strict), |name| mood.source_weight(name) * calm(name))?;
            let new = all_sources().find(|other| other.name == name)?;
            used.push(new.name);
            // values are kept by position, so a value goes along only where the new source has one of that name; a
            // moving one stops where the new source reads that value in whole steps (Synapse's Size onto Gears')
            clip.params = (new.params.iter().enumerate())
                .map(|(at, (name, default))| {
                    let had = def.params.iter().position(|(old, _)| old == name).and_then(|index| clip.params.get(index));
                    let mut param = had.cloned().unwrap_or(Param::new(*default));
                    if jumps(new.name, at) {
                        param.modulation = None;
                    }
                    param
                })
                .collect();
            let was = std::mem::replace(&mut clip.generator, new.name.into());
            // leaving a camera or a file for the generator
            (clip.video, clip.feed, clip.device, clip.transport) = (None, None, None, Default::default());
            if wild > 0.0 {
                shake(&mut clip.params, new.params, new.name, reach(heat) * wild, rng);
            }
            Some(format!("{} → {}", crate::plugins::shown(&was), crate::plugins::shown(new.name)))
        }
        Kind::Effects => {
            // hot tiles change the chain more than once, and it may grow a step longer
            let steps = 1 + (wild * 2.0).round() as usize;
            // what this tile brought stays: a later step swapping it out again would be no change to show
            let mut brought = Vec::new();
            let mut said = Vec::new();
            // a breakdown also takes a glow off: no other tile ever takes one out (the chain's steps
            // leave glows be), so one brought in stayed on every look after it (2026-11-23: Star
            // flare on 246 auto picks in a row and on all 792 tiles offered from them)
            if vibe == Vibe::Breakdown
                && let Some(at) = clip.effects.iter().position(|effect| job(&effect.kind) == Job::Glow)
            {
                said.push(format!("− {}", clip.effects.remove(at).kind));
            } else if clip.effects.len() >= LONGEST && rng.next() < vibe.drops() {
                // and in any vibe a long chain may let a tone or glow go, beside the step (user, 2026-12-12:
                // Exposure, once in, stayed a whole set); in place of the step it left FM in too many rounds
                let dressing: Vec<usize> = (0..clip.effects.len()).filter(|at| !in_body(&clip.effects[*at].kind)).collect();
                if let Some(at) = one(rng, &dressing) {
                    said.push(format!("− {}", crate::plugins::shown(&clip.effects.remove(at).kind)));
                }
            }
            said.extend((0..steps).filter_map(|_| effects_step(clip, bold, vibe, heat, stray, mood, homes, room, used, &mut brought, rng)));
            (!said.is_empty()).then(|| said.join(", "))
        }
        Kind::Shape => {
            pad(clip, def);
            // the vibe is the way the values go, so a Drop's Shape tile is fuller than a Breakdown's; leaned first, so
            // that it cannot pull back the value the tile moves
            lean(clip, def, vibe, heat, mood);
            let formed = bare_media(clip, used, rng);
            joined([formed, reshape(clip, def, bold, heat, rng)])
        }
        Kind::Motion => {
            let formed = bare_media(clip, used, rng);
            // hot tiles set more than one thing moving
            let moves = 1 + (wild * 2.0).round() as usize;
            let said: Vec<String> = (0..moves).filter_map(|_| motion_step(clip, def, bold, vibe, wild, stray, homes, rng)).collect();
            joined([formed, (!said.is_empty()).then(|| said.join(", "))])
        }
    }
}

/// How likely a generator look's Source tile comes back to one of the show's cameras or files, and a
/// media look's goes to another of them rather than to a generator: "now and then" (user, 2026-12-04;
/// guesses, untried).
pub(crate) const TO_MEDIA: f32 = 0.15;
pub(crate) const MEDIA_TO_MEDIA: f32 = 0.3;

/// The parts of a tile's change that happened, one after the other.
fn joined(parts: [Option<String>; 2]) -> Option<String> {
    let said: Vec<String> = parts.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// A media look with nothing to reshape gets a form first, one of `SHAPING`, as a texture does: its
/// Shape and Motion tiles move the chain's values (user, 2026-12-04). None where every one is taken.
fn shaped(clip: &mut Clip, vibe: Vibe, heat: f32, room: &Room, used: &mut Vec<&'static str>, rng: &mut Rng) -> Option<String> {
    let jobs: Vec<Job> = clip.effects.iter().map(|had| job(&had.kind)).collect();
    let free: Vec<&str> = (SHAPING.iter().copied())
        .filter(|name| !jobs.contains(&job(name)) && !NOT_OFFERED.contains(name) && !vibe.never().contains(name))
        .collect();
    let chain: Vec<&str> = clip.effects.iter().map(|had| had.kind.as_str()).collect();
    let name = one(rng, &unused(room.keep(free, &chain), used))?;
    insert(&mut clip.effects, fresh(name, heat, vibe, rng)?);
    used.push(name);
    Some(format!("+ {name}"))
}

/// The generator's values a Shape or Motion tile may move: not held by a modulation, `clips::aims`,
/// `never_moves` or the mode picker (`idle`), not a colour (the finish sets those), and strong enough
/// that a move shows (`WEAK`).
pub(crate) fn movable(clip: &Clip, def: &GeneratorDef) -> Vec<usize> {
    let values: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
    (def.params.iter().enumerate())
        .filter(|(at, (name, _))| {
            clip.params.get(*at).is_some_and(|param| param.modulation.is_none())
                && !clips::aims(def.name, name)
                && !never_moves(name)
                && !crate::plugins::fixed(def.name, *at)
                && !def.idle(*at, &values)
                && !matches!(*name, "Colour" | "Palette" | "Hue")
                && strength(def.name, name) >= WEAK
        })
        .map(|(at, _)| at)
        .collect()
}

/// Whether moving `effect`'s values changes the look's form: not its colour, its glow or its grain,
/// which moved alone read as the live look again (user's marks, 2026-11-15).
pub(crate) fn reshapes(effect: &str) -> bool {
    !matches!(job(effect), Job::Colour | Job::Glow) && effect != "Film grain"
}

/// One of `of` by weight.
pub(crate) fn weighed(rng: &mut Rng, of: &[usize], weight: impl Fn(usize) -> f32) -> Option<usize> {
    let total: f32 = of.iter().map(|at| weight(*at)).sum();
    let mut left = rng.next() * total;
    of.iter()
        .copied()
        .find(|at| {
            left -= weight(*at);
            left < 0.0
        })
        .or(of.last().copied())
}

/// The Shape tile's change. Mutate moves one of the strong values (two when hot) far enough to see,
/// the stronger the likelier: the generator's, or an effect's in the chain (a source with little
/// range of its own still reshapes through its kaleidoscope or its warp). Dice throws every value of
/// the generator and makes sure its two strongest land well away from where they were. A nudge of
/// every value by 0.1 read as the live look again (user's marks, 2026-11-15: 3 of 36 Shape tiles
/// great). Says which value moved; None when nothing strong is free, so the tile changes another kind.
pub(crate) fn reshape(clip: &mut Clip, def: &GeneratorDef, bold: bool, heat: f32, rng: &mut Rng) -> Option<String> {
    let own = movable(clip, def);
    let by_own = |at: usize| strength(def.name, def.params[at].0);
    // to its far side: at least `least` from where it was, towards the side with room
    let away = |value: f32, least: f32, rng: &mut Rng| {
        let up = if value + least > 1.0 {
            false
        } else if value - least < 0.0 {
            true
        } else {
            rng.next() < 0.5
        };
        let far = least + (1.0 - least) * rng.next() * 0.5;
        if up { (value + far).min(1.0) } else { (value - far).max(0.0) }
    };
    if bold && !own.is_empty() {
        let before: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
        clips::dice(clip, &[], rng, false)?;
        let mut strongest = own.clone();
        strongest.sort_by(|a, b| by_own(*b).total_cmp(&by_own(*a)));
        for at in strongest.into_iter().take(2) {
            if (clip.params[at].value - before[at]).abs() < 0.35 {
                clip.params[at].value = away(before[at], 0.35, rng);
            }
        }
        return Some("Dice".into());
    }
    let all = spots(clip, def);
    let mut free: Vec<usize> = (0..all.len())
        .filter(|at| {
            let ((owner, index), effect, name) = all[*at];
            match owner {
                None => own.contains(&index),
                Some(_) => {
                    param(clip, all[*at].0).modulation.is_none() && !never_moves(name) && reshapes(effect) && strength(effect, name) >= WEAK
                }
            }
        })
        .collect();
    let by_strength = |at: usize| strength(all[at].1, all[at].2);
    let count = 1 + usize::from(heat > STRAY || bold);
    let mut moved = Vec::new();
    for _ in 0..count {
        let Some(at) = weighed(rng, &free, by_strength) else { break };
        free.retain(|other| *other != at);
        let least = (0.3 + 0.3 * heat).min(0.6);
        let value = &mut param_mut(clip, all[at].0).value;
        *value = away(*value, least, rng);
        let ((owner, _), effect, name) = all[at];
        moved.push(if owner.is_some() { format!("{effect} {name}") } else { name.to_string() });
    }
    (!moved.is_empty()).then(|| format!("Mutate {}", moved.join(", ")))
}

/// Add, replace or drop one effect of the chain. A chain holds one effect per `Job`, none that
/// clashes with its source, and a new one goes in at its job's place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn effects_step(
    clip: &mut Clip,
    bold: bool,
    vibe: Vibe,
    heat: f32,
    stray: f32,
    mood: Mood,
    homes: &Homes,
    room: &Room,
    used: &mut Vec<&'static str>,
    brought: &mut Vec<&'static str>,
    rng: &mut Rng,
) -> Option<String> {
    let wild = wild(heat);
    let longest = 3 + usize::from(wild > 0.5);
    // the tone, colour and glow that Colour and Light bring are not what a tile swaps or counts
    let bodies: Vec<usize> = (0..clip.effects.len()).filter(|at| in_body(&clip.effects[*at].kind)).collect();
    // a breakdown strips a longer chain back before it adds
    let strip = vibe == Vibe::Breakdown && bodies.len() >= 2;
    // below the cap a chain may shed too, the likelier the longer it is (user, 2026-12-12: until then every
    // Effects tile added until the chain was full, so chains sat at the cap)
    let shed = bodies.len() > 1 && rng.next() < vibe.drops() * bodies.len() as f32 / longest as f32;
    let add = bodies.is_empty() || (!strip && !shed && !bold && bodies.len() < longest);
    // what goes, when one goes, is preferably an effect of the other energy
    let mut out = None;
    if !add {
        let against = if vibe.energy() > 2 { [Vibe::Chill, Vibe::Breakdown] } else { [Vibe::Drop, Vibe::Build] };
        let clash: Vec<usize> = (bodies.iter().copied())
            .filter(|at| {
                let kind = clip.effects[*at].kind.as_str();
                homes.of(kind).map_or(any_vibe(kind), |home| against.contains(&home))
            })
            .collect();
        let old: Vec<usize> = bodies.iter().copied().filter(|at| !brought.contains(&clip.effects[*at].kind.as_str())).collect();
        let clash: Vec<usize> = clash.into_iter().filter(|at| old.contains(at)).collect();
        // what works against the mood goes first: a colour effect from a tile asked for black and white
        let fights: Vec<usize> = old.iter().copied().filter(|at| mood.effect_fit(&clip.effects[*at].kind) < 0.0).collect();
        let fights = if mood.strength() > 0.25 { fights } else { Vec::new() };
        let at = one(rng, &fights).or_else(|| one(rng, &clash)).or_else(|| one(rng, &old))?;
        if bodies.len() > 1 && (strip || shed || rng.next() < vibe.drops()) {
            return Some(format!("− {}", crate::plugins::shown(&clip.effects.remove(at).kind)));
        }
        out = Some(at);
    }
    let jobs: Vec<Job> = (clip.effects.iter().enumerate()).filter(|(at, _)| Some(*at) != out).map(|(_, had)| job(&had.kind)).collect();
    // a camera's or a file's label is a file name, which may be a generator's too
    let source = generator(clip).map_or("", |def| def.name);
    // a key effect lets the layers below through and HDR boost needs an HDR output: neither is a look alone; one
    // reading the depth (Depth lines) is black without a Kinect
    let free: Vec<&str> = (EFFECTS.iter())
        .filter(|effect| {
            !effect.keys()
                && !effect.brightens()
                && !effect.reads_depth()
                && clip.effects.iter().all(|had| had.kind != effect.name)
                && !jobs.contains(&job(effect.name))
                && !clashes(source, effect.name)
                && !dead(clip, effect.name)
                && !vibe.never().contains(&effect.name)
                && !NOT_OFFERED.contains(&effect.name)
                && !homes.refuses("fx+:", effect.name)
                && !(mood.scheme && super::scheme::OWN_PALETTE.contains(&effect.name))
        })
        .map(|effect| effect.name)
        .chain(room.plugins().filter(|kind| clip.effects.iter().all(|had| had.kind != *kind) && !jobs.contains(&job(kind))))
        .collect();
    // the effect going out is not stacked under the new one
    let stack: Vec<&str> = std::iter::once(source)
        .chain((clip.effects.iter().enumerate()).filter(|(at, _)| Some(*at) != out).map(|(_, had)| had.kind.as_str()))
        .collect();
    let free = unused(room.keep(free, &stack), used);
    // a texture alone is no look: it is wrapped round a form before anything else goes on it
    let bare = TEXTURES.contains(&source) && clip.effects.iter().all(|had| !SHAPING.contains(&had.kind.as_str()));
    let shaping: Vec<&str> = free.iter().copied().filter(|name| SHAPING.contains(name)).collect();
    let fits: Vec<&str> = if bare && !shaping.is_empty() {
        shaping
    } else {
        free.iter().copied().filter(|name| homes.of(name).map_or(any_vibe(name), |home| home == vibe)).collect()
    };
    let liked = |name: &str| if FAVOURED.contains(&name) { 2.0 } else { 1.0 };
    let stray = if bare { 0.0 } else { stray };
    let new = steered(rng, &fits, &free, &free, stray, mood.strength() * 0.5, |name| mood.effect_weight(name) * liked(name))?;
    // a plugin comes at its defaults: its toggles, choices and events are not values to throw
    let effect = match room.plugin(new) {
        Some(plugin) => plugin.clone(),
        None => fresh(new, heat, vibe, rng)?,
    };
    used.push(new);
    brought.push(new);
    let mut said = match out {
        Some(at) => format!("{} → {}", crate::plugins::shown(&clip.effects.remove(at).kind), crate::plugins::shown(new)),
        None => format!("+ {}", crate::plugins::shown(new)),
    };
    insert(&mut clip.effects, effect);
    // Thermal maps brightness to heat: on a lifted picture it glows hot instead of sinking into its cold
    // end. Two of the user's favourite lineages (about 100 looks, 2026-11-16) carry Exposure at full in
    // front of it, so it comes with one where nothing sets the tone yet.
    if new == "Thermal"
        && clip.effects.iter().all(|had| job(&had.kind) != Job::Tone)
        && let Some(mut lift) = Effect::new(EXPOSURE)
    {
        lift.params[0].value = 0.8 + 0.2 * rng.next();
        insert(&mut clip.effects, lift);
        said.push_str(", + Exposure");
    }
    // FM's grey lines look much better coloured (user, 2026-11-18): a Colourise comes after it where nothing
    // colours the chain, unless the mood asks for black and white. Acid (0.6) is the green / magenta pair.
    if GREYS.contains(&new)
        && mood.colour >= 0.0
        && clip.effects.iter().all(|had| job(&had.kind) != Job::Colour)
        && let Some(mut tint) = Effect::new(super::colour::TINT)
    {
        tint.params[0].value = [0.0, 0.2, 0.4, 0.8][(rng.next() * 3.99) as usize];
        insert(&mut clip.effects, tint);
        said.push_str(", + Colourise");
    }
    Some(said)
}

/// Take out of the chain what `vibe` never has (`Vibe::never`), the live look's own too; what went.
pub(crate) fn calm(clip: &mut Clip, vibe: Vibe) -> Vec<String> {
    let (gone, kept) = std::mem::take(&mut clip.effects).into_iter().partition(|effect| vibe.never().contains(&effect.kind.as_str()));
    clip.effects = kept;
    gone.into_iter().map(|effect: Effect| format!("− {}", crate::plugins::shown(&effect.kind))).collect()
}

/// A value a modulation can go on: the generator's (None) or an effect's by its place in the
/// chain, then the parameter's position.
pub(crate) type Spot = (Option<usize>, usize);

pub(crate) fn param(clip: &Clip, (owner, index): Spot) -> &Param {
    match owner {
        Some(effect) => &clip.effects[effect].params[index],
        None => &clip.params[index],
    }
}

pub(crate) fn param_mut(clip: &mut Clip, (owner, index): Spot) -> &mut Param {
    match owner {
        Some(effect) => &mut clip.effects[effect].params[index],
        None => &mut clip.params[index],
    }
}

/// Take out of a finished tile what the user refused (`Homes::refuses`) that `base` did not have:
/// the steps never choose it, but a finish may still bring it along (the Colourise a colour or FM
/// brings, a tunnel's roll).
pub(crate) fn refuse(clip: &mut Clip, base: &Clip, homes: &Homes) {
    if homes.1.is_empty() {
        return;
    }
    clip.effects.retain(|effect| base.effects.iter().any(|had| had.kind == effect.kind) || !homes.refuses("fx+:", &effect.kind));
    let had = |owner: &str, at: usize| {
        let params = if owner == base.generator {
            Some(&base.params)
        } else {
            base.effects.iter().find(|effect| effect.kind == owner).map(|effect| &effect.params)
        };
        params.and_then(|params| params.get(at)).is_some_and(|param| param.modulation.is_some())
    };
    let names = |owner: &str| {
        let def = GENERATORS.iter().find(|def| def.name == owner).map(|def| def.params);
        def.or_else(|| EFFECTS.iter().find(|def| def.name == owner).map(|def| def.params)).unwrap_or_default()
    };
    let owner = clip.generator.clone();
    let effects = clip.effects.iter_mut().flat_map(|effect| {
        let kind = effect.kind.as_str();
        effect.params.iter_mut().enumerate().map(move |(at, param)| (kind, at, param))
    });
    let own = clip.params.iter_mut().enumerate().map(|(at, param)| (owner.as_str(), at, param));
    for (owner, at, param) in own.chain(effects) {
        let refused = names(owner).get(at).is_some_and(|(name, _)| homes.refuses("mod.target:", &format!("{owner}.{name}")));
        if param.modulation.is_some() && refused && !had(owner, at) {
            param.modulation = None;
        }
    }
}

/// Take the modulation off every value that `jumps`: a look Jam starts from may carry one from before
/// the rule, a Favourite or the user's hand, and every tile would inherit the spasm.
pub(crate) fn settle_jumps(clip: &mut Clip) {
    let owner = clip.generator.clone();
    let effects = clip.effects.iter_mut().flat_map(|effect| {
        let kind = effect.kind.as_str();
        effect.params.iter_mut().enumerate().map(move |(at, param)| (kind, at, param))
    });
    let own = clip.params.iter_mut().enumerate().map(|(at, param)| (owner.as_str(), at, param));
    for (owner, at, param) in own.chain(effects) {
        if jumps(owner, at) {
            param.modulation = None;
        }
    }
}

/// Every value of a padded look, with its owner's name and its own. Effects whose values are not
/// for moving are left out: the tone Light moves, the beat effects (they hit already), keys, and
/// the Tunnel wrap that `tunnel` tunes.
pub(crate) fn spots(clip: &Clip, def: &GeneratorDef) -> Vec<(Spot, &'static str, &'static str)> {
    let mut all: Vec<_> = def.params.iter().enumerate().map(|(index, (name, _))| ((None, index), def.name, *name)).collect();
    for (at, effect) in clip.effects.iter().enumerate() {
        let Some(def) = EFFECTS.iter().find(|def| def.name == effect.kind) else { continue };
        if def.name == WRAP || def.keys() || matches!(job(def.name), Job::Tone | Job::Beat) {
            continue;
        }
        all.extend(def.params.iter().enumerate().map(|(index, (name, _))| ((Some(at), index), def.name, *name)));
    }
    all
}

/// Set one more value moving, or hold one still: a value of the generator or of an effect in the
/// chain. Each modulation has a job: the drums hit a size or a glow, LFOs drift a turn, a bend or
/// a colour, random values glide a stepped value to another step. A look with `MOST_MOVING`
/// values moving swaps one for the new one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn motion_step(
    clip: &mut Clip,
    def: &GeneratorDef,
    bold: bool,
    vibe: Vibe,
    wild: f32,
    stray: f32,
    homes: &Homes,
    rng: &mut Rng,
) -> Option<String> {
    pad(clip, def);
    let all = spots(clip, def);
    let shown = |at: usize| {
        let ((owner, _), effect, name) = all[at];
        if owner.is_some() { format!("{effect} {name}") } else { name.to_string() }
    };
    let values: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
    let still: Vec<usize> = (0..all.len())
        .filter(|at| {
            let (spot, owner, name) = all[*at];
            let free = param(clip, spot).modulation.is_none()
                && !clips::aims(owner, name)
                && !never_moves(name)
                && !jumps(owner, spot.1)
                && !homes.refuses("mod.target:", &format!("{owner}.{name}"));
            // a colour moving with the shape held reads as the live look again (user's marks, 2026-11-15), and so does a
            // value too weak to show
            let shows =
                strength(owner, name) >= WEAK && !matches!(name, "Colour" | "Palette" | "Hue") && (spot.0.is_none() || reshapes(owner));
            free && shows
                && match spot.0 {
                    None => !def.idle(spot.1, &values) && !crate::plugins::fixed(def.name, spot.1),
                    Some(_) => {
                        [Move::Hit, Move::Drift, Move::Step].iter().any(|how| suits(*how, name)) && !matches!(name, "Depth" | "Threshold")
                    }
                }
        })
        .collect();
    let moving: Vec<usize> = (0..all.len()).filter(|at| param(clip, all[*at].0).modulation.is_some()).collect();
    // a breakdown has no kick: what moves with the drums holds still instead
    let drums: Vec<usize> = (moving.iter().copied())
        .filter(|at| param(clip, all[*at].0).modulation.as_ref().is_some_and(|modulation| modulation.any_source(drummed)))
        .collect();
    if vibe == Vibe::Breakdown
        && let Some(at) = one(rng, &drums)
    {
        param_mut(clip, all[at].0).modulation = None;
        return Some(format!("{} holds still", shown(at)));
    }
    if still.is_empty() {
        // everything moves already: the change left is to hold one still
        let at = one(rng, &moving)?;
        param_mut(clip, all[at].0).modulation = None;
        return Some(format!("{} holds still", shown(at)));
    }
    // enough moves: one stops for the new one
    let mut stopped = None;
    if moving.len() >= MOST_MOVING + usize::from(wild > 0.5)
        && let Some(at) = one(rng, &moving)
    {
        param_mut(clip, all[at].0).modulation = None;
        stopped = Some(at);
    }
    // a hot tile may move it the way another vibe would
    // a breakdown strays only to another calm way to move, never to the drums or a rising ramp
    let ways: &[Vibe] = if vibe == Vibe::Breakdown { &[Vibe::Chill, Vibe::Breakdown] } else { &Vibe::ALL };
    let recipe = if stray > 0.0 && rng.next() < stray * 0.5 { one(rng, ways)? } else { vibe };
    use engine::Shape::{Decay, Saw, Sine};
    let (source, shape, beats) = match (recipe, bold) {
        // a look may hit the kick more than once, the generator's own Kick beside: "one hit per look" left the drums
        // to Random on nearly every Drop (user, 2026-11-16: steering is to learn which hits look good together)
        (Vibe::Drop, false) => (one(rng, &[Source::Kick, Source::Kick, Source::Bass])?, Decay, 1.0),
        // Random glides (Sine): held values that cut read as flicker, "if it morphed, it would look good" (user's
        // marks, 2026-11-16)
        (Vibe::Drop, true) => (Source::Random, Sine, one(rng, &[1.0, 2.0])?),
        (Vibe::Build, false) => (Source::Hats, Decay, 1.0),
        // a ramp that climbs over a phrase
        (Vibe::Build, true) => (Source::Lfo, Saw, one(rng, &[8.0, 16.0])?),
        (Vibe::Chill, false) => (Source::Lfo, Sine, one(rng, &[8.0, 16.0])?),
        (Vibe::Chill, true) => (Source::Random, Sine, one(rng, &[4.0, 8.0])?),
        (Vibe::Breakdown, false) => (Source::Lfo, Sine, 32.0),
        // a slow glide: following the Mid band twitched with every vocal and pad hit (user, 2026-11-17)
        (Vibe::Breakdown, true) => (Source::Random, Sine, 16.0),
    };
    let how = match (source, shape) {
        (Source::Kick | Source::Bass | Source::Hats | Source::Mid, _) => Move::Hit,
        // the Drop's random values go to a step value: a count or a fold that glides through its steps
        (Source::Random, _) if recipe == Vibe::Drop => Move::Step,
        _ => Move::Drift,
    };
    // Mid on a glow swells what was lit already: it read as the live look (user's marks, 2026-11-16; Kick on it is fine)
    let lit_only = |name: &str| source == Source::Mid && matches!(name, "Glow" | "Flash" | "Shimmer" | "Spark");
    let liked: Vec<usize> = still.iter().copied().filter(|at| suits(how, all[*at].2) && !lit_only(all[*at].2)).collect();
    // no fitting value: any still one of the generator, but never a colour on the drums (with only colours left, nothing)
    let rest: Vec<usize> = (still.iter().copied())
        .filter(|at| all[*at].0.0.is_none() && (how != Move::Hit || !matches!(all[*at].2, "Colour" | "Palette" | "Hue")))
        .filter(|at| !lit_only(all[*at].2))
        .collect();
    let by_strength = |at: usize| strength(all[at].1, all[at].2);
    let Some(at) = weighed(rng, if liked.is_empty() { &rest } else { &liked }, by_strength) else {
        return stopped.map(|at| format!("{} holds still", shown(at)));
    };
    // the low vibes move less, hot tiles more; a weaker value further, so that its swing shows
    let reach = if recipe.energy() > 2 { 0.4 + 0.5 * rng.next() } else { 0.2 + 0.3 * rng.next() };
    let size = (reach * (1.0 + 0.6 * wild)).max((0.09 / by_strength(at)).min(0.8)).min(1.0);
    let value = &mut param_mut(clip, all[at].0).value;
    let amount = if how == Move::Hit {
        // a hit goes up (a kick that dims reads as a fault), from a rest low enough for it to show
        *value = value.min(1.0 - size * 0.6);
        size
    } else if *value < 0.5 {
        // towards the side of the range with more room, so the move shows
        size
    } else {
        -size
    };
    // drums gated so they read as hits, not as the band's wash; pads and voice follow the whole level (guesses, untried)
    let gate = match source {
        Source::Kick | Source::Bass => 0.3,
        Source::Hats => 0.2,
        _ => 0.0,
    };
    // a Drop's steps come round again, so they sit on the bar; a slow drift wanders
    let kind = if recipe == Vibe::Drop { RandomKind::Loop } else { RandomKind::Perlin };
    let random = if source == Source::Random { settled(kind, rng) } else { None };
    let named = random.as_ref().map_or(source_name(source), |random| random.kind.name().to_string());
    param_mut(clip, all[at].0).modulation = Some(Modulation { source, amount, shape, beats, gate, random, ..Default::default() });
    Some(format!("{named} → {}", shown(at)))
}

/// Every other Random a Motion tile sets going has a type of its own: Perlin, or a Loop that never changes (user,
/// 2026-12-26). Both glide all the way, as Jam's Random always does. The rest keep the plain glide. Guesses, untried.
pub(crate) fn settled(kind: RandomKind, rng: &mut Rng) -> Option<Box<Random>> {
    if rng.next() < 0.5 {
        return None;
    }
    let steps = if rng.next() < 0.5 { 4 } else { 8 };
    // the seed from Jam's own draws: the tiles are worked out anew every frame
    let seed = (rng.next() * (1 << 24) as f32) as u32;
    let mut random = Random { kind, glide: 1.0, octaves: 2, steps, lock: 1.0, seed, ..Random::default() };
    random.mend();
    Some(Box::new(random))
}

/// What already moves goes along with the vibe: faster for a Drop, slower and softer for Chill
/// and Breakdown. Only the timing and the reach change, never what moves. Each vibe pulls towards
/// its own range and stops there, so three picks of one vibe do not run the timings to an end
/// (halving on every pick left every LFO at one beat).
pub(crate) fn pace(clip: &mut Clip, vibe: Vibe) {
    // the Tunnel wrap's roll is `tunnel`'s
    let effects = clip.effects.iter_mut().filter(|effect| effect.kind != WRAP).flat_map(|effect| effect.params.iter_mut());
    for modulation in clip.params.iter_mut().chain(effects).filter_map(|param| param.modulation.as_mut()) {
        paced(modulation, vibe);
        modulation.with.iter_mut().for_each(|with| paced(&mut with.modulation, vibe));
    }
}

fn paced(modulation: &mut Modulation, vibe: Vibe) {
    let timed = matches!(modulation.source, Source::Lfo | Source::Random);
    match vibe {
        Vibe::Drop if timed && modulation.beats > 4.0 => modulation.beats = (modulation.beats / 2.0).max(4.0),
        Vibe::Chill if timed && modulation.beats < 8.0 => modulation.beats = (modulation.beats * 2.0).min(8.0),
        Vibe::Breakdown if timed && modulation.beats < 16.0 => modulation.beats = (modulation.beats * 2.0).min(16.0),
        Vibe::Chill if drummed(modulation.source) => modulation.amount = modulation.amount.clamp(-0.5, 0.5),
        Vibe::Breakdown if drummed(modulation.source) => modulation.amount = modulation.amount.clamp(-0.3, 0.3),
        _ => {}
    }
}

/// Moves with the drums.
fn drummed(source: Source) -> bool {
    matches!(source, Source::Kick | Source::Bass | Source::Hats)
}

/// The look's own answer to the kick (the Kick value most generators and some effects have) goes
/// with the vibe: a Drop's generator hits hard, Chill softly, a Breakdown not at all. Amounts are
/// guesses until played.
pub(crate) fn kick(clip: &mut Clip, vibe: Vibe) {
    let Some(def) = generator(clip) else { return };
    pad(clip, def);
    let set = |param: &mut Param, up: bool| {
        if param.modulation.is_none() {
            param.value = match vibe {
                Vibe::Drop if up => param.value.max(0.7),
                Vibe::Chill => param.value.min(0.3),
                Vibe::Breakdown => 0.0,
                _ => param.value,
            };
        }
    };
    if let Some(at) = def.params.iter().position(|(name, _)| *name == "Kick") {
        set(&mut clip.params[at], true);
    }
    for effect in &mut clip.effects {
        let own =
            EFFECTS.iter().find(|def| def.name == effect.kind).and_then(|def| def.params.iter().position(|(name, _)| *name == "Kick"));
        if let Some(at) = own {
            set(&mut effect.params[at], false);
        }
    }
}

/// A tunnel this tile brought in (a tunnel source, or a Tunnel wrap the live look lacks) gets a shape
/// of its own: its sides and its curve drawn, not the defaults or the last source's (user, 2026-11-17:
/// most tunnels on offer had the default sides and ran straight). Bend and Lift measure weak in
/// `STRENGTH`, so Shape tiles never move them; this is where they vary. Where the live look already flies
/// down a tunnel, a new one keeps its Bend and Lift (user, 2026-11-17): a transition into a tunnel curving
/// elsewhere jumped.
pub(crate) fn curve(clip: &mut Clip, base: &Clip, rng: &mut Rng) {
    // Tunnel bend runs straight at 0 and curves one way only, the others are straight at 0.5; a curve is
    // carried between them as how far from straight
    let straight_at_zero = |owner: &str| owner == "Tunnel bend";
    let off = |owner: &str, value: f32| if straight_at_zero(owner) { value * 0.5 } else { value - 0.5 };
    let read = |owner: &str, params: &[Param], names: &[(&str, f32)]| {
        let at = |name: &str| names.iter().position(|(had, _)| *had == name).and_then(|at| params.get(at));
        Some((off(owner, at("Bend")?.value), off(owner, at("Lift")?.value)))
    };
    let live = (generator(base).and_then(|def| read(def.name, &base.params, def.params))).or_else(|| {
        let def = EFFECTS.iter().find(|def| def.name == WRAP)?;
        let wrap = base.effects.iter().find(|effect| effect.kind == WRAP)?;
        read(WRAP, &wrap.params, def.params)
    });
    let draw = |params: &mut [Param], names: &[(&str, f32)], owner: &str, rng: &mut Rng| {
        let zero = straight_at_zero(owner);
        // where Sides has a round end: 1 on Tunnel bend and Tunnel lines, 0 on the Tunnel wrap; Tunnel's and
        // Tunnel frames' Sides are polygons all the way
        let round = match owner {
            "Tunnel bend" | "Tunnel lines" => Some(1.0),
            WRAP => Some(0.0),
            _ => None,
        };
        for (param, (name, _)) in params.iter_mut().zip(names) {
            if param.modulation.is_some() {
                continue;
            }
            let on = |off: f32| if zero { (off.abs() * 2.0).min(1.0) } else { (0.5 + off).clamp(0.0, 1.0) };
            match (*name, live) {
                // a third keep round, or a draw between the ends would never land on it
                ("Sides", _) => param.value = round.filter(|_| rng.next() < 0.35).unwrap_or_else(|| rng.next()),
                ("Bend", Some((bend, _))) => param.value = on(bend),
                ("Lift", Some((_, lift))) => param.value = on(lift),
                // a quarter stay straight that way, so not every tunnel turns away
                ("Bend" | "Lift", None) if rng.next() < 0.25 => param.value = on(0.0),
                ("Bend" | "Lift", None) => {
                    let by = 0.12 + 0.33 * rng.next();
                    param.value = on(if zero || rng.next() < 0.5 { by } else { -by });
                }
                _ => {}
            }
        }
    };
    if clip.generator != base.generator
        && let Some(def) = generator(clip)
    {
        draw(&mut clip.params, def.params, def.name, rng);
    }
    if base.effects.iter().all(|effect| effect.kind != WRAP)
        && let Some(def) = EFFECTS.iter().find(|def| def.name == WRAP)
    {
        for effect in clip.effects.iter_mut().filter(|effect| effect.kind == WRAP) {
            draw(&mut effect.params, def.params, WRAP, rng);
        }
    }
}

/// The effect `tunnel` tunes, and its parameters by name (stored by position, looked up so a new one
/// in the middle cannot point this at the wrong slider).
pub(crate) const WRAP: &str = "Tunnel wrap";

/// A Tunnel wrap in the look goes with the vibe: where nothing turns it yet, it rolls the slower
/// the calmer the vibe. It gets the vibe's Pace only where
/// this tile brought the tunnel in: a Morph between two paces would make the flight jump.
pub(crate) fn tunnel(clip: &mut Clip, base: &Clip, vibe: Vibe) {
    let Some(def) = EFFECTS.iter().find(|def| def.name == WRAP) else { return };
    let at = |name: &str| def.params.iter().position(|(param, _)| *param == name);
    let (Some(pace), Some(roll)) = (at("Pace"), at("Roll")) else { return };
    // Pace's steps are floor(p * 4.99): 0 its own pace, 0.25 a length every 2 bars, 0.5 every bar, 0.75 every 2 beats
    let (flight, turn) = match vibe {
        Vibe::Drop => (0.75, 16.0),
        Vibe::Build => (0.5, 32.0),
        Vibe::Chill => (0.0, 64.0),
        Vibe::Breakdown => (0.25, 128.0),
    };
    let added = base.effects.iter().all(|effect| effect.kind != WRAP);
    for effect in clip.effects.iter_mut().filter(|effect| effect.kind == WRAP) {
        // a tunnel from a show saved before these parameters has fewer
        for (_, default) in def.params.iter().skip(effect.params.len()) {
            effect.params.push(Param::new(*default));
        }
        if added {
            effect.params[pace].value = flight;
        }
        if effect.params[roll].modulation.is_none() {
            effect.params[roll].modulation = Some(Modulation {
                source: Source::Lfo,
                amount: 1.0,
                shape: engine::Shape::Saw,
                beats: turn,
                gate: 0.0,
                ..Default::default()
            });
        }
    }
}
