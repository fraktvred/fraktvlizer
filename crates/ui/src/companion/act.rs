//! What the phones asked, applied in the UI's frame like a mapping (`App::act_on`), so their edits
//! get undo, the unsaved mark and the Agent's view as any other. The phone thread has checked each
//! one already (`said::check`); here it is checked against the app: a value of the picked clip lands
//! only with the selection stamp the page was drawn from, and Jam's actions only while Jam shows in
//! Perform (the 3D tab's Jam would take them otherwise).
use super::*;
use crate::controls::{JamControl, Target};
use engine::Show;

/// How long a held value counts as held without word from the phone: a phone that went mid-drag
/// must not keep the undo step open for ever.
const HELD_LASTS: Duration = Duration::from_secs(1);

impl Companion {
    /// A phone's finger is on a value box: its moves are one undo step, as a drag on the laptop.
    pub(crate) fn holding(&self) -> bool {
        self.held_until.is_some_and(|until| Instant::now() < until)
    }
}

impl crate::App {
    /// Apply what the phones asked since the last frame.
    pub(crate) fn companion_act(&mut self, show: &mut Show) {
        let Some(acts) = self.companion.server.as_ref().map(Server::acts) else { return };
        let now = self.start.elapsed().as_secs_f64();
        if !acts.is_empty() {
            // Control's Phone row lights as a MIDI device's does
            self.devices_seen.insert("Phone".into(), now);
        }
        for act in acts {
            self.companion_one(act, show, now);
        }
    }

    pub(super) fn companion_one(&mut self, act: Act, show: &mut Show, now: f64) {
        let jam_shows = self.jam.on && self.workspace == crate::Workspace::Perform;
        let picked_stamp = state::stamp(show, self.clip_picked);
        match act {
            Act::Value { target, value, stamp, held } => {
                if said::of_the_clip(&target) && (stamp != Some(picked_stamp) || !self.names_the_picked_clip(&target)) {
                    return;
                }
                if matches!(target, Target::Jam(_)) && !jam_shows {
                    return;
                }
                self.companion.held_until = held.then(|| Instant::now() + HELD_LASTS);
                self.act_on(target, value, show, now);
            }
            Act::Press(target) => {
                if jam_shows {
                    self.act_on(target, 1.0, show, now);
                }
            }
            Act::Set(target, on) => {
                if matches!(target, Target::Jam(_)) && !jam_shows {
                    return;
                }
                if self.toggle_state(target, show) != Some(on) {
                    self.act_on(target, 1.0, show, now);
                }
            }
            Act::Effect { stamp, effect, on } => {
                let Some(at) = self.clip_picked.filter(|_| stamp == picked_stamp) else { return };
                let clip = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut());
                if let Some(effect) = clip.and_then(|clip| clip.effects.get_mut(effect)) {
                    effect.enabled = on;
                }
            }
            Act::GoJam => {
                self.workspace = crate::Workspace::Perform;
                if !self.jam.on {
                    self.jam_control(JamControl::Toggle, 1.0, show);
                }
            }
            // in any workspace and mode, as the laptop's chips; a set, never a flip
            Act::Autopilot { jam, on } => {
                if self.autopilot.on[jam as usize] != on {
                    self.autopilot_switch(jam, show);
                }
            }
            Act::Tap(at) => engine::lock(&self.tempo).tap(at.unwrap_or(now)),
        }
    }

    /// Whether a value target of the clip points at the clip picked now (the stamp says it is the
    /// same clip; this, that the page named its place).
    fn names_the_picked_clip(&self, target: &Target) -> bool {
        self.clip_picked.is_some_and(|(layer, column)| target.layer() == Some(layer) && target.column() == Some(column))
    }
}
