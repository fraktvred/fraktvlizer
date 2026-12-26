//! The changes a 3D Jam tile makes to the picked source: the seeded draws, which presets suit a
//! form, and each kind of change (build, look, tweak, a new body, motion, less), put together by
//! `variants_in`.

use super::*;

/// What every tile of a round shares: what the eight offered so far (a preset is offered once a round)
/// and whether one tile builds a mesh already (the pictures engine keeps 24 meshes).
struct Round<'a> {
    heat: f32,
    /// What the source's body is like: which presets suit it.
    form: Form,
    /// The Colour mood, -1..1 (Perform's Jam's slider): above 0 colourful presets, rows and colours
    /// moving; below 0 monochrome ones and colours taken out. 0: as before it was built.
    colour: f32,
    /// Values a mapping drives, by (child id, value; None for the object's own values): kept as they are.
    kept: &'a [(Option<u32>, usize)],
    used: Vec<&'static str>,
    mesh: bool,
    /// Values a tile of the round set moving, by (child id, value; None: the object's own): no two
    /// tiles move the same one.
    moving: Vec<(Option<u32>, usize)>,
}

impl Round<'_> {
    fn kept(&self, child: Option<u32>, index: usize) -> bool {
        self.kept.contains(&(child, index))
    }

    /// A row left as it is: switched off (the user's), an imported animation, of no preset this build
    /// has, or holding a mapped or modulated value (swapping or dropping it would take that away).
    fn fixed(&self, child: &Child) -> bool {
        !child.enabled
            || child.kind == "Clip"
            || preset(&child.kind).is_none()
            || child.params.iter().enumerate().any(|(index, param)| param.modulation.is_some() || self.kept(Some(child.id), index))
    }
}

/// The streams one change draws from: which preset or row, and the values, apart, so a value that
/// moved changes no choice of a preset or row.
struct Draws {
    pick: Rng,
    values: Rng,
}

fn stream(seed: u64, tile: usize, change: usize, what: u64) -> Rng {
    // xorshift's first numbers of neighbouring seeds are close: run it in before use (as Perform's Jam)
    let mut rng = Rng((seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (tile as u64 + 1).wrapping_mul(0xd1b5_4a32_d192_ed03)
        ^ (change as u64 + 1).wrapping_mul(0x94d0_49bb_1331_11eb)
        ^ what.wrapping_mul(0x6a09_e667_f3bc_c909))
        | 1);
    (0..4).for_each(|_| _ = rng.next());
    rng
}

/// One of `items` by `rng`, None for none.
fn one<T: Copy>(items: &[T], rng: &mut Rng) -> Option<T> {
    (!items.is_empty()).then(|| items[((rng.next() * items.len() as f32) as usize).min(items.len() - 1)])
}

/// One of `items` by `rng`, each as likely as its weight (one draw, as `one`); None for none.
fn weighted<T: Copy>(items: &[(T, f32)], rng: &mut Rng) -> Option<T> {
    let total: f32 = items.iter().map(|(_, weight)| weight.max(0.0)).sum();
    if total <= 0.0 {
        return one(&items.iter().map(|(item, _)| *item).collect::<Vec<_>>(), rng);
    }
    let mut left = rng.next() * total;
    for (item, weight) in items {
        left -= weight.max(0.0);
        if left < 0.0 {
            return Some(*item);
        }
    }
    items.last().map(|(item, _)| *item)
}

/// How much value `name` of preset `def` changes what a tile shows, 0 to about 1. Post-Processing
/// values are Perform's measured strengths (`jam::STRENGTH`: they are those effects); the 3D presets'
/// are guesses from their texts, untried, as Perform's were before the measure. Under `jam::WEAK`
/// Mutate and Motion leave a value (Dice still throws it), and the stronger the likelier: in Perform's
/// sheets a tile that moved a faint value read as the source again (user's marks, 2026-11-15).
pub(super) fn shows(def: &engine::PresetDef, name: &str) -> f32 {
    if def.kind == PresetKind::Post {
        return crate::jam::value_strength(def.name, name);
    }
    match (def.name, name) {
        // where a bend or pinch sits, how soon a pulse settles, a snap's length, a cloner's spread in time
        (_, "Centre" | "Falloff" | "Decay" | "Glide" | "Offset" | "Second") => 0.05,
        // Pulse's Axis only shows under a Stretch, Chrome's Sheen only on a Colour
        ("Pulse", "Axis") | ("Chrome", "Sheen") => 0.05,
        ("Explode" | "Burst", "Tumble") | ("Melt", "Spread") | ("Beads", "Drift") | ("Chrome", "Rough") => 0.08,
        ("Strobe", "Length") | ("Trail", "Gap" | "Fade") => 0.1,
        // the light swung, a rim or wrap widened, a halo: seen, but the object stays as it was
        ("Studio", "Turn") | ("Neon rim", "Width") | ("Backlit", "Spread") | ("Particles", "Glow") | ("Orbit", "Tilt") => 0.2,
        // shows, but kept rare: Bounce's squash was too silly for the user (2026-11-20)
        ("Pulse", "Stretch") => 0.2,
        ("Explode", "Chaos") => 0.2,
        // Spin's Back changes how it turns, not the shape: seen on text and logos, rarely moved
        ("Spin", "Back") => 0.3,
        (_, "Strength") => 0.3,
        (_, "Lines" | "Bands" | "Outline" | "Line" | "Spacing" | "Gap" | "Density" | "Scale" | "Width") => 0.5,
        // how far it moves, reshapes or grows, how many: the shape itself
        _ => 1.0,
    }
}

/// `shows` for the object's own value `index`: its Size reshapes the frame, as a text's or an SVG's
/// Depth turns a flat sign into a block; a turn of a round body barely shows, of a flat one it does.
fn own_shows(index: usize, form: Form) -> f32 {
    if index == 0 || index == engine::DEPTH_VALUE || form == Form::Flat { 1.0 } else { 0.4 }
}

