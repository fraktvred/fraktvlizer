//! What a change is made of, for the taste profile: short readable
//! strings worked out from the difference between two looks, so they need nothing from the step
//! that made a tile and work as well for a favourite, which keeps the look it was picked from.
//!
//! Learning goes by the change, not the whole look: the user keeps an effect chain and swaps
//! sources under it, so a look's chain would be counted once for every source tried under it.

use super::*;

/// The features of going from `before` to `after`, sorted. `kind` and `vibe` are the tile's, where
/// a tile made the change.
pub fn features(before: &Clip, after: &Clip, kind: Option<Kind>, vibe: Option<Vibe>, heat: f32) -> Vec<String> {
    let mut out = Vec::new();
    out.extend(kind.map(|kind| format!("kind:{}", kind.name())));
    out.extend(vibe.map(|vibe| format!("vibe:{}", vibe.name())));
    out.push(format!(
        "heat:{}",
        if heat < 0.34 {
            "low"
        } else if heat < 0.67 {
            "mid"
        } else {
            "high"
        }
    ));
    if after.generator != before.generator {
        out.push(format!("source:{}", after.generator));
        if let Some(at) = folder(&after.generator) {
            out.push(format!("source.folder:{}", SOURCE_FOLDERS[at].0));
            if folder(&before.generator) != Some(at) {
                out.push("source.leaves_folder".into());
            }
        }
    }
    chain(before, after, &mut out);
    motion(before, after, &mut out);
    colours(before, after, &mut out);
    let was = plugin_values(before);
    out.extend(plugin_values(after).into_iter().filter(|value| !was.contains(value)));
    out.sort();
    out.dedup();
    out
}

/// What a look carries for good, as the features of having brought it in: each effect, each pair
/// of neighbours in the chain and the palette. A favourite credits these besides its last change.
pub fn traits(look: &Clip) -> Vec<String> {
    let mut bare = Clip { effects: Vec::new(), colours: Vec::new(), ..look.clone() };
    bare.params.iter_mut().for_each(|param| param.modulation = None);
    let lasting = ["fx+:", "fx.pair:", "hue:", "palette."];
    features(&bare, look, None, None, 0.0).into_iter().filter(|feature| lasting.iter().any(|prefix| feature.starts_with(prefix))).collect()
}

/// The whole look as its parts, for remembering it as one combination (`Combos`): its source, each
/// effect, each saturated hue and each modulation by its source and the value it moves.
pub fn parts(look: &Clip) -> Vec<String> {
    let mut out = vec![format!("source:{}", look.generator)];
    out.extend(look.effects.iter().map(|effect| format!("fx:{}", effect.kind)));
    let modulated = |owner: &str, names: &[(&str, f32)], params: &[Param]| -> Vec<String> {
        let moved = params.iter().zip(names).filter_map(|(param, (name, _))| Some((param.modulation.as_ref()?, name)));
        moved.map(|(modulation, name)| format!("mod:{}>{owner}.{name}", source_name(modulation.source))).collect()
    };
    if let Some(def) = generator(look) {
        out.extend(modulated(def.name, def.params, &look.params));
    }
    for effect in &look.effects {
        if let Some(def) = EFFECTS.iter().find(|def| def.name == effect.kind) {
            out.extend(modulated(def.name, def.params, &effect.params));
        }
    }
    let mut colours_of = Vec::new();
    colours(&Clip { effects: Vec::new(), colours: Vec::new(), ..look.clone() }, look, &mut colours_of);
    out.extend(colours_of.into_iter().filter(|feature| feature.starts_with("hue:")));
    out.extend(plugin_values(look));
    out.sort();
    out.dedup();
    out
}

/// An FFGL source's values, each by the third of its range it sits in (user, 2026-12-04: the
/// taste learns which plugin settings don't work). A built-in's values have hand-set ranges and are
/// no feature (a Shape tile is `kind:Shape` alone); a plugin's come with nothing said of what they
/// do, so the votes on the tiles that moved them have to tell. Values Jam leaves be are left out.
fn plugin_values(look: &Clip) -> Vec<String> {
    if engine::ffgl::parse(&look.generator).is_none() {
        return Vec::new();
    }
    let Some(def) = crate::plugins::generator(&look.generator) else { return Vec::new() };
    let third = |value: f32| match value {
        ..0.34 => "low",
        ..0.67 => "mid",
        _ => "high",
    };
    let values = def.params.iter().zip(&look.params).enumerate().filter(|(at, _)| !crate::plugins::fixed(def.name, *at));
    values.map(|(_, ((name, _), param))| format!("plugin.value:{}>{name}:{}", look.generator, third(param.value))).collect()
}

