//! A modulator's own knobs as targets: the Amount of any of a value's modulators and the Lock of a looping Random
//! (user, 2026-12-26). A knob names the value it belongs to and follows it wherever a mapping of the value would.

use super::*;
use engine::random::{Random, RandomKind};
use engine::{Modulation, Source as Signal};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dial {
    /// -1 to 1, spread over 0..1.
    Amount,
    Lock,
}

/// Where the value stands is kept flat, since `Target` is `Copy` and can't hold itself; files hold the value's own
/// target (`Named`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Named", into = "Named")]
pub struct Knob {
    pub(super) layer: Option<usize>,
    pub(super) column: Option<usize>,
    effect: Option<usize>,
    object: Option<usize>,
    child: Option<usize>,
    /// The place among a patch's values instead of the clip's own.
    patch: bool,
    param: usize,
    /// 0 the value's first modulator, then those after it.
    modulator: usize,
    dial: Dial,
}

#[derive(Serialize, Deserialize)]
struct Named {
    of: Target,
    modulator: usize,
    dial: Dial,
}

/// By hand, and loose: derived, it took more than the Agent's schema has room for.
impl schemars::JsonSchema for Knob {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Knob".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "object",
            "description": "{\"of\": the Target of a modulated value, \"modulator\": 0 for its first, 1 for the first in \"with\", \
                \"dial\": \"Amount\" (0..1 is -1..1, 0.5 none) or \"Lock\" (a Loop Random's)}"
        })
    }
}

impl TryFrom<Named> for Knob {
    type Error = String;

    fn try_from(named: Named) -> Result<Knob, String> {
        Knob::on(named.of, named.modulator, named.dial).ok_or_else(|| format!("{:?} takes no modulator that can be mapped", named.of))
    }
}

impl From<Knob> for Named {
    fn from(knob: Knob) -> Named {
        Named { of: knob.value(), modulator: knob.modulator, dial: knob.dial }
    }
}

impl Knob {
    /// None for a target that is no value with a modulation row of its own. shortcut: a colour's channels neither;
    /// give `Knob` the colour and channel if they are asked for.
    fn on(value: Target, modulator: usize, dial: Dial) -> Option<Knob> {
        let none = Knob { layer: None, column: None, effect: None, object: None, child: None, patch: false, param: 0, modulator, dial };
        Some(match value {
            Target::LayerOpacity(layer) => Knob { layer: Some(layer), ..none },
            Target::CompositionEffect { effect, param } => Knob { effect: Some(effect), param, ..none },
            Target::LayerEffect { layer, effect, param } => Knob { layer: Some(layer), effect: Some(effect), param, ..none },
            Target::ClipEffect { layer, column, effect, param } => {
                Knob { layer: Some(layer), column: Some(column), effect: Some(effect), param, ..none }
            }
            Target::ClipParam { layer, column, param } => Knob { layer: Some(layer), column: Some(column), param, ..none },
            Target::PatchParam { layer, column, index } => {
                Knob { layer: Some(layer), column: Some(column), patch: true, param: index, ..none }
            }
            Target::ObjectValue { object, child, param } => Knob { object: Some(object), child, param, ..none },
            _ => return None,
        })
    }

    /// The target of the value it belongs to.
    pub fn value(&self) -> Target {
        let Knob { layer, column, effect, object, child, patch, param, .. } = *self;
        match (object, layer, column, effect) {
            (Some(object), ..) => Target::ObjectValue { object, child, param },
            (None, None, _, effect) => Target::CompositionEffect { effect: effect.unwrap_or(0), param },
            (None, Some(layer), None, None) => Target::LayerOpacity(layer),
            (None, Some(layer), None, Some(effect)) => Target::LayerEffect { layer, effect, param },
            (None, Some(layer), Some(column), Some(effect)) => Target::ClipEffect { layer, column, effect, param },
            (None, Some(layer), Some(column), None) if patch => Target::PatchParam { layer, column, index: param },
            (None, Some(layer), Some(column), None) => Target::ClipParam { layer, column, param },
        }
    }

