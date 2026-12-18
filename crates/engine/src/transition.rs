//! How a layer changes from one clip to the next, and the A/B crossfader. Plain data like the rest
//! of the show; the renderer reads a running `Fade` and draws both clips.
use serde::{Deserialize, Serialize};

use crate::{Clip, Colour, EFFECTS, Effect, GENERATORS, Modulation, Object, Param, Signals};

/// How two pictures mix: a layer onto what is below it (`Layer::blend`, `Group::blend`) and the clip
/// going out into the one coming in (`Transition::kind`). One list for both (user, 2026-12-18), so
/// every blend is a transition and every transition a blend; it is also one enum in the Agent's
/// schema, which had no room for the names twice. The few with no meaning on one side are left out
/// of that side's picker and mended to their twin (`as_layer`, `as_transition`).
///
/// As a transition a blend mode keeps Merge's timing: the old picture whole, then the two mixed by
/// the mode at the middle, then the new one whole. As a layer blend a transition's look is that
/// transition stopped where the opacity says: 0 the picture below, 1 the layer.
///
/// The variants carry `//` comments, not doc comments: a documented variant makes schemars write
/// each one as an object of its own, and the Agent's schema has no room for that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Blend {
    Normal,
    // the two pictures added; as a transition a flash where they cross
    Add,
    Screen,
    Multiply,
    // as a transition it is Merge
    Lighten,
    // as a transition each picture comes from (or goes to) the lighter of the two, so the change
    // goes through what is lit in both
    Darken,
    Overlay,
    Difference,
    Subtract,
    LumaKey,
    Mask,
    // the picture below seen through the layer as through glass: pushed along the slope of the
    // layer's brightness, the layer itself not shown (Resolume's Displace)
    Displace,
    // no transition at all; Normal on a layer
    Cut,
    // Wipe and Slide were dropped (2026-11-15); shows that saved them fade. Normal on a layer
    #[serde(alias = "Wipe", alias = "Slide")]
    Fade,
    Zoom,
    Luma,
    Dissolve,
    // both pictures at full strength while they cross, the lighter one showing: shapes lie over
    // each other where a Fade would dim both to grey. Lighten on a layer
    Merge,
    // Merge, with each picture pulled along the edges of the other, so shapes flow into each other
    Melt,
    // the new picture comes in as soft blobs, its bright parts first
    Liquid,
    // no mix of two pictures: the values glide from the old clip's to the new one's (`morph`);
    // where the clips differ in more than values it is a Melt, on a layer too
    Morph,
}

/// What the transition code calls a `Blend`: the same list.
pub type TransitionKind = Blend;

impl Blend {
    /// The layer and group blend pickers' order: the blend modes, then the transitions' looks.
    pub const LAYER_BLENDS: [Blend; 17] = [
        Blend::Normal,
        Blend::Add,
        Blend::Screen,
        Blend::Multiply,
        Blend::Lighten,
        Blend::Darken,
        Blend::Overlay,
        Blend::Difference,
        Blend::Subtract,
        Blend::LumaKey,
        Blend::Mask,
        Blend::Displace,
        Blend::Zoom,
        Blend::Luma,
        Blend::Dissolve,
        Blend::Melt,
        Blend::Liquid,
    ];

    /// The transition pickers' order: the transitions, then the blend modes.
    pub const TRANSITIONS: [Blend; 19] = [
        Blend::Cut,
        Blend::Fade,
        Blend::Zoom,
        Blend::Luma,
        Blend::Dissolve,
        Blend::Merge,
        Blend::Melt,
        Blend::Liquid,
        Blend::Morph,
        Blend::Add,
        Blend::Screen,
        Blend::Multiply,
        Blend::Darken,
        Blend::Overlay,
        Blend::Difference,
        Blend::Subtract,
        Blend::LumaKey,
        Blend::Mask,
        Blend::Displace,
    ];

