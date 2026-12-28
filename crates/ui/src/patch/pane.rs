//! The patch under Perform's deck (design canvas "Fraktvlizer clips and patch on one screen", user 2026-12-28):
//! the Patch workspace's canvas and bar in the large Program's place, with the shader code beside the nodes,
//! since the pane is wide and low. Nodes come from the node search alone: the left column stays Perform's
//! Browser (user: one that swapped its lists was clunky). The deck and the pane share the window's keys, so the
//! one clicked last has them (`App::pane_has_keys`).

use super::*;
use crate::Workspace;
use crate::clips::Slot;
use crate::widgets::Stage;

/// The room the "keys" tag takes in either half's bar.
pub(crate) const KEYS_TAG: f32 = 40.0;

impl App {
    /// Whether the patch under the deck has the edit keys and the inspector, rather than the deck.
    pub(crate) fn pane_has_keys(&self) -> bool {
        self.pane_clicked && self.workspace == Workspace::Perform && self.patch_is_under()
    }

    /// Whether ↵ on an empty page of the patch is meant for it: always in the Patch tab.
    pub(super) fn patch_page_has_keys(&self) -> bool {
        self.workspace != Workspace::Perform || self.pane_has_keys()
    }

    /// Gives the keys to the half of the middle column pressed on, the patch in `pane` or the deck. A press on
    /// a menu or the node search over it is neither's.
    pub(crate) fn clicked_half(&mut self, ui: &Ui, pane: Rect) {
        let pressed = ui.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
        if let Some(at) = pressed.filter(|at| ui.max_rect().contains(*at) && ui.ctx().layer_id_at(*at) == Some(ui.layer_id())) {
            self.pane_clicked = pane.contains(at);
        }
    }

    /// Edit the patch of the clip at `at`: node ids mean nothing in another patch, so what is picked, soloed
    /// or being wired goes.
    pub(crate) fn open_patch(&mut self, at: Slot) {
        (self.patch_at, self.node, self.solo_node, self.monitor_patch) = (at, None, None, false);
        (self.quick, self.wiring, self.wiring_into, self.boxing) = (None, None, None, None);
        self.nodes_picked.clear();
    }

    /// Open the patch of the clip at `at` with `node` picked: under the deck where it shows there, else in the
    /// Patch tab.
    pub(crate) fn edit_patch(&mut self, at: Slot, node: Option<u32>) {
        self.open_patch(at);
        self.node = node;
        if self.workspace == Workspace::Perform && self.patch_is_under() {
            self.pane_clicked = true;
        } else {
            self.workspace = Workspace::Patch;
        }
    }

    /// Show the picked clip's patch under the deck; with none picked the patch edited last, else what the
    /// selected layer plays, else the first patch.
    pub(crate) fn follow_picked_patch(&mut self, show: &Show) {
        let filled = |at: &Slot| crate::clips::clip(show, *at).is_some();
        let playing = show.layers.get(self.selected).and_then(|layer| layer.playing).map(|column| (self.selected, column));
        let at = (self.clip_picked.filter(filled))
            .or_else(|| Some(self.patch_at).filter(|at| patch_in(show, *at).is_some()))
            .or_else(|| playing.filter(filled))
            .or_else(|| patches(show).first().map(|(at, _)| *at));
        if let Some(at) = at.filter(|at| *at != self.patch_at) {
            self.open_patch(at);
        }
    }

    /// The pane below its seam.
    pub(crate) fn patch_pane(&mut self, ui: &mut Ui, show: &mut Show) {
        ui.spacing_mut().item_spacing.y = 0.0;
        // the clip may have been cleared or loaded away, and an undo may have taken nodes
        if crate::clips::clip(show, self.patch_at).is_none() {
            self.follow_picked_patch(show);
        }
        if patch_in(show, self.patch_at).is_some() {
            self.patch_back = Some(self.patch_at);
        }
        let has = |id: &u32| patch_in(show, self.patch_at).is_some_and(|patch| patch.node(*id).is_some());
        (self.node, self.solo_node) = (self.node.filter(has), self.solo_node.filter(has));
        self.nodes_picked.retain(|id| has(id));
        let patches = patches(show);
        self.graph(ui, show, &patches, true);
        // the whole patch alone is what its clip's thumbnail shows: Preview is for a node or a rewrite
        let monitored = if self.node_alone() { self.monitored(show) } else { None };
        self.ask_for_nodes(show, monitored);
    }

    /// Whether Preview shows a soloed node or an Agent's rewrite of this patch.
    pub(crate) fn node_alone(&self) -> bool {
        self.solo_node.is_some() || self.proposal.as_ref().is_some_and(|proposal| proposal.at == self.patch_at)
    }

    /// The page of a clip that is no patch: Convert, or why it can't be.
    pub(super) fn not_a_patch(&mut self, ui: &mut Ui, show: &mut Show) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        canvas::board(&ui.painter_at(area), area, area.min, 1.0);
        let at = self.patch_at;
        let Some(clip) = crate::clips::clip(show, at) else { return };
        let why_not = new::why_not_convert(clip);
        let sentence = why_not.map_or_else(
            || "Convert it to get the same look as nodes: its generator, then its effects. It keeps playing.".to_string(),
            |why| format!("{why}."),
        );
        let (title, button) = (format!("{} is not a patch", clip.title()), format!("Convert {}", clip.title()));
        let page =
            Stage { title: &title, sentence: &sentence, button: why_not.is_none().then_some(&*button), lands: &[], sketch_height: 0.0 };
        let answer = page.show(ui, area, |_, _| {});
        // under the default answer; a deck switch or a load may have put something else where the patch was
        if let Some(back) = self.patch_back.filter(|back| patch_in(show, *back).is_some()) {
            let label = format!("Back to {}", crate::clips::clip(show, back).map_or("the patch".into(), |clip| clip.title()));
            let row = Rect::from_center_size(Pos2::new(area.center().x, area.center().y + 38.0), Vec2::new(540.0, ROW));
            let layout = egui::Layout::top_down(egui::Align::Center);
            let mut under = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(layout).id_salt("back to the patch"));
            if Button::new(&label).quiet().show(&mut under).clicked() {
                self.open_patch(back);
                self.pick_clip(back);
                self.selected = back.0;
                return;
            }
        }
        if answer.pressed || answer.enter && self.patch_page_has_keys() {
            self.convert_clip(show, at, false);
        }
    }
}
