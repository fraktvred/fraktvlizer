//! Finding desk items by id, and mending the desk: unique ids, references to what is gone dropped,
//! numbers in range, each kind's own group kept.
use super::*;

impl Rig {
    /// The light with this id, by its place in `fixtures`.
    pub fn light(&self, id: u32) -> Option<usize> {
        self.fixtures.iter().position(|f| f.id == id)
    }

    pub fn group(&self, id: u32) -> Option<&LightGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// A group's lights by their place in `fixtures`, in the group's order.
    pub fn group_lights(&self, id: u32) -> Vec<usize> {
        self.group(id).map_or_else(Vec::new, |g| g.lights.iter().filter_map(|l| self.light(*l)).collect())
    }

    pub fn preset(&self, id: u32) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn chase(&self, id: u32) -> Option<&Chase> {
        self.chases.iter().find(|c| c.id == id)
    }

    pub fn moves_by_id(&self, id: u32) -> Option<&Move> {
        self.moves.iter().find(|m| m.id == id)
    }

    pub fn pad(&self, id: u32) -> Option<&Pad> {
        self.pads.iter().find(|p| p.id == id)
    }

    /// Ids for every light and desk item, references to what is gone dropped, every number in range.
    pub(crate) fn mend_desk(&mut self) {
        unique_ids(&mut self.fixtures, |f| &mut f.id);
        unique_ids(&mut self.groups, |g| &mut g.id);
        unique_ids(&mut self.presets, |p| &mut p.id);
        unique_ids(&mut self.chases, |c| &mut c.id);
        unique_ids(&mut self.moves, |m| &mut m.id);
        unique_ids(&mut self.pads, |p| &mut p.id);
        let lights: std::collections::HashSet<u32> = self.fixtures.iter().map(|f| f.id).collect();
        self.mend_kind_groups();
        for group in &mut self.groups {
            let mut seen = std::collections::HashSet::new();
            group.lights.retain(|l| lights.contains(l) && seen.insert(*l));
            if group.name == ALL_LIGHTS {
                group.lights.extend(self.fixtures.iter().map(|f| f.id).filter(|id| !seen.contains(id)));
            }
        }
        let groups: Vec<u32> = self.groups.iter().map(|g| g.id).collect();
        for preset in &mut self.presets {
            preset.groups.retain(|g| groups.contains(g));
            if let Arrive::Fade(beats) = &mut preset.arrive {
                *beats = within(*beats, 0.0..=MOST_BEATS, 1.0);
            }
            match &mut preset.look {
                Look::Colour { colour, more, extras, wheel } => {
                    colour.mend();
                    more.iter_mut().for_each(engine::Colour::mend);
                    if let Some(extras) = extras {
                        *extras = extras.map(|x| within(x, 0.0..=1.0, 0.0));
                    }
                    wheel.retain(|(l, _)| lights.contains(l));
                }
                Look::Position { aims, .. } => {
                    aims.retain(|a| lights.contains(&a.light));
                    for aim in aims {
                        (aim.pan, aim.tilt) = (within(aim.pan, 0.0..=1.0, 0.5), within(aim.tilt, 0.0..=1.0, 0.5));
                    }
                }
                Look::Beam { values } => {
                    for (_, value) in values.iter_mut() {
                        *value = within(*value, 0.0..=1.0, 0.0);
                    }
                    let mut seen = Vec::new();
                    values.retain(|(f, _)| {
                        !seen.contains(f) && {
                            seen.push(f.clone());
                            true
                        }
                    });
                }
            }
        }
        let colours: Vec<u32> = self.presets.iter().filter(|p| p.look.kind() == PresetKind::Colour).map(|p| p.id).collect();
        let positions: Vec<u32> = self.presets.iter().filter(|p| p.look.kind() == PresetKind::Position).map(|p| p.id).collect();
        for chase in &mut self.chases {
            chase.length_beats = within(chase.length_beats, 0.25..=MOST_BEATS, 4.0);
            if !STEPS_A_BAR.contains(&chase.steps_a_bar) {
                chase.steps_a_bar = 16;
            }
            chase.tail = within(chase.tail, 0.0..=64.0, 4.0);
            chase.blocks = chase.blocks.clamp(1, 64);
            for row in &mut chase.own {
                row.iter_mut().for_each(|v| *v = within(*v, 0.0..=1.0, 0.0));
            }
            match &mut chase.colour {
                ChaseColour::Own(colour) => colour.mend(),
                ChaseColour::Preset(id) if !colours.contains(id) => chase.colour = ChaseColour::Picture,
                _ => {}
            }
            chase.unlit.mend();
        }
        for movement in &mut self.moves {
            movement.points.retain(|p| positions.contains(&p.preset));
            for point in &mut movement.points {
                point.hold_beats = within(point.hold_beats, 0.0..=MOST_BEATS, 1.0);
                point.glide_beats = within(point.glide_beats, 0.0..=MOST_BEATS, 1.0);
            }
            movement.length_beats = within(movement.length_beats, 0.25..=MOST_BEATS, 8.0);
            movement.reach_degrees = within(movement.reach_degrees, 0.0..=180.0, 30.0);
            movement.spread_degrees = within(movement.spread_degrees, 0.0..=360.0, 0.0);
            movement.size = within(movement.size, 0.0..=2.0, 1.0);
        }
        // a pad whose preset, chase or move is gone goes too: ids are never handed out again, and an
        // undo brings back the whole rig with it
        let (presets, chases, moves) = (
            self.presets.iter().map(|p| p.id).collect::<Vec<_>>(),
            self.chases.iter().map(|c| c.id).collect::<Vec<_>>(),
            self.moves.iter().map(|m| m.id).collect::<Vec<_>>(),
        );
        self.pads.retain(|pad| match pad.does {
            Does::Preset(id) => presets.contains(&id),
            Does::Chase(id) => chases.contains(&id),
            Does::Move(id) => moves.contains(&id),
            Does::Hold(_) | Does::Stop => true,
        });
        for pad in &mut self.pads {
            if let Does::Hold(hold) = &mut pad.does {
                hold.group = hold.group.filter(|g| groups.contains(g));
            }
        }
        // two pads on one place: the later moves to the row's first free one
        let mut taken: Vec<(PadRow, u16)> = Vec::new();
        for pad in &mut self.pads {
            pad.slot = pad.slot.min(999);
            while taken.contains(&(pad.row, pad.slot)) {
                pad.slot += 1;
            }
            taken.push((pad.row, pad.slot));
        }
    }
}