    /// What the pickers call it.
    pub fn name(self) -> &'static str {
        match self {
            Blend::Normal => "Normal",
            Blend::Add => "Add",
            Blend::Screen => "Screen",
            Blend::Multiply => "Multiply",
            Blend::Lighten => "Lighten",
            Blend::Darken => "Darken",
            Blend::Overlay => "Overlay",
            Blend::Difference => "Difference",
            Blend::Subtract => "Subtract",
            Blend::LumaKey => "Luma key",
            Blend::Mask => "Mask",
            Blend::Displace => "Displace",
            Blend::Cut => "Cut",
            Blend::Fade => "Fade",
            Blend::Zoom => "Zoom",
            Blend::Luma => "Luma",
            Blend::Dissolve => "Dissolve",
            Blend::Merge => "Merge",
            Blend::Melt => "Melt",
            Blend::Liquid => "Liquid",
            Blend::Morph => "Morph",
        }
    }

    /// The one a layer draws with: the twin of those `LAYER_BLENDS` leaves out.
    pub fn as_layer(self) -> Blend {
        match self {
            Blend::Cut | Blend::Fade => Blend::Normal,
            Blend::Merge => Blend::Lighten,
            Blend::Morph => Blend::Melt,
            other => other,
        }
    }

    /// The one a transition draws with: the twin of those `TRANSITIONS` leaves out.
    pub fn as_transition(self) -> Blend {
        match self {
            Blend::Normal => Blend::Fade,
            Blend::Lighten => Blend::Merge,
            other => other,
        }
    }

    /// Whether a layer's composite reads the picture below in its shader: fixed-function blending
    /// cannot do these, because they depend on what is below in a way no factor expresses.
    pub fn reads_below(self) -> bool {
        // Add and Subtract too, so they clip as 8 bits did (`BELOW_FRAGMENT`); the transitions' looks
        // are drawn by the transition shader (`draws_as_transition`)
        matches!(self.as_layer(), Blend::Overlay | Blend::Difference | Blend::Add | Blend::Subtract | Blend::Displace)
            || self.draws_as_transition()
    }

    /// Whether a layer with this blend is drawn by `TRANSITION_FRAGMENT`, the picture below going out.
    pub fn draws_as_transition(self) -> bool {
        matches!(self.as_layer(), Blend::Zoom | Blend::Luma | Blend::Dissolve | Blend::Melt | Blend::Liquid)
    }

    /// The kind that mixes the two pictures when both are drawn.
    pub fn mix(self) -> Blend {
        if self == Blend::Morph { Blend::Melt } else { self.as_transition() }
    }

    /// The transition shader's `u.mode` for this kind (`TRANSITION_FRAGMENT`). Fixed numbers, not
    /// a place in a picker's list, so reordering a picker never changes a picture. Morph, which mixes
    /// nothing, is drawn as a Melt where it cannot glide (`mix`).
    pub fn shader_mode(self) -> u32 {
        match self.mix() {
            Blend::Cut => 0,
            Blend::Fade | Blend::Normal => 1,
            Blend::Zoom => 2,
            Blend::Luma => 3,
            Blend::Dissolve => 4,
            Blend::Merge | Blend::Lighten => 5,
            Blend::Add => 6,
            Blend::Difference => 7,
            Blend::Darken => 8,
            Blend::Melt | Blend::Morph => 9,
            Blend::Liquid => 10,
            Blend::Screen => 12,
            Blend::Multiply => 13,
            Blend::Overlay => 14,
            Blend::Subtract => 15,
            Blend::LumaKey => 16,
            Blend::Mask => 17,
            Blend::Displace => 18,
        }
    }
}

/// A layer's transition, or a clip's own when it comes in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Transition {
    pub kind: TransitionKind,
    /// How long it takes, in beats or seconds; 0 cuts.
    pub length: f32,
    /// In beats it follows the tempo, else `length` is seconds.
    #[serde(default = "yes")]
    pub beats: bool,
}

fn yes() -> bool {
    true
}

impl Default for Transition {
    /// A Difference over 8 beats (user, 2026-11-18; a Cut over one bar before show format 2, a
    /// Difference over two bars before format 3, over 4 beats before format 4).
    fn default() -> Transition {
        Transition { kind: TransitionKind::Difference, length: 8.0, beats: true }
    }
}

impl Transition {
    pub fn is_default(&self) -> bool {
        *self == Transition::default()
    }

