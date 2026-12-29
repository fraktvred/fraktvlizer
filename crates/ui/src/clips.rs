//! What Perform does to clips and slots, apart from drawing them: move, copy, paste, duplicate,
//! replace a clip's source, firing on the next beat or bar (launch quantize), and the show as the
//! Perform undo history keeps it.
use engine::{Clip, Fade, GENERATORS, Show, Signals};

/// A slot: (layer, column).
pub type Slot = (usize, usize);

pub use engine::Launch;

/// Something fired that waits for its beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fire {
    Clip(Slot),
    Column(usize),
    /// A column fired inside one layer group only (group, column), as Resolume's group rows do.
    GroupColumn(usize, usize),
}

impl Fire {
    pub fn apply(self, show: &mut Show) {
        match self {
            Fire::Column(column) => show.fire_column(column),
            Fire::GroupColumn(group, column) => {
                for layer in show.layers.iter_mut().filter(|layer| layer.group == Some(group)) {
                    if layer.clips.get(column).is_some_and(Option::is_some) {
                        layer.playing = Some(column);
                    }
                }
            }
            Fire::Clip((layer, column)) => {
                if let Some(layer) = show.layers.get_mut(layer).filter(|layer| layer.clips.get(column).is_some_and(Option::is_some)) {
                    layer.playing = Some(column);
                }
            }
        }
    }
}

/// Dice (random values) or Mutate (each moved by `graph::nudge`) a generator clip's parameters, or a
/// patch clip's as the patch editor does; `kept` are generator parameters that stay (mapped ones),
/// and modulated ones stay too, since something else is already moving them. None when the clip
/// has nothing to dice (video, text, camera, effect and shape clips); else how many values changed.
pub fn dice(clip: &mut Clip, kept: &[usize], rng: &mut crate::graph::Rng, mutate: bool) -> Option<usize> {
    if let Some(patch) = &mut clip.patch {
        let ids: Vec<u32> = patch.nodes.iter().map(|node| node.id).collect();
        return Some(if mutate { crate::graph::mutate(patch, rng) } else { crate::graph::dice(patch, &ids, rng) });
    }
    if clip.video.is_some() || clip.text.is_some() || clip.feed.is_some() || clip.fx || clip.shape.is_some() {
        return None;
    }
    // an FFGL source's values too, but for its events and those no slider shows (`plugins::fixed`)
    let def = crate::plugins::generator(&clip.generator)?;
    // missing parameters are at their default; fill them in so each can change
    for (_, default) in def.params.iter().skip(clip.params.len()) {
        clip.params.push(engine::Param::new(*default));
    }
    let mut changed = 0;
    for ((index, param), (name, _)) in clip.params.iter_mut().enumerate().zip(def.params) {
        if kept.contains(&index) || param.modulation.is_some() || aims(def.name, name) || crate::plugins::fixed(def.name, index) {
            continue;
        }
        param.value = if mutate { crate::graph::nudge(param.value, rng) } else { rng.next() };
        changed += 1;
    }
    Some(changed)
}

/// A parameter nothing random may move: a tunnel's bend, Distance and Hole stay put (user,
/// 2026-11-15), since a random one turns the end out of sight or turns most of the picture black.
/// Tunnel bend's Bend and Lift curve its path instead.
pub fn aims(generator: &str, param: &str) -> bool {
    matches!(param, "Distance" | "Hole") || (matches!(param, "Bend" | "Lift") && generator != "Tunnel bend")
}

/// The clip in a slot, if there is one.
pub fn clip(show: &Show, (layer, column): Slot) -> Option<&Clip> {
    show.layers.get(layer)?.clips.get(column)?.as_ref()
}

fn slot_mut(show: &mut Show, (layer, column): Slot) -> Option<&mut Option<Clip>> {
    show.layers.get_mut(layer)?.clips.get_mut(column)
}

/// Empty a slot; if its clip was playing, the layer stops.
pub fn clear(show: &mut Show, at: Slot) -> Option<Clip> {
    let taken = slot_mut(show, at)?.take();
    if let Some(layer) = show.layers.get_mut(at.0).filter(|layer| layer.playing == Some(at.1)) {
        layer.playing = None;
    }
    taken
}

/// Put `clip` into a slot, replacing what was there.
pub fn put(show: &mut Show, at: Slot, clip: Clip) {
    if let Some(slot) = slot_mut(show, at) {
        *slot = Some(clip);
    }
}