    pub(super) fn label(&self, show: &Show) -> String {
        let modulation = self.value().modulation(show);
        let count = modulation.as_ref().map_or(0, |modulation| 1 + modulation.with.len());
        let what = match modulation.as_ref().and_then(|modulation| modulation.nth(self.modulator)) {
            None => format!("modulator {}, no longer in the show", self.modulator + 1),
            Some(modulator) => {
                let source = crate::params::source_label(Some(modulator.source));
                let dial = if self.dial == Dial::Lock { "lock" } else { "amount" };
                // two may have the same source
                if count > 1 { format!("modulator {}, {source} {dial}", self.modulator + 1) } else { format!("{source} {dial}") }
            }
        };
        format!("{} › {what}", self.value().label(show))
    }

    /// Where it stands, 0..1; None without its modulator, and for the Lock of one that is no loop.
    pub(super) fn level(&self, show: &Show) -> Option<f32> {
        let modulation = self.value().modulation(show)?;
        let modulator = modulation.nth(self.modulator)?;
        match self.dial {
            Dial::Amount => Some((modulator.amount + 1.0) / 2.0),
            Dial::Lock => looping(modulator).map(|random| random.lock),
        }
    }

    /// `beat` is the beat count now: a loop's Lock goes on from the pattern heard.
    pub(super) fn apply(&self, value: f32, show: &mut Show, beat: f32) {
        let value = value.clamp(0.0, 1.0);
        let modulation = self.value().param(show).and_then(|param| param.modulation.as_mut());
        let Some(modulator) = modulation.and_then(|modulation| modulation.nth_mut(self.modulator)) else { return };
        match self.dial {
            Dial::Amount => {
                // without settings of its own its values are drawn from the amount: every step of the knob would jump
                if modulator.source == Signal::Random && modulator.random.is_none() {
                    modulator.random = Some(Box::new(Random::fresh(modulator.shape)));
                }
                modulator.amount = value * 2.0 - 1.0;
            }
            Dial::Lock => {
                if let Some(random) = looping(modulator) {
                    modulator.set_random(Random { lock: value, ..random.clone() }, modulator.beats, beat);
                }
            }
        }
    }
}

fn looping(modulator: &Modulation) -> Option<&Random> {
    modulator.random.as_deref().filter(|random| modulator.source == Signal::Random && random.kind == RandomKind::Loop)
}

impl Target {
    /// Knob `dial` of modulator `modulator` of the value this target drives.
    pub fn knob(self, modulator: usize, dial: Dial) -> Option<Target> {
        Knob::on(self, modulator, dial).map(Target::Knob)
    }

    /// The target of the value it drives or, for a modulator's knob, of the value that one belongs to.
    pub fn of_value(self) -> Target {
        if let Target::Knob(knob) = self { knob.value() } else { self }
    }

    /// This target, or a knob of the same modulator, on what `to` makes of its value's target.
    pub fn with_value(self, to: impl FnOnce(Target) -> Target) -> Target {
        match self {
            Target::Knob(knob) => to(knob.value()).knob(knob.modulator, knob.dial).unwrap_or(self),
            value => to(value),
        }
    }

    /// The range a mapping learnt from the control starts with. An amount goes from none to full the way it points
    /// now: over the whole range a fader pulled down would swing the value all the way backwards.
    pub fn start_range(&self, show: &Show) -> [f32; 2] {
        match self {
            Target::Knob(knob) if knob.dial == Dial::Amount => {
                [0.5, if knob.level(show).is_some_and(|level| level < 0.5) { 0.0 } else { 1.0 }]
            }
            _ => [0.0, 1.0],
        }
    }

    /// The knobs its value's modulators have.
    pub(super) fn knobs(self, show: &Show) -> Vec<Target> {
        let Some(modulation) = self.modulation(show) else { return Vec::new() };
        let of = |at| {
            let lock = modulation.nth(at).and_then(looping).map(|_| Dial::Lock);
            [Some(Dial::Amount), lock].into_iter().flatten().filter_map(move |dial| self.knob(at, dial))
        };
        (0..=modulation.with.len()).flat_map(of).collect()
    }