    /// Whether the change happens at once.
    pub fn cuts(&self) -> bool {
        self.kind == TransitionKind::Cut || self.length <= 0.0
    }

    /// The length in words: "1 bar", "2 beats", "0.5 s". The layer header shortens it where room is tight.
    pub fn time(&self) -> String {
        let number = |value: f32| format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_string();
        if !self.beats {
            return format!("{} s", number(self.length));
        }
        let bars = self.length / crate::beats_per_bar();
        if bars >= 1.0 && bars.fract() == 0.0 {
            format!("{} bar{}", number(bars), if bars == 1.0 { "" } else { "s" })
        } else {
            format!("{} beat{}", number(self.length), if self.length == 1.0 { "" } else { "s" })
        }
    }

    /// "Cut", or the kind and its time: "Fade 1 bar".
    pub fn label(&self) -> String {
        if self.cuts() { "Cut".into() } else { format!("{} {}", self.kind.name(), self.time()) }
    }
}

/// A change running on a layer: the clip going out (None when the layer was dark) and when it began,
/// on both clocks so the transition can be in either. Not saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Fade {
    pub from: Option<Clip>,
    /// The outgoing clip's clock, so a video going out keeps its place while it fades.
    pub clock: Option<crate::Clock>,
    pub transition: Transition,
    pub beat: f32,
    pub seconds: f32,
    /// The transition into `from` that was still running when this one began: the picture going
    /// out is then that mix as it stood, not `from` alone, so a change made mid-transition never
    /// jumps. Drawn while it runs, at most `MOST_UNDER` deep (`Fade::after`).
    pub under: Option<Box<Fade>>,
    /// The 3D sources as they were when the change began (a 3D Jam pick, `Fade::of_object`): the
    /// picture going out draws them in place of the show's, by id. Empty for every other change.
    pub objects: Vec<Object>,
    /// The object glides from `objects` to the show's (one picture, values eased) instead of two
    /// pictures mixing; decided when the change began, so the end of a fade under it never turns a
    /// mix into a glide halfway.
    pub glides: bool,
}

/// How many interrupted transitions a layer draws under the running one: each is one more clip a frame.
pub const MOST_UNDER: usize = 3;

impl Fade {
    pub fn new(from: Option<Clip>, transition: Transition, now: &Signals) -> Fade {
        Fade { from, clock: None, transition, beat: now.beat, seconds: now.seconds, under: None, objects: Vec::new(), glides: false }
    }

    /// The change of a layer playing `clip` (a 3D clip) whose object went from `before` to `after` (a
    /// 3D Jam pick, Back or Forward), with `transition`, while `running` may still run. Over a running
    /// glide it goes on from the object as it stands; over a running mix that mix is kept under it
    /// (`Fade::after`). It glides where `morph_object` can, else the two pictures mix.
    pub fn of_object(
        running: Option<Fade>,
        clip: &Clip,
        clock: Option<crate::Clock>,
        transition: Transition,
        (before, after): (&Object, &Object),
        now: &Signals,
    ) -> Fade {
        let running = running.filter(|fade| fade.progress(now) < 1.0);
        // what the audience sees of the object now: mid-glide, the values as they stand
        let gliding = running.as_ref().filter(|fade| fade.glides && fade.running_under(now).is_none());
        let shown = gliding
            .and_then(|fade| fade.objects.iter().find(|old| old.id == before.id))
            .and_then(|old| morph_object(old, before, fade_progress(gliding, now)))
            .unwrap_or_else(|| before.clone());
        let glides = morph_object(&shown, after, 0.5).is_some();
        let mut fade = if gliding.is_some() {
            Fade { clock, ..Fade::new(Some(clip.clone()), transition, now) }
        } else {
            Fade::after(running, Some(clip.clone()), clock, transition, now)
        };
        // a mix still running under it is drawn as the picture going out, so this one mixes too
        (fade.objects, fade.glides) = (vec![shown], glides && fade.under.is_none());
        fade
    }

