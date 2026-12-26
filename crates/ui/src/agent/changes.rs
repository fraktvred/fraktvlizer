//! From an answer to the show: the request sent, what changed, proposed clips, merging with edits
//! made meanwhile, and applying a reply.

use super::*;

/// What one run of the program reads: the state, the last lines of the chat, and what is asked now.
pub(super) fn request(state: &Snapshot, log: &[(bool, String)], asked: &str) -> String {
    let (show, setup) = (&state.show, &state.setup);
    // the decks not shown go without their clips (`keep_decks` puts them back): in a real show they were
    // 61k of its 65k characters (2026-12-13), read with every request and written out again in every answer
    let mut shown = show.clone();
    for deck in &mut shown.decks {
        deck.clips.clear();
    }
    let state = State {
        show: &shown,
        playing: show.layers.iter().map(|layer| layer.playing).collect(),
        blackout: show.master.blackout,
        bpm: state.bpm,
        setup,
        test_pattern: setup.test_pattern,
        identify: setup.identify,
        mappings: &state.mappings,
    };
    let from = log.len().saturating_sub(REMEMBERED);
    let conversation: Vec<String> =
        log[from..].iter().map(|(mine, line)| format!("{}: {line}", if *mine { "Person" } else { "You" })).collect();
    format!(
        "STATE\n{}\n\nCONVERSATION\n{}\n\nREQUEST\n{asked}",
        serde_json::to_string(&state).expect("plain data"),
        conversation.join("\n")
    )
}

/// What differs from `before` to `after`: per part what changed (a layer's name, "BPM") and how,
/// for the person to check before keeping an answer and as the record of what Keep did.
pub fn changes(before: &Snapshot, after: &Snapshot) -> Vec<(String, String)> {
    let (old, new) = (&before.show, &after.show);
    let names = |effects: &[engine::Effect]| {
        if effects.is_empty() { "none".to_string() } else { effects.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>().join(", ") }
    };
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut line = |what: &str, how: String| lines.push((what.to_string(), how));
    if (old.width, old.height) != (new.width, new.height) {
        line("Composition", format!("{}×{} → {}×{}", old.width, old.height, new.width, new.height));
    }
    if before.bpm != after.bpm {
        line("BPM", format!("{:.0} → {:.0}", before.bpm, after.bpm));
    }
    if old.master.blackout != new.master.blackout {
        line("Blackout", if new.master.blackout { "on" } else { "off" }.into());
    }
    if old.effects != new.effects {
        line("Composition effects", names(&new.effects));
    }
    let columns = |show: &Show| show.layers.first().map_or(0, |layer| layer.clips.len());
    if columns(old) != columns(new) {
        line("Columns", format!("{} → {}", columns(old), columns(new)));
    }
    for index in 0..old.layers.len().max(new.layers.len()) {
        let (Some(was), Some(is)) = (old.layers.get(index), new.layers.get(index)) else {
            match (old.layers.get(index), new.layers.get(index)) {
                (Some(was), None) => line(&was.name, "layer removed".into()),
                (None, Some(is)) => line(&is.name, format!("new layer, {} clips", is.clips.iter().flatten().count())),
                _ => {}
            }
            continue;
        };
        let mut parts = Vec::new();
        if was.name != is.name {
            parts.push(format!("renamed from {}", was.name));
        }
        if was.blend != is.blend {
            parts.push(format!("blend {}", is.blend.name()));
        }
        if was.opacity != is.opacity {
            parts.push(format!("opacity {:.0} %", is.opacity.value * 100.0));
        }
        if was.effects != is.effects {
            parts.push(format!("effects {}", names(&is.effects)));
        }
        let (mut added, mut changed, mut removed) = (0, 0, 0);
        for column in 0..was.clips.len().max(is.clips.len()) {
            match (was.clips.get(column).and_then(Option::as_ref), is.clips.get(column).and_then(Option::as_ref)) {
                (None, Some(_)) => added += 1,
                (Some(_), None) => removed += 1,
                (Some(a), Some(b)) if a != b => changed += 1,
                _ => {}
            }
        }
        for (count, what) in [(added, "new"), (changed, "changed"), (removed, "removed")] {
            if count > 0 {
                parts.push(format!("{count} {what} clip{}", if count == 1 { "" } else { "s" }));
            }
        }
        if was.playing != is.playing {
            parts.push(match is.playing.and_then(|column| Some((column, is.clips.get(column)?.as_ref()?))) {
                Some((column, clip)) => format!("plays column {} ({})", column + 1, clip.title()),
                None => "stops".into(),
            });
        }
        if !parts.is_empty() {
            line(&is.name, parts.join(", "));
        }
    }
    if old.groups != new.groups {
        line("Groups", new.groups.len().to_string());
    }
    if old.decks != new.decks {
        line("Decks", new.decks.iter().map(|deck| deck.name.as_str()).collect::<Vec<_>>().join(", "));
    }
    if before.setup != after.setup {
        let slices: usize = after.setup.screens.iter().map(|screen| screen.slices.len()).sum();
        line("Output setup", format!("{} screens, {slices} slices", after.setup.screens.len()));
    }
    if before.mappings != after.mappings {
        let own = |mappings: &[Mapping]| mappings.iter().filter(|m| m.builtin.is_none()).count();
        line("Mappings", format!("{} → {}", own(&before.mappings), own(&after.mappings)));
    }
    if lines.is_empty() && (old != new || before != after) {
        lines.push(("Show".into(), "small changes".into()));
    }
    lines
}