/// Drag a clip onto another slot: moved, or with `copy` (⌥) copied; what was there is replaced.
/// A move of a playing clip keeps it playing in its new place.
pub fn drag(show: &mut Show, from: Slot, to: Slot, copy: bool) {
    if from == to {
        return;
    }
    let Some(moved) = clip(show, from).cloned() else { return };
    let was_playing = show.layers.get(from.0).is_some_and(|layer| layer.playing == Some(from.1));
    if !copy {
        clear(show, from);
    }
    if slot_mut(show, to).is_none() {
        return;
    }
    if show.layers[to.0].playing == Some(to.1) {
        show.layers[to.0].playing = None;
    }
    put(show, to, moved);
    if was_playing && !copy && from.0 == to.0 {
        show.layers[to.0].playing = Some(to.1);
    }
}

/// A clip dragged onto another without ⌥: an effect clip's effects join that clip's chain (it
/// leaves its slot), any other clip trades places with it. Onto an empty slot it is a plain `drag`.
pub fn drop_clip(show: &mut Show, from: Slot, to: Slot, copy: bool) {
    match (clip(show, from).map(|clip| clip.fx), clip(show, to)) {
        (Some(true), Some(_)) => add_effects(show, from, to, copy),
        (Some(false), Some(_)) if !copy => swap(show, from, to),
        _ => drag(show, from, to, copy),
    }
}

/// Two clips trade slots. On one layer a playing one plays on in its new slot; across layers a
/// slot that played stops, as a clip dragged over the playing one does.
fn swap(show: &mut Show, from: Slot, to: Slot) {
    if from == to || slot_mut(show, from).is_none() || slot_mut(show, to).is_none() {
        return;
    }
    let moved = show.layers[from.0].clips[from.1].take();
    let other = std::mem::replace(&mut show.layers[to.0].clips[to.1], moved);
    show.layers[from.0].clips[from.1] = other;
    if from.0 == to.0 {
        let playing = &mut show.layers[from.0].playing;
        if *playing == Some(from.1) {
            *playing = Some(to.1);
        } else if *playing == Some(to.1) {
            *playing = Some(from.1);
        }
    } else {
        for (layer, column) in [from, to] {
            if show.layers[layer].playing == Some(column) {
                show.layers[layer].playing = None;
            }
        }
    }
}

/// Drag a clip onto another with ⇧: its effects go on the end of that clip's chain, and it leaves
/// its slot unless `copy` (⌥). Onto an empty slot it is a plain `drag`.
pub fn add_effects(show: &mut Show, from: Slot, to: Slot, copy: bool) {
    if from == to {
        return;
    }
    let Some(effects) = clip(show, from).map(|clip| clip.effects.clone()) else { return };
    let Some(target) = slot_mut(show, to).and_then(|slot| slot.as_mut()) else { return drag(show, from, to, copy) };
    target.effects.extend(effects);
    if !copy {
        clear(show, from);
    }
}

/// Several picked clips dropped together: each goes from its slot by `by` (layers, columns), with
/// `drop_clip`, or `add_effects` when `effects` (⇧). Returns where they went, in `from`'s order, or
/// None and changes nothing when one would land off the deck.
pub fn drop_many(show: &mut Show, from: &[Slot], by: (isize, isize), copy: bool, effects: bool) -> Option<Vec<Slot>> {
    let to = |(layer, column): Slot| {
        let layer = layer.checked_add_signed(by.0).filter(|layer| *layer < show.layers.len())?;
        let column = column.checked_add_signed(by.1).filter(|column| *column < show.layers[layer].clips.len())?;
        Some((layer, column))
    };
    let landed: Vec<Slot> = from.iter().map(|at| to(*at)).collect::<Option<_>>()?;
    let mut moves: Vec<(Slot, Slot)> = from.iter().copied().zip(landed.iter().copied()).collect();
    // the far side first: a slot is landed on only once the picked clip in it has gone on, so a
    // swap only ever trades with a clip that was not picked
    moves.sort_by_key(|((layer, column), _)| std::cmp::Reverse(*layer as isize * by.0 + *column as isize * by.1));
    for (from, to) in moves {
        if effects {
            add_effects(show, from, to, copy);
        } else {
            drop_clip(show, from, to, copy);
        }
    }
    Some(landed)
}

