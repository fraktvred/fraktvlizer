//! Starting a patch: the start page an empty patch shows (Blank, From a generator, Convert a clip,
//! Templates, Generators; board "Patch start page", 2026-11-24), a generator dropped on it, and turning
//! a clip into a patch.

use super::*;
use crate::structure;
use crate::widgets::{
    Lands, Stage, group_heading, picked_row, picked_tab, search_field, sketch_box, sketch_line, tag, tag_coloured, thumbnail,
};

/// The Generators tiles' pictures are clip pictures (`output::CLIP_SLOT`) numbered from here, far above
/// Jam's, the favourites' and the 3D tab's.
const GENERATOR_PICTURES: usize = 1 << 20;
/// Tiles a search shows at most, and so pictures: the atlas holds 256 for the whole window.
const MOST_FOUND: usize = 20;
/// The template tiles' pictures are clip pictures numbered from here, after the Generators tiles and the
/// one a drop shows. Clip pictures, not node pictures, so they stand still off hover as Settings ›
/// Thumbnails says: a dozen patches playing at once made the page lag.
const TEMPLATE_PICTURES: usize = GENERATOR_PICTURES + MOST_FOUND + 1;
/// Space between the start page's sections and cards.
const GAP: f32 = 12.0;
/// The window width under which the three ways in stack.
const STACK_UNDER: f32 = 760.0;

/// A start page tile's picture, or while it has none a quiet "building" in its well: the first pictures wait
/// for their shaders to build, and a blank well read as broken. Static on purpose (no redraw loop): the window
/// redraws when the picture lands, and a picture that never comes (no GPU, a shader that fails) costs nothing.
fn tile_picture(ui: &Ui, rect: Rect, picture: Option<(egui::TextureId, Rect)>) {
    let waiting = picture.is_none();
    thumbnail(ui, rect, picture, Color32::WHITE);
    if waiting {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "building", mono(TYPE_TAG), MUTE);
    }
}

/// Generator → Effect → Output as dashed boxes on faint wires: what the empty Patch tab will hold.
fn ghost_patch(painter: &egui::Painter, rect: Rect) {
    let size = Vec2::new(144.0, 60.0);
    let boxes: Vec<Rect> = (0..3).map(|n| Rect::from_min_size(rect.min + Vec2::new(n as f32 * 216.0, 20.0), size)).collect();
    let wire = sketch_line();
    for pair in boxes.windows(2) {
        let (from, to) = (pair[0].right_center(), pair[1].left_center());
        painter.line_segment([from, to], Stroke::new(2.0, wire));
        painter.circle_filled(from, 4.0, wire);
        painter.circle_filled(to, 4.0, wire);
    }
    for (node, name) in boxes.iter().zip(["Generator", "Effect", "Output"]) {
        sketch_box(painter, *node);
        painter.text(node.center(), Align2::CENTER_CENTER, name, body(TYPE_EMPTY_LANDS), FAINT);
    }
}

impl App {
    /// Put a new empty patch clip into the first empty slot of the layer selected in Perform, a new last column when it has none.
    pub(crate) fn new_patch_clip(&mut self, show: &mut Show) {
        let columns = structure::columns(show);
        let Some(column) = structure::free_slot(show, self.selected) else { return };
        let layer = &mut show.layers[self.selected];
        layer.clips[column] = Some(Clip {
            patch: Some(Patch { nodes: vec![engine::Node::new(1, OUTPUT, [520.0, 120.0])], ..Patch::default() }),
            ..Clip::new("Patch")
        });
        (self.patch_at, self.node) = ((self.selected, column), None);
        self.nodes_picked.clear();
        let added = if column >= columns { " (a new column)" } else { "" };
        let said = Ok(format!("New patch on {}, column {}{added}. ⌘Z undoes.", layer.name, column + 1));
        self.say(said);
    }

