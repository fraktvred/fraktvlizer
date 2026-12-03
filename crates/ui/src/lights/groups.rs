//! Groups in the Rig view's tree (lights desk D3): named sets of lights in an order (left to right,
//! outside in), which chases run along, moves spread over and presets go to. A group is
//! `output::LightGroup`, by light id; not a light's slice group (`Fixture::group`).
use super::*;

/// What a group row's menu asked for, done after the rows are drawn.
pub(super) enum GroupAct {
    Rename(u32),
    AddPicked(u32),
    RemovePicked(u32),
    Order(u32, Order),
    Delete(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    LeftToRight,
    OutsideIn,
    Reverse,
}

/// A new group of the lights at `picked` (rig places), in the order they were picked, named "Group n";
/// returns its id.
pub(super) fn new_group(rig: &mut Rig, picked: &[usize]) -> u32 {
    let lights = picked.iter().filter_map(|i| rig.fixtures.get(*i)).map(|f| f.id).collect();
    let name = (1..).map(|n| format!("Group {n}")).find(|name| !rig.groups.iter().any(|g| &g.name == name)).expect("a free name");
    let id = output::fresh_id();
    rig.groups.push(output::LightGroup { id, name, lights, kind: None });
    id
}

pub(super) use output::ALL_LIGHTS;

/// The group named `ALL_LIGHTS`, made of every light left to right if the rig has none yet; None for a
/// rig without lights. Made for a rig with lights and no groups (user, 2026-11-30: desks always have an
/// All group, so a new chase or move has something to play on); `Rig::mend` keeps every light in it.
pub(super) fn all_lights(rig: &mut Rig) -> Option<u32> {
    if rig.fixtures.is_empty() {
        return None;
    }
    if let Some(group) = rig.groups.iter().find(|g| g.name == ALL_LIGHTS) {
        return Some(group.id);
    }
    let ids: Vec<u32> = rig.fixtures.iter().map(|f| f.id).collect();
    let lights = ordered(rig, &ids, Order::LeftToRight);
    let id = output::fresh_id();
    rig.groups.push(output::LightGroup { id, name: ALL_LIGHTS.into(), lights, kind: None });
    Some(id)
}

/// `ids` put in `order` by where each light samples the picture: left to right (top to bottom where
/// two share a column), outside in (the two ends, then the next two in), or turned round.
pub(super) fn ordered(rig: &Rig, ids: &[u32], order: Order) -> Vec<u32> {
    if order == Order::Reverse {
        return ids.iter().rev().copied().collect();
    }
    let place = |id: &u32| rig.light(*id).map_or([0.0; 2], |i| rig.fixtures[i].sample.centre());
    let mut sorted = ids.to_vec();
    sorted.sort_by(|a, b| {
        let (a, b) = (place(a), place(b));
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    });
    if order == Order::LeftToRight {
        return sorted;
    }
    let mut out = Vec::with_capacity(sorted.len());
    let (mut low, mut high) = (0, sorted.len());
    while low < high {
        out.push(sorted[low]);
        low += 1;
        if low < high {
            high -= 1;
            out.push(sorted[high]);
        }
    }
    out
}

impl Rigging {
    /// The Groups section under the bridges: each group with its count; a click picks its lights.
    pub(super) fn group_rows(&mut self, ui: &mut Ui, rig: &mut Rig) {
        if rig.fixtures.is_empty() {
            return;
        }
        list_heading(ui, "Groups", &rig.groups.len().to_string());
        if rig.groups.is_empty() {
            // the step from lights to Build's Library, said where it is taken (user, 2026-11-30: it was hidden)
            egui::Frame::new()
                .inner_margin(egui::Margin { left: 10, right: 10, top: 0, bottom: 4 })
                .show(ui, |ui| crate::widgets::note(ui, "Chases, moves and presets play on groups. Draw group (D) across lights, then G."));
            return;
        }
        let mut act = None;
        for g in 0..rig.groups.len() {
            let group = &rig.groups[g];
            let id = group.id;
            if let Some((renaming, name)) = &mut self.renaming_group
                && *renaming == id
            {
                let mut done = false;
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    done = crate::widgets::draft_field(ui, name, "Group name", ui.available_width() - 10.0);
                });
                if done {
                    let name = name.trim().to_string();
                    if !name.is_empty() {
                        rig.groups[g].name = name;
                    }
                    self.renaming_group = None;
                }
                continue;
            }
            let members = rig.group_lights(id);
            let whole = !members.is_empty() && members.iter().all(|i| self.picked.contains(i));
            let tag = lights(members.len());
            let swatch = members.first().map(|i| swatch(rig, &rig.fixtures[*i]));
            let shown = tree_row(10.0, swatch, &group.name, &tag, whole);
            let response = tree::row(ui, shown, "group").hint(ui, "lights-light-group");
            if response.clicked() {
                self.picked = members.clone();
            }
            if response.double_clicked() {
                act = Some(GroupAct::Rename(id));
            }
            let picked_any = !self.picked.is_empty();
            // a kind's own group always holds that kind's lights (`Rig::mend`): adding, taking out and
            // deleting would come straight back, so they say so instead
            let of_kind = group.kind.is_some();
            crate::menu::context(&response, |ui| {
                if of_kind {
                    let why = "This kind's own group always holds every light of the kind. Draw a group for a part of them.";
                    if crate::menu::item(ui, "Rename", "↵", "Gives the group another name; chases and presets keep it.") {
                        act = Some(GroupAct::Rename(id));
                    }
                    crate::menu::separator(ui);
                    for (label, order, body) in [
                        ("Order left to right", Order::LeftToRight, "Orders the lights by where they sit on the picture, left first."),
                        ("Order outside in", Order::OutsideIn, "Orders the lights from both ends in, so a chase runs to the middle."),
                        ("Reverse order", Order::Reverse, "Turns the order round."),
                    ] {
                        if crate::menu::item(ui, label, "", body) {
                            act = Some(GroupAct::Order(id, order));
                        }
                    }
                    crate::menu::separator(ui);
                    crate::menu::disabled(ui, "Delete group", "", why);
                    return;
                }
                if crate::menu::item(ui, "Rename", "↵", "Gives the group another name; chases and presets keep it.") {
                    act = Some(GroupAct::Rename(id));
                }
                if picked_any && crate::menu::item(ui, "Add picked lights", "", "Puts the picked lights at the group's end.") {
                    act = Some(GroupAct::AddPicked(id));
                }
                if picked_any && crate::menu::item(ui, "Remove picked lights", "", "Takes the picked lights out of the group.") {
                    act = Some(GroupAct::RemovePicked(id));
                }
                crate::menu::separator(ui);
                for (label, order, body) in [
                    ("Order left to right", Order::LeftToRight, "Orders the lights by where they sit on the picture, left first."),
                    ("Order outside in", Order::OutsideIn, "Orders the lights from both ends in, so a chase runs to the middle."),
                    ("Reverse order", Order::Reverse, "Turns the order round."),
                ] {
                    if crate::menu::item(ui, label, "", body) {
                        act = Some(GroupAct::Order(id, order));
                    }
                }
                crate::menu::separator(ui);
                if crate::menu::danger(ui, "Delete group", "", "The lights stay; presets and chases on it lose it.") {
                    act = Some(GroupAct::Delete(id));
                }
            });
        }
        if let Some(act) = act {
            self.group_act(rig, act);
        }
    }

    fn group_act(&mut self, rig: &mut Rig, act: GroupAct) {
        let ids: Vec<u32> = self.picked.iter().filter_map(|i| rig.fixtures.get(*i)).map(|f| f.id).collect();
        let Some(at) = rig.groups.iter().position(|g| match act {
            GroupAct::Rename(id) | GroupAct::AddPicked(id) | GroupAct::RemovePicked(id) | GroupAct::Order(id, _) | GroupAct::Delete(id) => {
                g.id == id
            }
        }) else {
            return;
        };
        let group = &mut rig.groups[at];
        match act {
            GroupAct::Rename(id) => self.renaming_group = Some((id, group.name.clone())),
            GroupAct::AddPicked(_) => group.lights.extend(ids.iter().filter(|id| !group.lights.contains(id)).collect::<Vec<_>>()),
            GroupAct::RemovePicked(_) => group.lights.retain(|l| !ids.contains(l)),
            GroupAct::Order(_, order) => {
                let lights = group.lights.clone();
                rig.groups[at].lights = ordered(rig, &lights, order);
            }
            GroupAct::Delete(_) => {
                let name = rig.groups.remove(at).name;
                self.say(Ok(format!("Deleted {name}. ⌘Z undoes.")));
            }
        }
    }
}

