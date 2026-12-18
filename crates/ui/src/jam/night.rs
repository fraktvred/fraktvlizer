//! What the user does by hand beside Jam's tiles during a night, written to Jam's log for tuning
//! Jam and Autopilot (user, 2026-11-22): edits to a live look, hand launches, the live controls,
//! the music's sections and the quit. Nothing learns from these lines yet (`log::Event::teaches`).
//!
//! A hand change is found by comparing the show before and after each frame, so a key, a mapped
//! controller, the inspector, undo and the Agent are all caught in one place. A frame in which Jam
//! or Autopilot moved the show is theirs (`Night::not_by_hand`; Autopilot's Time from the music
//! through the frame's base after it, as the undo history does).

use super::log::{self, Event};
use super::*;
use engine::Layer;
use std::sync::Arc;

/// A hand change ends when nothing changed for this long and no pointer is down, so a drag or a
/// fader sweep is one line, not one a frame. A guess.
const SETTLE: f64 = 1.5;

#[derive(Default)]
pub struct Night {
    /// The show before the hand change under way, when it began (Unix ms) and whether Autopilot was on then.
    pending: Option<(Arc<Show>, u64, bool)>,
    /// When the show last changed by hand (egui seconds).
    changed_at: f64,
    /// The show moved this frame by something else than a hand: a Jam line that moves it
    /// (`log::Event::moves_the_show`), a column Autopilot fired, another show loaded.
    pub not_by_hand: bool,
    dark: bool,
    section: Option<control::Section>,
}

impl Night {
    /// Another show came in: a change under way in the old one is dropped, since its layers' ids may be the new one's.
    pub fn loaded(&mut self) {
        (self.pending, self.not_by_hand) = (None, true);
    }
}

impl App {
    /// Once a frame after every edit of it: `start` is the show as the frame began, `base` the same
    /// after Autopilot's change of it, `show` as the edits left it.
    pub(crate) fn night_watch(&mut self, ctx: &egui::Context, start: &Arc<Show>, base: &Arc<Show>, show: &Show) {
        let (time, held) = ctx.input(|input| (input.time, input.pointer.any_down()));
        if std::mem::take(&mut self.jam.night.not_by_hand) {
            // what the hand did ends before the frame that moved the show otherwise
            self.night_flush(start);
        } else if differs(base, show) {
            if self.jam.night.pending.is_none() {
                self.jam.night.pending = Some((base.clone(), log::now(), self.autopilot.on.contains(&true)));
            }
            self.jam.night.changed_at = time;
        } else if !held && time - self.jam.night.changed_at > SETTLE {
            self.night_flush(show);
        }
        let dark = engine::lock(&self.lights).dark;
        if dark != std::mem::replace(&mut self.jam.night.dark, dark) {
            let autopilot = self.autopilot.on.contains(&true);
            self.jam_log(Event::Live { control: "Dark".into(), value: f32::from(u8::from(dark)), autopilot });
        }
        let section = self.autopilot.sections.section();
        if self.jam.night.section.replace(section).is_some_and(|was| was != section) {
            self.jam_log(Event::Section { music: self.music_now() });
        }
    }

    /// Write the hand change under way, ending in `end`.
    pub(crate) fn night_flush(&mut self, end: &Show) {
        let Some((start, at, autopilot)) = self.jam.night.pending.take() else { return };
        for event in changes(&start, end, autopilot) {
            self.jam_log_at(at, event);
        }
    }
}

/// The clip `layer` plays.
fn live(layer: &Layer) -> Option<&Clip> {
    layer.clips.get(layer.playing?)?.as_ref()
}

/// Whether anything the log watches differs: the master, the deck, and each layer's playing clip and mix.
fn differs(a: &Show, b: &Show) -> bool {
    a.master != b.master
        || a.deck != b.deck
        || a.layers.len() != b.layers.len()
        || a.layers.iter().zip(&b.layers).any(|(a, b)| {
            a.playing != b.playing
                || a.opacity.value != b.opacity.value
                || a.blend != b.blend
                || a.bypass != b.bypass
                || a.solo != b.solo
                || a.effects != b.effects
                || live(a) != live(b)
        })
}