/// Clips copied together (⌘C on several picked), each at its place from the set's top left slot.
pub type Copied = Vec<(Slot, Clip)>;

/// The clips in `picked` as `Copied`; empty slots are left out.
pub fn copy_of(show: &Show, picked: &[Slot]) -> Copied {
    let top = picked.iter().map(|at| at.0).min().unwrap_or(0);
    let left = picked.iter().map(|at| at.1).min().unwrap_or(0);
    picked.iter().filter_map(|at| Some(((at.0 - top, at.1 - left), clip(show, *at)?.clone()))).collect()
}

/// `copied` put down with its top left slot on `at`, replacing what was there; returns the slots
/// filled. Clips that would land off the deck are left out.
pub fn paste(show: &mut Show, at: Slot, copied: &Copied) -> Vec<Slot> {
    let mut filled = Vec::new();
    for ((layer, column), clip) in copied {
        let to = (at.0 + layer, at.1 + column);
        if slot_mut(show, to).is_some() {
            put(show, to, clip.clone());
            filled.push(to);
        }
    }
    filled
}

/// Copy a clip into the next empty slot on its layer; returns where it went.
pub fn duplicate(show: &mut Show, at: Slot) -> Option<Slot> {
    let copy = clip(show, at)?.clone();
    let layer = show.layers.get_mut(at.0)?;
    let column = (at.1 + 1..layer.clips.len()).chain(0..at.1).find(|column| layer.clips[*column].is_none())?;
    layer.clips[column] = Some(copy);
    Some((at.0, column))
}

/// The browser's sources after the generators, in index order (`source`). New ones go on the end,
/// so an armed index stays the source it was.
pub const CUSTOM: [&str; 13] = [
    "Patch",
    "Text",
    "Camera",
    "Shader",
    "Countdown",
    "Image",
    "Depth",
    "Infrared",
    "Text backdrop",
    "Text copies",
    "Text motion",
    "Text surface",
    "Logo",
];

/// How many sources the browser lists.
pub const SOURCES: usize = GENERATORS.len() + CUSTOM.len();

/// A clip playing source `armed` (an index of `GENERATORS`, else of `CUSTOM` after them). Image and
/// Logo ask for their file first; None when that is cancelled.
pub fn source(armed: usize) -> Option<Clip> {
    if let Some(def) = GENERATORS.get(armed) {
        return Some(Clip::new(def.name));
    }
    Some(match CUSTOM.get(armed - GENERATORS.len()).copied().unwrap_or("Camera") {
        "Patch" => Clip::patch(),
        "Text" => Clip::text(),
        "Shader" => Clip::shader(),
        "Countdown" => countdown(crate::local_clock()),
        "Image" => Clip::video(&pick_image()?),
        "Logo" => crate::text_looks::logo(&pick_image()?),
        "Depth" => Clip::depth(),
        "Infrared" => Clip::infrared(),
        name => crate::text_looks::source(name).unwrap_or_else(Clip::camera),
    })
}

/// A text clip counting down, in the mono font, to the next whole hour at least an hour after
/// `clock` (seconds since local midnight): a time to correct, not to keep.
pub fn countdown(clock: f32) -> Clip {
    let hour = (clock / 3600.0) as u32 % 24;
    let text = engine::Text {
        lines: "{left}".into(),
        font: engine::Font::GeistMono,
        until: format!("{:02}:00", (hour + 2) % 24),
        ..engine::Text::default()
    };
    Clip { text: Some(text), generator: "Countdown".into(), ..Clip::text() }
}

/// The video files a clip plays (ffmpeg, or HAP in the app): the file dialogs' filter, and what a drop takes.
pub const VIDEO_EXTENSIONS: [&str; 13] = ["mp4", "mov", "m4v", "mkv", "webm", "avi", "gif", "mpg", "mpeg", "wmv", "mxf", "mts", "ogv"];

/// Whether a dropped path can be played or imported: a video, an image, a folder of images, a 3D model, or a three.js scene.
pub fn playable(path: &std::path::Path) -> bool {
    let text = path.to_string_lossy();
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    engine::is_still(&text)
        || engine::is_model(&text)
        || engine::ffgl::is_scene(path)
        || extension == "fbx"
        || VIDEO_EXTENSIONS.contains(&extension.as_str())
}

