//! Adding nodes: the library, the quick-add search, and the canvas's and nodes' right-click menus.

use super::*;

impl App {
    /// Every kind of node by category, under a search field; a click (or Enter in the search, for
    /// the first match) adds one after the picked node (`add_after`), a drag places it.
    pub(crate) fn library(&mut self, ui: &mut Ui, show: &mut Show) {
        use crate::view::{IN_FOLDER, browser_row};
        let query = self.find.trim().to_lowercase();
        let searching = !query.is_empty();
        let folders: Vec<(&'static str, Vec<&'static str>)> = library_folders()
            .into_iter()
            .map(|(folder, kinds)| (folder, kinds.into_iter().filter(|kind| fuzzy(&query, title(kind), folder)).collect::<Vec<_>>()))
            .filter(|(folder, kinds)| !kinds.is_empty() && (searching || library_tab(folder, kinds) == self.library_tab))
            .collect();
        strip(ui, "Nodes", &folders.iter().map(|(_, kinds)| kinds.len()).sum::<usize>().to_string());
        let mut add = None;
        egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 8, bottom: 6 }).show(ui, |ui| {
            let width = ui.available_width();
            let field = crate::widgets::search_field(ui, &mut self.find, Id::unique(FIND), "Search", "/", Vec2::new(width, ROW));
            let field = field.hint(ui, "patch-find-node");
            self.find.retain(|c| c != '/'); // the key that focused the field may have typed itself; no node name has one
            if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                add = folders.first().and_then(|(_, kinds)| kinds.first().copied());
            }
            ui.add_space(2.0);
            let before = ui.cursor().min;
            if let Some(tab) = crate::widgets::segmented(ui, &["Sources", "Effects", "Tools"], self.library_tab, Some(width)) {
                self.library_tab = tab;
            }
            info::over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), || info::text("patch-library-tabs"));
        });
        egui::ScrollArea::vertical().id_salt("library").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (folder, kinds) in &folders {
                if !self.browser_folder(ui, folder, kinds.len(), searching) {
                    continue;
                }
                for kind in kinds {
                    // the swatch is the node's kind colour, as on its top edge
                    let response = browser_row(ui, IN_FOLDER, title(kind), category(kind).0, false, "", DIM);
                    response.dnd_set_drag_payload(LibraryNode(kind));
                    let response = response.hint_with(ui, || {
                        let about = engine::about(kind);
                        let how = "Goes in after the picked node and takes over its wiring. \
                        The swatch is its kind: teal generates, blue filters, magenta \
                        combines, green is your own shader.";
                        Info::new(title(kind), if about.is_empty() { how } else { about })
                            .key("Click", "Add after")
                            .key("Drag", "Place")
                            .key("Drop on wire", "Insert")
                    });
                    if response.clicked() {
                        add = Some(*kind);
                    }
                }
            }
        });
        let Some(kind) = add else { return };
        let Some(patch) = patch_at(show, self.patch_at) else { return };
        self.node = Some(add_after(patch, self.node, kind));
        self.nodes_picked.clear();
        self.find.clear();
    }

    /// Open the node search at `at` on screen.
    pub(crate) fn open_quick(&mut self, at: Pos2, origin: Pos2, after: Option<u32>, into: Option<(u32, usize)>, wire: Option<Wire>) {
        let place = (at - origin) / self.patch_view.zoom;
        // where there is a picture to change, what changes it comes first
        let tab = usize::from(after.is_some() || wire.is_some());
        let place = [place.x, place.y - 10.0];
        self.quick = Some(Quick { tab, after_picked: false, at, place, after, into, wire, filter: String::new() });
    }

    /// Open the node search at `at` for a node after the picked one (+ Node).
    pub(crate) fn open_quick_after_picked(&mut self, at: Pos2) {
        self.open_quick(at, at, None, None, None);
        if let Some(quick) = &mut self.quick {
            (quick.after_picked, quick.tab) = (true, usize::from(self.node.is_some()));
        }
    }

    /// The node search at the pointer: only the nodes that fit where it opened.
    pub(crate) fn quick_add(&mut self, ui: &mut Ui, patch: &mut Patch) {
        let Some(quick) = &mut self.quick else { return };
        let needs_input = quick.after.is_some() || quick.wire.is_some();
        let picked_node = self.node.filter(|_| quick.after_picked).and_then(|id| patch.node(id));
        let heading = match (quick.after.and_then(|id| patch.node(id)), &quick.into) {
            _ if let Some(node) = picked_node => {
                if node.kind == OUTPUT {
                    "Before Output".into()
                } else {
                    format!("After {}", node.title())
                }
            }
            (Some(node), _) => format!("After {} (takes a picture)", title(&node.kind)),
            (None, Some((id, _))) => format!("Into {} (makes a picture)", patch.node(*id).map_or("", |n| title(&n.kind))),
            _ if quick.wire.is_some() => "Into the wire (takes a picture)".into(),
            _ => "Add node (type to filter)".into(),
        };
        let mut picked = None;
        let mut close = false;
        let area = egui::Area::new(Id::unique("quick add")).order(egui::Order::Foreground).fixed_pos(quick.at).show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_width(220.0);
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(&heading).font(body(11.0)).color(MUTE));
                });
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                    let size = Vec2::new(ui.available_width(), ROW);
                    let field = crate::widgets::search_field(ui, &mut quick.filter, Id::unique("quick filter"), "Search", "", size);
                    if !field.has_focus() && !field.lost_focus() {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
                        close = true;
                    }
                });
                egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 4 }).show(ui, |ui| {
                    // a search looks in every tab, so none is picked while something is typed
                    let shown = if quick.filter.trim().is_empty() { quick.tab } else { usize::MAX };
                    let width = ui.available_width();
                    let before = ui.cursor().min;
                    if let Some(tab) = crate::widgets::segmented(ui, &["Sources", "Effects", "Tools"], shown, Some(width)) {
                        quick.tab = tab;
                        quick.filter.clear();
                    }
                    info::over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), || info::text("patch-library-tabs"));
                });
                let query = quick.filter.trim().to_lowercase();
                let mut fits: Vec<&str> = library_folders()
                    .into_iter()
                    .filter(|(folder, kinds)| !query.is_empty() || library_tab(folder, kinds) == quick.tab)
                    .flat_map(|(folder, kinds)| kinds.into_iter().map(move |kind| (folder, kind)))
                    .filter(|(_, kind)| if needs_input { graph::takes_picture(kind) } else { true })
                    .filter(|(folder, kind)| fuzzy(&query, title(kind), folder))
                    .map(|(_, kind)| kind)
                    .collect();
                // the name typed beats a loose match, so Enter adds what was meant ("hue" adds Hue); for a wire, what
                // works on its picture before the generators it would only colour (their colour input, `vivid`)
                fits.sort_by_key(|kind| {
                    let name = title(kind).to_lowercase();
                    let colours_only = needs_input && GENERATORS.iter().any(|def| def.name == *kind);
                    (!name.starts_with(&query), !name.contains(&query), colours_only)
                });
                if ui.input(|input| input.key_pressed(Key::Enter)) {
                    picked = fits.first().copied();
                }
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for kind in fits {
                        let (colour, tag) = category(kind);
                        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                        let hot = response.hovered();
                        if hot {
                            ui.painter().rect_filled(rect, 0.0, RAISED);
                        }
                        ui.painter().rect_filled(
                            Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.center().y - 4.0), Vec2::splat(8.0)),
                            0.0,
                            colour,
                        );
                        ui.painter().text(Pos2::new(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, title(kind), body(12.0), FG);
                        ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, tag, mono(10.0), MUTE);
                        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Quick add {}", title(kind))));
                        if response.clicked() {
                            picked = Some(kind);
                        }
                    }
                });
            });
        });
        let pressed_outside =
            ui.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
        if pressed_outside {
            close = true;
        }
        if let Some(kind) = picked {
            let id = if quick.after_picked { add_after(patch, self.node, kind) } else { patch.add(kind, quick.place) };
            if let Some(after) = quick.after {
                patch.connect(after, id, 0);
            }
            if let Some((into, input)) = quick.into {
                patch.connect(id, into, input);
            }
            if let Some(wire) = &quick.wire {
                graph::insert(patch, wire, id);
            }
            (self.node, self.nodes_picked) = (Some(id), Vec::new());
        }
        if picked.is_some() || close {
            self.quick = None;
        }
    }

    /// The right-click menu of the empty canvas, or of the wire under the pointer.
    pub(crate) fn canvas_menu(&mut self, background: &egui::Response, patch: &mut Patch, origin: Pos2) {
        let (wire, at) = (self.wire_menu.clone(), self.menu_at);
        let mut quick = None;
        menu::context(background, |ui| {
            if let Some(wire) = &wire {
                if menu::item(ui, "Insert node…", "", "Opens the node search to put a node into this wire.") {
                    quick = Some(Some(wire.clone()));
                }
                if menu::danger(ui, "Delete wire", "⌫", "Disconnects these two nodes.") {
                    patch.disconnect(wire.to, wire.input);
                }
                return;
            }
            for kind in ["Kaleido", "Mix", SHADER, "Tunnel"] {
                let (_, tag) = category(kind);
                if menu::item(ui, title(kind), tag, "Adds this node where you right-clicked.") {
                    let place = (at - origin) / self.patch_view.zoom;
                    self.node = Some(patch.add(kind, [place.x, place.y]));
                }
            }
            if menu::item(ui, "More nodes…", "", "Opens the node search here.") {
                quick = Some(None);
            }
            menu::separator(ui);
            match self.node_clipboard.clone() {
                Some(copied) => {
                    if menu::item(ui, "Paste", "⌘V", "Pastes copied nodes here, also from another patch.") {
                        let place = (at - origin) / self.patch_view.zoom;
                        self.nodes_picked = graph::paste(patch, &copied, graph::offset_to(&copied, [place.x, place.y]));
                    }
                }
                None => menu::disabled(ui, "Paste", "⌘V", "Nothing copied yet: select nodes and press [⌘C]."),
            }
            if menu::item(ui, "Select all", "⌘A", "Selects every node.") {
                self.nodes_picked = patch.nodes.iter().map(|n| n.id).collect();
            }
            if menu::item(ui, "Tidy", "L", "Lines the selected nodes, or all, up along their wires.") {
                graph::tidy(patch, &self.nodes_picked);
            }
            if menu::item(ui, "Mutate patch", "⇧⌘R", "Nudges every value a little; ones shown in Perform stay, unless all are.") {
                let changed = graph::mutate(patch, &mut self.rng);
                self.say(Ok(format!("Mutate moved {changed} values. ⌘Z undoes.")));
            }
            if menu::item(ui, "Fit view", "F", "Shows every node.") {
                self.fit = true;
            }
        });
        if let Some(wire) = quick {
            self.open_quick(at, origin, None, None, wire);
        }
    }

    pub(crate) fn node_menu(&mut self, response: &egui::Response, patch: &mut Patch, id: u32) {
        let output = patch.node(id).is_some_and(|node| node.kind == OUTPUT);
        menu::context(response, |ui| {
            if output {
                if menu::item(ui, "Disconnect", "", "Removes the wire into the Output node.") {
                    graph::disconnect(patch, id);
                }
                menu::disabled(ui, "Delete", "⌫", "A patch keeps exactly one Output node.");
                return;
            }
            // right-clicked among the picked nodes, the menu acts on all of them, as the keys do
            let mut ids: Vec<u32> = self.picked_nodes();
            ids.retain(|id| patch.node(*id).is_some_and(|node| node.kind != OUTPUT));
            if !ids.contains(&id) {
                ids = vec![id];
            }
            let nodes = |verb: &str| if ids.len() > 1 { format!("{verb} {} nodes", ids.len()) } else { verb.to_string() };
            if menu::item(ui, "Solo in monitor", "", "Shows only this node in the monitor; the audience still sees the program.") {
                self.solo_node = Some(id);
            }
            if menu::item(ui, &nodes("Dice"), "⌘R", "Random values; ones shown in Perform stay, unless all are.") {
                let changed = graph::dice(patch, &ids, &mut self.rng);
                self.say(Ok(format!("Dice changed {changed} values. ⌘Z undoes.")));
            }
            if menu::item(ui, "Rename", "", "Names the node; Perform calls its parameters after it.") {
                (self.node, self.name_node) = (Some(id), true);
            }
            menu::separator(ui);
            if menu::item(ui, &nodes("Duplicate"), "⌘D", "Copies with values and the wires between them.") {
                let copies = duplicate(patch, &ids);
                if !copies.is_empty() {
                    (self.node, self.nodes_picked) = (copies.first().copied(), copies);
                }
            }
            if menu::item(ui, &nodes("Disconnect"), "", "Removes every wire into and out of it.") {
                for id in &ids {
                    graph::disconnect(patch, *id);
                }
            }
            let bypassed = patch.node(id).is_some_and(|node| node.bypass);
            if menu::choice(ui, &nodes("Bypass"), "⌘B", bypassed) {
                for node in patch.nodes.iter_mut().filter(|node| ids.contains(&node.id)) {
                    node.bypass = !bypassed;
                }
            }
            menu::separator(ui);
            if menu::item(ui, "Show all in Perform", "", "Shows every parameter on the clip in Perform.") {
                for node in patch.nodes.iter_mut().filter(|node| ids.contains(&node.id)) {
                    for port in &mut node.ports {
                        port.exposed = true;
                    }
                }
            }
            let has_params = patch.node(id).is_some_and(|node| !node.ports.is_empty());
            if has_params {
                if menu::item(
                    ui,
                    "Map to control…",
                    "",
                    "Move a knob or press a key: the node’s first parameter follows it and shows in Perform.",
                ) {
                    self.map_node = Some((id, 0));
                }
            } else {
                menu::disabled(ui, "Map to control…", "", "This node has no parameters to map.");
            }
            menu::separator(ui);
            if menu::danger(ui, &nodes("Delete"), "⌫", "Removes it; the wires around join where they can.") {
                for id in &ids {
                    graph::remove_joined(patch, *id);
                }
                (self.node, self.solo_node) = (None, self.solo_node.filter(|solo| !ids.contains(solo)));
                self.nodes_picked.clear();
            }
        });
    }
}