/// The log lines of everything watched that went from `a` to `b`.
fn changes(a: &Show, b: &Show, autopilot: bool) -> Vec<Event> {
    let mut lines = Vec::new();
    let (was, now) = (&a.master, &b.master);
    let switch = |on: bool| f32::from(u8::from(on));
    for (control, was, now) in [
        ("Blackout", switch(was.blackout), switch(now.blackout)),
        ("Strobe", switch(was.strobe), switch(now.strobe)),
        ("Flash", switch(was.flash), switch(now.flash)),
        ("Strobe rate", was.strobe_rate, now.strobe_rate),
        ("Master", was.opacity, now.opacity),
        ("Speed", was.speed, now.speed),
        ("Lights", was.lights, now.lights),
    ] {
        if was != now {
            lines.push(Event::Live { control: control.into(), value: now, autopilot });
        }
    }
    if a.deck != b.deck {
        // every layer holds another deck's clips now: a switch, not edits
        lines.push(Event::Live { control: "Deck".into(), value: b.deck as f32, autopilot });
        return lines;
    }
    if a.layers.len() != b.layers.len() {
        // a layer added or deleted: building the show, not playing it
        return lines;
    }
    // by id, so layers moved meanwhile are not told as each other's new looks
    for now in &b.layers {
        let Some(was) = a.layers.iter().find(|was| was.id == now.id) else { continue };
        let clip = live(now).map(|clip| Box::new(clip.clone()));
        if was.playing != now.playing {
            lines.push(Event::Launch { layer: now.name.clone(), column: now.playing, clip: clip.clone(), autopilot });
        }
        let mut changed = Vec::new();
        if was.playing == now.playing
            && let (Some(before), Some(after)) = (live(was), live(now))
        {
            clip_changes(before, after, &mut changed);
        }
        if was.opacity.value != now.opacity.value {
            changed.push(format!("opacity {:.2} → {:.2}", was.opacity.value, now.opacity.value));
        }
        if was.blend != now.blend {
            changed.push(format!("blend {} → {}", was.blend.name(), now.blend.name()));
        }
        for (what, was, now) in [("bypass", was.bypass, now.bypass), ("solo", was.solo, now.solo)] {
            if was != now {
                changed.push(format!("{what} {}", if now { "on" } else { "off" }));
            }
        }
        effect_changes("layer ", &was.effects, &now.effects, &mut changed);
        if !changed.is_empty() {
            lines.push(Event::Edit { layer: now.name.clone(), changes: changed, clip, autopilot });
        }
    }
    lines
}

/// What changed from `a` to `b` of one clip, in words, onto `out`.
fn clip_changes(a: &Clip, b: &Clip, out: &mut Vec<String>) {
    let from = out.len();
    if a.generator != b.generator || a.video != b.video {
        out.push(format!("source {} → {}", a.generator, b.generator));
    } else {
        let name = |at: usize| crate::controls::clip_param_name(b, at).unwrap_or_else(|| format!("param {}", at + 1));
        param_changes(&a.params, &b.params, name, out);
    }
    effect_changes("", &a.effects, &b.effects, out);
    if a.transition != b.transition {
        out.push("transition".into());
    }
    // what has no words of its own: text, a patch, the shape effect, the transport… (a rename, as Keep's, is no change of the look)
    let unnamed = |clip: &Clip| Clip { name: None, ..clip.clone() };
    if out.len() == from && unnamed(a) != unnamed(b) {
        out.push("other".into());
    }
}