/// Post-Processing Jam leaves out on a 3D source besides Perform's `NOT_OFFERED` (guesses, untried):
/// Exposure alone only brightens a white object, so its tile would read as the source again.
/// Chromatic aberration was here until it followed the object's edges (2026-11-20).
pub(super) const FAINT_POST: [&str; 1] = ["Exposure"];

pub(super) fn kind_of(child: &Child) -> Option<PresetKind> {
    preset(&child.kind).map(|def| def.kind)
}

/// Where a kind's rows sit among the others: an imported animation first, then what moves the
/// object, what reshapes it, what multiplies it, then how it is drawn and its pictures' effects.
fn order(kind: PresetKind) -> u8 {
    match kind {
        PresetKind::Clip => 0,
        PresetKind::Animate => 1,
        PresetKind::Deform => 2,
        PresetKind::Clone => 3,
        PresetKind::Surface | PresetKind::Light => 4,
        PresetKind::Post => 5,
    }
}

/// The row a new child of `kind` goes to: after the last row that comes before or with it.
pub(super) fn row_for(object: &Object, kind: PresetKind) -> usize {
    object.children.iter().rposition(|child| kind_of(child).is_some_and(|other| order(other) <= order(kind))).map_or(0, |row| row + 1)
}

/// What a source's body is like, for which changes suit it (user, 2026-11-20: the tiles must fit the
/// shape jammed on, text and SVGs most).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// A common shape: plain, few faces.
    Solid,
    /// Text, an SVG or the Plane: flat and wide, and text is there to be read.
    Flat,
    /// A crazy or Generative shape: intricate already, its mesh dense.
    Sculpture,
    /// An imported model.
    Model,
}

pub(crate) fn form(body: &Body) -> Form {
    match body {
        Body::Text { .. } | Body::Svg { .. } => Form::Flat,
        Body::Shape(name) if name == "Plane" => Form::Flat,
        Body::Shape(_) => Form::Solid,
        // the depth camera's cloud is as dense and uneven as a sculpture
        Body::Crazy { .. } | Body::Generative { .. } | Body::DepthCamera => Form::Sculpture,
        Body::File(_) | Body::Model(_) => Form::Model,
    }
}

/// How likely a tile brings preset `name` onto a body of `form`: 1 as any other, 0 never. Guesses from
/// what each does to such a body, untried.
fn suits(form: Form, name: &str) -> f32 {
    match form {
        // read first: moves that keep the words whole, deforms along the line (`ALONG_THE_LINE`) and
        // lights that draw the letters' outline
        Form::Flat => match name {
            "Wobble" | "Twist" | "Bend" | "Wave" | "Chrome" | "Hologram" | "Neon rim" | "Backlit" | "Beam" | "Neon" | "Slices" => 2.0,
            "Orbit" | "Taper" | "Melt" | "Particles" | "Strobe" | "Edges" | "Halftone" | "Tumble" => 0.6,
            "Roll" | "Squeeze" | "Points" | "Pixelate" | "Dither" | "Threshold" => 0.4,
            // tear the words apart or blur them into lumps
            "Explode" | "Burst" | "Swarm" | "Blow away" | "Noise" | "Turbulence" | "Beads" => 0.15,
            _ => 1.0,
        },
        // few faces: big shards and clean lines show best on them; a cube of cubes is still a cube
        Form::Solid => match name {
            "Explode" | "Burst" | "Blow away" | "Wireframe" | "Twist" | "Noise" | "Tumble" => 1.5,
            "Voxels" => 0.5,
            _ => 1.0,
        },
        // intricate already: the surface shows it, deforms blur it, and its dense lines tangle
        Form::Sculpture => match name {
            "Particles" | "Points" | "Chrome" | "Neon rim" | "Backlit" | "Tumble" => 1.5,
            "Explode" | "Burst" | "Blow away" | "Turbulence" | "Noise" | "Melt" => 0.4,
            "Wireframe" | "Beads" => 0.3,
            _ => 1.0,
        },
        Form::Model => match name {
            "Explode" | "Melt" => 0.6,
            _ => 1.0,
        },
    }
}

/// Deforms that read best along a flat body's line (its width, `AXES` Across): a word twisted into a
/// ribbon, bent into an arc, a wave running along it, tapering to its end.
pub(super) const ALONG_THE_LINE: [&str; 4] = ["Twist", "Bend", "Wave", "Taper"];

/// Whether a row of `object` moves it on its own (an Animate row but Stutter, a Clip, a drifting deform):
/// what a Stutter has to step.
fn moves(object: &Object) -> bool {
    object.children.iter().any(|child| {
        child.enabled
            && child.kind != "Stutter"
            && (matches!(kind_of(child), Some(PresetKind::Animate | PresetKind::Clip))
                || matches!(
                    child.kind.as_str(),
                    "Noise"
                        | "Wave"
                        | "Turbulence"
                        | "Ripple"
                        | "Burst"
                        | "Slices"
                        | "Tunnel"
                        | "Morph"
                        | "Swarm"
                        | "Magnet"
                        | "Impact"
                        | "Blow away"
                ))
    })
}

/// The presets of `kinds` a change may bring, each with how well it suits the body (`suits`): none the
/// object has (on or off) and none offered by an earlier tile of the round.
fn offered(object: &Object, kinds: &[PresetKind], round: &Round) -> Vec<(&'static str, f32)> {
    presets()
        .filter(|def| kinds.contains(&def.kind))
        .filter(|def| object.children.iter().all(|child| child.kind != def.name) && !round.used.contains(&def.name))
        // what Perform's Jam never offers, at the user's word (Film grain: too faint or jarring)
        .filter(|def| !crate::jam::NOT_OFFERED.contains(&def.name) && !FAINT_POST.contains(&def.name))
        // Stutter steps the motion above it: on a still object its tile would show nothing new
        .filter(|def| def.name != "Stutter" || moves(object))
        .map(|def| (def.name, suits(round.form, def.name) * (MOOD * round.colour * colourful(def.name)).exp()))
        .filter(|(_, weight)| *weight > 0.0)
        .collect()
}

