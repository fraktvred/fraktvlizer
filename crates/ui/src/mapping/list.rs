//! The Output workspace's list: screens, their slices and groups, renaming, and their right-click menus.

use super::*;

impl OutputEditor {
    pub(crate) fn screens(&mut self, ui: &mut Ui, setup: &mut Setup) {
        let count = setup.screens.len().to_string();
        let header = crate::widgets::strip(ui, "Screens", &count);
        let names = self.output.as_ref().map(|output| output.borrow().display_names().to_vec());
        // one Add menu in the strip, as the Lights tab's: three + buttons wrapped untidily in the narrow column
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room_before(ui, header, "Screens", &count), 4.0);
        let add = bar.add("add", |ui| {
            Button::new("").with_icon(crate::icons::Icon::Plus).named("Add").menu().height(18.0).show(ui).hint(ui, "out-add")
        });
        if let Some(add) = add {
            egui::Popup::menu(&add).width(menu::WIDTH).show(|ui| {
                ui.set_min_width(menu::WIDTH);
                self.add_menu(ui, setup, names.as_deref());
            });
        }
        egui::ScrollArea::vertical().id_salt("screens").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let count = setup.screens.len();
            for index in 0..count {
                let screen = &setup.screens[index];
                let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                let current = index == self.screen;
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    if current {
                        CONTROL
                    } else if response.hovered() {
                        PANEL
                    } else {
                        Color32::TRANSPARENT
                    },
                );
                ui.painter().text(
                    Pos2::new(rect.left() + 10.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    (index + 1).to_string(),
                    mono(11.0),
                    MUTE,
                );
                ui.painter().text(Pos2::new(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, &screen.name, medium(12.0), FG);
                crate::widgets::tag(ui.painter(), Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, &place(screen));
                let name = screen.name.clone();
                reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, current, format!("Screen {name}")));
                let response = response.hint(ui, "out-screen");
                if response.clicked() {
                    (self.screen, self.picked) = (index, Picked::Slice(0));
                }
                if response.double_clicked() {
                    self.screen_renaming = Some((index, name.clone()));
                }
                self.screen_menu(&response, setup, index);
                // the menu deleted a screen: the rows after it are another frame's, their indices are stale
                if setup.screens.len() < count {
                    break;
                }
                let screen = &setup.screens[index];
                if let (Some(display), Some(names)) = (screen.display, &names)
                    && screen.display_in(names).is_none()
                    && !screen.off
                {
                    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
                    let text = format!("Display {} missing, showing in a window", display + 1);
                    ui.painter().text(Pos2::new(row.left() + 28.0, row.center().y), Align2::LEFT_CENTER, &text, body(11.0), RED);
                    info::over(ui, row, || {
                        Info::new(
                            "Display missing",
                            format!(
                                "{} wants display {}, which is not connected, so it shows in a window. Plug it in, or right-click \
                                    the screen › *Send to*.",
                                info::literal(&screen.name),
                                display + 1
                            ),
                        )
                        .error()
                    });
                }
                if self.screen_renaming.as_ref().is_some_and(|(i, _)| *i == index) {
                    self.screen_rename_field(ui, setup, index);
                }
                self.slice_rows(ui, setup, index);
            }
        });
    }

    /// The Screens strip's Add menu: a screen (in a window, on a display, sent out), then a slice or
    /// a mask on the picked screen.
    fn add_menu(&mut self, ui: &mut Ui, setup: &mut Setup, names: Option<&[String]>) {
        let mut add_screen = None;
        let mut add_send = None;
        menu::heading(ui, "Screen");
        if menu::item(ui, "Window", "", "A screen shown in a window.") {
            add_screen = Some(None);
        }
        for display in 0..names.map_or(0, <[String]>::len) {
            if menu::item(ui, &format!("Display {}", display + 1), "", "A screen that fills this display.") {
                add_screen = Some(Some(display));
            }
        }
        for kind in output::SEND_KINDS {
            if menu::item(ui, kind, "", "A screen sent to other programs, named as the screen.") {
                add_send = Some(kind);
            }
        }
        for (name, why) in streams() {
            menu::disabled(ui, name, "", why);
        }
        if (add_screen.is_some() || add_send.is_some()) && self.editable(setup) {
            let mut screen = Screen::new(&format!("Screen {}", setup.screens.len() + 1));
            screen.send_to(add_screen.flatten(), names.unwrap_or_default());
            if let Some(kind) = add_send {
                screen.send_out(kind, SEND_SIZE);
            }
            screen.slices[0].corners = self.fitted(&screen.slices[0], &screen, setup.screens.len());
            setup.screens.push(screen);
            (self.screen, self.picked) = (setup.screens.len() - 1, Picked::Slice(0));
        }
        menu::separator(ui);
        menu::heading(ui, "Slice");
        let mut add_slice = None;
        if menu::item(ui, "Quad", "4 corners", "Four corners and a mesh to bend it.") {
            add_slice = Some(Some(output::Shape::Quad));
        }
        if menu::item(ui, "Triangle", "3 corners", "A polygon of three points, each dragged on its own.") {
            add_slice = Some(Some(output::Shape::triangle()));
        }
        if menu::item(ui, "Ellipse", "box + bend", "The ellipse inside a quad; its corners and mesh shape it.") {
            add_slice = Some(Some(output::Shape::Ellipse));
        }
        if menu::item(ui, "Polygon…", "click points", "Click its points on the output canvas; [↵] closes it, [Esc] stops.") {
            add_slice = Some(None);
        }
        match add_slice {
            Some(Some(shape))
                if self.editable(setup)
                    && let Some(screen) = setup.screens.get_mut(self.screen) =>
            {
                let mut slice = Slice { name: format!("Slice {}", screen.slices.len() + 1), shape, ..Slice::default() };
                slice.corners = self.fitted(&slice, screen, self.screen);
                screen.slices.push(slice);
                self.picked = Picked::Slice(screen.slices.len() - 1);
            }
            Some(None) if self.editable(setup) => {
                self.drawing = Some(Vec::new());
                self.say(Ok("Click the polygon’s points on the output canvas; ↵ closes it, Esc stops".into()));
            }
            _ => {}
        }
        menu::separator(ui);
        if menu::item(ui, "Mask", "", "A black cut-out on the picked screen. *Add point* gives it more points.")
            && self.editable(setup)
            && let Some(screen) = setup.screens.get_mut(self.screen)
        {
            screen.masks.push(Mask { name: format!("Mask {}", screen.masks.len() + 1), ..Mask::default() });
            self.picked = Picked::Mask(screen.masks.len() - 1);
        }
    }

    /// The slices (by group) and masks of screen `index` in the list.
    pub(crate) fn slice_rows(&mut self, ui: &mut Ui, setup: &mut Setup, index: usize) {
        let mut shown_groups: Vec<String> = Vec::new();
        let count = setup.screens[index].slices.len();
        for i in 0..count {
            let slice = &setup.screens[index].slices[i];
            let mut indent = 28.0;
            if let Some(group) = slice.group.clone() {
                indent = 44.0;
                if !shown_groups.contains(&group) {
                    shown_groups.push(group.clone());
                    self.group_row(ui, setup, index, &group);
                }
                if self.folded.contains(&(index, group)) {
                    continue;
                }
            }
            let slice = &setup.screens[index].slices[i];
            let selected = index == self.screen && (self.picked == Picked::Slice(i) || self.slices_picked.contains(&i));
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            // the picked slice gets the violet edge; the others picked with it stay RAISED without it
            let picked = index == self.screen && self.picked == Picked::Slice(i);
            if picked {
                crate::widgets::picked_row(ui.painter(), rect);
            } else if selected {
                ui.painter().rect_filled(rect, 0.0, RAISED);
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 0.0, CONTROL);
            }
            let text = if picked {
                FG
            } else if slice.hidden {
                MUTE
            } else {
                DIM
            };
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(rect.left() + indent, rect.center().y - 4.0), Vec2::splat(8.0)),
                0.0,
                label_colour(slice, i),
            );
            ui.painter().text(Pos2::new(rect.left() + indent + 14.0, rect.center().y), Align2::LEFT_CENTER, &slice.name, body(12.0), text);
            ui.painter().text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                kind(slice),
                mono(10.0),
                if picked { FG } else { MUTE },
            );
            if slice.locked {
                Icon::Lock.paint(
                    ui.painter(),
                    Rect::from_center_size(Pos2::new(rect.right() - 44.0, rect.center().y), Vec2::new(9.0, 11.0)),
                    MUTE,
                );
            }
            let name = slice.name.clone();
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, selected, format!("{name}, slice")));
            let locked = slice.locked;
            let response = response.hint_with(ui, || {
                if locked {
                    Info::new(
                        "Locked",
                        format!(
                            "{} cannot move or change shape, and its handles are hidden. *Lock* in its menu unlocks it.",
                            info::literal(&name)
                        ),
                    )
                    .key("⌘L", "Lock / unlock")
                } else {
                    info::text("out-slice")
                }
            });
            if response.clicked() {
                self.pick_slice(ui, index, i);
            }
            self.slice_menu(&response, setup, index, i);
            // the menu deleted or moved a slice: the rows after it are another frame's, their indices are stale
            if setup.screens[index].slices.len() < count {
                break;
            }
        }
        // the masks are looped over, so their menu's changes wait until after the loop
        let (mut deleted, mut inverted) = (None, None);
        let editable = !setup.show_mode;
        for (i, mask) in setup.screens[index].masks.iter().enumerate() {
            let selected = index == self.screen && self.picked == Picked::Mask(i);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            if selected {
                crate::widgets::picked_row(ui.painter(), rect);
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 0.0, CONTROL);
            }
            let swatch = Rect::from_min_size(Pos2::new(rect.left() + 28.0, rect.center().y - 4.0), Vec2::splat(8.0));
            ui.painter().rect_filled(swatch, 0.0, WELL);
            ui.painter().extend(Shape::dashed_line(
                &[swatch.left_top(), swatch.right_top(), swatch.right_bottom(), swatch.left_bottom(), swatch.left_top()],
                Stroke::new(1.0, MUTE),
                2.0,
                1.0,
            ));
            let name = if mask.name.is_empty() { format!("Mask {}", i + 1) } else { mask.name.clone() };
            ui.painter().text(
                Pos2::new(rect.left() + 42.0, rect.center().y),
                Align2::LEFT_CENTER,
                format!("Mask {name}"),
                body(12.0),
                if selected { FG } else { DIM },
            );
            ui.painter().text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{} pt", mask.points.len()),
                mono(10.0),
                if selected { FG } else { MUTE },
            );
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, selected, format!("Mask {name}")));
            menu::context(&response, |ui| {
                if menu::choice(ui, "Invert", "", mask.invert) && editable {
                    inverted = Some(i);
                }
                menu::separator(ui);
                if menu::danger(ui, "Delete mask", "⌫", "Removes the mask from its screen; [⌘Z] brings it back.") && editable {
                    deleted = Some(i);
                }
            });
            if response.hint(ui, "out-mask").clicked() {
                (self.screen, self.picked) = (index, Picked::Mask(i));
                self.slices_picked.clear();
            }
        }
        if let Some(i) = inverted {
            setup.screens[index].masks[i].invert ^= true;
        }
        if let Some(i) = deleted {
            setup.screens[index].masks.remove(i);
            if index == self.screen {
                self.picked = match self.picked {
                    Picked::Mask(m) if m == i => Picked::Slice(0),
                    Picked::Mask(m) if m > i => Picked::Mask(m - 1),
                    picked => picked,
                };
            }
        }
        ui.add_space(4.0);
    }

    /// A slice group's row: fold, name, how many, hide and lock all of it.
    pub(crate) fn group_row(&mut self, ui: &mut Ui, setup: &mut Setup, index: usize, group: &str) {
        let members: Vec<usize> =
            setup.screens[index].slices.iter().enumerate().filter(|(_, s)| s.group.as_deref() == Some(group)).map(|(i, _)| i).collect();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(rect, 0.0, CONTROL);
        }
        let folded = self.folded.contains(&(index, group.to_string()));
        let chevron = Rect::from_center_size(Pos2::new(rect.left() + 24.0, rect.center().y), Vec2::new(8.0, 8.0));
        (if folded { Icon::Right } else { Icon::Down }).paint(ui.painter(), chevron, MUTE);
        let first = members.first().copied().unwrap_or(0);
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(rect.left() + 34.0, rect.center().y - 4.0), Vec2::splat(8.0)),
            0.0,
            label_colour(&setup.screens[index].slices[first], first),
        );
        ui.painter().text(Pos2::new(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, group, medium(12.0), DIM);
        ui.painter().text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("group of {}", members.len()),
            mono(10.0),
            MUTE,
        );
        let response = response.hint(ui, "out-slicegroup");
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Group {group}")));
        if response.clicked() {
            if ui.input(|input| input.pointer.interact_pos().is_some_and(|p| p.x < rect.left() + 30.0)) {
                if folded {
                    self.folded.retain(|f| *f != (index, group.to_string()));
                } else {
                    self.folded.push((index, group.to_string()));
                }
            } else {
                (self.screen, self.picked, self.slices_picked) = (index, Picked::Slice(first), members.clone());
            }
        }
        let editable = !setup.show_mode;
        menu::context(&response, |ui| {
            let hidden = members.iter().all(|i| setup.screens[index].slices[*i].hidden);
            let locked = members.iter().all(|i| setup.screens[index].slices[*i].locked);
            if menu::choice(ui, "Hide group", "", hidden) && editable {
                for i in &members {
                    setup.screens[index].slices[*i].hidden = !hidden;
                }
            }
            if menu::choice(ui, "Lock group", "", locked) && editable {
                for i in &members {
                    setup.screens[index].slices[*i].locked = !locked;
                }
            }
            if menu::item(ui, "Ungroup", "⇧⌘G", "Keeps the slices, removes the group.") && editable {
                arrange::ungroup(&mut setup.screens[index], &members);
            }
        });
    }

    /// Click on a slice: pick it, with ⇧ add it to the selection; a slice of a group picks the group.
    pub(crate) fn pick_slice(&mut self, ui: &Ui, screen: usize, slice: usize) {
        let shift = ui.input(|input| input.modifiers.shift);
        if screen != self.screen {
            self.slices_picked.clear();
        }
        self.screen = screen;
        if shift {
            if let Some(at) = self.slices_picked.iter().position(|i| *i == slice) {
                self.slices_picked.remove(at);
            } else {
                self.slices_picked.push(slice);
            }
            if let Picked::Slice(current) = self.picked
                && !self.slices_picked.contains(&current)
            {
                self.slices_picked.push(current);
            }
        } else {
            self.slices_picked.clear();
        }
        self.picked = Picked::Slice(slice);
        self.point = None;
    }

    /// The picked slices: the box or ⇧ selection, else the picked one with its group.
    pub(crate) fn selection(&self, setup: &Setup) -> Vec<usize> {
        if !self.slices_picked.is_empty() {
            return self.slices_picked.clone();
        }
        match (self.picked, setup.screens.get(self.screen)) {
            (Picked::Slice(i), Some(screen)) if i < screen.slices.len() => arrange::with_group(screen, i),
            _ => Vec::new(),
        }
    }

    pub(crate) fn screen_rename_field(&mut self, ui: &mut Ui, setup: &mut Setup, index: usize) {
        let Some((_, text)) = &mut self.screen_renaming else { return };
        let width = ui.available_width() - 36.0;
        let done = ui
            .horizontal(|ui| {
                ui.add_space(26.0);
                crate::widgets::draft_field(ui, text, "Name", width)
            })
            .inner;
        if !done {
            return;
        }
        let name = text.trim().to_string();
        self.screen_renaming = None;
        if !name.is_empty() && !setup.show_mode {
            setup.screens[index].name = name;
        }
    }

    pub(crate) fn screen_menu(&mut self, response: &egui::Response, setup: &mut Setup, index: usize) {
        let names = self.output.as_ref().map(|output| output.borrow().display_names().to_vec()).unwrap_or_default();
        let editable = !setup.show_mode;
        let mut photo = false;
        menu::context(response, |ui| {
            menu::submenu(
                ui,
                "Send to",
                "Where the output goes; a missing display falls back to a window.\n- *Nowhere* draws nothing\n- *Window* a window \
                    here\n- *Display* fills that display\n- *NDI*, *Syphon*, *Spout* other programs",
                |ui| {
                    let screen = &mut setup.screens[index];
                    if menu::choice(ui, "Nowhere", "", screen.off) && editable {
                        screen.off = true;
                    }
                    let window = !screen.off && screen.send.is_none();
                    if menu::choice(ui, "Window", "", window && screen.display.is_none()) && editable {
                        screen.off = false;
                        screen.send_to(None, &names);
                    }
                    let shown_on = screen.display_in(&names);
                    for display in 0..names.len() {
                        if menu::choice(ui, &format!("Display {}", display + 1), "", window && shown_on == Some(display)) && editable {
                            screen.off = false;
                            screen.send_to(Some(display), &names);
                        }
                    }
                    for kind in output::SEND_KINDS {
                        let on = !screen.off && screen.send.as_ref().is_some_and(|to| to.kind == kind);
                        if menu::choice(ui, kind, "", on) && editable {
                            screen.send_out(kind, SEND_SIZE);
                        }
                    }
                    for (name, why) in streams() {
                        menu::disabled(ui, name, "", why);
                    }
                },
            );
            let here = engine::lock(&self.editing).screens.contains(&index);
            if menu::choice(ui, "Edit on this output", "⌘E", here) {
                let mut editing = engine::lock(&self.editing);
                if here {
                    editing.screens.retain(|s| *s != index);
                } else {
                    editing.screens.push(index);
                }
            }
            if menu::item(ui, "Venue photo…", "", "A photo of the venue to map over; *Show* in the screen's properties fades it.") {
                photo = true;
            }
            let identified = engine::lock(&self.editing).identify == Some(index);
            if menu::choice(ui, "Identify this screen", "", identified) {
                engine::lock(&self.editing).identify = (!identified).then_some(index);
            }
            menu::disabled(ui, "Test pattern here only", "", "Not built yet: *Test pattern* goes on every screen.");
            menu::separator(ui);
            if menu::item(ui, "Duplicate screen", "", "Copies it with its slices and masks; the copy takes no display.") && editable {
                let copy = Screen {
                    name: format!("{} copy", setup.screens[index].name),
                    display: None,
                    display_name: None,
                    ..setup.screens[index].clone()
                };
                setup.screens.insert(index + 1, copy);
            }
            if menu::item(ui, "Rename", "↵", "Names the screen.") {
                self.screen_renaming = Some((index, setup.screens[index].name.clone()));
            }
            menu::separator(ui);
            if setup.screens.len() > 1 {
                if menu::danger(ui, "Delete screen", "", "Removes it with its slices and masks; [⌘Z] brings it back.") && editable {
                    setup.screens.remove(index);
                    (self.screen, self.picked) = (index.saturating_sub(1), Picked::Slice(0));
                }
            } else {
                menu::disabled(ui, "Delete screen", "", "The last screen cannot go.");
            }
        });
        if photo
            && let Some(path) = rfd::FileDialog::new().add_filter("Photo", &["jpg", "jpeg", "png"]).pick_file()
            && let Some(screen) = setup.screens.get_mut(index)
        {
            screen.photo = Some(path.to_string_lossy().into_owned());
            self.show_photo = true;
        }
    }

    pub(crate) fn slice_menu(&mut self, response: &egui::Response, setup: &mut Setup, screen: usize, index: usize) {
        let editable = !setup.show_mode;
        let others: Vec<(usize, String)> =
            setup.screens.iter().enumerate().filter(|(i, _)| *i != screen).map(|(i, s)| (i, s.name.clone())).collect();
        let selection = self.selection(setup);
        let (fit, fit_default) = {
            let on = &setup.screens[screen];
            (self.fitted(&on.slices[index], on, screen), self.fitted(&Slice::default(), on, screen))
        };
        menu::context(response, |ui| {
            let screen_ref = &mut setup.screens[screen];
            if menu::item(ui, "Duplicate", "⌘D", "Copies the slice, slightly offset, on this screen.")
                && editable
                && let Some(copy) = arrange::duplicate(screen_ref, index)
            {
                self.picked = Picked::Slice(copy);
            }
            if menu::item(ui, "Rename", "↵", "Names the slice.") {
                self.slice_renaming = Some(screen_ref.slices[index].name.clone());
                self.picked = Picked::Slice(index);
            }
            menu::submenu(ui, "Colour", "Its label in the list, on the canvas and in *Edit on output*.", |ui| {
                for (number, colour) in output::LABELS.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 0.0, RAISED);
                    }
                    ui.painter().rect_filled(
                        Rect::from_min_size(Pos2::new(rect.left() + 12.0, rect.center().y - 5.0), Vec2::splat(10.0)),
                        0.0,
                        Color32::from_rgb(colour[0], colour[1], colour[2]),
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 30.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        LABEL_NAMES[number],
                        body(12.0),
                        FG,
                    );
                    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Colour {number}")));
                    if response.clicked() {
                        screen_ref.slices[index].colour = Some(number as u8);
                        ui.close();
                    }
                }
            });
            let locked = screen_ref.slices[index].locked;
            if menu::choice(ui, "Lock", "⌘L", locked) && editable {
                screen_ref.slices[index].locked = !locked;
            }
            menu::separator(ui);
            if menu::item(ui, "Copy warp", "⌥⌘C", "Copies its corners and mesh bend.") {
                self.warp_clipboard = Some(arrange::copy_warp(&screen_ref.slices[index]));
            }
            match self.warp_clipboard.clone() {
                Some(warp) => {
                    if menu::item(ui, "Paste warp", "⌥⌘V", "Gives the picked slices the copied warp.") && editable {
                        arrange::paste_warp(screen_ref, &selection, &warp);
                    }
                }
                None => menu::disabled(ui, "Paste warp", "⌥⌘V", "Copy a warp first."),
            }
            if menu::item(ui, "Fit composition", "", "Corners to the largest box of its picture's shape, centred: bars, no stretch.")
                && editable
            {
                screen_ref.slices[index].corners = fit;
            }
            menu::submenu(
                ui,
                "Warp preset",
                "Bends the mesh to a surface; the corners stay.\n- *Flat* no bend\n- *Cylinder* a column or curved wall\n- *Sphere* \
                    a dome\n- *Corner* two walls meeting",
                |ui| {
                    for preset in output::WarpPreset::ALL {
                        if menu::item(ui, preset.name(), "", "Replaces the bend; the corners stay.") && editable {
                            screen_ref.slices[index].warp_preset(preset);
                        }
                    }
                },
            );
            menu::submenu(
                ui,
                "Reset",
                "Puts part of the slice back.\n- *Whole slice* all but name, colour, group\n- *Corners* to the screen's edges\n- \
                    *Flatten bend* mesh flat, grid kept",
                |ui| {
                    let slice = &mut screen_ref.slices[index];
                    if menu::item(ui, "Whole slice", "", "Everything but its name, colour and group; it fits the composition.") && editable
                    {
                        *slice = Slice {
                            name: slice.name.clone(),
                            colour: slice.colour,
                            group: slice.group.clone(),
                            corners: fit_default,
                            ..Slice::default()
                        };
                    }
                    if menu::item(ui, "Corners", "", "Corners back to the screen's edges.") && editable {
                        slice.corners = Slice::default().corners;
                    }
                    if menu::item(ui, "Flatten bend", "", "Every mesh point back; the grid size stays.") && editable {
                        slice.mesh.flatten();
                    }
                },
            );
            menu::separator(ui);
            let sources = self.slice_sources.clone();
            menu::submenu(ui, "Source", "What the slice shows: the *Composition*, or one layer or group on its own.", |ui| {
                let slice = &mut screen_ref.slices[index];
                for (source, name) in &sources {
                    if menu::choice(ui, name, "", slice.source == *source) && editable {
                        slice.source = *source;
                    }
                }
                menu::disabled(ui, "Deck", "", DECK_SOURCE);
            });
            menu::submenu(
                ui,
                "Rotate and flip",
                "Turns or mirrors the input.\n- *0°…270°* quarter turns\n- *Flip H* left for right\n- *Flip V* top for bottom",
                |ui| {
                    let slice = &mut screen_ref.slices[index];
                    for (turns, name) in ROTATIONS.iter().enumerate() {
                        if menu::choice(ui, name, "", slice.rotate % 4 == turns as u8) && editable {
                            slice.rotate = turns as u8;
                        }
                    }
                    menu::separator(ui);
                    if menu::choice(ui, "Flip H", "", slice.flip[0]) && editable {
                        slice.flip[0] = !slice.flip[0];
                    }
                    if menu::choice(ui, "Flip V", "", slice.flip[1]) && editable {
                        slice.flip[1] = !slice.flip[1];
                    }
                },
            );
            menu::separator(ui);
            if selection.len() > 1 {
                if menu::item(ui, "Group with selection", "⌘G", "Puts the picked slices in a new group.") && editable {
                    arrange::group(screen_ref, &selection);
                }
            } else {
                menu::disabled(ui, "Group with selection", "⌘G", "Pick two or more slices first: drag a box, or [⇧]-click.");
            }
            if menu::item(ui, "Add mask on this slice", "", "A mask on this slice's corners, ready to shape.") && editable {
                let corners = screen_ref.slices[index].corners;
                screen_ref.masks.push(Mask {
                    name: format!("{} mask", screen_ref.slices[index].name),
                    points: corners.to_vec(),
                    ..Mask::default()
                });
                self.picked = Picked::Mask(screen_ref.masks.len() - 1);
            }
            let mut to = None;
            if setup.screens[screen].slices.len() > 1 {
                menu::submenu(ui, "Move to screen", "Moves the slice to another screen, warp and all.", |ui| {
                    if others.is_empty() {
                        menu::disabled(ui, "No other screen", "", "Add a screen first.");
                    }
                    for (i, name) in &others {
                        if menu::item(ui, name, "", "Moves the slice there.") {
                            to = Some(*i);
                        }
                    }
                });
            } else {
                menu::disabled(ui, "Move to screen", "", "A screen keeps at least one slice: add another here first.");
            }
            if let Some(to) = to
                && editable
                && setup.screens[screen].slices.len() > 1
            {
                let slice = setup.screens[screen].slices.remove(index);
                setup.screens[to].slices.push(slice);
                (self.screen, self.picked) = (to, Picked::Slice(setup.screens[to].slices.len() - 1));
                return;
            }
            menu::separator(ui);
            if setup.screens[screen].slices.len() > 1 {
                if menu::danger(ui, "Delete", "⌫", "Removes the slice; [⌘Z] brings it back.") && editable {
                    setup.screens[screen].slices.remove(index);
                    self.picked = Picked::Slice(index.saturating_sub(1));
                    self.slices_picked.clear();
                }
            } else {
                menu::disabled(ui, "Delete", "⌫", "A screen keeps at least one slice.");
            }
        });
    }
}