/// Clips in `after` that are new or changed against `before`, with their layer and column, for the pane's list.
pub(super) fn proposed_clips(before: &Show, after: &Show) -> Vec<(String, Clip)> {
    let mut clips = Vec::new();
    for (index, layer) in after.layers.iter().enumerate() {
        for (column, clip) in layer.clips.iter().enumerate() {
            let Some(clip) = clip else { continue };
            let was = before.layers.get(index).and_then(|layer| layer.clips.get(column)?.as_ref());
            if was != Some(clip) {
                clips.push((format!("{} › {}", layer.name, column + 1), clip.clone()));
            }
        }
    }
    clips.truncate(MAX_PROPOSED);
    clips
}

/// Rows in the pane for an answer's clips; the rest are only counted in `changes`.
const MAX_PROPOSED: usize = 8;

/// `ours` with what `theirs` changed against `base`, part by part: show settings, each master
/// value, each layer's settings, each clip slot, what each layer plays, the setup, the mappings,
/// the BPM. Keep is `merge(asked on, proposal, now)` and Undo `merge(kept, before, now)`, so
/// either takes only its own changes and the person's edits made meanwhile stay. Returns whether
/// edits of the person's were replaced: when layers or columns were added or removed on either
/// side, slots cannot be matched and the show is taken from `theirs` whole.
pub(super) fn merge(base: &Snapshot, theirs: &Snapshot, ours: &Snapshot) -> (Snapshot, bool) {
    fn pick<T: PartialEq + Clone>(base: &T, theirs: &T, ours: &T) -> T {
        if theirs != base { theirs.clone() } else { ours.clone() }
    }
    let (b, t, o) = (&base.show, &theirs.show, &ours.show);
    let shape = |show: &Show| show.layers.iter().map(|layer| layer.clips.len()).collect::<Vec<_>>();
    // layers moved on one side cannot be merged slot by slot (a rename still can)
    let in_place = |a: &Show, b: &Show| a.match_layers(b).into_iter().enumerate().all(|(index, at)| at == Some(index));
    let (show, lost) = if shape(b) == shape(t) && shape(b) == shape(o) && in_place(b, t) && in_place(b, o) {
        let settings = |show: &Show| Show { layers: Vec::new(), master: engine::Master::default(), ..show.clone() };
        let mut show = pick(&settings(b), &settings(t), &settings(o));
        show.master = engine::Master {
            opacity: pick(&b.master.opacity, &t.master.opacity, &o.master.opacity),
            speed: pick(&b.master.speed, &t.master.speed, &o.master.speed),
            blackout: pick(&b.master.blackout, &t.master.blackout, &o.master.blackout),
            lights: pick(&b.master.lights, &t.master.lights, &o.master.lights),
            strobe: pick(&b.master.strobe, &t.master.strobe, &o.master.strobe),
            strobe_auto: pick(&b.master.strobe_auto, &t.master.strobe_auto, &o.master.strobe_auto),
            strobe_rate: pick(&b.master.strobe_rate, &t.master.strobe_rate, &o.master.strobe_rate),
            strobe_colour: pick(&b.master.strobe_colour, &t.master.strobe_colour, &o.master.strobe_colour),
            strobe_over_black: pick(&b.master.strobe_over_black, &t.master.strobe_over_black, &o.master.strobe_over_black),
            flash: pick(&b.master.flash, &t.master.flash, &o.master.flash),
            freeze: pick(&b.master.freeze, &t.master.freeze, &o.master.freeze),
        };
        // what is not saved (playing, solo, a held clip, a running fade, the video clock) is the live show's
        let settings = |layer: &engine::Layer| engine::Layer {
            clips: Vec::new(),
            playing: None,
            solo: false,
            held: None,
            fade: None,
            clock: None,
            ..layer.clone()
        };
        show.layers = (0..o.layers.len())
            .map(|index| {
                let (b, t, o) = (&b.layers[index], &t.layers[index], &o.layers[index]);
                let mut layer = pick(&settings(b), &settings(t), &settings(o));
                layer.clips = (0..o.clips.len()).map(|column| pick(&b.clips[column], &t.clips[column], &o.clips[column])).collect();
                (layer.solo, layer.held, layer.fade, layer.clock) = (o.solo, o.held.clone(), o.fade.clone(), o.clock);
                let playing = pick(&b.playing, &t.playing, &o.playing);
                layer.playing = playing.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some));
                layer
            })
            .collect();
        (show, false)
    } else {
        (t.clone(), o != b)
    };
    let merged = Snapshot {
        show,
        setup: pick(&base.setup, &theirs.setup, &ours.setup),
        mappings: pick(&base.mappings, &theirs.mappings, &ours.mappings),
        bpm: pick(&base.bpm, &theirs.bpm, &ours.bpm),
    };
    (merged, lost)
}