/// Effects that came and went, a swap of one for another, and the neighbours the change put side by side.
fn chain(before: &Clip, after: &Clip, out: &mut Vec<String>) {
    let kinds = |clip: &Clip| -> Vec<String> { clip.effects.iter().map(|effect| effect.kind.clone()).collect() };
    let (was, now) = (kinds(before), kinds(after));
    let added: Vec<&String> = now.iter().filter(|kind| !was.contains(kind)).collect();
    let removed: Vec<&String> = was.iter().filter(|kind| !now.contains(kind)).collect();
    out.extend(added.iter().map(|kind| format!("fx+:{kind}")));
    out.extend(removed.iter().map(|kind| format!("fx-:{kind}")));
    if let ([old], [new]) = (&removed[..], &added[..]) {
        out.push(format!("fx.swap:{old}>{new}"));
    }
    out.extend(
        now.windows(2).filter(|pair| !was.windows(2).any(|old| old == *pair)).map(|pair| format!("fx.pair:{}>{}", pair[0], pair[1])),
    );
    if !added.is_empty() || !removed.is_empty() {
        out.push(format!("fx.count:{}", now.len()));
    }
}

/// Modulation that is new: on a value nothing moved before, or from another source than before. The
/// values of a new source are all new; an effect the change brought is told by its `fx+`. One only
/// retimed is left out: every tile's vibe retimes what already moves (`pace`).
fn motion(before: &Clip, after: &Clip, out: &mut Vec<String>) {
    let mut moved = |owner: &str, on: &str, names: &[(&str, f32)], was: &[Param], now: &[Param]| {
        for (index, param) in now.iter().enumerate() {
            let Some(modulation) = &param.modulation else { continue };
            // beside the plain `mod:Random`, which stays as it was learnt; one with no type plays the old glide
            let random_kind = |modulation: &Modulation| {
                modulation.random.as_ref().filter(|_| modulation.source == Source::Random).map(|random| random.kind)
            };
            let kind = random_kind(modulation);
            if kind != was.get(index).and_then(|param| random_kind(param.modulation.as_ref()?)) {
                out.extend(kind.map(|kind| format!("mod.random:{}", kind.name())));
            }
            if was.get(index).and_then(|param| param.modulation.as_ref()).is_some_and(|old| old.source == modulation.source) {
                continue;
            }
            let timed = matches!(modulation.source, Source::Lfo | Source::Random);
            let source = source_name(modulation.source);
            let beats = modulation.beats;
            let beats = if beats.fract() == 0.0 { format!("{beats:.0}") } else { format!("{beats:.2}") };
            out.push(if timed { format!("mod:{source}/{:?}/{beats}", modulation.shape) } else { format!("mod:{source}") });
            out.push(format!("mod.on:{on}"));
            out.extend(names.get(index).map(|(name, _)| format!("mod.target:{owner}.{name}")));
            if timed && modulation.beats >= 8.0 {
                out.push("mod.speed:slow".into());
            }
        }
    };
    if let Some(def) = generator(after) {
        let was = if after.generator == before.generator { &before.params[..] } else { &[] };
        moved(def.name, "source", def.params, was, &after.params);
    }
    for effect in &after.effects {
        let was = before.effects.iter().find(|old| old.kind == effect.kind);
        let def = EFFECTS.iter().find(|def| def.name == effect.kind);
        if let (Some(was), Some(def)) = (was, def) {
            moved(def.name, "effect", def.params, &was.params, &effect.params);
        }
    }
}

