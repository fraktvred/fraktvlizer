//! The left column of the 3D tab (board B): New and Import…, the show's 3D sources, where the picked one plays; importing models.

use super::*;

/// New's panel: four 76-point tiles a row and the margins.
pub(super) const NEW_WIDTH: f32 = 332.0;

/// New's groups of shape tiles, in the board's order: heading, names, what a new one draws, its Info text.
type NewGroup = (&'static str, Vec<&'static str>, fn(&str) -> engine::Body, fn(&str) -> &'static str);

fn new_groups() -> [NewGroup; 5] {
    fn about(defs: &'static [engine::SourceDef], name: &str) -> &'static str {
        defs.iter().find(|def| def.name == name).map_or("", |def| def.about)
    }
    [
        ("Common shapes", engine::SHAPES.to_vec(), |name| engine::Body::Shape(name.into()), |_| "A new 3D source of this shape."),
        (
            "Objects",
            engine::BUNDLED.iter().map(|model| model.name).collect(),
            |name| engine::Body::Model(name.into()),
            |name| engine::BUNDLED.iter().find(|model| model.name == name).map_or("", |model| model.about),
        ),
        (
            "Abstract shapes",
            engine::CRAZY.iter().map(|def| def.name).collect(),
            |name| engine::Body::Crazy { name: name.into(), shape: engine::Param::new(0.5) },
            |name| about(&engine::CRAZY, name),
        ),
        (
            "Generative",
            engine::GENERATIVE.iter().map(|def| def.name).collect(),
            // `Object::generative`'s values, without taking an id every frame
            |name| engine::Body::Generative { name: name.into(), seed: 0.5, density: 0.5, swirl: 0.5, drift: engine::Param::new(0.3) },
            |name| about(&engine::GENERATIVE, name),
        ),
        (
            "Live",
            vec!["Depth camera"],
            |_| engine::Body::DepthCamera,
            |_| "What an Azure Kinect sees, made into a surface each frame, for every preset to play on. Needs one on USB 3.",
        ),
    ]
}

/// The shape `shape` drawing `body` as New's tile `index` shows it: larger than a new one and turned a
/// little, so it reads as a solid, under an id of its own (`VIEWED - 200` down) that no show has.
fn shown_shape(shape: &str, body: engine::Body, index: usize) -> Object {
    let mut placement: Vec<engine::Param> = engine::PLACEMENT.iter().map(|(_, default)| engine::Param::new(*default)).collect();
    (placement[0].value, placement[4].value, placement[5].value) = (0.75, 0.56, 0.45);
    Object {
        id: VIEWED - 200 - index as u32,
        name: shape.into(),
        body,
        placement,
        children: Vec::new(),
        shown: Vec::new(),
        subdivision: 0.0,
        // as a new one: a model's own colours show
        texture: engine::Param::new(1.0),
        device: None,
        people: engine::Param::new(0.0),
        own_pivot: false,
    }
}

impl App {
    /// The left column (board B): New and Import…, every 3D source of the show, then where the
    /// picked one plays and Add to layer.
    pub(super) fn three_sources(&mut self, ui: &mut Ui, show: &mut Show) {
        strip(ui, "3D sources", &show.objects.len().to_string());
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let half = (ui.available_width() - 4.0) / 2.0;
                let new = Button::new("New").width(half).show(ui);
                crate::icons::chevron(ui.painter(), new.rect.right() - 8.0, new.rect.center().y, MUTE);
                let new = new.hint(ui, "3d-new");
                let import = Button::new("Import…").width(half).show(ui).hint(ui, "3d-import");
                if import.clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("3D file", &["glb", "gltf", "obj", "fbx"]).pick_file()
                {
                    self.import_model(&path, show, None);
                }
                egui::Popup::menu(&new).width(NEW_WIDTH).show(|ui| self.new_panel(ui, show));
            });
        });
        let mut act: Option<(u32, &'static str)> = None;
        let mut add_to: Option<(u32, usize)> = None;
        let layers: Vec<String> = show.layers.iter().map(|layer| layer.name.clone()).collect();
        egui::ScrollArea::vertical().id_salt("3d sources").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if show.objects.is_empty() {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 10)).show(ui, |ui| {
                    note(ui, "No 3D sources yet.");
                });
            }
            for (index, object) in show.objects.iter().enumerate() {
                let picked = self.three.picked == Some(object.id);
                let bones = self.model(object).is_some_and(|info| info.bones);
                let users = show.object_users(object.id);
                let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click_and_drag());
                let painter = ui.painter();
                if picked {
                    crate::widgets::picked_row(painter, rect);
                } else if response.hovered() {
                    painter.rect_filled(rect, 0.0, CONTROL);
                }
                // a 48 × 27 well with a picture of the object (its kind until one is drawn), a red "?" when its file is gone
                let gone = object.path().is_some_and(|path| self.three.disk.gone.contains(path));
                let well = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.center().y - 13.5), Vec2::new(48.0, 27.0));
                painter.rect_filled(well, 0.0, WELL);
                let picture = if gone { None } else { self.clip_picture(ui, SOURCES + index, Clip::of_object(object), None, rect) };
                let painter = ui.painter();
                if gone {
                    painter.text(well.center(), Align2::CENTER_CENTER, "?", body(11.0), RED);
                } else if picture.is_some() {
                    crate::widgets::thumbnail(ui, well, picture, Color32::WHITE);
                } else {
                    let icon = kind_icon(object);
                    let size = if icon == crate::icons::Icon::Logo { 18.0 } else { 14.0 };
                    icon.paint(painter, Rect::from_center_size(well.center(), Vec2::splat(size)), FG);
                }
                let words = Rect::from_min_max(Pos2::new(well.right() + 8.0, rect.top()), Pos2::new(rect.right() - 28.0, rect.bottom()));
                let clipped = painter.with_clip_rect(words);
                let name_colour = if gone { RED } else { FG };
                let renaming = self.renaming.as_ref().is_some_and(|(what, _)| *what == crate::view::Rename::Object(object.id));
                if !renaming {
                    clipped.text(Pos2::new(words.left(), rect.top() + 13.0), Align2::LEFT_CENTER, &object.name, medium(12.0), name_colour);
                }
                let under = if gone { format!("{} is missing", kind(object)) } else { kind(object) };
                let under_colour = if gone {
                    RED
                } else if picked {
                    FG
                } else {
                    MUTE
                };
                clipped.text(Pos2::new(words.left(), rect.top() + 27.0), Align2::LEFT_CENTER, &under, body(11.0), under_colour);
                if users > 0 {
                    let count = if picked { FG } else { MUTE };
                    painter.text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, users.to_string(), mono(11.0), count);
                }
                if renaming {
                    // in place of the name, at the house rename's size (`rename_field`); its text lines up with the name's
                    let field =
                        Rect::from_min_max(Pos2::new(words.left() - 3.0, rect.top() + 5.0), Pos2::new(words.right(), rect.top() + 21.0));
                    self.rename_field(&mut ui.new_child(egui::UiBuilder::new().max_rect(field)), field.width());
                }
                crate::widgets::reachable(ui, &response, || egui::WidgetInfo::selected(egui::Role::Button, true, picked, &object.name));
                response.dnd_set_drag_payload(crate::view::Drag::Object(object.id));
                let response = response.hint_with(ui, || {
                    let still = if bones { " Imported as a still pose: its bones' animation is not played yet." } else { "" };
                    Info::new(&object.name, format!("{}. Clips playing it: {users}. Every clip follows an edit.{still}", kind(object)))
                        .key("Click", "Pick")
                        .key("Double-click", "Rename")
                        .key("Drag", "Onto a slot in Perform")
                        .key("Right-click", "Menu")
                });
                if response.clicked() {
                    self.three.picked = Some(object.id);
                }
                if response.double_clicked() {
                    act = Some((object.id, "rename"));
                }
                menu::context(&response, |ui| {
                    menu::submenu(ui, "Add to layer", "Puts a clip of it in the first empty slot of a layer, and plays it.", |ui| {
                        for (index, name) in layers.iter().enumerate() {
                            if menu::item(ui, name, "", "Puts a clip of it in this layer's first empty slot.") {
                                add_to = Some((object.id, index));
                            }
                        }
                    });
                    menu::separator(ui);
                    if menu::item(ui, "Rename", "↵", "Its clips are called by its name.") {
                        act = Some((object.id, "rename"));
                    }
                    if menu::item(ui, "Duplicate", "⌘D", "A copy of its own: editing it changes nothing else.") {
                        act = Some((object.id, "duplicate"));
                    }
                    if object.path().is_some() {
                        // a text's font file is replaced in its Font picker
                        let replaceable = matches!(object.body, engine::Body::File(_) | engine::Body::Svg { .. });
                        if replaceable && menu::item(ui, "Replace file…", "", "Another file in its place; its presets and clips stay.") {
                            act = Some((object.id, "replace"));
                        }
                        if menu::item(ui, "Show file in folder", "", "Opens the folder its file is in.") {
                            act = Some((object.id, "reveal"));
                        }
                    }
                    menu::separator(ui);
                    if menu::danger(ui, "Delete", "⌫", "Clips playing it are emptied; ⌘Z brings both back.") {
                        act = Some((object.id, "delete"));
                    }
                });
            }
            if let Some(object) = self.three.picked.and_then(|id| show.object(id)) {
                let id = object.id;
                let slots = playing(show, id);
                ui.add_space(8.0);
                let header = strip(ui, &format!("{} plays on", object.name), &slots.len().to_string());
                ui.painter().hline(header.x_range(), header.top() + 0.5, Stroke::new(1.0, LINE));
                ui.add_space(4.0);
                for (deck, layer, column) in &slots {
                    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
                    let painter = ui.painter();
                    let name = show.layers.get(*layer).map_or_else(|| format!("Layer {}", layer + 1), |layer| layer.name.clone());
                    painter.text(row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, body(12.0), DIM);
                    // another deck's slot names its deck, so the count matches the source's badge
                    let at = match deck.and_then(|deck| show.decks.get(deck)) {
                        Some(deck) => format!("{} › column {}", deck.name, column + 1),
                        None => format!("column {}", column + 1),
                    };
                    painter.text(row.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, at, mono(11.0), MUTE);
                }
                egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 }).show(ui, |ui| {
                    if slots.is_empty() {
                        note(ui, "No clip plays it yet.");
                        ui.add_space(4.0);
                    }
                    let button = Button::new("Add to layer").width(ui.available_width()).show(ui);
                    crate::icons::chevron(ui.painter(), button.rect.right() - 8.0, button.rect.center().y, MUTE);
                    let button = button.hint(ui, "3d-add-to-layer");
                    egui::Popup::menu(&button).width(button.rect.width().max(menu::WIDTH)).show(|ui| {
                        if layers.is_empty() {
                            menu::disabled(ui, "No layers", "", "Add a layer first, in Perform.");
                        }
                        for (index, name) in layers.iter().enumerate() {
                            if menu::item(ui, name, "", "Puts a clip of it in this layer's first empty slot.") {
                                add_to = Some((id, index));
                            }
                        }
                    });
                });
            }
        });
        if let Some((id, layer)) = add_to {
            self.three.layer = layer;
            act = Some((id, "add"));
        }
        if let Some((id, what)) = act {
            self.three_act(show, id, what);
        }
    }

    /// New's panel (board "Templates"): Write (3D text, Extrude an SVG…), then the common shapes
    /// as live tiles, four a row, then the crazy shapes and Generative the same way (`new_groups`).
    pub(super) fn new_panel(&mut self, ui: &mut Ui, show: &mut Show) {
        ui.set_min_width(NEW_WIDTH - 16.0);
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let mut made: Option<(Object, String)> = None;
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            let width = ui.available_width();
            ui.label(group_label("Write"));
            let write = |ui: &mut Ui, icon: crate::icons::Icon, label: &str, side: &str| {
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
                let hot = response.hovered() || response.has_focus();
                let painter = ui.painter();
                painter.rect_filled(rect, 0.0, if hot { RAISED } else { CONTROL });
                let colour = if hot { FG } else { DIM };
                let icon_size = if icon == crate::icons::Icon::Logo { 13.0 } else { 12.0 };
                icon.paint(painter, Rect::from_center_size(rect.left_center() + Vec2::new(16.0, 0.0), Vec2::splat(icon_size)), colour);
                painter.text(rect.left_center() + Vec2::new(28.0, 0.0), Align2::LEFT_CENTER, label, body(12.0), colour);
                painter.text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, side, body(11.0), MUTE);
                crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                response
            };
            let text = write(ui, crate::icons::Icon::Text, "3D text", "your words, any font").hint(ui, "3d-text");
            if text.clicked() {
                made = Some((Object::text("FRAKTVRED"), "Added 3D text: type your words on the right. ⌘Z undoes.".into()));
            }
            let svg = write(ui, crate::icons::Icon::Logo, "Extrude an SVG…", "logos").hint(ui, "3d-svg");
            if svg.clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_file()
            {
                let object = Object::svg(&path.to_string_lossy());
                let said = format!("Extruded {} as one solid. ⌘Z undoes.", object.name);
                made = Some((object, said));
            }
            let logo = write(ui, crate::icons::Icon::Logo, engine::LOGO, "comes with the app").hint(ui, "3d-logo");
            if logo.clicked() {
                made =
                    Some((Object { name: "Fraktvred".into(), ..Object::svg(engine::LOGO) }, "Added the Fraktvred logo. ⌘Z undoes.".into()));
            }
            // each group's tiles four a row, numbered on through the groups (`NEW_TILES`)
            let mut index = 0;
            for (heading, names, made_of, about) in new_groups() {
                ui.add_space(4.0);
                ui.label(group_label(heading));
                for row in names.chunks(4) {
                    ui.horizontal(|ui| {
                        for &shape in row {
                            let (rect, response) = ui.allocate_exact_size(Vec2::new(76.0, 64.0), Sense::click());
                            let hot = response.hovered() || response.has_focus();
                            let painter = ui.painter();
                            painter.rect_filled(rect, 0.0, PANEL);
                            let picture = Rect::from_min_size(rect.min + Vec2::splat(1.0), Vec2::new(74.0, 44.0));
                            let object = shown_shape(shape, made_of(shape), index);
                            let shown = self.clip_picture(ui, NEW_TILES + index, Clip::of_object(&object), Some(object), rect);
                            index += 1;
                            crate::widgets::thumbnail(ui, picture, shown, Color32::WHITE);
                            let painter = ui.painter();
                            let label = if hot { FG } else { DIM };
                            painter.text(Pos2::new(rect.left() + 6.0, rect.bottom() - 10.0), Align2::LEFT_CENTER, shape, body(11.0), label);
                            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, if hot { LINE_STRONG } else { LINE }), StrokeKind::Inside);
                            crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, shape));
                            if response.hint_with(ui, || Info::new(shape, about(shape))).clicked() {
                                let mut object = Object { body: made_of(shape), ..Object::shape(shape) };
                                // an object's own colours show, as an imported model's; the depth camera starts white,
                                // its colours needing the Kinect's colour camera as the Camera source
                                if object.textured() && object.body != engine::Body::DepthCamera {
                                    object.texture = engine::Param::new(1.0);
                                }
                                made = Some((object, format!("Added {shape}. ⌘Z undoes.")));
                            }
                        }
                    });
                }
            }
        });
        if let Some((object, said)) = made {
            self.three.picked = Some(object.id);
            show.objects.push(object);
            self.say(Ok(said));
            ui.close();
        }
    }

    /// Make a 3D source of the model file at `path` (Import…, a dropped file), or find the one the
    /// show has of it, and play it in `slot` if one. The show's own source is found at once; a new
    /// file is read on an "import" thread and added when read (`imports_done`), so a big one never
    /// stalls the control window. An `.fbx` is refused (user, 2026-11-19: FBX later).
    pub(crate) fn import_model(&mut self, path: &std::path::Path, show: &mut Show, slot: Option<crate::clips::Slot>) {
        let text = path.to_string_lossy().into_owned();
        let name = path.file_name().map_or_else(|| text.clone(), |name| name.to_string_lossy().into_owned());
        if text.to_lowercase().ends_with(".fbx") {
            return self.say(Err(format!("{name}: {}", engine::FBX_REFUSED)));
        }
        if let Some(object) = show.objects.iter().find(|object| object.path() == Some(&text)) {
            self.three.picked = Some(object.id);
            if let Some(at) = slot {
                crate::clips::replace_source(show, at, Clip::of_object(object));
            }
            return;
        }
        // dropped again while it is read: the newest slot wins
        if let Some(reading) = self.three.importing.iter_mut().find(|reading| reading.path == text && reading.replacing.is_none()) {
            reading.slot = slot.or(reading.slot);
            return;
        }
        self.read_model_file(path, slot, None);
    }

    /// Read the model file at `path` on an "import" thread, so a big one never stalls the control window;
    /// `imports_done` then adds it as a source (playing in `slot` if one) or, with `replacing`, gives that
    /// source the file.
    pub(crate) fn read_model_file(&mut self, path: &std::path::Path, slot: Option<crate::clips::Slot>, replacing: Option<u32>) {
        let text = path.to_string_lossy().into_owned();
        let name = path.file_name().map_or_else(|| text.clone(), |name| name.to_string_lossy().into_owned());
        let (send, read) = std::sync::mpsc::channel();
        let (file, wake) = (text.clone(), self.wake.clone());
        let started = std::thread::Builder::new().name("import".into()).spawn(move || {
            let _ = send.send(engine::model_info(&file));
            if let Some(wake) = wake {
                wake();
            }
        });
        if let Err(error) = started {
            return self.say(Err(format!("{name} could not be read: {error}")));
        }
        let reading = Importing { path: text, name, slot, replacing, read };
        self.say(Ok(reading.note()));
        self.three.importing.push(reading);
    }

    /// Add the sources whose files Import finished reading, each in its slot if it was dropped on
    /// one: in the frame's edit, so the add is one undo step.
    pub(crate) fn imports_done(&mut self, show: &mut Show) {
        // a long read keeps its note up: the status bar drops one after 10 s
        if let Some(last) = self.three.importing.last() {
            self.messages.keep_up(&last.note(), self.start.elapsed().as_secs_f64());
        }
        // taken: adding a source needs the whole App; a file still being read is pushed back
        for reading in std::mem::take(&mut self.three.importing) {
            let failed = if reading.replacing.is_some() { "could not be read" } else { "could not be imported" };
            let info = match reading.read.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.three.importing.push(reading);
                    continue;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.say(Err(format!("{} {failed}: reading it failed", reading.name)));
                    continue;
                }
                Ok(Err(error)) => {
                    self.say(Err(format!("{} {failed}: {error}", reading.name)));
                    continue;
                }
                Ok(Ok(info)) => info,
            };
            let Importing { path, name, slot, replacing, .. } = reading;
            // what the file holds is known now: the tab reads its animations' names from here
            self.three.models.insert(path.clone(), Some(info.clone()));
            if let Some(id) = replacing {
                if let Some(object) = show.object_mut(id) {
                    object.set_path(&path);
                    self.say(Ok("Replaced the file. ⌘Z undoes.".into()));
                }
                continue;
            }
            // the show may have a source of it by now (an Agent answer, an undo): that one plays
            let id = match show.objects.iter().find(|object| object.path() == Some(&path)) {
                Some(object) => object.id,
                None => {
                    let object = Object::file(&path, &info);
                    let said = match (info.bones, info.clips.as_slice()) {
                        (true, _) => format!("Imported {name} as a still pose: its bones' animation is not played yet"),
                        (false, []) => format!("Imported {name}"),
                        (false, [one]) => format!("Imported {name} with 1 clip: {one}"),
                        (false, clips) => format!("Imported {name} with {} clips: {}", clips.len(), clips.join(", ")),
                    };
                    self.say(Ok(format!("{said}. Drawn white. ⌘Z undoes.")));
                    let id = object.id;
                    show.objects.push(object);
                    id
                }
            };
            self.three.picked = Some(id);
            if let Some(at) = slot
                && let Some(object) = show.object(id)
            {
                crate::clips::replace_source(show, at, Clip::of_object(object));
            }
        }
    }
}