/// Values and modulations that moved between two lists of a source's or an effect's params.
fn param_changes(a: &[Param], b: &[Param], name: impl Fn(usize) -> String, out: &mut Vec<String>) {
    for (at, (was, now)) in a.iter().zip(b).enumerate() {
        if was.value != now.value {
            out.push(format!("{} {:.2} → {:.2}", name(at), was.value, now.value));
        }
        match (&was.modulation, &now.modulation) {
            (None, Some(modulation)) => out.push(format!("{} moved by {:?}", name(at), modulation.source)),
            (Some(_), None) => out.push(format!("{} still", name(at))),
            (Some(was), Some(now)) if was != now => out.push(format!("{} modulation", name(at))),
            _ => {}
        }
    }
}

/// Effects added, removed, switched and moved between two chains, prefixed `prefix` ("layer ").
fn effect_changes(prefix: &str, a: &[Effect], b: &[Effect], out: &mut Vec<String>) {
    let kinds = |chain: &[Effect]| chain.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>();
    if kinds(a) != kinds(b) {
        let from = out.len();
        let mut left = kinds(a);
        for effect in b {
            match left.iter().position(|kind| *kind == effect.kind) {
                Some(at) => _ = left.remove(at),
                None => out.push(format!("{prefix}+ {}", effect.kind)),
            }
        }
        out.extend(left.iter().map(|kind| format!("{prefix}− {kind}")));
        if out.len() == from {
            out.push(format!("{prefix}effects reordered"));
        }
        return;
    }
    for (was, now) in a.iter().zip(b) {
        if was.enabled != now.enabled {
            out.push(format!("{prefix}{} {}", now.kind, if now.enabled { "on" } else { "off" }));
        }
        param_changes(&was.params, &now.params, |at| format!("{prefix}{}", crate::controls::param_name(now, at)), out);
        if was.colours != now.colours {
            out.push(format!("{prefix}{} colours", now.kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(lines: &[Event]) -> Vec<String> {
        lines
            .iter()
            .flat_map(|line| match line {
                Event::Edit { changes, .. } => changes.clone(),
                Event::Launch { column, .. } => vec![format!("launch {column:?}")],
                Event::Live { control, value, .. } => vec![format!("{control} {value}")],
                _ => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn hand_changes_are_told_in_words() {
        let mut a = Show::demo();
        a.layers[0].playing = Some(0);
        let mut b = a.clone();
        assert!(!differs(&a, &b) && changes(&a, &b, false).is_empty());
        let clip = b.layers[0].clips[0].as_mut().expect("the demo's first slot holds a clip");
        clip.params[0].value += 0.25;
        clip.effects.push(Effect::new("Bloom").unwrap());
        b.layers[0].opacity.value = 0.5;
        b.master.blackout = true;
        assert!(differs(&a, &b));
        let said = words(&changes(&a, &b, true));
        let name = crate::controls::clip_param_name(b.layers[0].clips[0].as_ref().unwrap(), 0).unwrap();
        assert!(said[0] == "Blackout 1", "{said:?}");
        assert!(said.iter().any(|word| word.starts_with(&name)), "{said:?}");
        assert!(said.contains(&"+ Bloom".to_string()), "{said:?}");
        assert!(said.iter().any(|word| word.starts_with("opacity") && word.ends_with("0.50")), "{said:?}");
        assert!(matches!(changes(&a, &b, true)[1], Event::Edit { autopilot: true, .. }));
        // a launch is a launch, not an edit of the clip it replaced
        let mut c = a.clone();
        c.layers[0].playing = None;
        assert_eq!(words(&changes(&a, &c, false)), ["launch None"]);
        // a removed effect and a moved one
        let mut d = b.clone();
        d.layers[0].clips[0].as_mut().unwrap().effects.pop();
        assert_eq!(words(&changes(&b, &d, false)), ["− Bloom"]);
        let mut e = d.clone();
        e.layers[0].clips[0].as_mut().unwrap().effects.extend([Effect::new("Bloom").unwrap(), Effect::new("Hue").unwrap()]);
        let mut f = e.clone();
        let chain = &mut f.layers[0].clips[0].as_mut().unwrap().effects;
        let last = chain.len() - 1;
        chain.swap(last - 1, last);
        assert_eq!(words(&changes(&e, &f, false)), ["effects reordered"]);
    }
}
