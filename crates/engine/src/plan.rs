//! A frame as the passes that draw it, decided before any is recorded: `Engine::plan` turns the show
//! into steps (a clip's source, its effects, a composite; `steps.rs`), fuses runs of them (`fused.rs`)
//! and `lay_out` says for each which texture it draws into and reads the layer so far from, adding
//! the passes no step names (the background, a scale up after steps drawn smaller, a patch's passes).
//! `Engine::record` (`draw.rs`) only carries the list out, so what a show costs in passes can be read,
//! and tested, without drawing it. `lay_out` needs no GPU; `Engine::plan` still does (it asks for
//! pipelines, uploads video frames and makes the frames effects keep while it decides).

use super::*;

/// A texture a pass draws into, or reads the layer so far from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// One of the two full-size textures a layer is built in (`Engine::scratch`).
    Scratch(usize),
    /// One of the two textures of a smaller size (`Engine::reduced`).
    Reduced((u32, u32), usize),
    /// The composition, the open group or a part.
    Base(Base),
    /// The clip going out of a transition (`Engine::fade`).
    Fade,
    /// A layer of the frames an effect or generator keeps.
    Frames(FramesKey, usize),
    /// The texture of a patch's pass, at a size (`Engine::patch_targets`).
    PatchPass((u32, u32), usize),
    /// A layer of a patch's media, at a size (`Engine::patch_targets`, `Step::IntoMedia`).
    PatchMedia((u32, u32), usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum What {
    /// The composition cleared to the show's background, when no step's pass clears it as it begins.
    Background,
    /// The layer so far, drawn smaller, scaled up before the first step at full size.
    ScaleUp,
    /// A pass of a patch drawn in passes (`Engine::patch_split`), before the step that samples them.
    PatchPass(usize),
    /// A copy into the frames a node of that patch keeps: its step's `PatchRemember` at this index.
    PatchRemember(usize),
    /// The step itself. Bloom, Star flare, Neon and FM are chains of passes under this one (`Plan::gpu_passes`).
    Step,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pass {
    pub(crate) what: What,
    /// Its step in `Plan::steps`, whose values (`Engine::values`, by the same index) it draws with.
    /// A `ScaleUp` names the step it comes before, a `Background` none (0).
    pub(crate) step: usize,
    /// The layer whose cost it is (`lowering.rs`): the step's, or for a `ScaleUp` the layer scaled up.
    pub(crate) layer: Option<usize>,
    /// The size it draws at: the composition's, or smaller (`Engine::step_scale`).
    pub(crate) size: (u32, u32),
    pub(crate) into: Place,
    /// Where it reads the layer so far (or, for a copy, the picture it copies); None for a source.
    pub(crate) from: Option<Place>,
    /// It is the first pass onto the composition and draws all of it, so it clears it to the
    /// background as it begins instead of a `Background` pass before it.
    pub(crate) clears: bool,
}

/// One frame's passes, in the order they are recorded after the simulation steps.
pub(crate) struct Plan {
    /// The steps after fusion, each with the layer it draws for (None: a group's, the composition's).
    pub(crate) steps: Vec<(Step, Option<usize>)>,
    pub(crate) passes: Vec<Pass>,
    /// The simulation steps and particle passes that come first, and where their values start.
    pub(crate) sims: (usize, Vec<(FramesKey, SimPass)>),
}

impl Plan {
    /// How many render passes the GPU gets for the frame at a composition `height` rows tall.
    #[cfg(test)]
    pub(crate) fn gpu_passes(&self, height: u32) -> usize {
        let chain = |pass: &Pass| match (&pass.what, &self.steps.get(pass.step)) {
            (What::Step, Some((Step::Effect(effect, None, _) | Step::IntoPass(_, _, patch::Way::Chain { effect, .. }), _))) => {
                match *effect {
                    effect if bloom::is_bloom(effect) => bloom::passes(height),
                    effect if blur::is_blur(effect) => blur::passes(height),
                    effect if star::is_star(effect) => star::PASSES,
                    effect if neon::is_neon(effect) => neon::passes(height),
                    effect if fm::is_fm(effect) => fm::PASSES,
                    effect if track::is_track(effect) => track::PASSES,
                    _ => 1,
                }
            }
            (What::Step, Some((Step::Effect(effect, Some(_), _), _))) if trace::is_trace(*effect) => trace::PASSES,
            _ => 1,
        };
        self.sims.1.len() + self.passes.iter().map(chain).sum::<usize>()
    }
}

/// The passes that draw `steps` into a composition of `full` pixels. `scale` is the scale a step
/// draws at (`Engine::step_scale`), `split` how many passes a patch is drawn in before its output
/// (`Engine::patch_split`; None as one shader).
///
/// A layer is built in the two scratch textures: a source draws into the first, each effect reads one
/// and writes the other. Steps drawn smaller do the same in the two textures of their size, and the
/// layer is scaled up once, into the free scratch texture, before the first step at full size.
pub(crate) fn lay_out(
    steps: &[(Step, Option<usize>)],
    full: (u32, u32),
    scale: impl Fn(&Step, Option<usize>) -> f32,
    split: impl Fn(u64) -> Option<usize>,
) -> Vec<Pass> {
    use Place::{Fade, Frames, Reduced, Scratch};
    // The first pass that draws onto the composition clears it to the background as it begins, which
    // saves a pass of its own. Not when a pass reads the composition first (a blend reading below
    // does), or none draws onto it.
    let first = steps.iter().position(|(step, _)| step.touches(Base::Comp));
    let clearing = first.filter(|index| match &steps[*index].0 {
        Step::Composite(blend, Base::Comp) => !blend.reads_below(),
        step => matches!(step, Step::Dim(Base::Comp) | Step::Flash(Base::Comp)),
    });
    let mut passes = Vec::new();
    let scale_of = &scale;
    if clearing.is_none() {
        // the background even when nothing plays
        let into = Place::Base(Base::Comp);
        passes.push(Pass { what: What::Background, step: 0, layer: None, size: full, into, from: None, clears: true });
    }
    let mut current = 0; // which scratch texture holds the layer so far
    // or, after steps drawn at a lower scale: the size of the reduced texture holding it, which of its
    // two, and the layer it is (its scaling up is that layer's cost)
    let mut low: Option<((u32, u32), usize, Option<usize>)> = None;
    for (index, (step, layer)) in steps.iter().enumerate() {
        let layer = *layer;
        // laid out with the patch after it, in place of its pass
        if let Step::IntoPass(..) = step {
            continue;
        }
        // a patch's media are drawn at the size of the patch they are drawn for, whose passes read them at theirs
        let fed = matches!(step, Step::IntoMedia(..))
            .then(|| steps[index..].iter().find(|(step, _)| matches!(step, Step::Patch(..))).map(|(step, layer)| scale(step, *layer)))
            .flatten();
        let scale = scale(step, layer);
        if scale >= 1.0
            && let Some((size, at, of)) = low.take()
        {
            current = 1 - current;
            let (into, from) = (Scratch(current), Some(Reduced(size, at)));
            passes.push(Pass { what: What::ScaleUp, step: index, layer: of, size: full, into, from, clears: false });
        }
        let size = if scale < 1.0 { scaled(full, scale) } else { full };
        if let Step::Patch(graph, remembers, _) = step
            && let Some(count) = split(*graph)
        {
            // a node's input is copied into its frames before it draws, its own picture after
            let copy = |at: usize, remember: &PatchRemember| {
                let from = match remember.from {
                    patch::Drawn::Pass(pass) => Place::PatchPass(size, pass),
                    patch::Drawn::Media(layer) => Place::PatchMedia(size, layer),
                };
                let (into, from) = (Frames(remember.key, remember.layer), Some(from));
                Pass { what: What::PatchRemember(at), step: index, layer, size, into, from, clears: false }
            };
            // the `IntoPass` steps just before it (among its media's)
            let ways = steps[..index]
                .iter()
                .enumerate()
                .rev()
                .take_while(|(_, (step, _))| matches!(step, Step::IntoMedia(..) | Step::IntoPass(..)));
            let ways: Vec<_> = ways
                .filter_map(|(at, (step, _))| if let Step::IntoPass(_, pass, way) = step { Some((at, *pass, *way)) } else { None })
                .collect();
            for pass in 0..count {
                let copies = |when: &dyn Fn(&PatchRemember) -> bool| -> Vec<Pass> {
                    remembers.iter().enumerate().filter(|(_, remember)| when(remember)).map(|(at, remember)| copy(at, remember)).collect()
                };
                passes.extend(copies(&|remember| remember.after.is_none() && remember.pass == pass));
                let into = Place::PatchPass(size, pass);
                let way = ways.iter().find(|(_, of, _)| *of == pass);
                match way {
                    Some(&(at, _, patch::Way::Chain { input, .. })) => {
                        let from = match input {
                            patch::Drawn::Pass(input) => Place::PatchPass(size, input),
                            patch::Drawn::Media(input) => Place::PatchMedia(size, input),
                        };
                        passes.push(Pass { what: What::Step, step: at, layer, size, into, from: Some(from), clears: false });
                    }
                    // drawn into the first reduced texture of its size (the layer's are free: a patch is its source),
                    // `from` naming the pass it stands for, whose group 3 it binds; then scaled up into that pass
                    Some(&(at, _, patch::Way::Smaller { .. })) if scaled(full, scale_of(&steps[at].0, layer)).1 < size.1 => {
                        let small = scaled(full, scale_of(&steps[at].0, layer));
                        let reduced = Reduced(small, 0);
                        passes.push(Pass {
                            what: What::Step,
                            step: at,
                            layer,
                            size: small,
                            into: reduced,
                            from: Some(into),
                            clears: false,
                        });
                        passes.push(Pass { what: What::ScaleUp, step: at, layer, size, into, from: Some(reduced), clears: false });
                    }
                    _ => passes.push(Pass { what: What::PatchPass(pass), step: index, layer, size, into, from: None, clears: false }),
                }
                passes.extend(copies(&|remember| remember.after == Some(pass)));
            }
        }
        let pass = |into, from| Pass { what: What::Step, step: index, layer, size, into, from, clears: clearing == Some(index) };
        if scale < 1.0 {
            let into = match low {
                Some((at_size, at, _)) if at_size == size => 1 - at,
                _ => 0,
            };
            let from = match (step, low) {
                (Step::Generator(..) | Step::Patch(..), _) => None,
                (_, Some((at_size, at, _))) => Some(Reduced(at_size, at)),
                (_, None) => Some(Scratch(current)),
            };
            passes.push(pass(Reduced(size, into), from));
            low = Some((size, into, layer));
            continue;
        }
        let (into, from) = match step {
            Step::Generator(..)
            | Step::Video(_)
            | Step::Image(_)
            | Step::Text(_)
            | Step::Patch(..)
            | Step::Camera(..)
            | Step::Object(_)
            | Step::PluginSource(_) => {
                current = 0;
                (Scratch(0), None)
            }
            Step::Effect(..) | Step::Fused(..) | Step::Plugin(_) | Step::Transition => {
                current = 1 - current;
                (Scratch(current), Some(Scratch(1 - current)))
            }
            Step::Remember(key, layer) => (Frames(*key, *layer), Some(Scratch(current))),
            Step::IntoPass(..) => unreachable!("laid out with its patch"),
            Step::IntoMedia(_, at) => {
                let size = fed.filter(|scale| *scale < 1.0).map_or(full, |scale| scaled(full, scale));
                passes.push(Pass {
                    what: What::Step,
                    step: index,
                    layer,
                    size,
                    into: Place::PatchMedia(size, *at),
                    from: None,
                    clears: false,
                });
                continue;
            }
            // drawn into the scratch texture the layer is not in, reading the base, which the two then
            // swap (`Engine::record`): a copy of the whole base first cost a 4K pass per blend
            Step::Composite(blend, _) if blend.reads_below() => (Scratch(1 - current), Some(Scratch(current))),
            Step::Composite(_, base) => (Place::Base(*base), Some(Scratch(current))),
            Step::Clear(base) | Step::Dim(base) | Step::Flash(base) => (Place::Base(*base), None),
            Step::Grab(base) => {
                current = 0;
                (Scratch(0), Some(Place::Base(*base)))
            }
            Step::Keep => (Fade, Some(Scratch(current))),
        };
        passes.push(pass(into, from));
    }
    passes
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: (u32, u32) = (320, 180);
    const HALF: (u32, u32) = (160, 90);

    fn laid(steps: &[(Step, Option<usize>)], halved: &[usize], split: Option<usize>) -> Vec<Pass> {
        let scale = |step: &Step, _: Option<usize>| match step {
            Step::Generator(index, _) | Step::Effect(index, ..) | Step::IntoPass(_, _, patch::Way::Smaller { generator: index })
                if halved.contains(index) =>
            {
                0.5
            }
            _ => 1.0,
        };
        lay_out(steps, FULL, scale, |_| split)
    }

    /// No GPU: a heavy source and a heavy effect draw at half size in the two half-size textures,
    /// the layer is scaled up once, and the composite that ends it clears the composition itself.
    #[test]
    fn steps_drawn_smaller_are_scaled_up_once_before_the_first_full_size_step() {
        use Place::{Reduced, Scratch};
        let layer = Some(0);
        let steps = [
            (Step::Generator(7, None), layer),
            (Step::Effect(7, None, None), layer),
            (Step::Effect(1, None, None), layer),
            (Step::Composite(Blend::Normal, Base::Comp), layer),
        ];
        let passes = laid(&steps, &[7], None);
        let seen: Vec<_> = passes.iter().map(|pass| (pass.what, pass.size, pass.into, pass.from)).collect();
        assert_eq!(
            seen,
            [
                (What::Step, HALF, Reduced(HALF, 0), None),
                (What::Step, HALF, Reduced(HALF, 1), Some(Reduced(HALF, 0))),
                (What::ScaleUp, FULL, Scratch(1), Some(Reduced(HALF, 1))),
                (What::Step, FULL, Scratch(0), Some(Scratch(1))),
                (What::Step, FULL, Place::Base(Base::Comp), Some(Scratch(0))),
            ]
        );
        assert_eq!(passes.iter().map(|pass| pass.clears).collect::<Vec<_>>(), [false, false, false, false, true]);
        // the scale up is the layer's cost too
        assert!(passes.iter().all(|pass| pass.layer == layer));
    }

    /// No GPU: nothing playing is the background alone; a blend that reads below cannot clear the
    /// composition it reads, so the background gets its own pass; a patch in passes draws them first.
    #[test]
    fn the_background_and_a_patch_s_passes_are_passes_of_the_plan() {
        assert_eq!(laid(&[], &[], None).iter().map(|pass| pass.what).collect::<Vec<_>>(), [What::Background]);
        let steps = [(Step::Patch(1, Vec::new(), None), Some(0)), (Step::Composite(Blend::Difference, Base::Comp), Some(0))];
        let passes = laid(&steps, &[], Some(2));
        let whats: Vec<_> = passes.iter().map(|pass| pass.what).collect();
        assert_eq!(whats, [What::Background, What::PatchPass(0), What::PatchPass(1), What::Step, What::Step]);
        // the blend draws into the scratch texture the layer is not in
        assert_eq!((passes[4].into, passes[4].from), (Place::Scratch(1), Some(Place::Scratch(0))));
        assert!(!passes[4].clears);
    }

    /// No GPU: a patch's passes drawn their own way take the place of their passes: a heavy generator into the
    /// half-size texture, then scaled up into its pass (the scale up the patch's layer's cost); a chain effect from
    /// its input's pass into its own; the rest with their shaders.
    #[test]
    fn a_patch_s_passes_drawn_their_own_way_take_their_places() {
        use Place::{PatchPass, Reduced};
        let layer = Some(0);
        let steps = [
            (Step::IntoPass(1, 0, patch::Way::Smaller { generator: 7 }), layer),
            (Step::IntoPass(1, 1, patch::Way::Chain { effect: 3, input: patch::Drawn::Pass(0) }), layer),
            (Step::Patch(1, Vec::new(), None), layer),
            (Step::Composite(Blend::Normal, Base::Comp), layer),
        ];
        let passes = laid(&steps, &[7], Some(3));
        let seen: Vec<_> = passes.iter().map(|pass| (pass.what, pass.step, pass.size, pass.into, pass.from)).collect();
        assert_eq!(
            seen,
            [
                (What::Step, 0, HALF, Reduced(HALF, 0), Some(PatchPass(FULL, 0))),
                (What::ScaleUp, 0, FULL, PatchPass(FULL, 0), Some(Reduced(HALF, 0))),
                (What::Step, 1, FULL, PatchPass(FULL, 1), Some(PatchPass(FULL, 0))),
                (What::PatchPass(2), 2, FULL, PatchPass(FULL, 2), None),
                (What::Step, 2, FULL, Place::Scratch(0), None),
                (What::Step, 3, FULL, Place::Base(Base::Comp), Some(Place::Scratch(0))),
            ]
        );
        assert!(passes.iter().all(|pass| pass.layer == layer));
        // a patch already drawn at the generator's scale or smaller (lowered) leaves it to its shader
        let lowered = lay_out(&steps, FULL, |step, _| if matches!(step, Step::Composite(..)) { 1.0 } else { 0.5 }, |_| Some(3));
        assert_eq!(lowered.iter().filter(|pass| pass.what == What::PatchPass(0)).count(), 1);
    }

    /// What a clip costs, read from the plan: a run of point-wise effects is one pass, a Bloom its
    /// chain, and a heavy generator's layer is scaled up once.
    #[test]
    fn a_show_s_plan_counts_its_passes() {
        let Gpu { device, queue, .. } = Gpu::open();
        let show_of = |source: &str, effects: &[&str]| {
            let mut clip = Clip::new(source);
            clip.effects = effects.iter().map(|kind| Effect::new(kind).expect("a built-in effect")).collect();
            let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("A", 1) };
            Show { width: 320, height: 180, layers: vec![layer], ..Show::new() }
        };
        let plan_of = |show: &Show, fuse: bool| {
            let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
            engine.fuse_effects = fuse;
            engine.plan(show, 1.0, &Signals::default())
        };
        let colours = show_of("Plasma", &["Hue", "Invert", "Exposure"]);
        // the source, its effects, the composite
        assert_eq!(plan_of(&colours, false).gpu_passes(180), 5);
        assert_eq!(plan_of(&colours, true).gpu_passes(180), 3);
        let glowing = plan_of(&show_of("Plasma", &["Bloom"]), true);
        assert_eq!(glowing.passes.len(), 3);
        assert_eq!(glowing.gpu_passes(180), 2 + bloom::passes(180));
        assert_eq!(plan_of(&show_of("Plasma", &["Neon"]), true).gpu_passes(180), 2 + neon::passes(180));
        assert_eq!(plan_of(&show_of("Plasma", &["Blur"]), true).gpu_passes(180), 2 + blur::passes(180));
        assert_eq!(plan_of(&show_of("Plasma", &["FM"]), true).gpu_passes(180), 2 + fm::PASSES);
        assert_eq!(plan_of(&show_of("Plasma", &["Track Field"]), true).gpu_passes(180), 2 + track::PASSES);
        // Clouds at half size, a scale up, Hue at full size, the composite
        let heavy = plan_of(&show_of("Clouds", &["Hue"]), true);
        let whats: Vec<_> = heavy.passes.iter().map(|pass| (pass.what, pass.size)).collect();
        assert_eq!(whats, [(What::Step, HALF), (What::ScaleUp, FULL), (What::Step, FULL), (What::Step, FULL)]);
    }
}