    /// What the Patch tab shows while the show has no patch clip (board "No patch in the show yet",
    /// 2026-11-24): the canvas's empty board, a dashed patch to come, a sentence, New patch and where it lands.
    pub(crate) fn no_patch(&mut self, ui: &mut Ui, show: &mut Show) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        canvas::board(&ui.painter_at(area), area, area.min, 1.0);
        // the first empty slot of the selected layer, else a new last column, as `new_patch_clip` will pick
        let lands = show
            .layers
            .get(self.selected)
            .map(|layer| (layer.name.clone(), layer.clips.iter().position(Option::is_none).unwrap_or_else(|| structure::columns(show))));
        let lands = match &lands {
            Some((layer, column)) => {
                vec![Lands::Words("Goes on "), Lands::Name(layer), Lands::Words(", column "), Lands::Number((column + 1).to_string())]
            }
            None => Vec::new(),
        };
        let page = Stage {
            title: "No patch in this show",
            sentence: "A patch wires generators and effects into one shader that plays as a clip. \
                       Start from scratch, a template, or a clip you already have.",
            button: Some("New patch"),
            lands: &lands,
            sketch_height: 100.0,
        };
        let answer = page.show(ui, area, ghost_patch);
        if answer.pressed || answer.enter {
            self.new_patch_clip(show);
        }
    }

    /// The page an empty patch shows. The whole of it takes a generator dropped on it.
    pub(crate) fn new_patch(&mut self, ui: &mut Ui, show: &mut Show, area: Rect) {
        ui.painter().rect_filled(area, 0.0, GROUND);
        let mut scroll = ui.new_child(egui::UiBuilder::new().max_rect(area).id_salt("new patch"));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut scroll, |ui| self.new_patch_page(ui, show));
        self.generator_drop(ui, show, area);
    }

    /// The three ways in, then Templates, then Generators, top to bottom.
    fn new_patch_page(&mut self, ui: &mut Ui, show: &mut Show) {
        let inner = ui.max_rect().shrink2(Vec2::new(24.0, 20.0));
        let mut page = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        page.spacing_mut().item_spacing.y = GAP;
        self.ways_in(&mut page, show);
        self.templates_section(&mut page, show);
        self.generators_section(&mut page, show);
        let bottom = page.min_rect().bottom() + 20.0;
        ui.advance_cursor_after_rect(Rect::from_min_max(ui.max_rect().min, Pos2::new(ui.max_rect().right(), bottom)));
    }

    /// Blank, From a generator and Convert a clip: side by side, stacked under `STACK_UNDER`.
    fn ways_in(&mut self, ui: &mut Ui, show: &mut Show) {
        let width = ui.available_width();
        let side_by_side = width >= STACK_UNDER;
        let card_width = if side_by_side { (width - 2.0 * GAP) / 3.0 } else { width };
        let top = ui.cursor().top();
        let left = ui.max_rect().left();
        // card grounds are painted under their content once each card's height is known
        let grounds = [(); 3].map(|_| ui.painter().add(Shape::Noop));
        let mut drawn = [Rect::NOTHING; 3];
        let mut y = top;
        for (index, rect) in drawn.iter_mut().enumerate() {
            let x = if side_by_side { left + index as f32 * (card_width + GAP) } else { left };
            let at = if side_by_side { top } else { y };
            let space = Rect::from_min_size(Pos2::new(x, at), Vec2::new(card_width, 10_000.0)).shrink2(Vec2::new(16.0, 14.0));
            let mut card = ui.new_child(egui::UiBuilder::new().max_rect(space).id_salt(("way in", index)));
            card.spacing_mut().item_spacing.y = 8.0;
            match index {
                0 => self.blank_card(&mut card),
                1 => Self::generator_card(&mut card),
                _ => self.convert_card(&mut card, show),
            }
            *rect = Rect::from_min_max(Pos2::new(x, at), Pos2::new(x + card_width, card.min_rect().bottom() + 14.0));
            y = rect.bottom() + 4.0;
        }
        if side_by_side {
            let height = drawn.iter().fold(0.0_f32, |most, rect| most.max(rect.height()));
            drawn.iter_mut().for_each(|rect| rect.set_height(height));
        }
        for (index, (rect, ground)) in drawn.iter().zip(grounds).enumerate() {
            let shape = if index == 1 {
                // a well to drop into: the slot's ground inside a dashed edge
                let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
                let mut shapes = vec![Shape::rect_filled(*rect, 0.0, SLOT)];
                shapes.extend(Shape::dashed_line(&corners, Stroke::new(1.0, LINE_STRONG), 4.0, 3.0));
                Shape::Vec(shapes)
            } else {
                Shape::rect_filled(*rect, 0.0, PANEL)
            };
            ui.painter().set(ground, shape);
        }
        let bottom = drawn.iter().fold(top, |most, rect| most.max(rect.bottom()));
        ui.advance_cursor_after_rect(Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + width, bottom)));
    }

    fn blank_card(&mut self, ui: &mut Ui) {
        ui.label(group_label("Blank"));
        ui.label(egui::RichText::new("Only the Output node. Drag from its input into empty space to pick the first node.").color(DIM));
        if Button::new("Start blank").show(ui).hint(ui, "patch-start-blank").clicked() {
            self.started_blank.push(self.patch_at);
        }
    }

    fn generator_card(ui: &mut Ui) {
        ui.label(group_label("From a generator"));
        ui.label(
            egui::RichText::new(
                "Drop a generator anywhere on this page, from the list below or the library. \
                It opens as a patch with its code yours to change; the generator stays as it is.",
            )
            .color(DIM),
        );
    }

    /// The clip it would convert, with its picture, place and chain, then Convert and Other clip.
    fn convert_card(&mut self, ui: &mut Ui, show: &mut Show) {
        ui.label(group_label("Convert a clip"));
        let convertible = |at: Slot| crate::clips::clip(show, at).is_some_and(|clip| graph::convert(clip).is_some());
        let suggested = self
            .clip_picked
            .filter(|at| convertible(*at))
            .or_else(|| {
                show.layers.get(self.selected).and_then(|layer| layer.playing).map(|c| (self.selected, c)).filter(|at| convertible(*at))
            })
            .or_else(|| clips_of(show).into_iter().find(|at| convertible(*at)));
        let Some(at) = suggested else {
            ui.label(egui::RichText::new("No generator clip in the show to convert.").color(MUTE));
            return;
        };
        let clip = crate::clips::clip(show, at).cloned().unwrap_or_else(|| Clip::new("Solid"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (picture, _) = ui.allocate_exact_size(Vec2::new(112.0, 63.0), Sense::hover());
            thumbnail(ui, picture, self.picture(ui, at, picture), Color32::WHITE);
            if show.layers[at.0].playing == Some(at.1) {
                ui.painter().circle_filled(picture.min + Vec2::splat(7.0), 3.0, focus());
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(egui::RichText::new(clip.title()).font(medium(12.0)).color(FG));
                ui.label(egui::RichText::new(format!("{} › column {}", show.layers[at.0].name, at.1 + 1)).font(body(11.0)).color(MUTE));
                ui.add(egui::Label::new(egui::RichText::new(chain(&clip)).font(body(11.0)).color(MUTE)).truncate());
            });
        });
        ui.label(egui::RichText::new("Same look as a patch: its generator, then its effects as nodes. Mappings follow.").color(DIM));
        let mut converting = None;
        ui.horizontal(|ui| {
            if Button::new(&format!("Convert {}", clip.title())).default().show(ui).clicked() {
                converting = Some(at);
            }
            let mut other = None;
            picker_sized(ui, "", "Other clip", Vec2::new(110.0, ROW), true, |ui| other = self.other_clips(ui, show, at));
            converting = converting.or(other);
        });
        if let Some(at) = converting {
            let empty = self.patch_at;
            if self.convert_clip(show, at, false) && empty != at && patch_at(show, empty).is_some_and(|patch| graph::empty(patch)) {
                crate::clips::clear(show, empty);
            }
        }
    }

    /// Other clip's list: the deck's clips by layer, each with its picture and chain; those that can't
    /// be converted dimmed, a tag saying why. Returns the one clicked.
    fn other_clips(&self, ui: &mut Ui, show: &Show, suggested: Slot) -> Option<Slot> {
        ui.set_min_width(360.0);
        let mut picked = None;
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (l, layer) in show.layers.iter().enumerate() {
                let slots: Vec<(usize, &Clip)> = (layer.clips.iter().enumerate())
                    .filter(|(c, _)| (l, *c) != self.patch_at)
                    .filter_map(|(c, clip)| Some((c, clip.as_ref()?)))
                    .collect();
                if slots.is_empty() {
                    continue;
                }
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 0)).show(ui, |ui| {
                    group_heading(ui, &layer.name, &slots.len().to_string());
                });
                for (c, clip) in slots {
                    let at = (l, c);
                    let why_not = why_not_convert(clip);
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                    let painter = ui.painter_at(rect);
                    if at == suggested {
                        picked_row(&painter, rect);
                    } else if response.hovered() && why_not.is_none() {
                        painter.rect_filled(rect, 0.0, RAISED);
                    }
                    let fade = |colour: Color32| if why_not.is_some() { colour.gamma_multiply(0.4) } else { colour };
                    let picture = Rect::from_min_size(rect.left_center() + Vec2::new(8.0, -18.0), Vec2::new(64.0, 36.0));
                    thumbnail(ui, picture, self.picture(ui, at, picture), fade(Color32::WHITE));
                    let text_left = picture.right() + 10.0;
                    let text_width = rect.right() - 70.0 - text_left;
                    let line = |y: f32, text: String, font: egui::FontId, colour: Color32| {
                        let mut job = egui::text::LayoutJob::simple_singleline(text, font, colour);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(text_width);
                        painter.galley(Pos2::new(text_left, rect.top() + y), painter.layout_job(job), colour);
                    };
                    line(7.0, clip.title().to_string(), medium(12.0), fade(FG));
                    line(24.0, why_not.map_or_else(|| chain(clip), str::to_string), body(11.0), fade(MUTE));
                    let right = rect.right_center() - Vec2::new(10.0, 0.0);
                    if let Some(reason) = why_not.map(|_| tag_for(clip)) {
                        tag(&painter, right, Align2::RIGHT_CENTER, reason);
                    } else if layer.playing == Some(c) {
                        tag_coloured(&painter, right, Align2::RIGHT_CENTER, "playing", focus());
                    }
                    let name = format!("{} › {}", layer.name, clip.title());
                    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, why_not.is_none(), &name));
                    let response = response.hint_with(ui, || match why_not {
                        Some(why) => Info::new(name.clone(), why),
                        None => Info::new(name.clone(), "Converts this clip instead."),
                    });
                    if response.clicked() && why_not.is_none() {
                        picked = Some(at);
                        ui.close();
                    }
                }
            }
        });
        picked
    }

    /// The templates in a grid, each playing, with a line on its look under its name.
    fn templates_section(&mut self, ui: &mut Ui, show: &mut Show) {
        // the user's own are copied (few, and `self` is edited while they draw); the built-ins only lent
        let mine = self.templates.clone();
        let all: Vec<(&str, &str, &Patch)> = engine::templates()
            .iter()
            .map(|(name, look, patch)| (*name, *look, patch))
            .chain(mine.iter().map(|(name, patch)| (name.as_str(), "your template", patch)))
            .collect();
        group_heading(ui, "Templates", &all.len().to_string());
        let width = ui.available_width();
        let per_row = ((width + 4.0) / 154.0).floor().clamp(3.0, 7.0);
        let tile = ((width - 4.0 * (per_row - 1.0)) / per_row).floor();
        let picture_height = (tile * 9.0 / 16.0).round();
        let mut chosen = None;
        let (mut rename, mut delete) = (None, None);
        let built_in = all.len() - self.templates.len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for (index, (name, chain, patch)) in all.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(Vec2::new(tile, picture_height + 44.0), Sense::click());
                ui.painter().rect_filled(rect, 0.0, if response.hovered() { CONTROL } else { PANEL });
                let picture = Rect::from_min_size(rect.min, Vec2::new(rect.width(), picture_height));
                let clip = || Clip { patch: Some((*patch).clone()), ..Clip::new("Patch") };
                tile_picture(ui, picture, self.start_picture(ui, TEMPLATE_PICTURES + index, clip, picture));
                let text = Rect::from_min_max(Pos2::new(rect.left() + 7.0, picture.bottom() + 6.0), rect.right_bottom() - Vec2::splat(7.0));
                let painter = ui.painter_at(rect);
                let renaming = self.template_renaming.as_mut().filter(|(at, _)| index >= built_in && *at == index - built_in);
                if let Some((_, typed)) = renaming {
                    let field_rect = Rect::from_min_size(text.min - Vec2::new(3.0, 2.0), Vec2::new(text.width() + 6.0, 20.0));
                    let field = ui.put(field_rect, egui::TextEdit::singleline(typed).margin(egui::Margin::symmetric(4, 2)));
                    if !field.has_focus() && !field.lost_focus() {
                        field.request_focus();
                    }
                    if field.lost_focus() {
                        rename = Some((index - built_in, typed.trim().to_string()));
                    }
                } else {
                    one_line(&painter, text.min, text.width(), name, medium(12.0), FG);
                }
                one_line(&painter, text.min + Vec2::new(0.0, 18.0), text.width(), chain, body(11.0), MUTE);
                if index >= built_in {
                    menu::context(&response, |ui| {
                        if menu::item(ui, "Rename", "", "Gives your template another name.") {
                            self.template_renaming = Some((index - built_in, name.to_string()));
                        }
                        if menu::danger(ui, "Delete template", "", "Removes it from *New patch*; patches made from it stay.") {
                            delete = Some(index - built_in);
                        }
                    });
                }
                reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Template {name}")));
                if response
                    .hint_with(ui, || {
                        Info::new(
                            name.to_string(),
                            format!("{}. Loads into this patch; the values worth playing live show in Perform.", info::literal(chain)),
                        )
                    })
                    .clicked()
                {
                    chosen = Some(index);
                }
            }
        });
        if let Some((index, name)) = rename {
            self.template_renaming = None;
            if let Some(template) = self.templates.get_mut(index).filter(|_| !name.is_empty()) {
                template.0 = name;
                let saved = self.save_templates().map(|()| "Template renamed".to_string());
                self.say(saved);
            }
        }
        if let Some(index) = delete.filter(|index| *index < self.templates.len()) {
            let (name, _) = self.templates.remove(index);
            let saved = self.save_templates().map(|()| format!("Deleted the template {name}"));
            self.say(saved);
        }
        if let Some(index) = chosen
            && let Some(patch) = patch_at(show, self.patch_at)
        {
            *patch = all[index].2.clone();
            self.fit = true;
        }
    }

    /// The generators a patch can hold as code, a folder at a time or found by name; a click or a
    /// drop opens one.
    fn generators_section(&mut self, ui: &mut Ui, show: &mut Show) {
        let folders: Vec<(&str, Vec<&'static str>)> = crate::view::SOURCE_FOLDERS
            .iter()
            .map(|(folder, _, names)| (*folder, names.iter().copied().filter(|name| engine::generator_as_shader(name).is_some()).collect()))
            .filter(|(_, names): &(&str, Vec<&str>)| !names.is_empty())
            .collect();
        let count: usize = folders.iter().map(|(_, names)| names.len()).sum();
        // page state that is no show data: kept in egui's memory
        let (find_id, folder_id) = (Id::unique("start generators find"), Id::unique("start generators folder"));
        let mut find = ui.data(|data| data.get_temp::<String>(find_id)).unwrap_or_default();
        let mut folder = ui.data(|data| data.get_temp::<usize>(folder_id)).unwrap_or(0).min(folders.len().saturating_sub(1));
        ui.horizontal(|ui| {
            let heading = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width() - 240.0, ROW));
            ui.scope_builder(egui::UiBuilder::new().max_rect(heading), |ui| group_heading(ui, "Generators", &count.to_string()));
            ui.add_space((ui.available_width() - 240.0).max(0.0));
            search_field(ui, &mut find, Id::unique("start generators field"), "Search", "", Vec2::new(240.0, ROW))
                .hint(ui, "patch-find-generator");
        });
        let found: Vec<&'static str> = if find.trim().is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for (index, (name, names)) in folders.iter().enumerate() {
                    let size = Vec2::new(ui.painter().layout_no_wrap(name.to_string(), body(12.0), DIM).size().x + 20.0, ROW);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    let picked = index == folder;
                    if picked {
                        picked_tab(ui.painter(), rect);
                    } else {
                        ui.painter().rect_filled(rect, 0.0, if response.hovered() { RAISED } else { CONTROL });
                    }
                    let colour = if picked || response.hovered() { FG } else { DIM };
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, *name, body(12.0), colour);
                    reachable(ui, &response, || WidgetInfo::selected(Role::Tab, true, picked, *name));
                    if response.hint_with(ui, || Info::new(*name, format!("{} generators.", names.len()))).clicked() {
                        folder = index;
                    }
                }
            });
            folders.get(folder).map(|(_, names)| names.clone()).unwrap_or_default()
        } else {
            let all = folders.iter().flat_map(|(folder, names)| names.iter().map(move |name| (*folder, *name)));
            all.filter(|(folder, name)| crate::widgets::fuzzy(&find, name, folder)).map(|(_, name)| name).take(MOST_FOUND).collect()
        };
        if found.is_empty() {
            crate::widgets::nothing_matches(ui, &find, None);
        }
        ui.data_mut(|data| {
            data.insert_temp(find_id, find);
            data.insert_temp(folder_id, folder);
        });
        if found.is_empty() {
            return;
        }
        let width = ui.available_width();
        let per_row = ((width + 4.0) / 124.0).floor().clamp(5.0, 10.0);
        let tile = ((width - 4.0 * (per_row - 1.0)) / per_row).floor();
        let picture_height = (tile * 9.0 / 16.0).round();
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for (index, name) in found.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(Vec2::new(tile, picture_height + 22.0), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 0.0, if response.hovered() { CONTROL } else { PANEL });
                let picture = Rect::from_min_size(rect.min, Vec2::new(rect.width(), picture_height));
                tile_picture(ui, picture, self.generator_picture(ui, GENERATOR_PICTURES + index, name, picture));
                let painter = ui.painter_at(rect);
                one_line(&painter, Pos2::new(rect.left() + 7.0, picture.bottom() + 4.0), rect.width() - 14.0, name, body(11.0), DIM);
                // the library's payload, so a drop goes the same way from either
                response.dnd_set_drag_payload(LibraryNode(name));
                reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Generator {name}")));
                let response = response.hint_with(ui, || {
                    Info::new(*name, "Opens a copy as a patch: its code in a Shader node, yours to change. The generator stays as it is.")
                        .key("Click", "Open as patch")
                        .key("Drag", "Drop on the page")
                });
                if response.clicked() {
                    open = Some(*name);
                }
            }
        });
        if let Some(name) = open {
            self.open_generator(show, name);
        }
    }

    /// Generator `name` at its defaults as clip picture `number`.
    fn generator_picture(&self, ui: &Ui, number: usize, name: &str, rect: Rect) -> Option<(egui::TextureId, Rect)> {
        self.start_picture(ui, number, || Clip::new(name), rect)
    }

    /// `clip` as clip picture `number`, moving or still as Settings › Thumbnails says, asked for (and
    /// made) only while on screen.
    fn start_picture(&self, ui: &Ui, number: usize, clip: impl FnOnce() -> Clip, rect: Rect) -> Option<(egui::TextureId, Rect)> {
        if ui.is_rect_visible(rect) {
            let live = match self.prefs.thumbnails {
                crate::files::Thumbnails::Live => true,
                crate::files::Thumbnails::Hover => ui.rect_contains_pointer(rect),
                crate::files::Thumbnails::Still => false,
            };
            let mut wanted = self.wanted.borrow_mut();
            wanted.clips.push((number, clip()));
            if !live {
                wanted.still_clips.push(number);
            }
        }
        self.shown_picture((output::CLIP_SLOT, number))
    }

    /// While a generator is dragged over the page: a dashed edge round it and a card naming what a
    /// drop does; the drop opens it. Quiet on purpose: the page stays readable under a light scrim.
    fn generator_drop(&mut self, ui: &mut Ui, show: &mut Show, area: Rect) {
        let Some(dragged) = egui::DragAndDrop::payload::<LibraryNode>(ui.ctx()) else { return };
        let name = dragged.0;
        if engine::generator_as_shader(name).is_none() || !ui.rect_contains_pointer(area) {
            return;
        }
        if ui.input(|input| input.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ui.ctx());
            self.open_generator(show, name);
            return;
        }
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, SCRIM);
        crate::view::dashed(ui, area.shrink(12.0));
        let card = Rect::from_center_size(area.center(), Vec2::new(440.0, 82.0));
        painter.add(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(128) }.as_shape(card, 0));
        painter.rect_filled(card, 0.0, CONTROL);
        painter.rect_filled(Rect::from_min_size(card.min, Vec2::new(card.width(), 2.0)), 0.0, focus());
        let picture = Rect::from_min_size(card.min + Vec2::new(16.0, 14.0), Vec2::new(96.0, 54.0));
        thumbnail(ui, picture, self.generator_picture(ui, GENERATOR_PICTURES + MOST_FOUND, name, picture), Color32::WHITE);
        let text = Pos2::new(picture.right() + 14.0, picture.top() + 2.0);
        painter.text(text, Align2::LEFT_TOP, format!("Drop to open {name} as a patch"), semibold(13.0), FG);
        let layer = show.layers.get(self.patch_at.0).map_or("", |layer| layer.name.as_str());
        let place = format!("A copy in {layer}, column {}. {name} itself stays as it is.", self.patch_at.1 + 1);
        one_line(&painter, text + Vec2::new(0.0, 22.0), card.right() - 16.0 - text.x, &place, body(12.0), DIM);
        painter.text(text + Vec2::new(0.0, 40.0), Align2::LEFT_TOP, "Esc cancels", body(11.0), MUTE);
    }

    /// Fill the empty patch being edited with generator `name` as code (Open as patch), on its shader node.
    fn open_generator(&mut self, show: &mut Show, name: &str) {
        let Some(patch) = graph::fork(&Clip::new(name)) else { return };
        let shader = patch.nodes.get(1).map(|node| node.id);
        crate::clips::put(show, self.patch_at, Clip { patch: Some(patch), name: Some(name.to_string()), ..Clip::new("Patch") });
        (self.node, self.fit) = (shader, true);
        self.nodes_picked.clear();
        self.say(Ok(format!("Opened {name} as a patch, its code yours to change. ⌘Z in Perform undoes it.")));
    }

    /// Turn the generator clip at `at` into a patch with the same look and move its mappings onto
    /// the patch's parameters. Opens it in the editor, on the source's shader node when `fork` (Open as
    /// patch: the source becomes a copy of its generator's code, `graph::fork`).
    pub fn convert_clip(&mut self, show: &mut Show, at: (usize, usize), fork: bool) -> bool {
        let Some(clip) = crate::clips::clip(show, at).cloned() else { return false };
        let made = if fork { graph::fork(&clip) } else { graph::convert(&clip) };
        let Some(patch) = made else { return false };
        let shader = fork.then(|| patch.nodes[1].id);
        for mapping in &mut self.mappings {
            mapping.target = match mapping.target {
                crate::controls::Target::ClipParam { layer, column, param } if (layer, column) == at => {
                    crate::controls::Target::PatchParam { layer, column, index: graph::converted_index(&clip, None, param) }
                }
                crate::controls::Target::ClipEffect { layer, column, effect, param } if (layer, column) == at => {
                    crate::controls::Target::PatchParam { layer, column, index: graph::converted_index(&clip, Some(effect), param) }
                }
                other => other,
            };
        }
        let converted = Clip {
            patch: Some(patch),
            effects: Vec::new(),
            params: Vec::new(),
            name: Some(clip.title().to_string()),
            ..Clip::new("Patch")
        };
        crate::clips::put(show, at, converted);
        (self.patch_at, self.node, self.workspace, self.fit) = (at, shader, crate::Workspace::Patch, true);
        let title = clip.title();
        let done =
            if fork { format!("Opened {title} as a patch, its code yours to change") } else { format!("Converted {title} to a patch") };
        self.say(Ok(format!("{done}. ⌘Z in Perform undoes it.")));
        true
    }
}