/// Ask for an image file (or several: then their folder, as a slideshow).
fn pick_image() -> Option<std::path::PathBuf> {
    let picked = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_files()?;
    match &picked[..] {
        [one] => Some(one.clone()),
        many => many.first()?.parent().map(std::path::Path::to_path_buf),
    }
}

/// Give the clip in a slot a new source and keep its effects and name; an empty slot gets a new clip.
/// A text look (`text_looks`) is its effects, so it brings its own, and shows the words a text there already had.
pub fn replace_source(show: &mut Show, at: Slot, mut new: Clip) {
    let Some(slot) = slot_mut(show, at) else { return };
    if let Some(old) = slot.take() {
        new.name = old.name;
        if new.effects.is_empty() {
            new.effects = old.effects;
        } else if let (Some(text), Some(old)) = (&mut new.text, old.text) {
            (text.lines, text.until) = (old.lines, old.until);
        }
    }
    *slot = Some(new);
}

/// Start a layer's transition and its clip's clock wherever this frame changed what it plays,
/// from what it played before: whichever way the change came (a click, a key, a mapping, a
/// column, Stop, the Agent), it goes through here. A deck switch holds the clip, so it is no
/// change. Runs only while the layers are the same ones as before (not after a load or a
/// renumbering). The clip it plays getting effects added, removed, reordered or switched on or off
/// runs `effect_transition` (Settings › Effect changes, its own apart from the layer's; user,
/// 2026-11-16: a Tunnel wrap coming or going jumped; 2026-12-18: the layer's was too slow for it);
/// values moving do not.
pub fn start_fades(before: &Show, show: &mut Show, now: &Signals, effect_transition: engine::Transition) {
    if before.layers.len() != show.layers.len() {
        return;
    }
    for (old, layer) in before.layers.iter().zip(&mut show.layers) {
        let state = |layer: &engine::Layer| (layer.playing, layer.held.is_some());
        // nothing else started a transition this frame (a Jam pick starts its own)
        if state(old) == state(layer)
            && old.fade == layer.fade
            && let (Some(was), Some(is)) = (old.live(), layer.live())
            && chain(was) != chain(is)
            // the same clip but for its effects: a moved layer or another show is no effect change
            && without_effects(was) == without_effects(is)
        {
            let transition = without_difference(effect_transition);
            // the clip plays on: its clock is not started again; quick changes chain as any others do.
            // A cut leaves a running clip transition alone rather than snapping it to its end.
            if !transition.cuts() {
                layer.fade = Some(Fade::after(old.fade.clone(), Some(was.clone()), old.clock, transition, now));
            }
            continue;
        }
        // a deck switch holds the clip, and switching back plays it from its slot: no change either way
        let resumed = old.playing.is_none() && old.held.is_some() && old.live() == layer.live();
        if state(old) == state(layer) || (layer.playing.is_none() && layer.held.is_some()) || resumed {
            continue;
        }
        // a Jam pick of the same video or camera plays on from where it was, the first one into a new slot too
        let carries_on = old.live().zip(layer.live()).is_some_and(|(was, is)| crate::jam::carries_on(was, is));
        let transition = layer.transition_to(layer.live());
        let transition = if carries_on { without_difference(transition) } else { transition };
        // a change while a transition runs goes on from the picture as it is
        let running = old.fade.clone();
        layer.fade = (!transition.cuts()).then(|| Fade::after(running, old.live().cloned(), old.clock, transition, now));
        layer.clock = if carries_on { old.clock } else { Some(engine::Clock::new(now)) };
    }
}

/// `transition` between two pictures of the same source: a Difference would cancel them to black
/// halfway, so it fades instead.
pub(crate) fn without_difference(mut transition: engine::Transition) -> engine::Transition {
    if transition.kind == engine::TransitionKind::Difference {
        transition.kind = engine::TransitionKind::Fade;
    }
    transition
}

fn without_effects(clip: &Clip) -> Clip {
    Clip { effects: Vec::new(), ..clip.clone() }
}

/// The effects a clip draws, in order: what changes its picture at once when it changes.
fn chain(clip: &Clip) -> Vec<&str> {
    clip.effects.iter().filter(|effect| effect.enabled).map(|effect| effect.kind.as_str()).collect()
}