    /// A transition out of `from` that begins while `running` (the layer's fade, if any) may still be
    /// under way: the picture going out is the one on screen. A Morph between clips of one look is one
    /// clip on its way, so it goes on from the values as they are; any other running mix is kept
    /// under the new one and finishes there. `clock` is `from`'s.
    pub fn after(running: Option<Fade>, from: Option<Clip>, clock: Option<crate::Clock>, transition: Transition, now: &Signals) -> Fade {
        let fresh = |from| Fade { clock, ..Fade::new(from, transition, now) };
        let Some(running) = running.filter(|fade| fade.progress(now) < 1.0 && fade.from.is_some()) else { return fresh(from) };
        let Some(to) = from else { return fresh(None) };
        if running.transition.kind == TransitionKind::Morph
            && running.running_under(now).is_none()
            && let Some(between) = morph(running.from.as_ref().expect("filtered above"), &to, running.progress(now))
        {
            return fresh(Some(between));
        }
        let mut running = running;
        running.trim(now, MOST_UNDER - 1);
        Fade { under: Some(Box::new(running)), ..fresh(Some(to)) }
    }

    /// The interrupted transition, while it still runs.
    pub fn running_under(&self, now: &Signals) -> Option<&Fade> {
        self.under.as_deref().filter(|under| under.progress(now) < 1.0)
    }

    /// Drop the interrupted transitions that have finished, and any below `depth` more.
    pub fn trim(&mut self, now: &Signals, depth: usize) {
        if depth == 0 || self.running_under(now).is_none() {
            self.under = None;
        } else if let Some(under) = &mut self.under {
            under.trim(now, depth - 1);
        }
    }

    /// This transition and those it interrupted that still run, the running one first.
    pub fn chain(&self, now: &Signals) -> Vec<&Fade> {
        std::iter::successors(Some(self), |fade| fade.running_under(now)).take(MOST_UNDER + 1).collect()
    }

    /// 0 as it starts, 1 once the incoming clip has fully taken over.
    pub fn progress(&self, now: &Signals) -> f32 {
        if self.transition.cuts() {
            return 1.0;
        }
        let elapsed = if self.transition.beats { now.beat - self.beat } else { now.seconds - self.seconds };
        (elapsed / self.transition.length).clamp(0.0, 1.0)
    }
}

/// `to` as a Morph shows it at `progress` (0..1, eased here): every value, modulation amount and
/// own colour on its way from `from`'s. None when the two differ in more than that (another
/// source, other effects or another order of them, a patch, a video, text), where only a mix of
/// two pictures can change one into the other.
pub fn morph(from: &Clip, to: &Clip, progress: f32) -> Option<Clip> {
    let plain = |clip: &Clip| {
        clip.patch.is_none()
            && clip.video.is_none()
            && clip.text.is_none()
            && clip.feed.is_none()
            && clip.shape.is_none()
            && clip.object.is_none()
            && !clip.fx
    };
    let def = GENERATORS.iter().find(|def| def.name == to.generator)?;
    let same_chain = from.effects.len() == to.effects.len()
        && from.effects.iter().zip(&to.effects).all(|(old, new)| old.kind == new.kind && old.enabled == new.enabled);
    if !plain(from) || !plain(to) || from.generator != to.generator || !same_chain {
        return None;
    }
    // slow out of the old look and into the new one, as a hand would move a fader
    let t = progress.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let effects = (from.effects.iter().zip(&to.effects))
        .map(|(old, new)| {
            let defaults = EFFECTS.iter().find(|def| def.name == new.kind).map_or(&[][..], |def| def.params);
            Effect {
                params: between(&old.params, &new.params, defaults, t),
                colours: colours_between(&old.colours, &new.colours, t),
                ..new.clone()
            }
        })
        .collect();
    Some(Clip {
        params: between(&from.params, &to.params, def.params, t),
        colours: colours_between(&from.colours, &to.colours, t),
        effects,
        ..to.clone()
    })
}

fn fade_progress(fade: Option<&Fade>, now: &Signals) -> f32 {
    fade.map_or(1.0, |fade| fade.progress(now))
}

