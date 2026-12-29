//! The browser: sources and effects in their folders, search, and dragging them out.

use super::*;

/// A line under a monitor: its name, and a note at the right.
pub(crate) fn caption(ui: &mut Ui, name: &str, colour: Color32, note: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    ui.painter().text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, name, body(11.0), colour);
    let painter = ui.painter().with_clip_rect(rect);
    let note = painter.layout_job(crate::widgets::words_and_numbers(note, 11.0, MUTE));
    painter.galley(Pos2::new(rect.right() - note.size().x, rect.center().y - note.size().y / 2.0), note, MUTE);
}

/// The Info View of a source in the browser: what it shows (its `about`), and for one that hears the
/// music by itself, that it does.
pub(crate) fn source_info(name: &str) -> Info {
    let about = match name {
        "Image" => {
            "A picture from a file, or a folder of pictures stepping on the beat: pick several files to show their folder. \
                    Files dropped onto a slot work too."
        }
        "Countdown" => {
            "A text clip counting down to a time of night, set as *Until* in its inspector. Any text may say \
                        {left}, {time} or {bpm}."
        }
        "Shader" => {
            "Your own WGSL, starting as white rings on the kick. Its uniform lines are sliders in Perform; Edit shader opens the code."
        }
        _ => crate::text_looks::about(name).unwrap_or_else(|| engine::about(name)),
    };
    let body = if about.is_empty() { crate::info::text("gen").body.to_string() } else { about.to_string() };
    let hears = GENERATORS.iter().any(|def| def.name == name && def.hears());
    let body = if hears { format!("{body} Follows the audio input by itself.") } else { body };
    let source = GENERATORS.iter().position(|def| def.name == name);
    Info { source, ..Info::new(name, body).key("Click", "Arm").key("Drag", "Place") }
}

/// A row of the browser: swatch, name, a note at the right. `colour` RED marks a missing file (name and
/// note red), ORANGE something that cannot run here (name MUTE, note orange).
pub(crate) fn browser_row(
    ui: &mut Ui,
    indent: f32,
    name: &str,
    swatch: Color32,
    armed: bool,
    side: &str,
    colour: Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click_and_drag());
    let missing = colour == RED;
    let warned = colour == ORANGE;
    let colour = match (armed, response.hovered()) {
        (true, _) => {
            crate::widgets::picked_row(ui.painter(), rect);
            FG
        }
        (false, true) => {
            ui.painter().rect_filled(rect, 0.0, CONTROL);
            FG
        }
        (false, false) if warned => MUTE,
        (false, false) => colour,
    };
    // the armed row's "armed" tag in the picked colour, a missing file's in red
    let side_colour = if armed {
        focus()
    } else if missing {
        RED
    } else if warned {
        ORANGE
    } else {
        MUTE
    };
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(rect.left() + 10.0 + indent, rect.center().y - 5.5), Vec2::new(18.0, 11.0)),
        0.0,
        swatch,
    );
    let name_ends = match side {
        "" => rect.right() - 10.0,
        side => {
            let tag = Pos2::new(rect.right() - 10.0, rect.center().y);
            crate::widgets::tag_coloured(ui.painter(), tag, Align2::RIGHT_CENTER, side, side_colour).left() - 8.0
        }
    };
    let name_starts = rect.left() + 36.0 + indent;
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), body(12.0), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width((name_ends - name_starts).max(0.0));
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    ui.painter().galley(Pos2::new(name_starts, rect.center().y - galley.size().y / 2.0), galley, colour);
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, armed, name));
    response
}

/// What kind the results under it are (Sources, Effects, Media, Favourites), above their folders:
/// a search lists every tab at once, whichever tab is picked.
pub(crate) fn kind_heading(ui: &mut Ui, kind: &str, count: usize) {
    ui.add_space(4.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, kind));
    let painter = ui.painter();
    painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE_STRONG));
    let galley = painter.layout_job(crate::widgets::caps_job(kind));
    painter.galley(Pos2::new(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, MUTE);
    painter.text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, count.to_string(), mono(TYPE_TAG), MUTE);
}