/// The decks not shown were sent without their clips (`request`), so an answer carries none: each gets its clips
/// back by name, per layer as `match_layers` lines the layers up, so a layer the answer added or moved keeps
/// its row. The shown deck stays the one shown, since switching moves clips the Agent never had.
pub(super) fn keep_decks(new: &mut Show, old: &Show) {
    new.deck = old.deck;
    if new.decks.is_empty() {
        new.decks = old.decks.clone();
    }
    let layers = new.match_layers(old);
    for (index, deck) in new.decks.iter_mut().enumerate() {
        let Some(was) = old.decks.iter().find(|was| was.name == deck.name).filter(|_| index != old.deck) else { continue };
        deck.clips = layers.iter().map(|at| at.and_then(|at| was.clips.get(at).cloned()).unwrap_or_default()).collect();
    }
}

/// An LFO's own wave is not in the Agent's schema (`Modulation::lfo`), nor are Random's settings (`random`) and
/// further modulators (`with`), called waves here too, so an answer seldom carries one: each value of `new` moved
/// by the same source and shape as the value in the same place of `old` gets its wave back (Random's settings by
/// the source alone, further modulators whatever moves it now), wherever a value sits (clips, effects, colours, 3D sources, patches), matched on the JSON so no
/// list of places can miss one. Layers, groups and columns are lined up first as `App::replaced` does
/// (by id), lists of things with ids (3D sources, patch nodes) by id, and a wave never crosses into another
/// effect, generator or node (`kind`, `generator`): nearly every LFO is a Sine, so a place shifted by an
/// added layer or clip would otherwise hand another value's wave on. shortcut: effects in a chain, and the
/// decks not shown, are matched by place, so a wave on an effect the answer moved within its chain is dropped.
pub(super) fn keep_lfos(new: &mut Show, old: &Show) {
    use serde_json::Value;
    fn carry(new: &mut Value, old: &Value) -> bool {
        match (new, old) {
            (Value::Object(new), Value::Object(old)) => {
                let other = |key: &str| new.contains_key(key) && new.get(key) != old.get(key);
                if other("kind") || other("generator") {
                    return false;
                }
                let mut carried = false;
                let same = |key: &str| new.get(key) == old.get(key);
                let (source, shape) = (same("source"), same("shape"));
                // the further modulators stand on their own, so they outlive a change of the first
                for (unseen, keeps) in [("lfo", source && shape), ("random", source), ("with", true)] {
                    if keeps
                        && new.contains_key("source")
                        && !new.contains_key(unseen)
                        && let Some(was) = old.get(unseen)
                    {
                        new.insert(unseen.into(), was.clone());
                        carried = true;
                    }
                }
                for (key, value) in new.iter_mut() {
                    if let Some(was) = old.get(key) {
                        carried |= carry(value, was);
                    }
                }
                carried
            }
            (Value::Array(new), Value::Array(old)) => {
                let id = |value: &Value| value.get("id").and_then(Value::as_u64).filter(|id| *id != 0);
                if !new.is_empty() && new.iter().all(|value| id(value).is_some()) {
                    new.iter_mut().fold(false, |carried, value| match old.iter().find(|was| id(was) == id(value)) {
                        Some(was) => carry(value, was) | carried,
                        None => carried,
                    })
                } else {
                    new.iter_mut().zip(old).fold(false, |carried, (a, b)| carry(a, b) | carried)
                }
            }
            _ => false,
        }
    }
    /// `old`'s list put in `new`'s order: `at[i]` is where `new`'s item i was, Null where it is new.
    fn lined_up(old: &Value, at: &[Option<usize>]) -> Value {
        Value::Array(at.iter().map(|at| at.and_then(|at| old.get(at)).cloned().unwrap_or(Value::Null)).collect())
    }
    let (Ok(mut json), Ok(mut was)) = (serde_json::to_value(&*new), serde_json::to_value(old)) else { return };
    let ids = |of: &Show| of.column_ids.clone();
    let (new_ids, old_ids) = (ids(new), ids(old));
    let mut columns: Vec<Option<usize>> = new_ids.iter().map(|id| old_ids.iter().position(|was| was == id)).collect();
    // an answer that dropped every column id got fresh ones from `mend`: its columns are where they were
    if columns.iter().all(Option::is_none) && new_ids.len() == old_ids.len() {
        columns = (0..new_ids.len()).map(Some).collect();
    }
    let (Value::Object(fields), Value::Object(was_fields)) = (&mut json, &mut was) else { return };
    let mut carried = false;
    // layers and groups found by name keep no id in common: they are carried by their lined-up places
    for (key, at) in [("layers", new.match_layers(old)), ("groups", new.match_groups(old))] {
        let (Some(Value::Array(list)), Some(was_list)) = (fields.get_mut(key), was_fields.remove(key)) else { continue };
        for (item, mut was) in list.iter_mut().zip(lined_up(&was_list, &at).as_array().into_iter().flatten().cloned()) {
            if let Some(clips) = was.get_mut("clips") {
                *clips = lined_up(clips, &columns);
            }
            carried |= carry(item, &was);
        }
    }
    for (key, value) in fields.iter_mut().filter(|(key, _)| !matches!(key.as_str(), "layers" | "groups")) {
        if let Some(was) = was_fields.get(key) {
            carried |= carry(value, was);
        }
    }
    if carried && let Ok(kept) = serde_json::from_value::<Show>(json) {
        // what plays is no show data, so the JSON lost it: it comes back from the answer as it was
        let kept = kept.with_live_from(new);
        *new = kept;
    }
}

