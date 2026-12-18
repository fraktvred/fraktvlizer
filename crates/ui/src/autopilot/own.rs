//! Clips', layers' and groups' own Autopilots (`engine::OwnAutopilot`; user, 2026-12-18, Resolume's
//! way): each steps its layer, or its group's layers together, after a length of its own, whether
//! Classic's or Jam's Autopilot is on or not. A clip's goes before its layer's; a layer going by
//! either is left alone by its group's and by Classic's column fires. Lengths count from when the
//! column was first seen playing, so a hand fire starts the count again.
use super::*;
use crate::clips::Fire;
use engine::{Layer, OwnAutopilot};

/// Who a timer counts for, by id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    Layer(u32),
    Group(u32),
}

/// The column an owner plays, and the beat it was first seen playing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Timer {
    owner: Owner,
    column: usize,
    since: f64,
}

/// The own Autopilot a layer goes by: its playing clip's, else its own.
pub fn layer_own(layer: &Layer) -> Option<OwnAutopilot> {
    let clip = layer.playing.and_then(|column| layer.clips.get(column)?.as_ref());
    clip.and_then(|clip| clip.autopilot).or(layer.autopilot)
}

/// Whether Classic's column fires leave layer `index` alone: it, its clip or its group has an Autopilot of its own.
pub fn goes_its_own_way(show: &Show, index: usize) -> bool {
    let Some(layer) = show.layers.get(index) else { return false };
    layer_own(layer).is_some() || layer.group.and_then(|group| show.groups.get(group)).is_some_and(|group| group.autopilot.is_some())
}

/// A length in beats; seconds at `bpm` (the phrase's `shortcut` too).
fn beats(own: OwnAutopilot, bpm: f64) -> f64 {
    if own.seconds {
        own.every.clamp(*EVERY_SECONDS.start(), *EVERY_SECONDS.end()) as f64 * bpm / 60.0
    } else {
        own.every.clamp(*EVERY.start(), *EVERY.end()) as f64 * bar()
    }
}

/// A slot Autopilot may play: filled, and no 3D clip (Autopilot does not launch 3D, Decided 24).
fn playable(layer: &Layer, column: usize) -> bool {
    layer.clips.get(column).is_some_and(|clip| clip.as_ref().is_some_and(|clip| clip.object.is_none()))
}

/// The inspector's Autopilot rows for a clip, layer or group: what comes next (`off` names None: "Off", or
/// "Layer's" for a clip), then after how long.
/// `paused` is said under them while the setting is overridden (`App::own_paused`), so a row never reads as running when it is not.
pub fn own_rows(ui: &mut eframe::egui::Ui, own: &mut Option<OwnAutopilot>, off: &str, width: f32, paused: Option<&str>) {
    use crate::info::Hint;
    let shown = own.map_or(off, |own| own.next.name());
    let mut picked = None;
    crate::widgets::picker_sized(ui, "Autopilot", shown, eframe::egui::Vec2::new(width, crate::style::ROW), true, |ui| {
        if crate::menu::choice(ui, off, "", own.is_none()) {
            picked = Some(None);
        }
        for next in engine::AutoNext::ALL {
            if crate::menu::choice(ui, next.name(), "", own.is_some_and(|own| own.next == next)) {
                picked = Some(Some(next));
            }
        }
    })
    .hint(ui, "own-autopilot");
    match picked {
        Some(None) => *own = None,
        Some(Some(next)) => *own = Some(OwnAutopilot { next, ..own.unwrap_or_default() }),
        None => {}
    }
    if let Some(own) = own {
        length_row(ui, "After", &mut own.every, &mut own.seconds, width).hint(ui, "own-after");
        if let Some(paused) = paused {
            crate::widgets::note(ui, paused);
        }
    }
}