/// A palette that changed: its saturated hues by name, how many, and whether it has a dark colour.
fn colours(before: &Clip, after: &Clip, out: &mut Vec<String>) {
    let palette = |clip: &Clip| -> Vec<[f32; 3]> {
        clip.colours.iter().chain(clip.effects.iter().flat_map(|effect| &effect.colours)).map(engine::Colour::rgb).collect()
    };
    let (was, now) = (palette(before), palette(after));
    if was == now {
        return;
    }
    out.push("colour.changed".into());
    let light = |colour: &[f32; 3]| colour.iter().copied().fold(0.0, f32::max);
    let saturated = |colour: &&[f32; 3]| {
        let low = colour.iter().copied().fold(1.0, f32::min);
        light(colour) > 0.2 && (light(colour) - low) / light(colour) > 0.3
    };
    let mut hues: Vec<&str> = now.iter().filter(saturated).filter_map(|colour| hue_of(*colour)).map(hue_name).collect();
    hues.sort();
    hues.dedup();
    out.extend(hues.iter().map(|hue| format!("hue:{hue}")));
    if !now.is_empty() {
        out.push(format!("palette.hues:{}", hues.len()));
    }
    if now.iter().any(|colour| light(colour) < 0.2) {
        out.push("palette.dark_slot".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{Modulation, Shape};

    fn chained() -> Clip {
        Clip { effects: vec![Effect::new("Exposure").unwrap(), Effect::new("Thermal").unwrap()], ..Clip::new("Tunnel") }
    }

    fn has(features: &[String], feature: &str) -> bool {
        features.iter().any(|known| known == feature)
    }

    #[test]
    fn a_source_swap_under_a_kept_chain_gives_source_features_and_no_chain_features() {
        let before = chained();
        let after = Clip { effects: before.effects.clone(), colours: before.colours.clone(), ..Clip::new("Plasma") };
        let found = features(&before, &after, Some(Kind::Source), Some(Vibe::Chill), 0.35);
        assert_eq!(
            found,
            ["heat:mid", "kind:Source", "source.folder:Flow", "source.leaves_folder", "source:Plasma", "vibe:Chill"],
            "nothing of the chain or the palette, which stayed"
        );
        let inside = features(&before, &Clip::new("Tunnel bend"), None, None, 0.1);
        assert!(has(&inside, "source.folder:Tunnels") && !has(&inside, "source.leaves_folder") && has(&inside, "heat:low"));
    }

    #[test]
    fn effects_that_come_go_and_swap_are_told_apart_with_the_pairs_they_make() {
        let before = chained();
        let mut after = before.clone();
        after.effects.push(Effect::new("RGB split").unwrap());
        assert_eq!(
            features(&before, &after, Some(Kind::Effects), None, 0.9),
            ["fx+:RGB split", "fx.count:3", "fx.pair:Thermal>RGB split", "heat:high", "kind:Effects"]
        );
        let mut swapped = before.clone();
        swapped.effects[1] = Effect::new("Halftone").unwrap();
        let found = features(&before, &swapped, None, None, 0.5);
        assert!(has(&found, "fx.swap:Thermal>Halftone") && has(&found, "fx+:Halftone") && has(&found, "fx-:Thermal"));
        assert!(has(&found, "fx.pair:Exposure>Halftone") && !has(&found, "fx.pair:Exposure>Thermal"));
        // values moved and nothing else: only what the tile was
        let mut shaped = before.clone();
        shaped.params[0].value = 0.9;
        assert_eq!(features(&before, &shaped, Some(Kind::Shape), None, 0.5), ["heat:mid", "kind:Shape"]);
    }

    #[test]
    fn new_motion_names_its_source_its_target_and_whether_it_is_slow() {
        let before = chained();
        let mut after = before.clone();
        after.effects[1].params[0].modulation =
            Some(Modulation { source: Source::Lfo, amount: 0.3, shape: Shape::Sine, beats: 16.0, gate: 0.0, ..Default::default() });
        after.params[0].modulation =
            Some(Modulation { source: Source::Kick, amount: 0.5, shape: Shape::Decay, beats: 1.0, gate: 0.0, ..Default::default() });
        let found = features(&before, &after, Some(Kind::Motion), None, 0.5);
        let first = |of: &'static [(&'static str, f32)]| of[0].0;
        let tunnel = first(GENERATORS.iter().find(|def| def.name == "Tunnel").unwrap().params);
        let thermal = first(EFFECTS.iter().find(|def| def.name == "Thermal").unwrap().params);
        for feature in ["mod:LFO/Sine/16", "mod.speed:slow", "mod.on:effect", "mod:Kick", "mod.on:source"] {
            assert!(has(&found, feature), "{feature} in {found:?}");
        }
        assert!(has(&found, &format!("mod.target:Tunnel.{tunnel}")) && has(&found, &format!("mod.target:Thermal.{thermal}")));
        // motion that was there already is no part of the next change, nor is one only retimed
        let mut retimed = after.clone();
        retimed.effects[1].params[0].modulation.as_mut().unwrap().beats = 4.0;
        assert_eq!(features(&after, &retimed, None, None, 0.5), ["heat:mid"]);
        // under a new source, what moves its values came with the change
        let swapped = Clip { effects: after.effects.clone(), params: after.params.clone(), ..Clip::new("Tunnel bend") };
        assert!(has(&features(&after, &swapped, None, None, 0.5), "mod:Kick"));
    }

    /// A Random's type is learnt beside Random, so a vote down on a Loop sinks Loops most and Perlin only as a Random.
    #[test]
    fn a_randoms_type_is_a_feature_of_its_own() {
        let of = |kind: Option<engine::random::RandomKind>| {
            let random = kind.map(|kind| Box::new(engine::Random { kind, ..Default::default() }));
            let mut clip = chained();
            clip.params[0].modulation = Some(Modulation { source: Source::Random, random, ..Default::default() });
            clip
        };
        use engine::random::RandomKind::{Loop, Perlin};
        let plain = features(&chained(), &of(None), None, None, 0.5);
        let looped = features(&chained(), &of(Some(Loop)), None, None, 0.5);
        assert!(!plain.iter().any(|feature| feature.starts_with("mod.random:")), "as it was learnt before: {plain:?}");
        assert!(plain.iter().all(|feature| has(&looped, feature)) && has(&looped, "mod.random:Loop"), "{looped:?}");
        // another type on a value Random moved already is a change; the same one is none
        assert_eq!(features(&of(Some(Loop)), &of(Some(Perlin)), None, None, 0.5), ["heat:mid", "mod.random:Perlin"]);
        assert_eq!(features(&of(Some(Loop)), &of(Some(Loop)), None, None, 0.5), ["heat:mid"]);
        // settings kept under another source play nothing
        let mut kept = of(Some(Loop));
        kept.params[0].modulation.as_mut().unwrap().source = Source::Lfo;
        assert!(!has(&features(&chained(), &kept, None, None, 0.5), "mod.random:Loop"));
    }

    #[test]
    fn a_new_palette_names_its_hues_and_a_favourite_gives_its_picks_change() {
        let before = chained();
        let colours = [[0.02, 0.02, 0.05], [0.1, 0.3, 1.0], [0.9, 0.9, 0.9], [0.1, 0.3, 1.0]];
        let after = Clip { colours: colours.map(engine::Colour::from).to_vec(), ..before.clone() };
        let found = features(&before, &after, None, None, 0.5);
        assert_eq!(found, ["colour.changed", "heat:mid", "hue:Blue", "palette.dark_slot", "palette.hues:1"]);
        // what the look carries for good: its effects, their pairs and the palette, not how it was reached
        assert_eq!(
            traits(&after),
            ["fx+:Exposure", "fx+:Thermal", "fx.pair:Exposure>Thermal", "hue:Blue", "palette.dark_slot", "palette.hues:1"]
        );
        let pick = crate::favourites::Pick { before, after: None, change: "Blue".into(), heat: 0.5, colour: 0.3, light: 0.0 };
        let favourite =
            crate::favourites::Favourite { clip: after, when: 0, from: "Jam".into(), show: String::new(), pick: Some(pick), name: None };
        assert_eq!(favourite.change(), Some(found));
    }

    /// A plugin's values are features where they moved (user, 2026-12-04), so a vote down on a
    /// setting of a plugin sinks that setting more than the plugin set otherwise.
    #[test]
    fn a_plugin_sources_values_are_learnt_by_setting() {
        use engine::ffgl::{ParamInfo, ParamKind, PluginInfo, PluginKind};
        let param = |name: &str, kind: ParamKind| ParamInfo { name: name.into(), kind, default: 0.5 };
        let info = PluginInfo {
            name: "Feature Aurora".into(),
            id: "FAur".into(),
            kind: PluginKind::Source,
            params: vec![param("Width", ParamKind::Number { min: 0.0, max: 1.0 }), param("Flash", ParamKind::Event)],
        };
        let kind = engine::ffgl::kind(&info.name, "FeatureAurora.bundle");
        crate::plugins::source_def(&kind, &info);
        let set = |width: f32| Clip { params: vec![Param::new(width), Param::new(0.9)], ..Clip::new(&kind) };
        let width = |third: &str| format!("plugin.value:{kind}>Width:{third}");

        assert_eq!(features(&set(0.5), &set(0.9), Some(Kind::Shape), None, 0.5), ["heat:mid".into(), "kind:Shape".into(), width("high")]);
        assert_eq!(features(&set(0.5), &set(0.6), None, None, 0.5), ["heat:mid"], "within a third is no change");
        let brought = features(&Clip::new("Tunnel"), &set(0.1), None, None, 0.5);
        assert!(has(&brought, &width("low")) && !brought.iter().any(|feature| feature.contains("Flash")), "{brought:?}");
        assert!(!features(&Clip::new("Tunnel"), &Clip::new("Plasma"), None, None, 0.5).iter().any(|f| f.starts_with("plugin.")));

        let mut combos = Combos::default();
        combos.remember(&set(0.9), -2.0);
        assert!(combos.score(&set(0.95)) < combos.score(&set(0.1)), "the setting voted down sinks most");
    }

    /// The user's favourites, as the plan counted them: 102 of 131 picks brought a new source, 70% from another folder.
    #[test]
    fn the_users_favourited_picks_are_mostly_source_swaps() {
        let of = crate::favourites::tests::fixture();
        let changes: Vec<Vec<String>> = of.iter().filter_map(|favourite| favourite.change()).collect();
        let sources = changes.iter().filter(|change| change.iter().any(|feature| feature.starts_with("source:"))).count();
        let leave = changes.iter().filter(|change| change.iter().any(|feature| feature == "source.leaves_folder")).count();
        assert_eq!((changes.len(), sources, leave), (131, 102, 71));
    }
}