impl App {
    /// A folder's heading in the browser; true while its rows show. A search opens every folder.
    pub(crate) fn browser_folder(&mut self, ui: &mut Ui, name: &'static str, count: usize, searching: bool) -> bool {
        let frame = ui.ctx().cumulative_frame_nr();
        if let Some((unfold, at)) = self.browser_fold_all
            && at == frame
            && !searching
        {
            if unfold {
                self.browser_folded.remove(name);
            } else {
                self.browser_folded.insert(name);
            }
        }
        let open = searching || !self.browser_folded.contains(name);
        let response = crate::widgets::folder(ui, name, count, open).hint_with(ui, || {
            Info::new(name, "A folder of the browser; a search opens them all.")
                .key("Click", "Fold or unfold")
                .key("⌥-click", "Fold or unfold all")
                .key("Right-click", "Menu")
        });
        let mut all = None;
        if response.clicked() && !searching {
            if ui.input(|input| input.modifiers.alt) {
                all = Some(!open);
            } else if !self.browser_folded.remove(name) {
                self.browser_folded.insert(name);
            }
        }
        if !searching {
            crate::menu::context(&response, |ui| {
                if crate::menu::item(ui, "Fold all", "", "Folds every folder of the browser.") {
                    all = Some(false);
                }
                if crate::menu::item(ui, "Unfold all", "", "Unfolds every folder of the browser.") {
                    all = Some(true);
                }
            });
        }
        if let Some(unfold) = all {
            self.browser_fold_all = Some((unfold, frame + 1));
            ui.ctx().request_repaint();
        }
        open
    }

