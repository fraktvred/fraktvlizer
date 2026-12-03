//! A new venue's rig taking the last venue's desk (Decided 10).
use super::*;

impl Rig {
    /// Whether this rig has a desk of its own (chases, moves or pads; groups and presets alone are
    /// part of focusing a venue).
    pub fn has_desk(&self) -> bool {
        !self.chases.is_empty() || !self.moves.is_empty() || !self.pads.is_empty()
    }

    /// How many of `from`'s groups this rig has by name, for the new-venue offer.
    pub fn groups_matching(&self, from: &Rig) -> Brought {
        let unmatched: Vec<String> =
            from.groups.iter().filter(|g| !self.groups.iter().any(|mine| mine.name == g.name)).map(|g| g.name.clone()).collect();
        Brought { matched: from.groups.len() - unmatched.len(), groups: from.groups.len(), unmatched }
    }

    /// A new venue's rig takes the last venue's chases, moves, presets and pads (Decided 10): groups
    /// matched by name (one that doesn't match leaves its items on no group), colour and beam presets
    /// as they were, position presets with no aims (positions are focused again at each venue). Every
    /// item gets a fresh id. Returns how the groups matched.
    pub fn bring_desk(&mut self, from: &Rig) -> Brought {
        let brought = self.groups_matching(from);
        let mine: Vec<(String, u32)> = self.groups.iter().map(|g| (g.name.clone(), g.id)).collect();
        let group = |old: u32| -> u32 {
            let name = from.group(old).map(|g| g.name.clone());
            mine.iter().find(|(n, _)| Some(n) == name.as_ref()).map_or(0, |(_, id)| *id)
        };
        let presets: Vec<(u32, u32)> = from.presets.iter().map(|p| (p.id, fresh_id())).collect();
        let chases: Vec<(u32, u32)> = from.chases.iter().map(|c| (c.id, fresh_id())).collect();
        let moves: Vec<(u32, u32)> = from.moves.iter().map(|m| (m.id, fresh_id())).collect();
        let new = |pairs: &[(u32, u32)], old: u32| pairs.iter().find(|(o, _)| *o == old).map_or(0, |(_, n)| *n);
        for preset in &from.presets {
            let mut copy = preset.clone();
            copy.id = new(&presets, preset.id);
            copy.groups = preset.groups.iter().map(|g| group(*g)).filter(|g| *g != 0).collect();
            match &mut copy.look {
                Look::Position { aims, .. } => aims.clear(),
                Look::Colour { wheel, .. } => wheel.clear(),
                Look::Beam { .. } => {}
            }
            self.presets.push(copy);
        }
        for chase in &from.chases {
            let colour = match chase.colour {
                ChaseColour::Preset(p) => ChaseColour::Preset(new(&presets, p)),
                ref other => other.clone(),
            };
            self.chases.push(Chase { id: new(&chases, chase.id), group: group(chase.group), colour, ..chase.clone() });
        }
        for movement in &from.moves {
            let points = movement.points.iter().map(|p| MovePoint { preset: new(&presets, p.preset), ..*p }).collect();
            self.moves.push(Move { id: new(&moves, movement.id), group: group(movement.group), points, ..movement.clone() });
        }
        for pad in &from.pads {
            let does = match pad.does {
                Does::Preset(p) => Does::Preset(new(&presets, p)),
                Does::Chase(c) => Does::Chase(new(&chases, c)),
                Does::Move(m) => Does::Move(new(&moves, m)),
                Does::Hold(hold) => Does::Hold(Hold { group: hold.group.map(group).filter(|g| *g != 0), ..hold }),
                Does::Stop => Does::Stop,
            };
            self.pads.push(Pad { id: fresh_id(), does, ..pad.clone() });
        }
        self.mend();
        brought
    }
}