pub(super) fn count(object: &Object, kind: PresetKind) -> usize {
    object.children.iter().filter(|child| kind_of(child) == Some(kind)).count()
}

fn under_cap(object: &Object, kind: PresetKind) -> bool {
    CAPS.iter().find(|(capped, _)| *capped == kind).is_none_or(|(_, most)| count(object, kind) < *most)
}

/// At least `least` from `value`, to the side with room (a coin where both have it, drawn either way
/// so a moved value changes no later draw).
fn away(value: f32, least: f32, rng: &mut Rng) -> f32 {
    let (coin, how) = (rng.next(), rng.next());
    let up = if value + least > 1.0 {
        false
    } else if value - least < 0.0 {
        true
    } else {
        coin < 0.5
    };
    let far = least + (1.0 - least) * how * 0.5;
    if up { (value + far).min(1.0) } else { (value - far).max(0.0) }
}

/// Value `index` of `def` moved by `to` from where it is: a stepped one lands on another step.
fn moved(def: &engine::PresetDef, index: usize, before: f32, to: f32) -> f32 {
    match def.reading(index) {
        Reading::Steps(steps) => {
            let (was, count) = (steps.index(before), steps.count());
            let mut now = steps.index(to);
            if now == was {
                now = if was + 1 < count { was + 1 } else { was.saturating_sub(1) };
            }
            steps.value(now)
        }
        _ => to,
    }
}

/// A new child of `name` at its defaults, nudged a little (`dice`: all the way), Colour left white; on
/// a flat body a deform of `ALONG_THE_LINE` runs along its width.
fn fresh(name: &'static str, id: u32, dice: bool, round: &Round, rng: &mut Rng) -> Option<Child> {
    let heat = round.heat;
    let mut child = Child::with_id(name, id)?;
    let def = preset(name)?;
    for (index, (param, (value_name, _))) in child.params.iter_mut().zip(def.params).enumerate() {
        let draw = rng.next();
        if *value_name == "Colour" {
            // white unless the mood is colourful: then, the likelier the higher, a hue of the draw's
            let lit = matches!(def.kind, PresetKind::Surface | PresetKind::Light);
            if lit && round.colour > 0.0 && rng.next() < round.colour {
                param.value = on_the_wheel(draw);
            }
            continue;
        }
        let to = if dice { draw } else { (param.value + (draw * 2.0 - 1.0) * (0.05 + 0.15 * heat)).clamp(0.0, 1.0) };
        param.value = match def.reading(index) {
            Reading::Steps(steps) => steps.value(steps.index(to)),
            _ => to,
        };
        if *value_name == "Axis" && round.form == Form::Flat && ALONG_THE_LINE.contains(&name) {
            param.value = engine::AXES.value(1);
        }
    }
    Some(child)
}

/// `new` takes the place of row `row`, with the old row's Colour where both have one: Jam never
/// touches a Colour (hard rule 2), where the tree's Replace with starts the new one white.
fn swap(object: &mut Object, row: usize, mut new: Child) -> String {
    let old = &object.children[row];
    let colour = |child: &Child| preset(&child.kind)?.params.iter().position(|(name, _)| *name == "Colour");
    if let (Some(from), Some(to)) = (colour(old), colour(&new))
        && let Some(param) = old.params.get(from)
    {
        new.params[to] = param.clone();
    }
    let label = format!("{} → {}", old.kind, new.kind);
    object.children[row] = new;
    label
}