impl Rig {
    /// Each kind's own group holds exactly the lights of that kind: its order kept, new ones put at its
    /// end left to right; made for a kind the rig has and none holds, dropped once its kind is gone and
    /// nothing plays on it. Lights without a definition belong to no kind. A rig whose groups were all made
    /// by hand before kinds had groups is left as it was (user, 2026-12-01: a venue grouped by hand keeps
    /// its Reach strip and faders), until `make_kind_groups`.
    fn mend_kind_groups(&mut self) {
        let by_hand = self.groups.iter().any(|g| g.kind.is_none() && g.name != ALL_LIGHTS);
        if by_hand && !self.has_kind_groups() {
            return;
        }
        self.keep_kind_groups();
    }

    /// Whether the rig keeps a group for each kind.
    pub fn has_kind_groups(&self) -> bool {
        self.groups.iter().any(|g| g.kind.is_some())
    }

    /// A group for each kind, from now on, on a rig grouped by hand before kinds had groups.
    pub fn make_kind_groups(&mut self) {
        self.keep_kind_groups();
    }

    fn keep_kind_groups(&mut self) {
        let kind_of = |rig: &Rig, id: u32| rig.light(id).and_then(|i| rig.mode_of(&rig.fixtures[i])).map(|(d, _)| d.kind);
        let kinds: Vec<crate::LightKind> = self.fixtures.iter().filter_map(|f| self.mode_of(f).map(|(d, _)| d.kind)).collect();
        for kind in [
            crate::LightKind::Par,
            crate::LightKind::PixelBar,
            crate::LightKind::Panel,
            crate::LightKind::Strobe,
            crate::LightKind::Mover,
            crate::LightKind::Fog,
        ] {
            if kinds.contains(&kind) && !self.groups.iter().any(|g| g.kind == Some(kind)) {
                let name = kind_group_name(kind).to_string();
                self.groups.push(LightGroup { id: fresh_id(), name, lights: Vec::new(), kind: Some(kind) });
            }
        }
        let used: Vec<u32> = self
            .chases
            .iter()
            .map(|c| c.group)
            .chain(self.moves.iter().map(|m| m.group))
            .chain(self.presets.iter().flat_map(|p| p.groups.iter().copied()))
            .chain(self.pads.iter().filter_map(|p| if let Does::Hold(h) = p.does { h.group } else { None }))
            .collect();
        for g in 0..self.groups.len() {
            let Some(kind) = self.groups[g].kind else { continue };
            let mut kept: Vec<u32> = self.groups[g].lights.clone();
            kept.retain(|l| kind_of(self, *l) == Some(kind));
            let mut new: Vec<&crate::Fixture> =
                self.fixtures.iter().filter(|f| !kept.contains(&f.id) && kind_of(self, f.id) == Some(kind)).collect();
            new.sort_by(|a, b| {
                let (a, b) = (a.sample.centre(), b.sample.centre());
                a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
            });
            kept.extend(new.iter().map(|f| f.id));
            self.groups[g].lights = kept;
        }
        self.groups.retain(|g| g.kind.is_none() || !g.lights.is_empty() || used.contains(&g.id));
    }
}