/// Clips', layers' and groups' own Autopilots are out of the schema (`engine::OwnAutopilot`), so an answer
/// never carries them: each comes back where its layer, group and column still are, a clip's while that
/// slot still plays the same source.
pub(super) fn keep_own_autopilots(new: &mut Show, old: &Show) {
    let columns: Vec<Option<usize>> = new.column_ids.iter().map(|id| old.column_ids.iter().position(|was| was == id)).collect();
    let (layers, groups) = (new.match_layers(old), new.match_groups(old));
    for (layer, was) in new.layers.iter_mut().zip(layers) {
        let Some(was) = was.and_then(|at| old.layers.get(at)) else { continue };
        layer.autopilot = layer.autopilot.or(was.autopilot);
        for (column, clip) in layer.clips.iter_mut().enumerate() {
            let old_clip = columns.get(column).copied().flatten().and_then(|at| was.clips.get(at)?.as_ref());
            if let (Some(clip), Some(old_clip)) = (clip, old_clip)
                && clip.generator == old_clip.generator
            {
                clip.autopilot = clip.autopilot.or(old_clip.autopilot);
            }
        }
    }
    for (group, was) in new.groups.iter_mut().zip(groups) {
        if let Some(was) = was.and_then(|at| old.groups.get(at)) {
            group.autopilot = group.autopilot.or(was.autopilot);
        }
    }
}

