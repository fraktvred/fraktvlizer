//! The properties panel: the picked screen's or slice's settings, and the show's own size fields.

use super::*;

pub(crate) fn body_font() -> egui::FontId {
    body(11.0)
}

/// The outputs a screen could send to that are not built, and why.
pub(crate) fn streams() -> [(&'static str, &'static str); 1] {
    [("Virtual", "Not built yet: Capture records the composition; a virtual screen would record one screen as mapped.")]
}

/// A new Send screen's picture size until changed. shortcut: not the composition's, which the
/// Output properties don't hold; take it from the show if that matters.
pub(crate) const SEND_SIZE: (u32, u32) = (1920, 1080);

/// A Send screen's picture size, Width and Height side by side, written back only when typed or
/// dragged (so a size from a file stays as it was until then).
fn send_size(ui: &mut Ui, to: &mut output::SendTo, width: f32, locked: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (w, h) = to.size();
        let (mut typed_w, mut typed_h) = (w as f32, h as f32);
        for (label, value, default) in [("Width", &mut typed_w, SEND_SIZE.0), ("Height", &mut typed_h, SEND_SIZE.1)] {
            Value::new(label, value, 16.0..=8192.0)
                .default(default as f32)
                .integer()
                .show(ui, (width - 5.0) / 2.0)
                .hint(ui, "out-sendsize");
        }
        let typed = (typed_w.round() as u32, typed_h.round() as u32);
        if typed != (w, h) && !locked {
            *to = output::SendTo::new(&to.kind, typed);
        }
    });
}

/// Why a slice cannot show one deck on its own.
pub(crate) const DECK_SOURCE: &str = "A deck has no picture of its own: only the shown deck plays. Pick one of its layers instead.";

/// A screen's heading in the properties: raised and brighter than a section's, since the screen
/// holds the slice above it, with its pixel size; quiet actions at its right.
fn screen_heading(ui: &mut Ui, name: &str, size: &str, actions: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, RAISED);
    painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE_STRONG));
    let named = painter.text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, name, medium(12.0), FG);
    painter.text(Pos2::new(named.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, size, mono(10.5), MUTE);
    let mut bar = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 4.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    bar.spacing_mut().item_spacing.x = 2.0;
    actions(&mut bar);
}

/// Under the picked slice's or mask's name: the screen it sits on, its name, and `about` it at the
/// right (readouts apart by tabs, `meta::Meta::split`). Read-outs, so plain text, not fields.
fn crumb(ui: &mut Ui, screen: &str, name: &str, about: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let painter = ui.painter();
    let at = painter.text(Pos2::new(rect.left() + 2.0, rect.center().y), Align2::LEFT_CENTER, format!("{screen} ›"), body(11.0), MUTE);
    painter.text(Pos2::new(at.right() + 4.0, rect.center().y), Align2::LEFT_CENTER, name, medium(11.0), DIM);
    crate::meta::Meta::split(about, body(11.0), MUTE).paint(painter, Pos2::new(rect.right() - 2.0, rect.center().y), Align2::RIGHT_CENTER);
}

/// What a slice can show: the composition, each layer, each group, named as Perform names them.
pub(crate) fn slice_sources(show: &Show) -> Vec<(output::SliceSource, String)> {
    let mut sources = vec![(output::SliceSource::Composition, "Composition".to_string())];
    sources.extend(show.layers.iter().enumerate().map(|(i, layer)| (output::SliceSource::Layer(i), format!("{} (layer)", layer.name))));
    sources.extend(show.groups.iter().enumerate().map(|(i, group)| (output::SliceSource::Group(i), format!("{} (group)", group.name))));
    sources
}