/// `to` as a 3D Jam pick glides into it at `progress` (0..1, eased as `morph`): every value and
/// modulation amount of its rows, Placement and the body's own value on its way from `from`'s. None
/// where only two pictures mixing can change one into the other: other rows (ids, presets, order or
/// eyes), another mesh (the body's Shape step, Seed, words, Subdivision), or another body.
/// shortcut: a row only one side has never glides (the plan had it ease in from Amount 0); upgrade
/// when the user finds Build picks mix where they should glide.
pub fn morph_object(from: &Object, to: &Object, progress: f32) -> Option<Object> {
    let same_rows = from.children.len() == to.children.len()
        && from.children.iter().zip(&to.children).all(|(old, new)| (old.id, &old.kind, old.enabled) == (new.id, &new.kind, new.enabled));
    // the body but for its own value, unless that value builds the mesh (a crazy shape's Shape)
    let mut mesh = from.clone();
    if !matches!(to.body, crate::Body::Crazy { .. })
        && let (Some((_, _, own)), Some((_, _, new))) = (mesh.own_value(crate::DEPTH_VALUE), to.clone().own_value(crate::DEPTH_VALUE))
    {
        *own = new.clone();
    }
    if !same_rows || mesh.body != to.body || from.subdivision != to.subdivision || from.own_pivot != to.own_pivot {
        return None;
    }
    let t = progress.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let mut between_object = to.clone();
    for ((child, old), new) in between_object.children.iter_mut().zip(&from.children).zip(&to.children) {
        let Some(def) = crate::preset(&new.kind) else { continue };
        let mut params = between(&old.params, &new.params, def.params, t);
        // a stepped value takes its new step at once: halfway between two steps is no look
        for (index, param) in params.iter_mut().enumerate() {
            if matches!(def.reading(index), crate::Reading::Steps(_)) {
                param.value = new.params.get(index).map_or(param.value, |stored| stored.value);
            }
        }
        child.params = params;
    }
    between_object.placement = between(&from.placement, &to.placement, &crate::PLACEMENT, t);
    if let (Some((_, default, own)), Some((_, _, old))) =
        (between_object.own_value(crate::DEPTH_VALUE), from.clone().own_value(crate::DEPTH_VALUE))
    {
        let new = own.clone();
        *own = between(std::slice::from_ref(old), std::slice::from_ref(&new), &[("", default)], t).remove(0);
    }
    Some(between_object)
}

/// Each parameter `t` of the way from `from`'s to `to`'s; one a clip does not store is at its default.
fn between(from: &[Param], to: &[Param], defaults: &[(&str, f32)], t: f32) -> Vec<Param> {
    let count = from.len().max(to.len());
    let stored = |params: &[Param], index: usize| {
        params.get(index).cloned().unwrap_or_else(|| Param::new(defaults.get(index).map_or(0.0, |(_, default)| *default)))
    };
    (0..count)
        .map(|index| {
            let (old, new) = (stored(from, index), stored(to, index));
            let modulation = match (old.modulation, new.modulation) {
                (Some(old), Some(new)) if old.source == new.source => Some(Modulation {
                    amount: old.amount + (new.amount - old.amount) * t,
                    gate: old.gate + (new.gate - old.gate) * t,
                    ..new
                }),
                // a new modulator comes in from nothing, an old one goes out to nothing
                (_, Some(new)) => Some(Modulation { amount: new.amount * t, ..new }),
                (Some(old), None) => Some(Modulation { amount: old.amount * (1.0 - t), ..old }),
                (None, None) => None,
            };
            Param { value: old.value + (new.value - old.value) * t, modulation }
        })
        .collect()
}

/// Own colours glide one by one; a palette of another size is taken as it is.
/// Glides in RGB, as it did before colours were Hue, Saturation and Brightness, so a Morph looks as it
/// did; the new colours' modulations come in at once.
fn colours_between(from: &[Colour], to: &[Colour], t: f32) -> Vec<Colour> {
    if from.len() != to.len() {
        return to.to_vec();
    }
    from.iter()
        .zip(to)
        .map(|(old, new)| {
            let (old, mut glided) = (old.rgb(), new.clone());
            let rgb = new.rgb();
            glided.set_rgb(std::array::from_fn(|channel| old[channel] + (rgb[channel] - old[channel]) * t));
            glided
        })
        .collect()
}