    /// What tells the value it drives from another one at the same place: the ids round it, what kind its owner is,
    /// a patch's node and port. shortcut: a clip replaced by another of the same source and effects in one slot
    /// reads as the same; clips would need ids.
    fn owner(&self, show: &Show) -> (Vec<Option<u32>>, Vec<String>) {
        let kinds = |effects: &[Effect]| effects.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>();
        let layer = |at: usize| show.layers.get(at).map(|layer| layer.id);
        match *self {
            Target::LayerOpacity(at) => (vec![layer(at)], Vec::new()),
            Target::CompositionEffect { .. } => (Vec::new(), kinds(&show.effects)),
            Target::LayerEffect { layer: at, .. } => {
                (vec![layer(at)], show.layers.get(at).map_or(Vec::new(), |layer| kinds(&layer.effects)))
            }
            Target::ClipParam { layer: at, column, .. }
            | Target::ClipEffect { layer: at, column, .. }
            | Target::PatchParam { layer: at, column, .. } => {
                let mut ids = vec![layer(at), show.column_ids.get(column).copied()];
                let Some(clip) = show.layers.get(at).and_then(|layer| layer.clips.get(column)?.as_ref()) else { return (ids, Vec::new()) };
                if let (Target::PatchParam { index, .. }, Some(patch)) = (*self, &clip.patch) {
                    let ports =
                        patch.nodes.iter().flat_map(|node| node.ports.iter().enumerate().map(move |(port, value)| (node.id, port, value)));
                    let shown = ports.filter(|(_, _, value)| value.exposed).nth(index);
                    ids.extend([shown.map(|(node, ..)| node), shown.map(|(_, port, _)| port as u32)]);
                }
                let mut names = kinds(&clip.effects);
                names.push(clip.generator.clone());
                (ids, names)
            }
            Target::ObjectValue { object, child, .. } => {
                let object = show.objects.get(object);
                let child = child.and_then(|child| object?.children.get(child));
                (
                    vec![object.map(|object| object.id), child.map(|child| child.id)],
                    child.map(|child| child.kind.clone()).into_iter().collect(),
                )
            }
            _ => Default::default(),
        }
    }

    /// What moves the value it drives. Reads only, where `param` may fill in a short list.
    fn modulation(&self, show: &Show) -> Option<Modulation> {
        let clip = |layer: usize, column: usize| show.layers.get(layer)?.clips.get(column)?.as_ref();
        let param = match *self {
            Target::LayerOpacity(layer) => &show.layers.get(layer)?.opacity,
            Target::CompositionEffect { effect, param } => show.effects.get(effect)?.params.get(param)?,
            Target::LayerEffect { layer, effect, param } => show.layers.get(layer)?.effects.get(effect)?.params.get(param)?,
            Target::ClipEffect { layer, column, effect, param } => clip(layer, column)?.effects.get(effect)?.params.get(param)?,
            Target::ClipParam { layer, column, param } => clip(layer, column)?.params.get(param)?,
            Target::PatchParam { layer, column, index } => {
                let patch = clip(layer, column)?.patch.as_ref()?;
                let ports = patch.nodes.iter().flat_map(|node| &node.ports).chain(patch.snapshots.as_ref().map(|s| &s.blend));
                &ports.filter(|port| port.exposed).nth(index)?.param
            }
            Target::ObjectValue { object, child, param } => {
                let object = show.objects.get(object)?;
                match child {
                    Some(child) => object.children.get(child)?.params.get(param)?,
                    None if param < engine::PLACEMENT.len() => object.placement(param),
                    None => return object.clone().own_value(param)?.2.modulation.clone(),
                }
            }
            _ => return None,
        };
        param.modulation.clone()
    }
}