impl Autopilot {
    /// The column `owner` steps to once `length` has passed since `column` was first seen playing, and
    /// the count goes on from there; None meanwhile, or with nothing else to play.
    fn own_due(&mut self, owner: Owner, column: usize, beat: f64, length: f64, next: impl FnOnce(u64) -> Option<usize>) -> Option<usize> {
        let Some(timer) = self.own.iter_mut().find(|timer| timer.owner == owner) else {
            self.own.push(Timer { owner, column, since: beat });
            return None;
        };
        if timer.column != column {
            *timer = Timer { owner, column, since: beat };
            return None;
        }
        let due = timer.since + length;
        if beat < due {
            return None;
        }
        let roll = (due.to_bits() ^ column as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 17;
        let to = next(roll)?;
        // from where it was due, so the steps keep to the bars; after a stall (a sleep), from now
        *timer = Timer { owner, column: to, since: if beat - due < length { due } else { beat } };
        Some(to)
    }
}

impl App {
    /// Once a frame: step every layer and group whose own Autopilot's length has passed. Never the
    /// layer Jam plays on while Jam is shown or its Autopilot plays: its picks would take the clip's setting along.
    pub(super) fn autopilot_own(&mut self, show: &mut Show, beat: f64) {
        let bpm = engine::lock(&self.tempo).bpm as f64;
        let jam_layer = self.jam_holds_layer(show);
        let (mut seen, mut stepped) = (Vec::new(), false);
        for index in 0..show.layers.len() {
            let layer = &show.layers[index];
            let (Some(own), Some(column)) = (layer_own(layer), layer.playing) else { continue };
            if Some(index) == jam_layer {
                continue;
            }
            let owner = Owner::Layer(layer.id);
            seen.push(owner);
            let filled: Vec<usize> = (0..layer.clips.len()).filter(|column| playable(layer, *column)).collect();
            if let Some(to) = self.autopilot.own_due(owner, column, beat, beats(own, bpm), |roll| own.next.after(&filled, column, roll)) {
                show.layers[index].playing = Some(to);
                stepped = true;
            }
        }
        for (group, own) in show.groups.iter().enumerate().filter_map(|(at, group)| Some((at, group.autopilot?))) {
            let members: Vec<usize> = (0..show.layers.len())
                .filter(|index| {
                    show.layers[*index].group == Some(group) && Some(*index) != jam_layer && layer_own(&show.layers[*index]).is_none()
                })
                .collect();
            let owner = Owner::Group(show.groups[group].id);
            // the column it stepped to while any member plays it: a member with no clip there plays on
            // in the one before, and read first it reset the count, so the group stepped there for ever
            let timed = self.autopilot.own.iter().find(|timer| timer.owner == owner).map(|timer| timer.column);
            let plays = |column: usize| members.iter().any(|index| show.layers[*index].playing == Some(column));
            let Some(column) =
                timed.filter(|column| plays(*column)).or_else(|| members.iter().find_map(|index| show.layers[*index].playing))
            else {
                continue;
            };
            seen.push(owner);
            let width = members.iter().map(|index| show.layers[*index].clips.len()).max().unwrap_or(0);
            let filled: Vec<usize> =
                (0..width).filter(|column| members.iter().any(|index| playable(&show.layers[*index], *column))).collect();
            if let Some(to) = self.autopilot.own_due(owner, column, beat, beats(own, bpm), |roll| own.next.after(&filled, column, roll)) {
                for index in &members {
                    if playable(&show.layers[*index], to) {
                        show.layers[*index].playing = Some(to);
                    }
                }
                stepped = true;
            }
        }
        self.autopilot.own.retain(|timer| seen.contains(&timer.owner));
        // a step of Autopilot's is no hand launch in Jam's log, as Classic's fires are not
        if stepped {
            self.jam.night.not_by_hand = true;
        }
    }

    /// Before a queued fire lands: where it is Classic's planned column, what the layers that go their own
    /// way play (and Jam autopilot's layer while Classic shows), to be put back after it (`launch_queued`).
    pub(crate) fn autopilot_keeps(&self, at: f64, fire: Fire, show: &Show) -> Vec<(usize, Option<usize>)> {
        let ours = matches!(&self.autopilot.classic.plan, Some(Plan { at: when, what: Planned::Column(c), .. }) if *when == at && Fire::Column(c.column) == fire);
        if !ours {
            return Vec::new();
        }
        (0..show.layers.len()).filter(|index| self.classic_leaves(show, *index)).map(|index| (index, show.layers[index].playing)).collect()
    }

    /// Whether Classic's column fires leave layer `index` alone: it goes by an Autopilot of its own, or Jam
    /// autopilot plays it unseen. The one rule for the fire, its choice, the slots' outline, the Next panel and Preview.
    pub(crate) fn classic_leaves(&self, show: &Show, index: usize) -> bool {
        goes_its_own_way(show, index) || (self.jam_plays_unseen() && self.jam_layer(show) == index)
    }

    /// The layer Jam holds, which no own Autopilot steps: while Jam is shown or its Autopilot plays.
    fn jam_holds_layer(&self, show: &Show) -> Option<usize> {
        (self.jam.on || self.autopilot.on[1]).then(|| self.jam_layer(show))
    }

    /// What the inspector says under layer `index`'s own Autopilot rows while Jam holds that layer.
    pub(crate) fn own_paused(&self, show: &Show, index: usize) -> Option<&'static str> {
        (self.jam_holds_layer(show) == Some(index)).then_some("Paused: Jam plays on this layer.")
    }

    /// Whether Classic's fire of `column` changes anything: a layer it reaches has a clip there.
    pub(crate) fn classic_reaches(&self, show: &Show, column: usize) -> bool {
        (0..show.layers.len())
            .any(|index| !self.classic_leaves(show, index) && show.layers[index].clips.get(column).is_some_and(Option::is_some))
    }

    /// The layers and groups with an Autopilot of their own, for the top bar's chip: (name, layer or group
    /// index, is a group, held by Jam: the layer it plays, or a group with that layer among its members).
    pub(crate) fn own_autopilots(&self, show: &Show) -> Vec<(String, usize, bool, bool)> {
        let jams = self.jam_holds_layer(show);
        let layers = show
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer_own(layer).is_some())
            .map(|(at, layer)| (layer.name.clone(), at, false, jams == Some(at)));
        let groups = show.groups.iter().enumerate().filter(|(_, group)| group.autopilot.is_some()).map(|(at, group)| {
            let held = jams.and_then(|layer| show.layers.get(layer)).is_some_and(|layer| layer.group == Some(at));
            (group.name.clone(), at, true, held)
        });
        layers.chain(groups).collect()
    }

    /// What the group inspector says under group `index`'s own Autopilot rows while Jam holds one of its layers.
    pub(crate) fn own_group_paused(&self, show: &Show, index: usize) -> Option<String> {
        let layer = show.layers.get(self.jam_holds_layer(show)?).filter(|layer| layer.group == Some(index))?;
        Some(format!("Jam plays on {}: it stays out of the group's steps.", layer.name))
    }
}