/// Stop the layers whose video has reached the end of its pass with At end set to Stop. `duration`
/// gives a file's length once known; a video whose length is not known yet keeps playing.
pub fn stop_finished(show: &mut Show, now: &Signals, duration: impl Fn(&str) -> Option<f32>) {
    for layer in &mut show.layers {
        let Some((clip, clock)) = layer.live().zip(layer.clock) else { continue };
        let Some(length) = clip.video.as_deref().and_then(&duration).filter(|_| clip.transport.at_end == engine::AtEnd::Stop) else {
            continue;
        };
        if clip.transport.position(&clock, Some(length), now).1 {
            layer.stop();
        }
    }
}

/// Drop the transitions that have finished. True while any still runs, so the window keeps drawing.
pub fn finish_fades(show: &mut Show, now: &Signals) -> bool {
    for layer in &mut show.layers {
        if layer.fade.as_ref().is_some_and(|fade| fade.progress(now) >= 1.0) {
            layer.fade = None;
        } else if let Some(fade) = &mut layer.fade {
            // the interrupted ones that have finished under it are no longer drawn
            fade.trim(now, engine::MOST_UNDER);
        }
    }
    show.layers.iter().any(|layer| layer.fade.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each slot's clip name ("" for empty), layer by layer.
    fn names(show: &Show) -> Vec<Vec<String>> {
        show.layers
            .iter()
            .map(|layer| layer.clips.iter().map(|clip| clip.as_ref().and_then(|c| c.name.clone()).unwrap_or_default()).collect())
            .collect()
    }

    /// One layer of four slots holding `names` ("" empty), and a second layer of empty slots.
    fn row(names: [&str; 4]) -> Show {
        let mut show = Show::demo();
        show.layers.truncate(2);
        for layer in &mut show.layers {
            layer.clips = vec![None; 4];
            layer.playing = None;
        }
        for (column, name) in names.into_iter().enumerate().filter(|(_, name)| !name.is_empty()) {
            show.layers[0].clips[column] = Some(Clip { name: Some(name.into()), ..Clip::new("Plasma") });
        }
        show
    }

    #[test]
    fn several_clips_move_together_and_none_is_lost() {
        // overlapping: A B moved one right swaps C round to the front
        let mut show = row(["A", "B", "C", ""]);
        assert_eq!(drop_many(&mut show, &[(0, 0), (0, 1)], (0, 1), false, false), Some(vec![(0, 1), (0, 2)]));
        assert_eq!(names(&show)[0], ["C", "A", "B", ""]);
        // and back one left the other way round
        assert!(drop_many(&mut show, &[(0, 1), (0, 2)], (0, -1), false, false).is_some());
        assert_eq!(names(&show)[0], ["A", "B", "C", ""]);
        // copied with ⌥: the originals stay
        let mut show = row(["A", "B", "", ""]);
        drop_many(&mut show, &[(0, 0), (0, 1)], (0, 1), true, false);
        assert_eq!(names(&show)[0], ["A", "A", "B", ""]);
        // down a layer, and none off the deck
        let mut show = row(["A", "", "B", ""]);
        drop_many(&mut show, &[(0, 0), (0, 2)], (1, 1), false, false);
        assert_eq!(names(&show), [["", "", "", ""], ["", "A", "", "B"]]);
        let before = names(&show);
        assert_eq!(drop_many(&mut show, &[(1, 1), (1, 3)], (0, 1), false, false), None);
        assert_eq!(names(&show), before, "a move that falls off the deck changes nothing");
    }

    #[test]
    fn copied_clips_paste_in_their_shape() {
        let mut show = row(["", "A", "", "B"]);
        let copied = copy_of(&show, &[(0, 3), (0, 1)]);
        assert_eq!(paste(&mut show, (1, 0), &copied), [(1, 2), (1, 0)]);
        assert_eq!(names(&show)[1], ["A", "", "B", ""]);
        // what falls off the end is left out
        assert_eq!(paste(&mut show, (1, 2), &copied), [(1, 2)]);
    }

    #[test]
    fn only_videos_images_folders_and_models_are_playable() {
        let playable = |path: &str| playable(std::path::Path::new(path));
        assert!(["a.MP4", "a.png", "a.jpeg", "Flyers", "a.glb", "a.fbx"].into_iter().all(playable));
        assert!(!["a.pdf", "a.txt", "a.psd"].into_iter().any(playable));
    }

    #[test]
    fn a_change_of_clip_starts_the_transition_and_it_ends_on_time() {
        use engine::{Transition, TransitionKind};
        let mut before = Show::demo(); // Base plays column 0
        before.layers[0].transition = Transition { kind: TransitionKind::Fade, length: 2.0, beats: true };
        let cut = Transition { kind: TransitionKind::Cut, ..Transition::default() };
        before.layers[1].transition = cut;
        let at = |beat| Signals { beat, ..Signals::default() };
        let mut show = before.clone();
        show.layers[0].playing = Some(1);
        show.layers[1].playing = Some(0);
        start_fades(&before, &mut show, &at(10.0), Transition::default());
        let fade = show.layers[0].fade.as_ref().unwrap();
        assert_eq!((fade.from.as_ref().map(|clip| clip.generator.as_str()), fade.beat), (Some("Gradient"), 10.0));
        assert!(show.layers[1].fade.is_none());
        assert!(finish_fades(&mut show, &at(11.0)));
        assert!(!finish_fades(&mut show, &at(12.0)) && show.layers[0].fade.is_none());

        // a clip's own transition wins over the layer's; stopping fades out with the layer's
        let mut own = show.clone();
        own.layers[0].clips[2].as_mut().unwrap().transition = Some(cut);
        own.layers[0].playing = Some(2);
        start_fades(&show, &mut own, &at(0.0), Transition::default());
        assert!(own.layers[0].fade.is_none());
        let mut stopped = show.clone();
        stopped.layers[0].stop();
        start_fades(&show, &mut stopped, &at(0.0), Transition::default());
        assert_eq!(stopped.layers[0].fade.as_ref().and_then(|fade| fade.from.as_ref()).map(|clip| clip.generator.as_str()), Some("Plasma"));
        assert_eq!(own.layers[0].clock.map(|clock| clock.beat), Some(0.0), "a new clip's clock starts");

        // a video set to Stop at its end stops its layer once its pass is over
        let mut video = Show::demo();
        video.layers[0].clips[0] = Some(Clip {
            transport: engine::Transport { at_end: engine::AtEnd::Stop, ..Default::default() },
            ..Clip::video(std::path::Path::new("a.mp4"))
        });
        video.layers[0].clock = Some(engine::Clock::new(&Signals::default()));
        let seconds = |seconds| Signals { seconds, ..Signals::default() };
        stop_finished(&mut video, &seconds(3.0), |_| Some(4.0));
        assert_eq!(video.layers[0].playing, Some(0));
        stop_finished(&mut video, &seconds(4.5), |_| Some(4.0));
        assert_eq!(video.layers[0].playing, None);

        // a deck switch holds what plays: no transition
        let mut switched = show.clone();
        switched.layers[0].held = switched.layers[0].live().cloned().map(|clip| engine::Held { deck: 0, column: 0, clip });
        switched.layers[0].playing = None;
        start_fades(&show, &mut switched, &at(0.0), Transition::default());
        assert!(switched.layers[0].fade.is_none());
    }

    #[test]
    fn effects_added_or_taken_off_the_playing_clip_transition_and_chain() {
        use engine::{Effect, Transition, TransitionKind};
        let mut before = Show::demo();
        // the layer's own is slow: an effect change runs the effect transition, not this
        before.layers[0].transition = Transition { kind: TransitionKind::Melt, length: 8.0, beats: true };
        let quick = Transition { kind: TransitionKind::Fade, length: 1.0, beats: true };
        let cut = Transition { kind: TransitionKind::Cut, ..quick };
        let at = |beat| Signals { beat, ..Signals::default() };
        before.layers[0].clips[0].as_mut().unwrap().effects.clear();
        let edit = |show: &Show, change: &dyn Fn(&mut Vec<Effect>)| {
            let mut edited = show.clone();
            change(&mut edited.layers[0].clips[0].as_mut().unwrap().effects);
            edited
        };
        let mut added = edit(&before, &|effects| effects.push(Effect::new("Tunnel wrap").unwrap()));
        start_fades(&before, &mut added, &at(1.0), quick);
        let fade = added.layers[0].fade.clone().expect("adding an effect transitions");
        assert!(fade.from.as_ref().unwrap().effects.is_empty() && fade.beat == 1.0);
        assert_eq!(fade.transition, quick);
        assert_eq!(added.layers[0].clock, before.layers[0].clock, "the clip plays on");
        // a second change mid-way goes on from the picture as it is
        let mut more = edit(&added, &|effects| effects.push(Effect::new("Kaleido").unwrap()));
        start_fades(&added, &mut more, &at(1.5), quick);
        assert!(more.layers[0].fade.as_ref().unwrap().under.is_some());
        // a cut shows the change at once and leaves a transition already running as it was
        let mut cut_mid_way = edit(&added, &|effects| effects.push(Effect::new("Kaleido").unwrap()));
        start_fades(&added, &mut cut_mid_way, &at(1.5), cut);
        assert_eq!(cut_mid_way.layers[0].fade, added.layers[0].fade);
        // a Difference would black the shared source out halfway: it fades instead
        let mut differs = edit(&before, &|effects| effects.push(Effect::new("Tunnel wrap").unwrap()));
        start_fades(&before, &mut differs, &at(1.0), Transition { kind: TransitionKind::Difference, ..quick });
        assert_eq!(differs.layers[0].fade.as_ref().unwrap().transition.kind, TransitionKind::Fade);
        // values moving, or a cut, start nothing
        let mut moved = edit(&before, &|_| {});
        moved.layers[0].clips[0].as_mut().unwrap().params[0].value = 0.9;
        start_fades(&before, &mut moved, &at(1.0), quick);
        let mut off = edit(&before, &|effects| effects.push(Effect::new("Tunnel wrap").unwrap()));
        start_fades(&before, &mut off, &at(1.0), cut);
        assert!(moved.layers[0].fade.is_none() && off.layers[0].fade.is_none());
    }

    #[test]
    fn launch_waits_for_the_next_beat_or_bar() {
        assert_eq!(
            (Launch::Off.start(5.3), Launch::Beat.start(5.3), Launch::Bar.start(5.3), Launch::Bar.start(8.0)),
            (5.3, 6.0, 8.0, 12.0)
        );
    }

    #[test]
    fn clips_move_copy_duplicate_and_change_source_keeping_effects() {
        let mut show = Show::demo(); // Base: Gradient, Plasma, Noise flow, Solid, Patch; Base plays column 1
        drag(&mut show, (0, 0), (0, 6), false);
        assert_eq!(
            (clip(&show, (0, 0)), clip(&show, (0, 6)).map(|c| c.generator.as_str()), show.layers[0].playing),
            (None, Some("Gradient"), Some(6))
        );
        drag(&mut show, (0, 6), (1, 7), true); // copied to another layer
        assert_eq!(clip(&show, (1, 7)).map(|c| c.generator.as_str()), Some("Gradient"));
        assert!(clip(&show, (0, 6)).is_some());
        assert_eq!(duplicate(&mut show, (0, 6)), Some((0, 7)));
        assert_eq!(duplicate(&mut show, (0, 6)), Some((0, 0)), "wraps round to the first empty slot");
        show.layers[0].clips[1].as_mut().unwrap().effects.push(engine::Effect::new("Hue").unwrap());
        show.layers[0].clips[1].as_mut().unwrap().name = Some("Warm".into());
        replace_source(&mut show, (0, 1), source(0).unwrap());
        let replaced = clip(&show, (0, 1)).unwrap();
        assert_eq!((replaced.generator.as_str(), replaced.effects.len(), replaced.name.as_deref()), (GENERATORS[0].name, 1, Some("Warm")));
        // a text look brings its own effects; one dropped on a text keeps the words
        let look = |name: &str| crate::text_looks::source(name).unwrap();
        put(&mut show, (1, 3), engine::Clip { effects: vec![engine::Effect::new("Hue").unwrap()], ..engine::Clip::text() });
        slot_mut(&mut show, (1, 3)).unwrap().as_mut().unwrap().text.as_mut().unwrap().lines = "ANNA".into();
        replace_source(&mut show, (1, 3), look("Text surface"));
        let named = clip(&show, (1, 3)).unwrap();
        assert_eq!((&named.effects, named.text.as_ref().unwrap().lines.as_str()), (&look("Text surface").effects, "ANNA"));
        clear(&mut show, (1, 3));
        put(&mut show, (1, 2), engine::Clip::effect("Hue").unwrap());
        add_effects(&mut show, (1, 2), (0, 1), false); // ⇧: onto the chain, the effect clip leaves
        assert_eq!((clip(&show, (0, 1)).unwrap().effects.len(), clip(&show, (1, 2))), (2, None));
        // a plain drop: an effect clip adds its effects, a clip with a source swaps and plays on where it went
        put(&mut show, (1, 2), engine::Clip::effect("Hue").unwrap());
        drop_clip(&mut show, (1, 2), (0, 1), false);
        assert_eq!((clip(&show, (0, 1)).unwrap().effects.len(), clip(&show, (1, 2))), (3, None));
        show.layers[0].playing = Some(1);
        let (one, two) = (clip(&show, (0, 1)).cloned(), clip(&show, (0, 2)).cloned());
        drop_clip(&mut show, (0, 1), (0, 2), false);
        assert_eq!((clip(&show, (0, 1)).cloned(), clip(&show, (0, 2)).cloned(), show.layers[0].playing), (two, one, Some(2)));
        drop_clip(&mut show, (0, 2), (1, 1), false); // across layers the slot that played stops
        assert_eq!(show.layers[0].playing, None);
        assert_eq!(clear(&mut show, (0, 6)).map(|c| c.generator), Some("Gradient".into()));
        assert_eq!(show.layers[0].playing, None, "the playing clip was cleared");
    }

    #[test]
    fn the_undo_history_leaves_out_what_plays() {
        let mut show = Show::demo();
        let before = show.saved_part();
        show.fire_column(1);
        show.master.blackout = true;
        assert_eq!(show.saved_part(), before, "firing and blackout are not edits");
        let mut undone = before.clone();
        undone.layers[0].clips[1] = None;
        let restored = undone.with_live_from(&show);
        assert_eq!((restored.layers[0].playing, restored.layers[1].playing, restored.master.blackout), (None, Some(1), true));
        // undoing Delete layer: each layer finds what it plays by name, the one brought back plays nothing
        let mut live = show.clone();
        live.layers.remove(1);
        let restored = before.with_live_from(&live);
        assert_eq!(restored.layers.iter().map(|layer| layer.playing).collect::<Vec<_>>(), [Some(1), None, Some(1), Some(1)]);
    }

    #[test]
    fn dice_changes_a_generators_free_parameters_only() {
        let mut rng = crate::graph::Rng(7);
        let mut clip = Clip::new("Tunnel frames"); // ten parameters
        clip.params.truncate(2);
        clip.params[1].modulation = Some(engine::Modulation {
            source: engine::Source::Bass,
            amount: 0.5,
            shape: engine::Shape::Sine,
            beats: 1.0,
            gate: 0.0,
            ..Default::default()
        });
        let before = clip.params[1].value;
        // parameter 2 is mapped, 1 modulated, the last four aim or open the tunnel: four of ten change
        assert_eq!(dice(&mut clip, &[2], &mut rng, false), Some(4));
        assert_eq!(clip.params.len(), 10);
        assert!(clip.params[6..9].iter().all(|p| p.value == 0.5) && clip.params[9].value == 0.25);
        assert_eq!(clip.params[1].value, before);
        let diced: Vec<f32> = clip.params.iter().map(|p| p.value).collect();
        assert_eq!(dice(&mut clip, &[2], &mut rng, true), Some(4));
        assert!(clip.params.iter().zip(&diced).all(|(p, d)| (p.value - d).abs() <= 0.3 + 1e-6));
        assert_eq!(dice(&mut Clip::video(std::path::Path::new("a.mov")), &[], &mut rng, false), None);
    }

    #[test]
    fn custom_sources_and_the_countdown() {
        let custom = |name: &str| source(GENERATORS.len() + CUSTOM.iter().position(|c| *c == name).unwrap()).unwrap();
        assert!(custom("Patch").patch.is_some() && custom("Text").text.is_some() && custom("Camera").feed.is_some());
        assert!(custom("Shader").lone_shader().is_some());
        assert_eq!(custom("Depth").feed, Some(engine::Feed::Depth));
        assert_eq!(custom("Infrared").feed, Some(engine::Feed::Infrared));
        assert_eq!(custom("Countdown").title(), "Countdown");
        // at 22:40 it counts to midnight; at 23:10 to 01:00
        let until = |clock: f32| countdown(clock).text.unwrap().until;
        assert_eq!((until(22.0 * 3600.0 + 2400.0), until(23.0 * 3600.0 + 600.0)), ("00:00".to_string(), "01:00".to_string()));
    }
}