impl OutputEditor {
    pub(crate) fn properties(&mut self, ui: &mut Ui, setup: &mut Setup) {
        let index = self.screen;
        let locked = setup.show_mode;
        let Some(screen) = setup.screens.get_mut(index) else { return };
        match self.picked {
            Picked::Slice(i) => {
                let fits =
                    screen.slices.get(i).map(|slice| (self.fitted(&Slice::default(), screen, index), self.fitted(slice, screen, index)));
                if let Some(slice) = screen.slices.get_mut(i)
                    && let Some((fit_default, fit)) = fits
                {
                    let fresh = Slice {
                        name: slice.name.clone(),
                        colour: slice.colour,
                        group: slice.group.clone(),
                        corners: fit_default,
                        ..Slice::default()
                    };
                    let mut changed = slice.clone();
                    let top = ui.cursor().top();
                    self.slice_properties(ui, &mut changed, &fresh, fit, i, &screen.name);
                    // the slice's label colour down the edge of everything that is the slice's, as its outline on the canvas
                    let left = ui.max_rect().left();
                    let rail = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + 3.0, ui.cursor().top()));
                    ui.painter().rect_filled(rail, 0.0, label_colour(&changed, i));
                    if !locked {
                        *slice = changed;
                    }
                }
            }
            Picked::Mask(i) => {
                let screen_name = screen.name.clone();
                if let Some(mask) = screen.masks.get_mut(i) {
                    let mut changed = mask.clone();
                    let mut remove = false;
                    let top = ui.cursor().top();
                    // the same name row and crumb as a slice's, with Delete where a slice has colour and lock
                    egui::Frame::new().inner_margin(8).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let delete = Button::new("Delete").danger().width(64.0);
                            let width = ui.available_width() - 4.0 - 64.0;
                            crate::widgets::field(ui, &mut changed.name, "Name", width).hint(ui, "out-maskname");
                            if delete.show(ui).hint(ui, "out-deletemask").clicked() {
                                remove = true;
                            }
                        });
                        crumb(ui, &screen_name, &changed.name, &format!("{} points", changed.points.len()));
                    });
                    let soft = if changed.feather > 0.0 { format!("Soft {:.2}", changed.feather) } else { "Hard edge".into() };
                    let summary = format!("{soft}{}", if changed.invert { ", inverted" } else { "" });
                    let fresh = Mask { invert: changed.invert, name: changed.name.clone(), ..Mask::default() };
                    let open = section(ui, &mut self.sections_folded, "Mask", &summary, |ui| {
                        if reset(ui, "Reset shape", changed.points != fresh.points) {
                            changed.points = fresh.points.clone();
                        }
                    });
                    if open {
                        egui::Frame::new().inner_margin(8).show(ui, |ui| {
                            field(ui, "Soft edge", &mut changed.feather, 0.0..=0.3, Mask::default().feather);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if Button::new("Invert").toggle(changed.invert).show(ui).hint(ui, "out-invert").clicked() {
                                    changed.invert = !changed.invert;
                                }
                                if Button::new("Add point")
                                    .enabled(changed.points.len() < MASK_POINTS)
                                    .show(ui)
                                    .hint(ui, "out-addpoint")
                                    .clicked()
                                {
                                    add_point(&mut changed);
                                }
                                if Button::new("Delete point")
                                    .enabled(changed.points.len() > 3)
                                    .show(ui)
                                    .hint(ui, "out-deletepoint")
                                    .clicked()
                                {
                                    changed.points.pop();
                                }
                            });
                        });
                    }
                    // a mask has no label colour: its rail is a plain line, so the zone still reads as the mask's
                    let left = ui.max_rect().left();
                    let rail = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + 3.0, ui.cursor().top()));
                    ui.painter().rect_filled(rail, 0.0, LINE_STRONG);
                    if !locked {
                        *mask = changed;
                        if remove {
                            screen.masks.remove(i);
                            self.picked = Picked::Slice(0);
                        }
                    }
                }
            }
        }
        let Some(screen) = setup.screens.get_mut(index) else { return };
        let processing = |screen: &Screen| (screen.antialias, screen.scaling, screen.dither);
        let size = self.screen_size(screen, index).map(|[w, h]| crate::widgets::size_label(w as u32, h as u32)).unwrap_or_default();
        let name = screen.name.clone();
        screen_heading(ui, &name, &size, |ui| {
            let fresh = Screen::new("");
            if reset(ui, "Reset", processing(screen) != processing(&fresh)) && !locked {
                (screen.antialias, screen.scaling, screen.dither) = processing(&fresh);
            }
        });
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let width = ui.available_width();
            let (displays, names): (Vec<String>, Vec<String>) = self
                .output
                .as_ref()
                .map(|output| (output.borrow().displays().to_vec(), output.borrow().display_names().to_vec()))
                .unwrap_or_default();
            let shown_on = screen.display_in(&names);
            let current = match (screen.display, shown_on) {
                _ if screen.off => "Nowhere".to_string(),
                _ if let Some(to) = &screen.send => to.kind.clone(),
                (None, _) => "Window".to_string(),
                (Some(_), Some(display)) => displays[display].clone(),
                (Some(display), None) => format!("Display {} (missing)", display + 1),
            };
            // (off, display)
            let mut picked = None;
            let mut send = None;
            let window = !screen.off && screen.send.is_none();
            picker(ui, "Send to", &current, width, |ui| {
                if menu::choice(ui, "Nowhere", "", screen.off) {
                    picked = Some((true, screen.display));
                }
                if menu::choice(ui, "Window", "", window && screen.display.is_none()) {
                    picked = Some((false, None));
                }
                for (i, name) in displays.iter().enumerate() {
                    if menu::choice(ui, name, "", window && shown_on == Some(i)) {
                        picked = Some((false, Some(i)));
                    }
                }
                for kind in output::SEND_KINDS {
                    let on = !screen.off && screen.send.as_ref().is_some_and(|to| to.kind == kind);
                    if menu::choice(ui, kind, "", on) {
                        send = Some(kind);
                    }
                }
                for (name, why) in streams() {
                    menu::disabled(ui, name, "", why);
                }
            })
            .hint(ui, "out-sendto");
            if let Some(picked) = picked
                && !locked
            {
                screen.off = picked.0;
                // Nowhere keeps the display it had, and a Send screen its kind
                if !picked.0 {
                    screen.send_to(picked.1, &names);
                }
            }
            if let Some(kind) = send
                && !locked
            {
                screen.send_out(kind, SEND_SIZE);
            }
            if let Some(to) = screen.send.as_mut().filter(|_| !screen.off) {
                // NDI's licence asks for its link close to where NDI is picked
                if to.kind == "NDI" {
                    ui.hyperlink_to(egui::RichText::new("NDI® · ndi.video").font(body(11.0)).color(MUTE), "https://ndi.video");
                }
                send_size(ui, to, width, locked);
                if let Some(Some(problem)) = self.send_problems.get(index) {
                    ui.label(egui::RichText::new(problem).font(body(11.0)).color(ORANGE));
                }
            }
            // a display it fills is on top already; a missing display falls back to a window; a
            // Send screen has no window to show
            if !screen.windowless()
                && screen.display_in(&names).is_none()
                && Button::new("Always on top").toggle(screen.on_top).width(width).show(ui).hint(ui, "out-ontop").clicked()
                && !locked
            {
                screen.on_top = !screen.on_top;
            }
            if screen.photo.is_some() {
                let name = screen
                    .photo
                    .as_deref()
                    .map(|p| std::path::Path::new(p).file_name().map_or(p.to_string(), |n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                ui.label(egui::RichText::new(format!("Venue photo: {name}")).font(body(11.0)).color(MUTE));
                field(ui, "Show", &mut screen.photo_strength, 0.0..=1.0, 0.6);
            }
            let (mut antialias, mut scaling, mut dither) = processing(screen);
            let width = ui.available_width();
            picker(ui, "Scaling", scaling.name(), width, |ui| {
                for option in output::Scaling::ALL {
                    if menu::choice(ui, option.name(), "", scaling == option) {
                        scaling = option;
                    }
                }
            })
            .hint(ui, "out-scaling");
            let half = (ui.available_width() - 4.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if Button::new("Antialias").toggle(antialias).width(half).show(ui).hint(ui, "out-antialias").clicked() {
                    antialias = !antialias;
                }
                if Button::new("Dither").toggle(dither).width(half).show(ui).hint(ui, "out-dither").clicked() {
                    dither = !dither;
                }
            });
            if !locked {
                (screen.antialias, screen.scaling, screen.dither) = (antialias, scaling, dither);
            }
        });
    }

    /// The show-wide settings outputs depend on (Settings › This show has them too): the
    /// composition's size, with the screens' own sizes to match, its frame rate and background.
    pub(crate) fn this_show(&mut self, ui: &mut Ui, show: &mut Show, setup: &Setup) {
        let summary = format!("{}\t{} fps", crate::widgets::size_label(show.width, show.height), show.fps);
        if !section(ui, &mut self.sections_folded, "This show", &summary, |_| {}) {
            return;
        }
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let width = ui.available_width();
            // the windows' pixels, so the composition can be made to match one: the shown screen first; a
            // screen at None keeps a hidden window whose size is nobody's, so it is no match and no warning
            // a Send screen offers its own size
            let mut order: Vec<usize> = (0..setup.screens.len()).filter(|index| !setup.screens[*index].off).collect();
            order.sort_by_key(|index| *index != self.screen);
            let screens: Vec<(String, (u32, u32))> = order
                .into_iter()
                .filter_map(|index| {
                    let [w, h] = self.screen_size(&setup.screens[index], index)?;
                    Some((setup.screens[index].name.clone(), (w as u32, h as u32)))
                })
                .collect();
            crate::settings::size_picker(ui, show, "Composition", width, &screens).hint(ui, "out-compsize");
            ui.horizontal(|ui| {
                for response in crate::settings::size_fields(ui, show, width) {
                    response.hint(ui, "out-compsizefields");
                }
            });
            // the shown screen's window of another shape than the composition stretches what it shows
            if let Some((name, (w, h))) = screens.first()
                && (u64::from(*w) * u64::from(show.height)).abs_diff(u64::from(*h) * u64::from(show.width))
                    > u64::from(show.height.max(*h)) * 4
            {
                ui.label(egui::RichText::new(format!("{name} is {w} × {h}, another shape")).font(body(11.0)).color(ORANGE));
            }
            picker(ui, "Frame rate", &show.fps.to_string(), width, |ui| {
                for fps in crate::deck::RATES {
                    if menu::choice(ui, &fps.to_string(), "", show.fps == fps) {
                        show.fps = fps;
                    }
                }
            })
            .hint(ui, "out-framerate");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let hint = || info::text("out-background");
                // shortcut: no signals reach the Output workspace, so the swatch shows the colour at rest and the
                // values offer no Map to control…; hand it the app's signals if a modulated background needs it here
                let offers = crate::colour_picker::Offers { modulation: true, mapping: false };
                let size = egui::Vec2::new(40.0, ROW);
                let signals = engine::Signals::default();
                crate::colour_picker::colour_button(ui, "output background", &mut show.background, &signals, size, offers, hint);
                let hex = crate::colour_picker::hex(show.background.rgb());
                ui.label(egui::RichText::new(format!("Background: {hex}")).font(body(11.0)).color(MUTE));
            });
        });
    }

    /// The picked slice: who it is (name, colour, lock, where it sits), then its sections in the
    /// order its picture travels: Source, Shape and warp, Edge blend, Colour. `fit` is its corners
    /// keeping the composition's shape (`OutputEditor::fitted`).
    pub(crate) fn slice_properties(
        &mut self,
        ui: &mut Ui,
        slice: &mut Slice,
        fresh: &Slice,
        fit: [[f32; 2]; 4],
        index: usize,
        screen: &str,
    ) {
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let width = ui.available_width() - 2.0 * (ROW + 4.0);
                match &mut self.slice_renaming {
                    Some(text) => {
                        let field = crate::widgets::field(ui, text, "Name", width);
                        if !field.has_focus() && !field.lost_focus() {
                            field.request_focus();
                        }
                        if field.lost_focus() {
                            if !text.trim().is_empty() {
                                slice.name = text.trim().to_string();
                            }
                            self.slice_renaming = None;
                        }
                    }
                    None => {
                        let name = crate::widgets::field(ui, &mut slice.name, "Name", width).hint(ui, "out-slicename");
                        menu::context(&name, |ui| {
                            if menu::item(ui, "Reset slice", "", "Puts every setting of the slice back; its name and colour stay.") {
                                *slice = fresh.clone();
                            }
                        });
                    }
                }
                let colour = label_colour(slice, index);
                let mut chosen = None;
                let response = picker_sized(ui, "Colour", "", Vec2::new(ROW, ROW), true, |ui| {
                    for (number, c) in output::LABELS.iter().enumerate() {
                        if menu::choice(ui, LABEL_NAMES[number], "", slice.colour.map_or(index % 5 == number, |own| own as usize == number))
                        {
                            chosen = Some(number as u8);
                        }
                        let _ = c;
                    }
                });
                ui.painter().rect_filled(Rect::from_center_size(response.rect.center(), Vec2::splat(10.0)), 0.0, colour);
                response.hint(ui, "out-slicecolour");
                if let Some(chosen) = chosen {
                    slice.colour = Some(chosen);
                }
                if Button::icon(Icon::Lock, if slice.locked { "Unlock" } else { "Lock" })
                    .on(slice.locked)
                    .show(ui)
                    .hint(ui, "out-lock")
                    .clicked()
                {
                    slice.locked = !slice.locked;
                }
            });
            // where it sits and how many points it has: read-outs, so plain text, not fields
            let points = (slice.mesh.columns + 1) * (slice.mesh.rows + 1)
                + match &slice.shape {
                    output::Shape::Polygon { points, .. } => points.len(),
                    _ => 0,
                };
            crumb(ui, screen, &slice.name, &format!("{}\t{points} points", slice.shape.name()));
        });
        let cropped = if slice.input != Slice::default().input { ", cropped" } else { "" };
        let summary = format!("{}{cropped}", self.source_name(slice.source));
        if section(ui, &mut self.sections_folded, "Source", &summary, |ui| {
            if reset(ui, "Reset", slice.input != fresh.input) {
                slice.input = Slice::default().input;
            }
        }) {
            self.source_body(ui, slice);
        }
        let flat = slice.mesh.offsets.iter().all(|o| *o == [0.0; 2]);
        let summary = format!("{}, {}", slice.shape.name(), if flat { "flat" } else { "warped" });
        let open = section(ui, &mut self.sections_folded, "Shape and warp", &summary, |ui| {
            if reset(ui, "Reset", slice.corners != fresh.corners || !flat) {
                slice.corners = fresh.corners;
                slice.mesh.flatten();
            }
            if Button::new("Paste").quiet().enabled(self.warp_clipboard.is_some()).height(18.0).show(ui).hint(ui, "out-copywarp").clicked()
                && let Some((corners, mesh)) = self.warp_clipboard.clone()
            {
                (slice.corners, slice.mesh) = (corners, mesh);
            }
            if Button::new("Copy").quiet().height(18.0).show(ui).hint(ui, "out-copywarp").clicked() {
                self.warp_clipboard = Some(arrange::copy_warp(slice));
            }
        });
        if open {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                let half = (ui.available_width() - 4.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mut shape = None;
                    picker_sized(ui, "Shape", slice.shape.name(), Vec2::new(half, ROW), true, |ui| {
                        for (name, option) in
                            [("Quad", output::Shape::Quad), ("Triangle", output::Shape::triangle()), ("Ellipse", output::Shape::Ellipse)]
                        {
                            if menu::choice(ui, name, "", slice.shape.name() == name) {
                                shape = Some(option);
                            }
                        }
                        if menu::choice(ui, "Polygon", "", slice.shape.name() == "Polygon")
                            && !matches!(slice.shape, output::Shape::Polygon { .. })
                        {
                            shape = Some(output::Shape::Polygon { points: output::Shape::Quad.outline(), curved: Vec::new() });
                        }
                    })
                    .hint(ui, "out-shape");
                    if let Some(shape) = shape {
                        slice.shape = shape;
                    }
                    let current = if slice.mesh.offsets.iter().all(|o| *o == [0.0; 2]) { "Flat" } else { "Custom" };
                    let mut preset = None;
                    picker_sized(ui, "Preset", current, Vec2::new(half, ROW), true, |ui| {
                        for option in output::WarpPreset::ALL {
                            if menu::choice(ui, option.name(), "", false) {
                                preset = Some(option);
                            }
                        }
                    })
                    .hint(ui, "out-warppreset");
                    if let Some(preset) = preset {
                        slice.warp_preset(preset);
                    }
                });
                if let output::Shape::Polygon { points, curved } = &mut slice.shape
                    && Button::new("Add point").enabled(points.len() < output::MASK_POINTS).show(ui).hint(ui, "out-addpoint").clicked()
                {
                    output::add_point(points, curved);
                }
                let fit_button = Button::new("Fit composition").enabled(slice.corners != fit).width(ui.available_width()).show(ui);
                if fit_button.hint(ui, "out-slicefit").clicked() {
                    slice.corners = fit;
                }
                let (mut columns, mut rows) = (slice.mesh.columns as f32, slice.mesh.rows as f32);
                let half = (ui.available_width() - 4.0) / 2.0;
                let changed = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let a = Value::new("Columns", &mut columns, 1.0..=8.0)
                            .default(1.0)
                            .integer()
                            .number()
                            .show(ui, half)
                            .hint(ui, "out-meshgrid");
                        let b = Value::new("Rows", &mut rows, 1.0..=8.0)
                            .default(1.0)
                            .integer()
                            .number()
                            .show(ui, half)
                            .hint(ui, "out-meshgrid");
                        a.changed() || b.changed()
                    })
                    .inner;
                if changed {
                    slice.mesh.resize(columns as usize, rows as usize);
                }
            });
        }
        let blend = slice.blend.iter().zip(["L", "T", "R", "B"]).filter(|(v, _)| **v > 0.0).map(|(v, side)| format!("{side} {v:.2}"));
        let blend: Vec<String> = blend.collect();
        let summary = if blend.is_empty() { "Off".to_string() } else { blend.join(" ") };
        if section(ui, &mut self.sections_folded, "Edge blend", &summary, |ui| {
            if reset(ui, "Reset", (slice.blend, slice.gamma) != (fresh.blend, fresh.gamma)) {
                (slice.blend, slice.gamma) = (fresh.blend, fresh.gamma);
            }
        }) {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                let [l, t, r, b] = &mut slice.blend;
                fields(ui, ("Left", l, 0.0..=0.5, 0.0), ("Right", r, 0.0..=0.5, 0.0));
                fields(ui, ("Top", t, 0.0..=0.5, 0.0), ("Bottom", b, 0.0..=0.5, 0.0));
                field(ui, "Gamma", &mut slice.gamma, 1.0..=3.0, fresh.gamma);
            });
        }
        let colour = |slice: &Slice| (slice.brightness, slice.contrast, slice.gain);
        let [red, green, blue] = slice.gain;
        let changed: Vec<String> =
            [("Bright", slice.brightness), ("Contrast", slice.contrast), ("Red", red), ("Green", green), ("Blue", blue)]
                .into_iter()
                .filter(|(_, v)| *v != 1.0)
                .map(|(name, v)| format!("{name} {v:.2}"))
                .collect();
        // the first change and how many more, as the folded heading has room for one
        let summary = match changed.len() {
            0 => "Neutral".to_string(),
            1 => changed[0].clone(),
            n => format!("{} +{}", changed[0], n - 1),
        };
        if section(ui, &mut self.sections_folded, "Colour", &summary, |ui| {
            if reset(ui, "Reset", colour(slice) != colour(fresh)) {
                (slice.brightness, slice.contrast, slice.gain) = colour(fresh);
            }
        }) {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                fields(ui, ("Brightness", &mut slice.brightness, 0.0..=2.0, 1.0), ("Contrast", &mut slice.contrast, 0.0..=2.0, 1.0));
                let [red, green, blue] = &mut slice.gain;
                fields(ui, ("Red", red, 0.0..=2.0, 1.0), ("Green", green, 0.0..=2.0, 1.0));
                field(ui, "Blue", blue, 0.0..=2.0, 1.0);
            });
        }
    }

    /// The Source section's body: what the slice shows, the part of it cut, turned and flipped.
    fn source_body(&self, ui: &mut Ui, slice: &mut Slice) {
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let width = ui.available_width();
            let mut source = None;
            picker_sized(ui, "Source", &self.source_name(slice.source), Vec2::new(width, ROW), true, |ui| {
                for (option, name) in &self.slice_sources {
                    if menu::choice(ui, name, "", slice.source == *option) {
                        source = Some(*option);
                    }
                }
                menu::disabled(ui, "Deck", "", DECK_SOURCE);
            })
            .hint(ui, "out-source");
            if let Some(source) = source {
                slice.source = source;
            }
            let [left, top, w, h] = &mut slice.input;
            fields(ui, ("Left", left, 0.0..=1.0, 0.0), ("Top", top, 0.0..=1.0, 0.0));
            fields(ui, ("Width", w, 0.0..=1.0, 1.0), ("Height", h, 0.0..=1.0, 1.0));
            let half = (ui.available_width() - 4.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut turn = None;
                picker(ui, "Rotate", ROTATIONS[(slice.rotate % 4) as usize], half, |ui| {
                    for (turns, name) in ROTATIONS.iter().enumerate() {
                        if menu::choice(ui, name, "", slice.rotate % 4 == turns as u8) {
                            turn = Some(turns as u8);
                        }
                    }
                })
                .hint(ui, "out-rotateflip");
                if let Some(turn) = turn {
                    slice.rotate = turn;
                }
                let flip = (half - 2.0) / 2.0;
                if Button::new("Flip H").toggle(slice.flip[0]).width(flip).show(ui).hint(ui, "out-rotateflip").clicked() {
                    slice.flip[0] = !slice.flip[0];
                }
                if Button::new("Flip V").toggle(slice.flip[1]).width(flip).show(ui).hint(ui, "out-rotateflip").clicked() {
                    slice.flip[1] = !slice.flip[1];
                }
            });
        });
    }
}
