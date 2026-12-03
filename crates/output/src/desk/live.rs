//! What plays now changing: presses, the Speed master, the beat moved, pads let go and brought back.
use super::*;

impl PadsLive {
    /// Pad `id` pressed at `start` (the beat it starts on, `StartOn::start`): a pad that is on (or
    /// waiting) goes off; a Stop pad stops its row; any other starts, taking over from the pads of its
    /// row on the same lights (a preset from those whose lights it all covers, a chase or move from those
    /// on the same group), which stay under it while it fades in. Never an undo step (Decided 9).
    pub fn press(&mut self, rig: &Rig, id: u32, start: f32) -> Pressed {
        let Some(pad) = rig.pad(id) else { return Pressed::Nowhere };
        if let Some(at) = self.on.iter().position(|o| o.pad == Some(id) && o.until.is_none()) {
            self.on.remove(at);
            return Pressed::Off;
        }
        let row = pad.row;
        let in_row = |o: &PadOn| o.pad.and_then(|p| rig.pad(p)).is_some_and(|p| p.row == row);
        if pad.does == Does::Stop {
            self.on.retain(|o| !in_row(o));
            return Pressed::Off;
        }
        let (lights, fade) = match pad.does {
            Does::Preset(preset) => {
                let preset = rig.preset(preset).expect("mend drops a pad whose preset is gone");
                (crate::dmx::reached(rig, &self.reach, &preset.groups), preset.arrive.beats())
            }
            _ => (Vec::new(), 0.0),
        };
        if matches!(pad.does, Does::Preset(_)) && lights.is_empty() {
            return Pressed::Nowhere;
        }
        let group_of = |does: Does| match does {
            Does::Chase(id) => rig.chase(id).map(|c| c.group),
            Does::Move(id) => rig.moves_by_id(id).map(|m| m.group),
            _ => None,
        };
        let covers = |other: &PadOn| match (pad.does, other.does) {
            (Does::Preset(_), Does::Preset(_)) => other.lights.iter().all(|l| lights.contains(l)),
            (Does::Chase(_), Does::Chase(_)) | (Does::Move(_), Does::Move(_)) => group_of(pad.does) == group_of(other.does),
            _ => false,
        };
        let mut kept = Vec::new();
        for mut other in std::mem::take(&mut self.on) {
            if in_row(&other) && other.until.is_none() && covers(&other) {
                if fade <= 0.0 {
                    continue;
                }
                other.until = Some(start + fade);
            }
            kept.push(other);
        }
        self.on = kept;
        self.presses += 1;
        self.on.push(PadOn { pad: Some(id), does: pad.does, lights, start, order: self.presses, until: None });
        Pressed::On
    }

    /// The Speed master set at `beat`. Chases and moves play at (beat − start) × speed, so each playing
    /// one's start is moved to keep that where it is: they go on from where they are, faster or slower,
    /// instead of jumping (the engine's rule: time × a speed that moves jumps). Waiting pads keep theirs.
    pub fn set_speed(&mut self, speed: f32, beat: f32) {
        let speed = within(speed, 0.25..=4.0, 1.0);
        let old = self.speed;
        for on in self.on.iter_mut().chain(self.building.as_mut()) {
            if matches!(on.does, Does::Chase(_) | Does::Move(_)) && on.start <= beat {
                on.start = beat - (beat - on.start) * old / speed;
            }
        }
        self.speed = speed;
    }

    /// The beat count moved by `by` (Tap without Auto starts it at 0, Downbeat moves it back up to a bar):
    /// every start and swap end moves with it, so what plays goes on where it was instead of waiting for
    /// a start now far ahead.
    pub fn shift(&mut self, by: f32) {
        for on in self.on.iter_mut().chain(self.building.as_mut()) {
            on.start += by;
            if let Some(until) = &mut on.until {
                *until += by;
            }
        }
    }

    /// A Hold pad let go.
    pub fn release(&mut self, id: u32) {
        self.on.retain(|o| !(o.pad == Some(id) && matches!(o.does, Does::Hold(_))));
    }

    /// Every pad off (Release all).
    pub fn release_all(&mut self) {
        self.on.clear();
    }

    /// Pads swapped out whose time under their successor ran out at `beat` go.
    pub fn tend(&mut self, beat: f32) {
        self.on.retain(|o| o.until.is_none_or(|until| beat < until));
    }

    /// The ids of the pads that are on, for the autosave (Decided 18).
    pub fn ids(&self) -> Vec<u32> {
        self.on.iter().filter(|o| o.until.is_none()).filter_map(|o| o.pad).collect()
    }

    /// The pads that are on with the lights each plays on, for the show file (Decided 18), so a restart
    /// brings a preset back to the lights the reach sent it to.
    pub fn saved(&self) -> Vec<engine::LightsOn> {
        let on = self.on.iter().filter(|o| o.until.is_none());
        on.filter_map(|o| Some(engine::LightsOn { pad: o.pad?, lights: o.lights.clone() })).collect()
    }

    /// Pads that were on before a restart, on again from `beat`: each preset on the lights it played on
    /// (those the rig still has); pads the setup no longer has are dropped.
    pub fn restore(&mut self, rig: &Rig, saved: &[engine::LightsOn], beat: f32) {
        for kept in saved {
            let id = kept.pad;
            let Some(pad) = rig.pad(id) else { continue };
            if matches!(pad.does, Does::Hold(_) | Does::Stop) || self.on.iter().any(|o| o.pad == Some(id)) {
                continue;
            }
            let lights = match pad.does {
                Does::Preset(preset) => {
                    let kept: Vec<u32> = kept.lights.iter().copied().filter(|l| rig.light(*l).is_some()).collect();
                    // a file that kept no lights (before 2026-11-30), or whose lights all left the rig: all of
                    // the preset's groups, as the reach All would send it
                    if kept.is_empty() {
                        rig.preset(preset).map_or_else(Vec::new, |p| crate::dmx::reached(rig, &Reach::All, &p.groups))
                    } else {
                        kept
                    }
                }
                _ => Vec::new(),
            };
            self.presses += 1;
            self.on.push(PadOn { pad: Some(id), does: pad.does, lights, start: beat, order: self.presses, until: None });
        }
    }

    /// Within its ranges, and only pads and groups the rig still has (a setup replaced, a pad deleted).
    pub fn mend(&mut self, rig: &Rig) {
        self.speed = within(self.speed, 0.25..=4.0, 1.0);
        self.size = within(self.size, 0.0..=2.0, 1.0);
        self.on.retain(|on| on.pad.is_none_or(|id| rig.pad(id).is_some_and(|pad| pad.does == on.does)));
        self.levels.retain(|(g, _)| rig.group(*g).is_some());
        for (_, level) in &mut self.levels {
            *level = within(*level, 0.0..=1.0, 1.0);
        }
        if let Reach::Groups(groups) = &mut self.reach {
            groups.retain(|g| rig.group(*g).is_some());
        }
    }

    /// The level of group `id`.
    pub fn level(&self, id: u32) -> f32 {
        self.levels.iter().find(|(g, _)| *g == id).map_or(1.0, |(_, l)| *l)
    }
}