    /// Sources, effects or the show's media, under a search field.
    pub(crate) fn browser(&mut self, ui: &mut Ui, show: &mut Show) {
        let query = self.browser_find.trim().to_owned();
        // a search looks through every tab at once, by name and folder
        let searching = !query.is_empty();
        let matches = |name: &str, folder: &str| crate::widgets::fuzzy(&query, name, folder);
        let source_rows: Vec<(&str, Color32, Vec<usize>)> = SOURCE_FOLDERS
            .iter()
            .map(|(folder, colour, names)| (*folder, *colour, source_indices(names).filter(|i| matches(source_name(*i), folder)).collect()))
            .collect();
        let effect_rows: Vec<(&str, Color32, Vec<&str>)> = EFFECT_FOLDERS
            .iter()
            .map(|(folder, colour, names)| (*folder, *colour, names.iter().copied().filter(|name| matches(name, folder)).collect()))
            .collect();
        let mut shapes: Vec<engine::ShapeKind> = engine::ShapeKind::ALL.into_iter().filter(|kind| matches(kind.name(), "Shape")).collect();
        shapes.sort_by_key(|kind| kind.name().to_lowercase());
        let found = engine::ffgl::found();
        let plugin_rows: Vec<&engine::ffgl::Found> =
            crate::plugins::effects(&found).filter(|found| matches(&crate::plugins::name(found), PLUGIN_FOLDER)).collect();
        let plugin_sources: Vec<&engine::ffgl::Found> =
            crate::plugins::sources(&found).filter(|found| matches(&crate::plugins::name(found), PLUGIN_SOURCES)).collect();
        let sources = source_rows.iter().map(|(_, _, inside)| inside.len()).sum::<usize>() + plugin_sources.len();
        let effects = effect_rows.iter().map(|(_, _, inside)| inside.len()).sum::<usize>() + shapes.len() + plugin_rows.len();
        // only for the Media tab or a search, and from the disk once a second at most: this runs every
        // frame, and a slow stick or network drive would otherwise stall the window that applies the inputs
        let all_files = if self.browser_tab == 2 || searching { self.media_listed(show) } else { Vec::new() };
        let file_name = |path: &str| std::path::Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned());
        let mut files: Vec<&crate::media::Media> = all_files.iter().filter(|media| matches(&media.path, "Media")).collect();
        files.sort_by_cached_key(|media| file_name(&media.path).to_lowercase());
        // favourites are found by everything in them, and listed after everything else
        let liked = if searching { self.favourites_found(&query) } else { Vec::new() };
        let filed = if searching { self.folder_items_found(&query) } else { Vec::new() };
        let count = if searching {
            sources + effects + files.len() + liked.len() + filed.len()
        } else {
            let yours = self.folders.iter().map(|folder| folder.items.len()).sum::<usize>() + self.favourites.len();
            [sources, effects, files.len(), yours][self.browser_tab.min(3)]
        };
        // a row dragged out of a folder is let go of once nothing is dragged
        if egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_none() {
            self.folder_dragged = None;
        }
        // Media has no folders, and a search opens them all: there the strip says how many instead
        let folds = self.browser_tab != 2 && !searching;
        let bar = strip(ui, "Browser", &if folds { String::new() } else { count.to_string() });
        if folds {
            let mut bar = ui.new_child(
                egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(4.0, 4.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            bar.spacing_mut().item_spacing.x = 0.0;
            let frame = bar.ctx().cumulative_frame_nr();
            // right to left: Unfold all ends the strip
            for (label, unfold, text) in [("Unfold all", true, "more-unfold-all"), ("Fold all", false, "more-fold-all")] {
                let response = Button::new(label).quiet().height(16.0).show(&mut bar);
                // the folders are drawn below, later in this same frame
                if response.hint(&bar, text).clicked() {
                    self.browser_fold_all = Some((unfold, frame));
                }
            }
        }
        egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 8, bottom: 6 }).show(ui, |ui| {
            let width = ui.available_width();
            let search =
                crate::widgets::search_field(ui, &mut self.browser_find, Id::unique(BROWSER_FIND), "Search", "/", Vec2::new(width, ROW));
            search.hint(ui, "more-search");
            self.browser_find.retain(|c| c != '/');
            ui.add_space(2.0);
            let before = ui.cursor().min;
            if let Some(tab) = segmented(ui, &["Sources", "Effects", "Media", "Yours"], self.browser_tab, Some(width)) {
                self.browser_tab = tab;
            }
            info::over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), || info::text("browsertabs"));
            // something held over the Yours tab opens it, so a source, effect or file can be dropped on a folder
            let yours = Rect::from_min_size(before + Vec2::new(width * 0.75, 0.0), Vec2::new(width * 0.25, ROW));
            let held = egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_some_and(|drag| crate::folders::fileable(&drag));
            if held && ui.ctx().pointer_hover_pos().is_some_and(|pointer| yours.contains(pointer)) {
                self.browser_tab = 3;
            }
        });
        let list = ui.available_rect_before_wrap();
        let mut add_files = false;
        let mut forget = None;
        let mut make_loop: Option<std::path::PathBuf> = None;
        egui::ScrollArea::vertical().id_salt("browser").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if searching && count == 0 {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 10))
                    .show(ui, |ui| crate::widgets::nothing_matches(ui, &query, None));
            }
            let mut objects: Vec<&engine::Object> = show.objects.iter().filter(|object| matches(&object.name, "3D")).collect();
            objects.sort_by_cached_key(|object| object.name.to_lowercase());
            let tab = self.browser_tab.min(3);
            let kinds: Vec<usize> = std::iter::once(tab).chain((0..4).filter(|kind| searching && *kind != tab)).collect();
            for kind in kinds {
                match kind {
                    0 => {
                        if searching && sources + objects.len() > 0 {
                            kind_heading(ui, "Sources", sources + objects.len());
                        }
                        for (folder, colour, inside) in &source_rows {
                            if inside.is_empty() || !self.browser_folder(ui, folder, inside.len(), searching) {
                                continue;
                            }
                            for &index in inside {
                                let armed = index == self.armed;
                                let name = source_name(index);
                                let side = if armed { "armed" } else { "" };
                                let response = browser_row(ui, IN_FOLDER, name, colour.gamma_multiply(0.8), armed, side, DIM);
                                response.dnd_set_drag_payload(Drag::Source(index));
                                if response.hint_with(ui, || source_info(name)).clicked() {
                                    self.armed = index;
                                }
                            }
                        }
                        // the show's 3D sources (the 3D tab makes them), after the built-in sources
                        if !objects.is_empty() && self.browser_folder(ui, "3D", objects.len(), searching) {
                            for object in &objects {
                                let response = browser_row(ui, IN_FOLDER, &object.name, GEN.gamma_multiply(0.8), false, "3D", DIM);
                                response.dnd_set_drag_payload(Drag::Object(object.id));
                                if response
                                    .hint_with(ui, || {
                                        let info = Info::new(
                                            &object.name,
                                            "A 3D source of this show, made in the 3D tab. Every clip playing it follows an edit there.",
                                        )
                                        .key("Drag", "Place")
                                        .key("Double-click", "Edit in 3D");
                                        // its live picture, drawn like a hovered favourite's
                                        Info { look: Some(engine::Clip::of_object(object)), ..info }
                                    })
                                    .double_clicked()
                                {
                                    (self.three.picked, self.workspace) = (Some(object.id), crate::Workspace::ThreeD);
                                }
                            }
                        }
                        // drag only: `armed` names a built-in source by an index that must stay put
                        if !plugin_sources.is_empty() && self.browser_folder(ui, PLUGIN_SOURCES, plugin_sources.len(), searching) {
                            for found in &plugin_sources {
                                let Ok(info) = &found.info else { continue };
                                let name = crate::plugins::name(found);
                                let (side, about) = if engine::ffgl::is_scene(&found.path) {
                                    ("three.js", "A three.js scene from a file, played like a built-in source.")
                                } else {
                                    ("ffgl", "An FFGL source from a plugin folder, played like a built-in source.")
                                };
                                let response = browser_row(ui, IN_FOLDER, &name, GEN.gamma_multiply(0.8), false, side, DIM);
                                response.dnd_set_drag_payload(Drag::PluginSource(engine::ffgl::kind(&info.name, &found.file())));
                                response.hint_with(ui, || Info::new(&name, about).key("Drag", "Place"));
                            }
                        }
                    }
                    1 => {
                        if searching && effects > 0 {
                            kind_heading(ui, "Effects", effects);
                        }
                        for (folder, colour, inside) in &effect_rows {
                            if inside.is_empty() || !self.browser_folder(ui, folder, inside.len(), searching) {
                                continue;
                            }
                            for &name in inside {
                                let response = browser_row(ui, IN_FOLDER, name, colour.gamma_multiply(0.8), false, "", DIM);
                                response.dnd_set_drag_payload(Drag::Effect(name.to_string()));
                                let response = response.hint_with(ui, || {
                                    let about = engine::about(name);
                                    Info::new(
                                        name,
                                        if about.is_empty() {
                                            "An effect for a clip or a layer; on an empty slot it makes an effect clip."
                                        } else {
                                            about
                                        },
                                    )
                                    .key("Drag", "Add")
                                    .key("Click", "Add to picked clip")
                                });
                                if response.clicked() {
                                    self.add_to_picked_clip(&mut show.layers, name);
                                }
                            }
                        }
                        if !plugin_rows.is_empty() && self.browser_folder(ui, PLUGIN_FOLDER, plugin_rows.len(), searching) {
                            for found in &plugin_rows {
                                self.plugin_row(ui, &mut show.layers, found);
                            }
                        }
                        if !shapes.is_empty() && self.browser_folder(ui, "Shape", shapes.len(), searching) {
                            for &kind in &shapes {
                                let response = browser_row(ui, IN_FOLDER, kind.name(), focus(), false, "slices", DIM);
                                response.dnd_set_drag_payload(Drag::Shape(kind));
                                response.hint_with(ui, || {
                                    Info::new(
                                        kind.name(),
                                        "Lights the output's slices in turn while its clip plays (*Strobe*: all at once). Only the \
                                 outputs show it, not *Program*.",
                                    )
                                    .key("Drag", "Make a shape clip")
                                });
                            }
                        }
                    }
                    // the tab itself is drawn after the loop: its Favourites need the show to change
                    3 if searching => self.browser_yours_found(ui, show, &filed),
                    3 => {}
                    _ => {
                        // the Media tab lists files bare; a search puts them under their kind's heading
                        if searching && !files.is_empty() {
                            kind_heading(ui, "Media", files.len());
                        }
                        for media in &files {
                            let name = file_name(&media.path);
                            let side = if media.missing {
                                "missing"
                            } else if media.users.is_empty() {
                                "unused"
                            } else {
                                ""
                            };
                            let response = browser_row(
                                ui,
                                0.0,
                                &name,
                                if media.missing { RED } else { FAINT },
                                false,
                                side,
                                if media.missing { RED } else { DIM },
                            );
                            response.dnd_set_drag_payload(Drag::Media(media.path.clone()));
                            let path = media.path.clone();
                            let added = show.media.contains(&media.path);
                            response.context_menu(|ui| {
                                if !media.missing && !engine::is_still(&media.path) {
                                    let body = "Saves the longest clean loop of this video beside it, in Capture's format.";
                                    if menu::item(ui, "Make a loop", "", body) {
                                        make_loop = Some(std::path::PathBuf::from(&media.path));
                                    }
                                }
                                let body = "Takes the file off this list; the file itself stays on the disk.";
                                if added && media.users.is_empty() {
                                    if menu::danger(ui, "Remove from Media", "", body) {
                                        forget = Some(media.path.clone());
                                    }
                                } else {
                                    menu::disabled(
                                        ui,
                                        "Remove from Media",
                                        "",
                                        if media.users.is_empty() {
                                            "It is in the show’s media folder, so it is always listed."
                                        } else {
                                            "A clip plays this file."
                                        },
                                    );
                                }
                            });
                            response.hint_with(ui, || {
                                Info::new(name.clone(), crate::info::literal(&path)).key("Drag", "Place").key("Right-click", "Menu")
                            });
                        }
                    }
                }
            }
            if self.browser_tab == 2 {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 10)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if all_files.is_empty() {
                        ui.label(egui::RichText::new("Drop video files here").font(body(12.0)).color(FG));
                        crate::widgets::note(ui, "They are kept with the show. Drag one onto a slot to play it.");
                    }
                    add_files = Button::new("Add files…").show(ui).hint(ui, "more-add-files").clicked();
                });
            }
            if searching {
                self.browser_favourites(ui, show, Some(&liked));
            } else if self.browser_tab == 3 {
                self.browser_yours(ui, show);
            }
        });
        // a file dragged in from the desktop: everywhere but a slot it lands in Media
        if ui.input(|input| !input.raw.hovered_files.is_empty()) {
            ui.painter().rect_filled(list, 0.0, focus_band());
            dashed(ui, list.shrink(1.0));
            let at = Pos2::new(list.center().x, list.bottom() - 24.0);
            let galley = ui.painter().layout_no_wrap("Drop to add to Media".into(), body(12.0), FG);
            ui.painter().rect_filled(Rect::from_center_size(at, galley.size() + Vec2::new(20.0, 10.0)), 0.0, GROUND);
            ui.painter().galley(at - galley.size() / 2.0, galley, FG);
        }
        if let Some(video) = make_loop {
            self.make_loop(video);
        }
        if let Some(path) = forget {
            show.media.retain(|kept| *kept != path);
        }
        if add_files
            && let Some(paths) = rfd::FileDialog::new()
                .add_filter("Video or image", &[&crate::clips::VIDEO_EXTENSIONS[..], &["png", "jpg", "jpeg"]].concat())
                .pick_files()
        {
            self.add_media(&paths, show);
        }
    }

    /// The effect `kind` (a built-in's name or `ffgl::kind`) at the end of the picked clip's chain.
    fn add_to_picked_clip(&mut self, layers: &mut [engine::Layer], kind: &str) {
        match self.clip_picked.and_then(|at| layers.get_mut(at.0)?.clips.get_mut(at.1)?.as_mut()) {
            Some(clip) => add_effect(&mut clip.effects, kind),
            None => self.refuse(super::slots::PICK_FIRST),
        }
    }

    /// One plugin of the browser's FFGL folder: an effect to drag or click in like a built-in one, or,
    /// when it cannot run here, its name dimmed with why (user, 2026-12-04: listed, never hidden).
    fn plugin_row(&mut self, ui: &mut Ui, layers: &mut [engine::Layer], found: &engine::ffgl::Found) {
        let name = crate::plugins::name(found);
        match &found.info {
            Ok(info) => {
                let kind = engine::ffgl::kind(&info.name, &found.file());
                let response = browser_row(ui, IN_FOLDER, &name, FX.gamma_multiply(0.8), false, "ffgl", DIM);
                response.dnd_set_drag_payload(Drag::Effect(kind.clone()));
                let response = response.hint_with(ui, || {
                    Info::new(&name, "An FFGL plugin from a plugin folder, used like a built-in effect.")
                        .key("Drag", "Add")
                        .key("Click", "Add to picked clip")
                });
                if response.clicked() {
                    self.add_to_picked_clip(layers, &kind);
                }
            }
            Err(why) => {
                let response = browser_row(ui, IN_FOLDER, &name, FAINT, false, crate::plugins::tag(why), ORANGE);
                response.hint_with(ui, || Info::new(&name, format!("{why}. File: {}", found.file())));
            }
        }
    }
}

/// The browser's folder of FFGL plugins, after the built-in effects' folders.
const PLUGIN_FOLDER: &str = "FFGL plugins";
/// Its folder of FFGL sources and three.js scenes, after the 3D sources; a name of its own, as folders fold by name.
const PLUGIN_SOURCES: &str = "Plugin sources";