type Slot = crate::clips::Slot;

/// Every filled slot of the shown deck, layer by layer.
fn clips_of(show: &Show) -> Vec<Slot> {
    (show.layers.iter().enumerate())
        .flat_map(|(l, layer)| layer.clips.iter().enumerate().filter(|(_, clip)| clip.is_some()).map(move |(c, _)| (l, c)))
        .collect()
}

/// A clip's effects as a chain ("Kaleido → Hue"), or "No effects".
fn chain(clip: &Clip) -> String {
    if clip.effects.is_empty() {
        "No effects".to_string()
    } else {
        clip.effects.iter().map(|effect| effect.kind.as_str()).collect::<Vec<_>>().join(" → ")
    }
}

/// Why `clip` can't become a patch by Convert, or None when it can.
fn why_not_convert(clip: &Clip) -> Option<&'static str> {
    if graph::convert(clip).is_some() {
        None
    } else if clip.patch.is_some() {
        Some("Already a patch")
    } else if clip.video.is_some() {
        Some("A video goes into a patch as a Video node")
    } else if simulates(clip) {
        Some("A simulation plays only as a clip")
    } else {
        Some("Has no generator to convert")
    }
}

/// Its generator keeps a state of its own or steps on its clock, which a patch can't run.
fn simulates(clip: &Clip) -> bool {
    clip.object.is_none() && engine::GENERATORS.iter().any(|def| def.name == clip.generator && (def.steps() || def.simulates()))
}

/// The tag beside a clip Convert can't take.
fn tag_for(clip: &Clip) -> &'static str {
    if clip.patch.is_some() {
        "patch"
    } else if clip.video.is_some() {
        "video"
    } else if simulates(clip) {
        "simulation"
    } else if clip.text.is_some() {
        "text"
    } else if clip.object.is_some() {
        "3D"
    } else {
        "no generator"
    }
}

/// `text` on one line from `at`, cut with "…" at `width`.
fn one_line(painter: &egui::Painter, at: Pos2, width: f32, text: &str, font: egui::FontId, colour: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    painter.galley(at, painter.layout_job(job), colour);
}