/// Where the modulator at `at` is after the list `was` became `now`: as many taken out or put in at one place, the
/// rest untouched. One taken out goes past the end, where no modulator is, so its knob rests, never moves the
/// neighbour that took its place, and comes back with undo; the next modulator added there takes the knob over.
fn followed(at: usize, was: &[&Modulation], now: &[&Modulation]) -> usize {
    let same = |a: &Modulation, b: &Modulation| {
        // the first holds the others, which are compared one by one
        let bare = |m: &Modulation| Modulation { with: Vec::new(), ..m.clone() };
        bare(a) == bare(b)
    };
    let before = was.iter().zip(now).take_while(|(a, b)| same(a, b)).count();
    let (long, short) = if was.len() > now.len() { (was, now) } else { (now, was) };
    let block = long.len() - short.len();
    if at < before || block == 0 || !long[before + block..].iter().zip(&short[before..]).all(|(a, b)| same(a, b)) {
        return at;
    }
    let removed = was.len() > now.len();
    match at {
        // rests already
        _ if at >= long.len() => at,
        _ if removed && at < before + block => at + now.len() - before,
        _ if removed => at - block,
        _ if at < was.len() => at + block,
        _ => before + at - was.len(),
    }
}

impl App {
    /// Keep each modulator's knob on its modulator when the frame took one of the value's out or put one in (Off,
    /// + Modulator, undo, the Agent). After the values' own mappings were followed.
    pub(crate) fn follow_modulators(&mut self, before: &Show, show: &Show) {
        for mapping in &mut self.mappings {
            let Target::Knob(knob) = &mut mapping.target else { continue };
            // another value stood there before (a layer moved, a clip dropped in): its list says nothing about this one
            if knob.value().owner(before) != knob.value().owner(show) {
                continue;
            }
            let (was, now) = (knob.value().modulation(before), knob.value().modulation(show));
            fn all(modulation: &Option<Modulation>) -> Vec<&Modulation> {
                modulation.iter().flat_map(|m| (0..=m.with.len()).filter_map(|at| m.nth(at))).collect()
            }
            knob.modulator = followed(knob.modulator, &all(&was), &all(&now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{How, With};

    const SPEED: Target = Target::ClipParam { layer: 0, column: 0, param: 0 };

    fn of(source: Signal) -> Modulation {
        Modulation { source, ..Modulation::default() }
    }

    /// The demo show with its first clip's first value moved by `sources`.
    fn moved_by(sources: &[Signal]) -> Show {
        let mut show = Show::demo();
        let with = |source: &Signal| With { how: How::Add, modulation: of(*source) };
        let modulation = sources.first().map(|first| Modulation { with: sources[1..].iter().map(with).collect(), ..of(*first) });
        SPEED.param(&mut show).unwrap().modulation = modulation;
        show
    }

    fn modulation(show: &Show) -> Modulation {
        SPEED.modulation(show).unwrap()
    }

    #[test]
    fn a_knob_moves_its_modulators_amount_and_nothing_else() {
        let mut show = moved_by(&[Signal::Lfo, Signal::Bass]);
        let knob = SPEED.knob(1, Dial::Amount).unwrap();
        let rest = SPEED.param(&mut show).unwrap().value;
        for value in [0.0, 0.25, 0.5, 1.0] {
            knob.apply(value, &mut show, &mut Tempo::default(), 0.0);
            assert_eq!(modulation(&show).with[0].modulation.amount, value * 2.0 - 1.0);
            assert_eq!((knob.level(&mut show), knob.shown(&mut show)), (Some(value), Some(value)), "echo and pick up read what it set");
        }
        assert_eq!((modulation(&show).amount, SPEED.param(&mut show).unwrap().value), (0.5, rest));
        // past the modulators there are, and Lock on one that is no loop
        for gone in [SPEED.knob(2, Dial::Amount), SPEED.knob(0, Dial::Lock)].map(Option::unwrap) {
            let was = show.clone();
            gone.apply(1.0, &mut show, &mut Tempo::default(), 0.0);
            assert!(show == was && gone.level(&mut show).is_none());
        }
        assert_eq!(knob.start_range(&show), [0.5, 1.0]);
        knob.apply(0.2, &mut show, &mut Tempo::default(), 0.0);
        assert_eq!(knob.start_range(&show), [0.5, 0.0], "one that points down keeps doing so");
    }

    /// Lock turned up on a fader freezes the pattern that plays, and no step of the way there changes what is heard.
    #[test]
    fn a_swept_lock_keeps_the_pattern_heard() {
        let mut show = moved_by(&[Signal::Random]);
        let mut random = Random { kind: RandomKind::Loop, lock: 0.3, seed: 5, ..Random::default() };
        random.mend();
        SPEED.param(&mut show).unwrap().modulation.as_mut().unwrap().random = Some(Box::new(random));
        let mut tempo = Tempo::default();
        tempo.set_bpm(120.0, 0.0);
        let now = 200.0;
        let steps = tempo.beat(now) / modulation(&show).beats;
        let heard = |show: &Show, steps: f32| modulation(show).random.unwrap().at(steps);
        let round = |show: &Show, from: f32| -> Vec<f32> { (0..8).map(|step| heard(show, from + step as f32)).collect() };
        let from = (steps / 8.0).floor() * 8.0;
        let playing = round(&show, from);
        let knob = SPEED.knob(0, Dial::Lock).unwrap();
        for step in 30..=127 {
            knob.apply(step as f32 / 127.0, &mut show, &mut tempo, now);
            assert_eq!(round(&show, from), playing, "at {step}");
        }
        assert_eq!(round(&show, from + 8000.0), playing, "locked, it goes on repeating");
    }

    /// A Random of an older show or Jam draws by its amount: under a knob it gets a seed, and keeps its values.
    #[test]
    fn a_swept_amount_never_draws_a_random_anew() {
        let mut show = moved_by(&[Signal::Random]);
        let knob = SPEED.knob(0, Dial::Amount).unwrap();
        knob.apply(0.8, &mut show, &mut Tempo::default(), 0.0);
        let first = modulation(&show).random.expect("settings of its own");
        knob.apply(0.9, &mut show, &mut Tempo::default(), 0.0);
        assert_eq!(modulation(&show).random, Some(first));
    }

    #[test]
    fn a_knob_is_named_listed_and_kept_by_its_value() {
        let show = moved_by(&[Signal::Lfo, Signal::Bass]);
        let knob = SPEED.knob(1, Dial::Amount).unwrap();
        assert!(knob.label(&show).ends_with(" › modulator 2, Bass amount"), "{}", knob.label(&show));
        assert!(Target::all(&show).contains(&knob));
        let text = serde_json::to_string(&knob).unwrap();
        assert_eq!(text, r#"{"Knob":{"of":{"ClipParam":{"layer":0,"column":0,"param":0}},"modulator":1,"dial":"Amount"}}"#);
        assert_eq!(serde_json::from_str::<Target>(&text).unwrap(), knob);
        assert!(serde_json::from_str::<Target>(r#"{"Knob":{"of":"Tap","modulator":0,"dial":"Lock"}}"#).is_err());
        // every kind of value there and back
        let values = [
            Target::LayerOpacity(2),
            Target::CompositionEffect { effect: 1, param: 2 },
            Target::LayerEffect { layer: 1, effect: 2, param: 3 },
            Target::ClipEffect { layer: 1, column: 2, effect: 3, param: 4 },
            Target::PatchParam { layer: 1, column: 2, index: 3 },
            Target::ObjectValue { object: 1, child: None, param: 2 },
            Target::ObjectValue { object: 1, child: Some(2), param: 3 },
        ];
        for value in values {
            let knob = value.knob(3, Dial::Lock).unwrap();
            assert_eq!(knob.of_value(), value);
            assert_eq!((knob.layer(), knob.column(), knob.object_place()), (value.layer(), value.column(), value.object_place()));
        }
        assert_eq!(knob.at_column(4).of_value(), SPEED.at_column(4));
        let object = Target::ObjectValue { object: 1, child: Some(2), param: 3 }.knob(1, Dial::Amount).unwrap();
        assert_eq!(object.at_object(5, None), Target::ObjectValue { object: 5, child: None, param: 3 }.knob(1, Dial::Amount).unwrap());
    }

    /// `modulation` finds each value by hand, since it may not edit: the same one `param` hands to a knob's apply.
    #[test]
    fn a_knob_reads_the_value_it_sets() {
        let mut show = Show::demo();
        let mut object = engine::Object::text("A");
        object.children.push(engine::Child::new("Twist").unwrap());
        show.objects.push(object);
        show.effects.extend(Effect::new("Kaleido"));
        show.layers[0].effects.extend(Effect::new("Kaleido"));
        for clip in show.layers.iter_mut().flat_map(|layer| layer.clips.iter_mut().flatten()) {
            clip.effects.extend(Effect::new("Kaleido"));
            // every other one, so a place among those shown is not the place among all
            let ports = clip.patch.iter_mut().flat_map(|patch| patch.nodes.iter_mut().flat_map(|node| &mut node.ports));
            ports.step_by(2).for_each(|port| port.exposed = true);
        }
        show.mend();
        let values: Vec<Target> = Target::all(&show).into_iter().filter(|target| target.knob(0, Dial::Amount).is_some()).collect();
        for (at, value) in values.iter().enumerate() {
            // one amount each, so a neighbour's would show
            let modulation = Modulation { amount: at as f32 / values.len() as f32, ..of(Signal::Lfo) };
            value.param(&mut show).unwrap().modulation = Some(modulation);
        }
        for value in &values {
            let read = value.modulation(&show);
            assert!(read.is_some() && read == value.param(&mut show).unwrap().modulation, "{value:?}");
        }
        let kinds: std::collections::HashSet<_> = values.iter().map(std::mem::discriminant).collect();
        assert_eq!(kinds.len(), 7, "every kind of value is in the show");
    }

    /// A value and a copy of it with one modulator less change places: the mapping went with its column already, and
    /// what stood there before is another value.
    #[test]
    fn a_knob_is_left_alone_when_another_value_stood_there() {
        let mut before = moved_by(&[Signal::Lfo, Signal::Bass]);
        before.mend();
        let clip = before.layers[0].clips[0].clone();
        before.layers[0].clips[1] = clip;
        SPEED.at_column(1).param(&mut before).unwrap().modulation = Some(of(Signal::Bass));
        let mut after = before.clone();
        after.layers[0].clips.swap(0, 1);
        after.column_ids.swap(0, 1);
        let mut app = crate::test_app(crate::Workspace::Perform);
        // on the copy's Bass, which the move has brought to column 0
        let knob = SPEED.knob(0, Dial::Amount).unwrap();
        app.mappings = vec![Mapping::new(None, knob)];
        app.follow_modulators(&before, &after);
        assert_eq!(app.mappings[0].target, knob);
        // the same value with its LFO gone does move its Bass
        after = before.clone();
        SPEED.param(&mut after).unwrap().modulation = Some(of(Signal::Bass));
        app.mappings = vec![Mapping::new(None, SPEED.knob(1, Dial::Amount).unwrap())];
        app.follow_modulators(&before, &after);
        assert_eq!(app.mappings[0].target, knob);
    }

    #[test]
    fn a_knob_follows_its_modulator() {
        let [lfo, bass, hats] = [Signal::Lfo, Signal::Bass, Signal::Hats].map(of);
        let all = [&lfo, &bass, &hats];
        for (gone, left) in [(0, vec![&bass, &hats]), (1, vec![&lfo, &hats]), (2, vec![&lfo, &bass])] {
            let after: Vec<usize> = (0..3).map(|at| followed(at, &all, &left)).collect();
            assert_eq!(after[gone], 2, "one taken out rests past the end");
            assert!((0..3).filter(|at| *at != gone).all(|at| *left[after[at]] == *all[at]), "{after:?}");
            assert_eq!(after.iter().map(|at| followed(*at, &left, &all)).collect::<Vec<_>>(), [0, 1, 2], "undo brings each back");
        }
        // the value's only modulator switched off and on, and a whole other list: by place
        assert_eq!((followed(0, &[&lfo], &[]), followed(0, &[], &[&lfo])), (0, 0));
        assert_eq!(followed(1, &[&lfo, &bass], &[&hats]), 1);
    }
}