/// Put a reply into the app. Returns the line for the chat: what the agent said, then anything
/// that could not be applied, so the agent reads it with the next request and can put it right.
pub fn apply(reply: Reply, show: &mut Show, setup: &mut Setup, mappings: &mut Vec<Mapping>, tempo: &mut Tempo) -> String {
    let mut lines = vec![reply.say];
    if let Some(mut new) = reply.show {
        if !(1..=MAX_SIDE).contains(&new.width) || !(1..=MAX_SIDE).contains(&new.height) {
            lines.push(format!("Kept the show as it was: a composition of {}×{} is not possible.", new.width, new.height));
        } else {
            keep_decks(&mut new, show);
            // neither is in a show's JSON: what plays keeps playing unless the reply says otherwise
            new.mend(); // a deck that does not exist
            let mut new = new.with_live_from(show);
            for (layer, column, clip) in new.layers.iter_mut().flat_map(|layer| {
                let name = layer.name.clone();
                layer.clips.iter_mut().enumerate().filter_map(move |(column, clip)| Some((name.clone(), column, clip.as_mut()?)))
            }) {
                let Some(patch) = &mut clip.patch else { continue };
                for node in &mut patch.nodes {
                    node.sync();
                }
                if let Err(e) = engine::check_patch(patch) {
                    lines.push(format!("The patch on {layer}, column {}, does not compile: {e}", column + 1));
                }
            }
            keep_lfos(&mut new, show);
            keep_own_autopilots(&mut new, show);
            *show = new;
        }
    }
    if let Some(playing) = reply.playing {
        for (layer, column) in show.layers.iter_mut().zip(playing) {
            layer.playing = column;
        }
    }
    for layer in &mut show.layers {
        layer.playing = layer.playing.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some));
    }
    if let Some(blackout) = reply.blackout {
        show.master.blackout = blackout;
    }
    if let Some(bpm) = reply.bpm {
        (tempo.bpm, tempo.auto) = (bpm.clamp(20.0, 400.0), false);
    }
    if let Some(new) = reply.setup {
        if new.screens.is_empty() || new.screens.len() > MAX_SCREENS {
            lines.push(format!("Kept the output setup as it was: it needs 1 to {MAX_SCREENS} screens, not {}.", new.screens.len()));
        } else {
            // the rig is not in the Agent's schema (`Setup::rig`), so its answer never carries it
            let rig = std::mem::take(&mut setup.rig);
            let mut new = new;
            // nor a display's name (`Screen::display_name`): kept where the screen stays on its display
            for (index, screen) in new.screens.iter_mut().enumerate() {
                let old = setup.screens.get(index).filter(|old| old.display == screen.display);
                screen.display_name = old.and_then(|old| old.display_name.clone());
                // nor a Send screen's way out (`Screen::send`): kept by name, so a screen taken out
                // before it doesn't hand its kind to the next
                screen.send = setup.screens.iter().find(|old| old.name == screen.name).and_then(|old| old.send.clone());
            }
            *setup = Setup { test_pattern: setup.test_pattern, identify: setup.identify, rig, ..new };
            setup.mend(); // a mesh too fine to draw
        }
    }
    if let Some(on) = reply.test_pattern {
        setup.test_pattern = on;
    }
    if let Some(on) = reply.identify {
        setup.identify = on;
    }
    if let Some(new) = reply.mappings {
        *mappings = crate::controls::with_builtins(new);
    }
    lines.retain(|line| !line.trim().is_empty());
    if lines.is_empty() { "Done.".into() } else { lines.join("\n") }
}