/// A group heading inside a side list, inset from the panel's edge as its rows' text is.
pub(super) fn list_heading(ui: &mut Ui, name: &str, count: &str) {
    egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 0, bottom: 0 }).show(ui, |ui| {
        crate::widgets::group_heading(ui, name, count);
    });
}

/// A tree row of a group.
fn tree_row<'a>(indent: f32, swatch: Option<Color32>, name: &'a str, tag: &'a str, marked: bool) -> tree::Row<'a> {
    tree::Row { indent, swatch, name, tag, picked: false, marked, wrong: false, strong: false }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn groups_order_left_to_right_and_outside_in() {
        let fixtures = [0.9, 0.1, 0.5, 0.3]
            .iter()
            .enumerate()
            .map(|(i, x)| Fixture { id: 10 + i as u32, sample: Sample::Point([*x, 0.5]), ..Fixture::default() })
            .collect();
        let rig = Rig { fixtures, ..Rig::default() };
        let ids = [10, 11, 12, 13];
        assert_eq!(ordered(&rig, &ids, Order::LeftToRight), [11, 13, 12, 10]);
        assert_eq!(ordered(&rig, &ids, Order::OutsideIn), [11, 10, 13, 12]);
        assert_eq!(ordered(&rig, &ids, Order::Reverse), [13, 12, 11, 10]);
    }

    #[test]
    fn all_lights_is_made_once_and_never_for_an_empty_rig() {
        assert_eq!(all_lights(&mut Rig::default()), None);
        let fixtures = [0.9, 0.1]
            .iter()
            .enumerate()
            .map(|(i, x)| Fixture { id: 10 + i as u32, sample: Sample::Point([*x, 0.5]), ..Fixture::default() })
            .collect();
        let mut rig = Rig { fixtures, ..Rig::default() };
        let id = all_lights(&mut rig).expect("a group");
        assert_eq!(rig.group(id).map(|g| g.lights.clone()), Some(vec![11, 10]), "left to right");
        assert_eq!(all_lights(&mut rig), Some(id));
        assert_eq!(rig.groups.len(), 1);
    }
}