/// A row of Animate or Deform added (bold: diced), or one swapped for another of its kind.
/// Never a Clone: each copy draws the whole object again, nine tiles at once (user, 2026-11-19).
fn build(object: &mut Object, bold: bool, ids: &mut impl FnMut() -> u32, round: &mut Round, draws: &mut Draws) -> Option<String> {
    const KINDS: [PresetKind; 2] = [PresetKind::Animate, PresetKind::Deform];
    let room: Vec<PresetKind> = KINDS.into_iter().filter(|kind| under_cap(object, *kind)).collect();
    let addable: Vec<(&'static str, f32)> = offered(object, &room, round)
        .into_iter()
        .filter(|(name, _)| preset(name).is_some_and(|def| def.kind != PresetKind::Clip))
        .collect();
    let swappable: Vec<usize> = (0..object.children.len())
        .filter(|row| kind_of(&object.children[*row]).is_some_and(|kind| KINDS.contains(&kind)) && !round.fixed(&object.children[*row]))
        .collect();
    // the hotter, the likelier the bold tile adds a row thrown all the way, else it swaps one
    let swaps = draws.pick.next() >= if bold { 0.4 + 0.5 * round.heat } else { 1.0 };
    let (add, row) = (weighted(&addable, &mut draws.pick), one(&swappable, &mut draws.pick));
    match (add, row) {
        (Some(name), _) if !swaps || row.is_none() => {
            let child = fresh(name, ids(), bold, round, &mut draws.values)?;
            let kind = kind_of(&child)?;
            object.children.insert(row_for(object, kind), child);
            round.used.push(name);
            Some(format!("+ {name}"))
        }
        (_, Some(row)) => {
            let kind = kind_of(&object.children[row])?;
            let name = weighted(&offered(object, &[kind], round), &mut draws.pick)?;
            let new = fresh(name, ids(), bold, round, &mut draws.values)?;
            round.used.push(name);
            Some(swap(object, row, new))
        }
        _ => None,
    }
}

/// Bold: the Surface swapped (one added where there is none). Mild: the Light swapped or added,
/// or a Post-Processing row added or swapped. A Surface or Light switched off is the user's: left alone.
fn look(object: &mut Object, bold: bool, ids: &mut impl FnMut() -> u32, round: &mut Round, draws: &mut Draws) -> Option<String> {
    let one_only = |object: &mut Object, kind: PresetKind, round: &mut Round, draws: &mut Draws, id: u32| {
        let row = object.children.iter().position(|child| kind_of(child) == Some(kind));
        if row.is_some_and(|row| round.fixed(&object.children[row])) {
            return None;
        }
        let name = weighted(&offered(object, &[kind], round), &mut draws.pick)?;
        let new = fresh(name, id, false, round, &mut draws.values)?;
        round.used.push(name);
        Some(match row {
            Some(row) => swap(object, row, new),
            None => {
                object.children.insert(row_for(object, kind), new);
                format!("+ {name}")
            }
        })
    };
    let post = |object: &mut Object, round: &mut Round, draws: &mut Draws, id: u32| {
        let rows: Vec<usize> = (0..object.children.len())
            .filter(|row| kind_of(&object.children[*row]) == Some(PresetKind::Post) && !round.fixed(&object.children[*row]))
            .collect();
        let (name, row) = (weighted(&offered(object, &[PresetKind::Post], round), &mut draws.pick)?, one(&rows, &mut draws.pick));
        let new = fresh(name, id, false, round, &mut draws.values)?;
        round.used.push(name);
        if under_cap(object, PresetKind::Post) || row.is_none() {
            if !under_cap(object, PresetKind::Post) {
                return None;
            }
            object.children.insert(row_for(object, PresetKind::Post), new);
            return Some(format!("+ {name}"));
        }
        Some(swap(object, row?, new))
    };
    let id = ids();
    // a Surface switched off (or mapped) leaves the bold tile the mild one's change
    if bold && let Some(label) = one_only(object, PresetKind::Surface, round, draws, id) {
        return Some(label);
    }
    if draws.pick.next() < 0.5 {
        one_only(object, PresetKind::Light, round, draws, id).or_else(|| post(object, round, draws, id))
    } else {
        post(object, round, draws, id).or_else(|| one_only(object, PresetKind::Light, round, draws, id))
    }
}

/// Tweak, bold: one row's values all the way (the tree's Dice). Mild: Mutate, one value (two when
/// hot) moved far enough to see, or once a round the body's own value: a crazy shape's Shape on its
/// steps or a Generative's Seed (each a new mesh), or a Generative's Drift.
fn tweak(object: &mut Object, bold: bool, round: &mut Round, draws: &mut Draws) -> Option<String> {
    // values that may move: not Colour, not a beat rate (Every: as Perform's Jam, timings never move
    // on their own), not mapped, not modulated, on rows that are the user's to jam. Dice still throws Every.
    let movable = |object: &Object| -> Vec<(usize, usize, bool, f32)> {
        let mut spots = Vec::new();
        for (row, child) in object.children.iter().enumerate() {
            let Some(def) = preset(&child.kind) else { continue };
            // a Clone's values are left alone: a Count thrown up multiplies what every tile draws
            if !child.enabled || child.kind == "Clip" || def.kind == PresetKind::Clone {
                continue;
            }
            for (index, (name, _)) in def.params.iter().enumerate() {
                let modulated = child.params.get(index).is_some_and(|param| param.modulation.is_some());
                let lit = matches!(def.kind, PresetKind::Surface | PresetKind::Light);
                let seen = if *name == "Colour" { if lit { round.colour } else { 0.0 } } else { shows(def, name) };
                if (*name != "Colour" || seen > 0.0) && !modulated && !round.kept(Some(child.id), index) {
                    spots.push((row, index, *name == "Every", seen));
                }
            }
        }
        spots
    };
    let spots = movable(object);
    if bold {
        // a row with a value that shows: Dice on a light's Turn alone reads as the source again
        let strong = |spot: &&(usize, usize, bool, f32)| !spot.2 && spot.3 >= crate::jam::WEAK;
        let mut rows: Vec<usize> = spots.iter().filter(strong).map(|(row, ..)| *row).collect();
        if rows.is_empty() {
            rows = spots.iter().map(|(row, ..)| *row).collect();
        }
        rows.dedup();
        let row = one(&rows, &mut draws.pick)?;
        let child = &mut object.children[row];
        let kept: Vec<usize> = (0..child.params.len().max(8)).filter(|index| round.kept(Some(child.id), *index)).collect();
        super::super::tree::dice(child, &kept, &mut draws.values);
        return Some(format!("Dice {}", child.kind));
    }
    // a grey mood: the likelier the lower, a coloured row turns white
    if round.colour < 0.0 && draws.pick.next() < -round.colour {
        let coloured: Vec<(usize, usize)> = colour_spots(object, round.kept)
            .into_iter()
            .filter(|(row, index, _)| object.children[*row].params.get(*index).is_some_and(|param| param.value > 0.0))
            .map(|(row, index, _)| (row, index))
            .collect();
        if let Some((row, index)) = one(&coloured, &mut draws.pick) {
            object.children[row].params[index].value = 0.0;
            return Some(format!("White {}", object.children[row].kind));
        }
    }
    let body = body_value(object, round);
    // the body's own value takes the tile half the time where it can, always where no row can
    let on_body = draws.pick.next() < 0.5 || spots.iter().all(|(_, _, every, _)| *every);
    if let Some(which) = body.filter(|_| on_body) {
        return Some(move_body(object, which, round, draws));
    }
    // far enough to see: Perform's Mutate moves at least 0.3 (its sheets' "same as live" marks)
    let least = 0.25 + 0.2 * round.heat;
    let spot = |(row, index, _, shows): &(usize, usize, bool, f32)| ((*row, *index), *shows);
    let mut free: Vec<((usize, usize), f32)> =
        spots.iter().filter(|(_, _, every, shows)| !every && *shows >= crate::jam::WEAK).map(spot).collect();
    // only faint values left: one of them still beats a tile that changes nothing
    if free.is_empty() {
        free = spots.iter().filter(|(_, _, every, _)| !every).map(spot).collect();
    }
    let mut names = Vec::new();
    for _ in 0..1 + usize::from(round.heat > 0.5) {
        let Some((row, index)) = weighted(&free, &mut draws.pick) else { break };
        free.retain(|(spot, _)| *spot != (row, index));
        let child = &mut object.children[row];
        let def = preset(&child.kind)?;
        while child.params.len() < def.params.len() {
            child.params.push(engine::Param::new(def.params[child.params.len()].1));
        }
        let before = child.params[index].value;
        child.params[index].value = if def.params[index].0 == "Colour" {
            on_the_wheel(draws.values.next())
        } else {
            moved(def, index, before, away(before, least, &mut draws.values))
        };
        names.push(format!("{} {}", child.kind, def.params[index].0));
    }
    (!names.is_empty()).then(|| format!("Mutate {}", names.join(", ")))
}

/// The name of a common, crazy or Generative body: the one a Shape tile may swap.
pub(super) fn body_name(body: &Body) -> Option<&str> {
    match body {
        Body::Shape(name) | Body::Crazy { name, .. } | Body::Generative { name, .. } => Some(name),
        _ => None,
    }
}

/// Shape: another body, the rows kept. Mild: another of its family (common, crazy, Generative); bold:
/// one of another family. Text and an SVG keep their words and drawing (`flat_body`); a model is the
/// user's own and keeps its body, as does one whose own value is mapped or moving. A crazy or Generative one builds a mesh: one tile a round may.
/// A source still named after its body takes the new one's name.
fn new_body(object: &mut Object, bold: bool, round: &mut Round, draws: &mut Draws) -> Option<String> {
    if matches!(object.body, Body::Text { .. } | Body::Svg { .. }) {
        return flat_body(object, bold, round, draws);
    }
    let own = match &object.body {
        Body::Crazy { shape, .. } => Some(shape),
        Body::Generative { drift, .. } => Some(drift),
        _ => None,
    };
    if own.is_some_and(|param| param.modulation.is_some()) || round.kept(None, engine::DEPTH_VALUE) {
        return None;
    }
    let was = body_name(&object.body)?.to_string();
    let family = |body: &Body| std::mem::discriminant(body);
    let generative =
        |name: &str| Body::Generative { name: name.into(), seed: 0.5, density: 0.5, swirl: 0.5, drift: engine::Param::new(0.3) };
    let candidates: Vec<(Body, &'static str)> = (engine::SHAPES.iter().map(|name| (Body::Shape((*name).into()), *name)))
        .chain(engine::CRAZY.iter().map(|def| (Body::Crazy { name: def.name.into(), shape: engine::Param::new(0.5) }, def.name)))
        .chain(engine::GENERATIVE.iter().map(|def| (generative(def.name), def.name)))
        .filter(|(body, name)| *name != was && !round.used.contains(name) && (!round.mesh || matches!(body, Body::Shape(_))))
        .collect();
    let wanted: Vec<usize> = (0..candidates.len()).filter(|at| (family(&candidates[*at].0) == family(&object.body)) != bold).collect();
    let all: Vec<usize> = (0..candidates.len()).collect();
    let at = one(if wanted.is_empty() { &all } else { &wanted }, &mut draws.pick)?;
    let (mut new, name) = candidates[at].clone();
    if let Body::Generative { seed, .. } = &mut new {
        *seed = draws.values.next();
    }
    round.mesh |= !matches!(new, Body::Shape(_));
    round.used.push(name);
    if object.name == was {
        object.name = name.into();
    }
    object.body = new;
    Some(format!("{was} → {name}"))
}

/// Shape on text or an SVG: the words and the drawing stay (the user's own). Bold: text in another
/// bundled font (a font file of the user's stays), an SVG's Bevel thrown, each a new mesh, one a round;
/// else, and mild, the Depth thrown far (it scales the mesh, so it glides). Nothing while the Depth is
/// mapped or moving.
fn flat_body(object: &mut Object, bold: bool, round: &mut Round, draws: &mut Draws) -> Option<String> {
    if bold && !round.mesh {
        match &mut object.body {
            Body::Text { font, .. } if engine::FONTS.contains(&font.as_str()) => {
                let others: Vec<&'static str> =
                    engine::FONTS.iter().copied().filter(|other| *other != font.as_str() && !round.used.contains(other)).collect();
                if let Some(new) = one(&others, &mut draws.pick) {
                    let label = format!("{font} → {new}");
                    *font = new.into();
                    round.used.push(new);
                    round.mesh = true;
                    return Some(label);
                }
            }
            Body::Svg { bevel, .. } => {
                let was = *bevel;
                *bevel = away(was, 0.4, &mut draws.values);
                round.mesh = true;
                return Some(if *bevel > was { "Rounder bevel" } else { "Sharper bevel" }.into());
            }
            _ => {}
        }
    }
    let (Body::Text { depth, .. } | Body::Svg { depth, .. }) = &mut object.body else { return None };
    if depth.modulation.is_some() || round.kept(None, engine::DEPTH_VALUE) {
        return None;
    }
    let was = depth.value;
    depth.value = away(was, if bold { 0.45 } else { 0.25 + 0.2 * round.heat }, &mut draws.values);
    Some(if depth.value > was { "Deeper" } else { "Flatter" }.into())
}

/// The body's own value a Tweak tile may move.
#[derive(Clone, Copy)]
enum BodyValue {
    /// A crazy shape's Shape, on its steps: a new mesh.
    Steps,
    /// A Generative's Seed, on hundredths as Dice does: a new mesh.
    Seed,
    /// A Generative's Drift: no mesh.
    Drift,
}

fn body_value(object: &Object, round: &Round) -> Option<BodyValue> {
    let free = |param: &engine::Param| param.modulation.is_none() && !round.kept(None, engine::DEPTH_VALUE);
    match &object.body {
        Body::Crazy { shape, .. } if free(shape) && !round.mesh => Some(BodyValue::Steps),
        Body::Generative { .. } if !round.mesh => Some(BodyValue::Seed),
        Body::Generative { drift, .. } if free(drift) => Some(BodyValue::Drift),
        _ => None,
    }
}

fn move_body(object: &mut Object, which: BodyValue, round: &mut Round, draws: &mut Draws) -> String {
    let (step, reach) = (draws.values.next(), draws.values.next());
    match (&mut object.body, which) {
        (Body::Crazy { shape, .. }, BodyValue::Steps) => {
            round.mesh = true;
            let steps = engine::SHAPE_STEPS as i32;
            let was = (shape.value * engine::SHAPE_STEPS).round() as i32;
            let by = 1 + (reach * (1.0 + 5.0 * round.heat)) as i32;
            let by = if step < 0.5 { by } else { -by };
            let now = if (0..=steps).contains(&(was + by)) { was + by } else { (was - by).clamp(0, steps) };
            shape.value = now as f32 / engine::SHAPE_STEPS;
            "Mutate Shape".into()
        }
        (Body::Generative { seed, .. }, BodyValue::Seed) => {
            round.mesh = true;
            let was = (*seed * 100.0).round();
            let mut now = (step * 100.0).round();
            if now == was {
                now = (now + 1.0) % 101.0;
            }
            *seed = now / 100.0;
            "New seed".into()
        }
        (Body::Generative { drift, .. }, _) => {
            drift.value = away(drift.value, 0.15 + 0.25 * round.heat, &mut draws.values);
            "Mutate Drift".into()
        }
        _ => "Mutate".into(),
    }
}

/// Values the drums may hit: sizes and amounts, which a hit pushes out and lets fall back (Depth: text
/// or an SVG punching out on the kick).
pub(super) const HIT: [&str; 5] = ["Amount", "Size", "Strength", "Radius", "Depth"];

/// Values an LFO drifts: turns, and the amounts of what bends or twists.
fn drifts(preset: Option<&str>, name: &str) -> bool {
    matches!(name, "Turn" | "Tilt" | "Roll") || (matches!(preset, Some("Twist" | "Bend" | "Wobble" | "Wave")) && name == "Amount")
}

/// Where a value Motion may set moving is: a row's (by row) or one of the object's own values
/// (`Object::own_value`: Placement, and a text's or an SVG's Depth).
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Row(usize, usize),
    Own(usize),
}

/// Motion, bold: the drums (Kick, Bass or Hats) on a size or an amount, always pushing it up. Mild: an
/// LFO drifting a turn or a bend, or a Random glide on any value. Never on Colour, a beat rate, a
/// stepped value, a mapped or an already moving one (as Perform's Jam).
fn motion(object: &mut Object, bold: bool, round: &mut Round, draws: &mut Draws) -> Option<String> {
    use engine::{Modulation, Shape as Wave, Source as Signal};
    // every spot that may move, with its preset's name and the value's
    let mut spots: Vec<(Spot, Option<&'static str>, &'static str, f32)> = Vec::new();
    for (row, child) in object.children.iter().enumerate() {
        let Some(def) = preset(&child.kind) else { continue };
        // Strobe's 3-a-second latch does not hold a modulated Strength, so nothing sets it moving
        if !child.enabled || child.kind == "Clip" || child.kind == "Strobe" || def.kind == PresetKind::Clone {
            continue;
        }
        for (index, (name, _)) in def.params.iter().enumerate() {
            let moving = child.params.get(index).is_some_and(|param| param.modulation.is_some());
            let stepped = matches!(def.reading(index), Reading::Steps(_));
            let taken = round.moving.contains(&(Some(child.id), index));
            // a faint value set moving reads as the source again; a colour moves in a colourful mood
            let lit = matches!(def.kind, PresetKind::Surface | PresetKind::Light);
            let seen = if *name == "Colour" { if lit { round.colour } else { 0.0 } } else { shows(def, name) };
            if (*name != "Colour" || seen > 0.0)
                && !stepped
                && !moving
                && !taken
                && !round.kept(Some(child.id), index)
                && seen >= crate::jam::WEAK
            {
                spots.push((Spot::Row(row, index), Some(def.name), name, seen));
            }
        }
    }
    let depth = match &object.body {
        Body::Text { depth, .. } | Body::Svg { depth, .. } => Some(depth),
        _ => None,
    };
    let own = [0, 4, 5, 6].map(|index| (index, Some(object.placement(index)))).into_iter();
    for (index, param) in own.chain([(engine::DEPTH_VALUE, depth)]) {
        let Some(param) = param else { continue };
        if param.modulation.is_none() && !round.moving.contains(&(None, index)) && !round.kept(None, index) {
            let name = object.own_name(index).unwrap_or("Depth");
            spots.push((Spot::Own(index), None, name, own_shows(index, round.form)));
        }
    }
    // which signal, and which spots it may take, chosen before any value is read
    let lfo = draws.pick.next() < 0.5;
    let signal = if bold {
        [Signal::Kick, Signal::Bass, Signal::Hats][((draws.pick.next() * 3.0) as usize).min(2)]
    } else if lfo && spots.iter().any(|(_, preset, name, _)| drifts(*preset, name) || *name == "Colour") {
        Signal::Lfo
    } else {
        Signal::Random
    };
    let fits = |preset: Option<&str>, name: &str| match signal {
        Signal::Lfo => drifts(preset, name) || name == "Colour",
        Signal::Random => true,
        _ => HIT.contains(&name),
    };
    // the stronger the likelier, as Perform's Motion
    let fitting: Vec<(usize, f32)> = (0..spots.len()).filter(|at| fits(spots[*at].1, spots[*at].2)).map(|at| (at, spots[at].3)).collect();
    let (spot, preset_name, name, _) = spots[weighted(&fitting, &mut draws.pick)?];
    let (reach, period) = (draws.values.next(), draws.values.next());
    let (amount, beats, gate) = match signal {
        // drums hit hard and always up; gated so they read as hits (Perform's Kick / Bass 0.3, Hats 0.2)
        Signal::Kick | Signal::Bass | Signal::Hats => {
            (0.25 + 0.35 * reach * (0.5 + round.heat), 1.0, if signal == Signal::Hats { 0.2 } else { 0.3 })
        }
        // slow: a few bars a sweep, never a beat rate of its own that moves
        _ => (0.15 + 0.25 * reach * (0.5 + round.heat), [8.0, 16.0, 32.0][((period * 3.0) as usize).min(2)], 0.0),
    };
    let perlin = engine::random::RandomKind::Perlin;
    let random = if signal == Signal::Random { crate::jam::settled(perlin, &mut draws.values) } else { None };
    let source = match signal {
        Signal::Lfo => "LFO",
        Signal::Random => random.as_ref().map_or("Random", |random| random.kind.name()),
        Signal::Kick => "Kick",
        Signal::Bass => "Bass",
        Signal::Hats => "Hats",
        _ => "Music",
    };
    let modulation = Modulation { source: signal, amount: amount.min(1.0), shape: Wave::Sine, beats, gate, random, ..Default::default() };
    round.moving.push(match spot {
        Spot::Row(row, index) => (Some(object.children[row].id), index),
        Spot::Own(index) => (None, index),
    });
    let param = match spot {
        Spot::Row(row, index) => {
            let child = &mut object.children[row];
            let def = preset(&child.kind)?;
            while child.params.len() < def.params.len() {
                child.params.push(engine::Param::new(def.params[child.params.len()].1));
            }
            &mut child.params[index]
        }
        Spot::Own(index) => object.own_value(index)?.2,
    };
    // room for a hit to go up: the value comes down where it sits too high to show it
    if matches!(signal, Signal::Kick | Signal::Bass | Signal::Hats) {
        param.value = param.value.min(1.0 - modulation.amount);
    }
    // a colour gliding from white would only pale and back: it starts in the middle of the hues
    if name == "Colour" && param.value < LIT.0 {
        param.value = on_the_wheel(0.5);
    }
    param.modulation = Some(modulation);
    Some(match preset_name {
        Some(preset_name) => format!("{source} → {preset_name} {name}"),
        None => format!("{source} → {name}"),
    })
}

/// The tile that takes something away: a row of a kind not locked dropped (not a Clip, not one switched
/// off, mapped or moving), or, Motion free, a modulation stilled that no mapping holds.
/// Says which kind of thing went: Effects for a row, Motion for a modulation.
fn less(object: &mut Object, locks: [bool; 4], round: &Round, draws: &mut Draws) -> Option<(Kind, String)> {
    let rows: Vec<usize> =
        if locks[1] { Vec::new() } else { (0..object.children.len()).filter(|row| !round.fixed(&object.children[*row])).collect() };
    let moving: Vec<(usize, usize)> = if locks[3] {
        Vec::new()
    } else {
        (object.children.iter().enumerate())
            .filter(|(_, child)| child.enabled && child.kind != "Clip")
            .flat_map(|(row, child)| {
                (child.params.iter().enumerate())
                    .filter(move |(index, param)| param.modulation.is_some() && !round.kept(Some(child.id), *index))
                    .map(move |(index, _)| (row, index))
            })
            .collect()
    };
    let total = rows.len() + moving.len();
    let at = ((draws.pick.next() * total as f32) as usize).min(total.checked_sub(1)?);
    if at < rows.len() {
        let gone = object.children.remove(rows[at]);
        return Some((Kind::Effects, format!("− {}", gone.kind)));
    }
    let (row, index) = moving[at - rows.len()];
    let child = &mut object.children[row];
    child.params[index].modulation = None;
    let name = preset(&child.kind).and_then(|def| def.params.get(index)).map_or("value", |(name, _)| name);
    Some((Kind::Motion, format!("Still {} {name}", child.kind)))
}

/// One change of `kind` to `object`, None when it has nothing to change. Undone when it would leave
/// rows the engine does not draw (past its rows or copies), which a diced Count can do too.
fn change(
    object: &mut Object,
    kind: Kind,
    bold: bool,
    ids: &mut impl FnMut() -> u32,
    round: &mut Round,
    draws: &mut Draws,
) -> Option<String> {
    let before = object.clone();
    let mesh = round.mesh;
    let dropped = engine::not_drawn(object).len();
    let label = match kind {
        Kind::Shape => new_body(object, bold, round, draws),
        // a move or reshape row, or how it is drawn, by a coin; the other where the first has nothing
        Kind::Effects if draws.pick.next() < 0.5 - 0.25 * round.colour.abs() => {
            build(object, bold, ids, round, draws).or_else(|| look(object, bold, ids, round, draws))
        }
        Kind::Effects => look(object, bold, ids, round, draws).or_else(|| build(object, bold, ids, round, draws)),
        Kind::Tweak => tweak(object, bold, round, draws),
        Kind::Motion => motion(object, bold, round, draws),
    };
    if label.is_none() || engine::not_drawn(object).len() > dropped || *object == before {
        (*object, round.mesh) = (before, mesh);
        return None;
    }
    label
}

/// The eight tiles of `object` at `seed`: each the object with one thing changed (more when hot, from
/// `jam::MORE_CHANGES` on). `locks` by `Kind::ALL`: a locked kind changes nothing and its places go to
/// the free kinds (as Perform's). `kept`: values a mapping drives (child id, value; None: the object's own).
#[cfg(test)]
pub(crate) fn variants(object: &Object, seed: u64, heat: f32, locks: [bool; 4], kept: &[(Option<u32>, usize)]) -> Vec<Variant> {
    variants_in(object, seed, heat, 0.0, locks, kept)
}

/// `variants` in a Colour mood (-1..1, see `Round::colour`).
pub(crate) fn variants_in(
    object: &Object,
    seed: u64,
    heat: f32,
    colour: f32,
    locks: [bool; 4],
    kept: &[(Option<u32>, usize)],
) -> Vec<Variant> {
    let colour = if colour.is_finite() { colour.clamp(-1.0, 1.0) } else { 0.0 };
    let free: Vec<Kind> = Kind::ALL.into_iter().zip(locks).filter(|(_, locked)| !locked).map(|(kind, _)| kind).collect();
    // everything locked: the tiles change what they can rather than show the source eight times
    let free = if free.is_empty() { Kind::ALL.to_vec() } else { free };
    let mut round = Round { heat, kept, used: Vec::new(), mesh: false, moving: Vec::new(), form: form(&object.body), colour };
    (TILES.iter().enumerate())
        .map(|(tile, (kind, bold))| {
            let mut places = stream(seed, tile, 0, 0);
            let (kind, bold) = if free.contains(kind) { (*kind, *bold) } else { (free[tile % free.len()], places.next() < 0.5) };
            let mut slot = 0;
            let mut ids = || {
                slot += 1;
                placeholder(tile, slot)
            };
            let mut tile_object = object.clone();
            let draws = |change: usize| Draws { pick: stream(seed, tile, change, 1), values: stream(seed, tile, change, 2) };
            // key 2, once the tree has three rows: something taken away, and nothing else (approved board)
            if tile == 1
                && object.children.len() >= 3
                && let Some((kind, label)) = less(&mut tile_object, locks, &round, &mut draws(20))
            {
                return Variant { object: tile_object, kind, label: label.clone(), short: label, mesh: false, less: true };
            }
            // a kind with nothing to change hands the tile to another free kind, then to any built one
            let fallbacks = free.iter().chain(Kind::ALL.iter()).copied().filter(|other| *other != kind);
            let mut done = kind;
            let mut short = change(&mut tile_object, kind, bold, &mut ids, &mut round, &mut draws(0));
            for (at, other) in fallbacks.enumerate() {
                if short.is_some() {
                    break;
                }
                done = other;
                short = change(&mut tile_object, other, bold, &mut ids, &mut round, &mut draws(1 + at));
            }
            let short = short.unwrap_or_default();
            let mut label = short.clone();
            // hotter tiles change more kinds besides their own, in an order of the seed's
            let mut others: Vec<Kind> = free.iter().copied().filter(|other| *other != done).collect();
            for at in (1..others.len()).rev() {
                others.swap(at, ((places.next() * (at + 1) as f32) as usize).min(at));
            }
            let more = crate::jam::MORE_CHANGES.iter().filter(|from| heat >= **from).count();
            for (at, second) in others.into_iter().take(more).enumerate() {
                let bold = places.next() < 0.5;
                if let Some(more) = change(&mut tile_object, second, bold, &mut ids, &mut round, &mut draws(10 + at)) {
                    label = format!("{label}; {more}");
                }
            }
            let mesh = builds(&object.body, &tile_object.body);
            Variant { object: tile_object, kind: done, label, short, mesh, less: false }
        })
        .collect()
}

/// Whether `after` needs a mesh built that `before` did not: what a build reads changed (Depth only
/// scales the mesh and Drift only turns its parts, so neither builds). A common shape's mesh is made at once.
fn builds(before: &Body, after: &Body) -> bool {
    fn built(body: &Body) -> Option<String> {
        Some(match body {
            Body::Text { words, font, bevel, spacing, .. } => format!("text {words} {font} {bevel} {spacing}"),
            Body::Svg { path, bevel, .. } => format!("svg {path} {bevel}"),
            Body::Crazy { name, shape } => format!("crazy {name} {}", shape.value),
            Body::Generative { name, seed, density, swirl, .. } => format!("generative {name} {seed} {density} {swirl}"),
            Body::Shape(_) | Body::File(_) | Body::Model(_) | Body::DepthCamera => return None,
        })
    }
    built(after).is_some_and(|after| built(before).as_ref() != Some(&after))
}

/// Where `vivid`'s wheel is fully lit: the mesh shaders pale a Colour under an eighth towards white
/// (`tint`), and past a half it comes back the way it went.
const LIT: (f32, f32) = (0.125, 0.5);

/// A place `p` (0..1) along the lit part of the wheel (cyan, blue, violet, magenta, pink: no yellows or
/// greens to go muddy) as a Colour value, reflected at the ends rather than wrapped: the ends are far apart.
fn on_the_wheel(p: f32) -> f32 {
    let p = p.rem_euclid(2.0);
    LIT.0 + (LIT.1 - LIT.0) * if p > 1.0 { 2.0 - p } else { p }
}

/// The Colour values the Colour mood may move on `object`: each Surface's and Light's (Post's Colour
/// means the picture's own colour or white, so it stays), by (row, value), none switched off, mapped or moving.
pub(super) fn colour_spots(object: &Object, kept: &[(Option<u32>, usize)]) -> Vec<(usize, usize, PresetKind)> {
    let mut spots = Vec::new();
    for (row, child) in object.children.iter().enumerate() {
        let Some(def) = preset(&child.kind).filter(|def| matches!(def.kind, PresetKind::Surface | PresetKind::Light)) else { continue };
        let Some(index) = def.params.iter().position(|(name, _)| *name == "Colour") else { continue };
        let moving = child.params.get(index).is_some_and(|param| param.modulation.is_some());
        if child.enabled && !moving && !kept.contains(&(Some(child.id), index)) {
            spots.push((row, index, def.kind));
        }
    }
    spots
}

/// How colourful preset `name` makes a tile, -1 (it takes colour out: silver, flat greys, black and
/// white) to 1 (colours of its own: two lights, scan lines, neon). Weighs the presets by the Colour
/// mood as `suits` by the body. Guesses, untried.
pub(super) fn colourful(name: &str) -> f32 {
    match name {
        "Duo" | "Neon" | "RGB delay" => 1.0,
        "Hologram" | "Iridescent" | "Particles" => 0.7,
        "Neon rim" | "Beam" | "Star flare" => 0.5,
        "Beads" | "Points" | "Bloom" | "Halftone" | "Strobe" | "Trails" => 0.3,
        "Studio" | "Backlit" | "Toon" | "Wireframe" => -0.3,
        "Chrome" | "Edges" => -0.5,
        "Dither" => -0.6,
        "Threshold" => -0.9,
        _ => 0.0,
    }
}

/// How far the Colour mood leans the presets: a preset of colourfulness 1 at Colour 1 is e^MOOD as
/// likely as one of 0 (a guess).
const MOOD: f32 = 1.6;