/// The crossfader side a layer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Side {
    A,
    B,
}

/// How the crossfader's position becomes the two sides' opacity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Crossfade {
    /// Each side fades while the other comes in: both at half in the centre.
    Fade,
    /// Both sides full in the centre; each fades only on the far half. The default, so putting a
    /// layer on a side changes nothing until the fader moves.
    #[default]
    Additive,
    /// One side or the other, switching in the centre.
    Cut,
}

impl Crossfade {
    pub const ALL: [Crossfade; 3] = [Crossfade::Fade, Crossfade::Additive, Crossfade::Cut];

    pub fn name(self) -> &'static str {
        match self {
            Crossfade::Fade => "Fade",
            Crossfade::Additive => "Additive",
            Crossfade::Cut => "Cut",
        }
    }
}

/// The A/B crossfader over the layers put on a side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Crossfader {
    /// 0 is all A, 1 all B.
    pub position: f32,
    #[serde(default)]
    pub curve: Crossfade,
}

impl Default for Crossfader {
    fn default() -> Crossfader {
        Crossfader { position: 0.5, curve: Crossfade::Additive }
    }
}

impl Crossfader {
    pub fn is_default(&self) -> bool {
        *self == Crossfader::default()
    }

    /// What a layer on `side` is scaled by; a layer on neither side is not touched.
    pub fn weight(&self, side: Option<Side>) -> f32 {
        let Some(side) = side else { return 1.0 };
        let x = self.position.clamp(0.0, 1.0);
        let towards = if side == Side::A { 1.0 - x } else { x };
        match self.curve {
            Crossfade::Fade => towards,
            Crossfade::Additive => (towards * 2.0).min(1.0),
            Crossfade::Cut => {
                if towards > 0.5 || (towards == 0.5 && side == Side::B) {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knot() -> Object {
        let mut object = Object::crazy("Torus knot");
        object.children = ["Twist", "Ring", "Chrome"].iter().filter_map(|name| crate::Child::new(name)).collect();
        object
    }

    /// An object glides where only values moved: from `from`'s at 0 to `to`'s at 1, a stepped value
    /// on its new step at once; other rows, another Shape step or another body never glide.
    #[test]
    fn an_object_glides_only_where_values_moved() {
        let from = knot();
        let mut to = from.clone();
        to.children[0].params[0].value = 0.9; // Twist's Amount
        to.children[1].params[0].value = 1.0; // Ring's Count, stepped
        to.placement[4].value = 0.8;
        let start = morph_object(&from, &to, 0.0).unwrap();
        assert_eq!((start.children[0].params[0].value, start.placement[4].value), (0.5, 0.5));
        assert_eq!(start.children[1].params[0].value, 1.0, "a step jumps");
        let end = morph_object(&from, &to, 1.0).unwrap();
        assert!((end.children[0].params[0].value - 0.9).abs() < 1e-6 && (end.placement[4].value - 0.8).abs() < 1e-6);
        let half = morph_object(&from, &to, 0.5).unwrap().children[0].params[0].value;
        assert!(half > 0.5 && half < 0.9);
        let mut swapped = from.clone();
        swapped.children[2] = crate::Child::new("Hologram").unwrap();
        assert!(morph_object(&from, &swapped, 0.5).is_none(), "another Surface");
        let mut fewer = from.clone();
        fewer.children.pop();
        assert!(morph_object(&from, &fewer, 0.5).is_none(), "a row gone");
        let mut stepped = from.clone();
        if let crate::Body::Crazy { shape, .. } = &mut stepped.body {
            shape.value = 0.75;
        }
        assert!(morph_object(&from, &stepped, 0.5).is_none(), "another Shape step is another mesh");
        assert!(morph_object(&from, &Object { body: crate::Body::Shape("Cube".into()), ..from.clone() }, 0.5).is_none());
    }

    /// A pick while a glide runs goes on from the values as they stand, with nothing under it; a pick
    /// while a mix runs keeps that mix under it and mixes too. Neither is in the saved show.
    #[test]
    fn a_pick_mid_transition_goes_on_from_the_picture_on_screen() {
        let fade = Transition { kind: TransitionKind::Fade, length: 4.0, beats: true };
        let at = |beat: f32| Signals { beat, ..Signals::default() };
        let first = knot();
        let mut second = first.clone();
        second.children[0].params[0].value = 0.9;
        let mut third = second.clone();
        third.children[0].params[0].value = 0.1;
        let clip = Clip::of_object(&first);
        let gliding = Fade::of_object(None, &clip, None, fade, (&first, &second), &at(0.0));
        assert!(gliding.glides);
        let again = Fade::of_object(Some(gliding), &clip, None, fade, (&second, &third), &at(2.0));
        assert!(again.glides && again.under.is_none());
        let shown = morph_object(&first, &second, 0.5).unwrap();
        assert_eq!(again.objects, vec![shown], "from the values as they stood");
        // a Surface swap mixes; a pick during it keeps it under and mixes
        let mut swapped = second.clone();
        swapped.children[2] = crate::Child::new("Hologram").unwrap();
        let mixing = Fade::of_object(None, &clip, None, fade, (&second, &swapped), &at(0.0));
        assert!(!mixing.glides);
        let mut fourth = swapped.clone();
        fourth.children[0].params[0].value = 0.2;
        let over = Fade::of_object(Some(mixing), &clip, None, fade, (&swapped, &fourth), &at(1.0));
        assert!(over.under.is_some() && !over.glides, "a mix still under it: it mixes too");
        // live state: never in what is saved
        let layer = crate::Layer { clips: vec![Some(clip.clone())], playing: Some(0), fade: Some(over), ..crate::Layer::new("3D", 1) };
        let show = crate::Show { objects: vec![fourth], layers: vec![layer], ..crate::Show::new() };
        assert!(show.saved_part().layers[0].fade.is_none());
    }

    #[test]
    fn morph_glides_values_of_the_same_source_and_effects_and_nothing_else() {
        let mut from = Clip::new("Tunnel");
        from.effects.push(Effect::new("Invert").unwrap());
        let mut to = from.clone();
        to.params =
            GENERATORS.iter().find(|def| def.name == "Tunnel").unwrap().params.iter().map(|(_, default)| Param::new(*default)).collect();
        let (was, now) = (to.params[0].value, if to.params[0].value < 0.5 { 1.0 } else { 0.0 });
        to.params[0].value = now;
        to.params[1].modulation =
            Some(Modulation { source: crate::Source::Kick, amount: 0.8, shape: crate::Shape::Decay, beats: 1.0, gate: 0.0, lfo: None });
        // `from` stores no values: they are the defaults
        assert_eq!(morph(&from, &to, 0.0).unwrap().params[0].value, was);
        let half = morph(&from, &to, 0.5).unwrap();
        assert_eq!((half.params[0].value, half.params[1].modulation.as_ref().map(|m| m.amount)), ((was + now) / 2.0, Some(0.4)));
        assert_eq!(morph(&from, &to, 1.0).unwrap(), to);
        assert!(morph(&from, &to, 0.25).unwrap().params[0].value.is_finite());
        // another source or another chain is a mix of two pictures
        assert!(morph(&Clip::new("Bars"), &to, 0.5).is_none());
        assert!(morph(&Clip::new("Tunnel"), &to, 0.5).is_none());
        assert_eq!(TransitionKind::Morph.mix(), TransitionKind::Melt);
    }

    #[test]
    fn a_change_mid_transition_keeps_the_running_one_under_it() {
        let at = |beat| Signals { beat, ..Signals::default() };
        let melt = Transition { kind: TransitionKind::Melt, length: 4.0, beats: true };
        let first = Fade::new(Some(Clip::new("Bars")), melt, &at(0.0));
        // half way from Bars to Tunnel, Plasma is picked: Bars → Tunnel goes on under Tunnel → Plasma
        let second = Fade::after(Some(first.clone()), Some(Clip::new("Tunnel")), None, melt, &at(2.0));
        let names =
            |fade: &Fade, beat| fade.chain(&at(beat)).iter().map(|f| f.from.as_ref().unwrap().generator.clone()).collect::<Vec<_>>();
        assert_eq!(names(&second, 3.0), ["Tunnel", "Bars"]);
        assert_eq!(names(&second, 4.5), ["Tunnel"], "the one under ends on its own time");
        // finished or none: nothing under
        assert!(Fade::after(Some(first.clone()), Some(Clip::new("Tunnel")), None, melt, &at(5.0)).under.is_none());
        assert!(Fade::after(None, Some(Clip::new("Tunnel")), None, melt, &at(2.0)).under.is_none());
        // never deeper than MOST_UNDER
        let mut fade = first;
        for beat in 1..10 {
            fade = Fade::after(Some(fade), Some(Clip::new("Tunnel")), None, melt, &at(beat as f32 * 0.1));
        }
        assert_eq!(fade.chain(&at(1.0)).len(), MOST_UNDER + 1);
        // a Morph of one look goes on from its values, with nothing under
        let morphing = Transition { kind: TransitionKind::Morph, ..melt };
        let mut to = Clip::new("Tunnel");
        to.params = vec![Param::new(1.0)];
        let running = Fade::new(Some(Clip { params: vec![Param::new(0.0)], ..Clip::new("Tunnel") }), morphing, &at(0.0));
        let next = Fade::after(Some(running), Some(to), None, morphing, &at(2.0));
        assert!(next.under.is_none());
        assert_eq!(next.from.unwrap().params[0].value, 0.5);
    }

    #[test]
    fn labels_progress_and_crossfader_weights() {
        let fade = |length, beats| Transition { kind: TransitionKind::Fade, length, beats };
        assert_eq!(Transition::default().label(), "Difference 2 bars");
        assert_eq!(Transition { kind: TransitionKind::Cut, ..Transition::default() }.label(), "Cut");
        assert_eq!(fade(4.0, true).label(), "Fade 1 bar");
        assert_eq!(fade(8.0, true).label(), "Fade 2 bars");
        assert_eq!(Transition { kind: TransitionKind::Liquid, ..fade(2.0, true) }.label(), "Liquid 2 beats");
        // dropped kinds load as a Fade
        let old: Transition = serde_json::from_str(r#"{"kind":"Wipe","length":2.0}"#).unwrap();
        assert_eq!(old.kind, TransitionKind::Fade);
        assert_eq!(fade(0.5, false).label(), "Fade 0.5 s");
        assert_eq!(fade(0.0, false).label(), "Cut");

        let at = |beat, seconds| Signals { beat, seconds, ..Signals::default() };
        let running = Fade::new(None, fade(4.0, true), &at(10.0, 100.0));
        assert_eq!(running.progress(&at(11.0, 500.0)), 0.25);
        assert_eq!(running.progress(&at(30.0, 0.0)), 1.0);
        let timed = Fade::new(None, fade(2.0, false), &at(10.0, 100.0));
        assert_eq!(timed.progress(&at(99.0, 101.0)), 0.5);
        let cut = Transition { kind: TransitionKind::Cut, ..Transition::default() };
        assert_eq!(Fade::new(None, cut, &at(0.0, 0.0)).progress(&at(0.0, 0.0)), 1.0);

        let xf = |position, curve| Crossfader { position, curve };
        assert_eq!(xf(0.25, Crossfade::Fade).weight(Some(Side::A)), 0.75);
        assert_eq!(xf(0.25, Crossfade::Fade).weight(Some(Side::B)), 0.25);
        assert_eq!(xf(0.25, Crossfade::Fade).weight(None), 1.0);
        assert_eq!(xf(0.5, Crossfade::Additive).weight(Some(Side::A)), 1.0);
        assert_eq!(xf(0.75, Crossfade::Additive).weight(Some(Side::A)), 0.5);
        assert_eq!(Crossfader::default().weight(Some(Side::A)), 1.0);
        assert_eq!(xf(0.4, Crossfade::Cut).weight(Some(Side::B)), 0.0);
        assert_eq!(xf(0.5, Crossfade::Cut).weight(Some(Side::B)), 1.0);
        assert_eq!(xf(0.5, Crossfade::Cut).weight(Some(Side::A)), 0.0);
    }
}
