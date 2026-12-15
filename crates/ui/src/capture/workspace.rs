//! The Capture workspace drawn: its keys, the frames list, the canvas with the frames on it, the take bar and the settings column.

use super::*;

/// An Info View text for an area drawn without a response of its own.
fn info_over(ui: &Ui, rect: Rect, name: &'static str) {
    crate::info::over(ui, rect, || crate::info::text(name));
}

impl App {
    /// The whole Capture workspace under the top bar.
    pub fn capturing(&mut self, ui: &mut Ui, show: &mut Show) {
        self.capture_keys(ui);
        let monitor = self.monitor();
        crate::shell::columns(
            self,
            ui,
            &mut (),
            crate::shell::Sides::new("Frames", "Settings"),
            |app, ui, _| app.frames_list(ui),
            |app, ui, _| {
                egui::ScrollArea::vertical().id_salt("capture settings").show(ui, |ui| app.capture_settings(ui, show));
            },
            |app, ui, _| app.capture_canvas(ui, show, monitor),
        );
    }

    /// Capture's own keys: the arrows nudge the frame a pixel, ⇧ ten.
    pub(super) fn capture_keys(&mut self, ui: &Ui) {
        if ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) || self.keyboard {
            return;
        }
        let (show_width, show_height) = {
            let show = engine::lock(&self.show);
            (show.width, show.height)
        };
        let step = if ui.input(|input| input.modifiers.shift) { 10.0 } else { 1.0 };
        let mut moved = 0.0;
        for (key, sign) in [(Key::ArrowLeft, -1.0), (Key::ArrowUp, -1.0), (Key::ArrowRight, 1.0), (Key::ArrowDown, 1.0)] {
            if ui.input(|input| input.key_pressed(key)) {
                moved += sign * step;
            }
        }
        if moved != 0.0 {
            let prefs = &mut self.prefs.capture;
            let composition = (show_width, show_height);
            let [_, _, w, h] = prefs.framing(false).frame(composition);
            let (tw, th) = prefs.turn.turned(composition);
            let free = if (tw as f32 - w) > 0.5 { tw as f32 - w } else { th as f32 - h };
            if free > 0.5 {
                prefs.pan = (prefs.pan + moved / free).clamp(0.0, 1.0);
                self.save_settings();
            }
        }
    }

    pub(super) fn frames_list(&mut self, ui: &mut Ui) {
        strip(ui, "Frames", &PRESETS.len().to_string());
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(4.0);
        let recording = self.capture.recorder.recording();
        let composition = {
            let show = engine::lock(&self.show);
            self.prefs.capture.turn.turned((show.width, show.height))
        };
        for index in LIST_ORDER {
            let preset = &PRESETS[index];
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            let picked = index == self.prefs.capture.frame;
            let painter = ui.painter();
            if picked {
                crate::widgets::picked_row(painter, rect);
            } else if response.hovered() {
                painter.rect_filled(rect, 0.0, CONTROL);
            }
            let size = match index {
                CUSTOM if picked => self.prefs.capture.size,
                COMPOSITION => composition,
                _ => preset.size,
            };
            let aspect = size.0 as f32 / size.1.max(1) as f32;
            let shape = if aspect >= 1.0 { Vec2::new(14.0, (14.0 / aspect).max(5.0)) } else { Vec2::new((14.0 * aspect).max(5.0), 14.0) };
            let icon = Rect::from_center_size(Pos2::new(rect.left() + 17.0, rect.center().y), shape);
            painter.rect_stroke(icon, 0.0, Stroke::new(1.25, if picked { FG } else { MUTE }), StrokeKind::Inside);
            painter.text(
                Pos2::new(rect.left() + 32.0, rect.center().y),
                Align2::LEFT_CENTER,
                preset.name,
                body(12.0),
                if picked { FG } else { DIM },
            );
            painter.text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                ratio(size),
                mono(10.0),
                if picked { FG } else { MUTE },
            );
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, preset.name));
            let response = response.hint_with(ui, || {
                Info::new(format!("{} {}", preset.name, ratio(size)), format!("{} The file is {} × {}.", preset.about, size.0, size.1))
            });
            if response.clicked() {
                if recording {
                    self.refuse("The frame cannot change during a take: stop it first");
                } else {
                    let prefs = &mut self.prefs.capture;
                    (prefs.frame, prefs.pan) = (index, 0.5);
                    // another aspect at the resolution picked
                    match index {
                        CUSTOM => {}
                        // the composition's own pixels, which "same as the source" means
                        COMPOSITION => prefs.size = sized(composition, short_side(composition)),
                        _ => prefs.size = sized(preset.size, short_side(prefs.size)),
                    }
                    self.save_settings();
                }
            }
        }
        // the file's size is the frame's shape, so a custom size is typed where the frames are
        if self.prefs.capture.frame == CUSTOM {
            let size = self.prefs.capture.size;
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                let half = (ui.available_width() - 4.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let prefs = &mut self.prefs.capture;
                    let (mut w, mut h) = (prefs.size.0 as f32, prefs.size.1 as f32);
                    let typed_w = Value::new("Width", &mut w, 16.0..=8192.0).integer().number().show(ui, half);
                    let typed_h = Value::new("Height", &mut h, 16.0..=8192.0).integer().number().show(ui, half);
                    let changed = typed_w.hint(ui, "cap-size").changed() | typed_h.hint(ui, "cap-size").changed();
                    // stays Custom while typing, even through a preset's aspect, or the boxes would go mid-number
                    if changed && !recording {
                        prefs.size = (w.round() as u32, h.round() as u32);
                    }
                });
            });
            if self.prefs.capture.size != size {
                self.prefs.capture.mend();
                self.save_settings();
            }
        }
    }

    pub(super) fn capture_canvas(&mut self, ui: &mut Ui, show: &Show, monitor: Option<egui::TextureId>) {
        let prefs = self.prefs.capture.clone();
        let composition = (show.width.max(1), show.height.max(1));
        let (name, aspect) = (frame_name(&prefs), ratio(prefs.size));
        let title = || crate::toolbar::titled("Frame", name, &[&aspect]);
        let header = crate::toolbar::strip_titled(ui, title(), "");
        let [fx, fy, fw, fh] = prefs.framing(false).frame(composition);
        let (tw, th) = prefs.turn.turned(composition);
        let free_x = tw as f32 - fw > 0.5;
        let free_y = !free_x && th as f32 - fh > 0.5;
        // the toolbar in the heading: the turn, Hide outside, then where the frame goes; the
        // framing lives only here, beside the picture it frames
        let mut bar = crate::toolbar::Toolbar::new(ui, header, title());
        let mut pan = None;
        let turns = [Turn::None, Turn::Right, Turn::Left];
        let at = turns.iter().position(|turn| *turn == prefs.turn).unwrap_or(0);
        let rotate = bar.add("rotate", |ui| {
            let before = ui.cursor().min;
            let picked = segmented(ui, &["Upright", "90° right", "90° left"], at, None);
            info_over(ui, Rect::from_min_max(before, Pos2::new(ui.min_rect().right(), before.y + ROW)), "cap-rotate");
            picked
        });
        if let Some(Some(picked)) = rotate
            && turns[picked] != prefs.turn
        {
            if self.capture.recorder.recording() {
                self.refuse("The frame cannot change during a take: stop it first");
            } else {
                (self.prefs.capture.turn, self.prefs.capture.pan) = (turns[picked], 0.5);
                self.save_settings();
            }
        }
        let movable = free_x || free_y;
        bar.rule();
        // a view of the canvas only, never the file; with the frame filling the composition there is no outside
        let hide = bar.add("hide", |ui| {
            Button::new("Hide outside").toggle(self.capture.file_only).enabled(movable).show(ui).hint(ui, "cap-hide-outside")
        });
        if hide.is_some_and(|response| response.clicked()) {
            self.capture.file_only = !self.capture.file_only;
        }
        let (start, end) = if free_y { ("Top", "Bottom") } else { ("Left", "Right") };
        let place = |name: &str| {
            Info::new(format!("Frame to {}", name.to_lowercase()), "Puts the frame against an edge or in the middle of the composition.")
                .key("Arrows", "Nudge 1 px")
                .key("⇧ Arrows", "10 px")
        };
        bar.rule();
        // one press each, so quiet; the three go together
        bar.add("places", |ui| {
            for (name, to) in [(start, 0.0), ("Centre", 0.5), (end, 1.0)] {
                if Button::new(name).quiet().enabled(movable).show(ui).hint_with(ui, || place(name)).clicked() {
                    pan = Some(to);
                }
            }
        });

        // the canvas: the whole turned composition, the frame over it; canvas, strip and take row
        // stack without gaps, or the item spacing pushes the row out of the window
        ui.spacing_mut().item_spacing.y = 0.0;
        let take_height = 24.0 + 38.0;
        let (area, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), (ui.available_height() - take_height).max(80.0)), Sense::hover());
        ui.painter().rect_filled(area, 0.0, STAGE);
        let room = area.shrink2(Vec2::new(24.0, 30.0));
        let scale = (room.width() / tw as f32).min(room.height() / th as f32).max(0.01);
        let stage = Rect::from_center_size(room.center(), Vec2::new(tw as f32 * scale, th as f32 * scale));
        let painter = ui.painter_at(area);
        match monitor {
            Some(texture) => {
                self.monitors.push(stage);
                // the program picture, turned with the corners' texture places
                let uv = match prefs.turn {
                    Turn::None => [Pos2::new(0.0, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)],
                    Turn::Right => [Pos2::new(0.0, 1.0), Pos2::new(0.0, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0)],
                    Turn::Left => [Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0), Pos2::new(0.0, 0.0)],
                };
                let mut mesh = egui::Mesh::with_texture(texture);
                for (corner, uv) in [stage.left_top(), stage.right_top(), stage.right_bottom(), stage.left_bottom()].into_iter().zip(uv) {
                    mesh.vertices.push(egui::epaint::Vertex { pos: corner, uv, color: Color32::WHITE });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                painter.add(egui::Shape::mesh(mesh));
            }
            None => {
                painter.rect_filled(stage, 0.0, SLOT);
            }
        }
        let frame = Rect::from_min_size(stage.min + Vec2::new(fx, fy) * scale, Vec2::new(fw, fh) * scale);
        // outside the frame: dimmed, or gone in File only
        let shade = if self.capture.file_only { STAGE } else { Color32::from_black_alpha(184) };
        for outside in [
            Rect::from_min_max(stage.min, Pos2::new(stage.right(), frame.top())),
            Rect::from_min_max(Pos2::new(stage.left(), frame.bottom()), stage.max),
            Rect::from_min_max(Pos2::new(stage.left(), frame.top()), Pos2::new(frame.left(), frame.bottom())),
            Rect::from_min_max(Pos2::new(frame.right(), frame.top()), Pos2::new(stage.right(), frame.bottom())),
        ] {
            painter.rect_filled(outside, 0.0, shade);
        }
        painter.rect_stroke(frame, 0.0, Stroke::new(2.0, focus()), StrokeKind::Inside);
        let label =
            crate::meta::Meta::new().number(ratio(prefs.size), FG).number(crate::widgets::size_label(prefs.size.0, prefs.size.1), MUTE);
        let tag = Rect::from_min_size(frame.min + Vec2::new(4.0, 4.0), Vec2::new(label.width(&painter) + 8.0, META_HEIGHT));
        painter.rect_filled(tag, 0.0, Color32::from_rgba_unmultiplied(14, 17, 22, 180));
        label.paint(&painter, tag.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER);
        let response = ui.interact(frame, ui.scope_id().with("capture frame"), Sense::drag());
        let response = response.hint(ui, "cap-frame");
        if movable && response.hovered() {
            ui.ctx().set_cursor_icon(if free_x { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
        }
        if response.drag_started() {
            self.capture.dragging = Some(prefs.pan);
        }
        if let (Some(from), Some(pointer), Some(origin)) =
            (self.capture.dragging, response.interact_pointer_pos(), ui.input(|input| input.pointer.press_origin()))
        {
            let moved = pointer - origin;
            let (along, free) = if free_x { (moved.x, (tw as f32 - fw) * scale) } else { (moved.y, (th as f32 - fh) * scale) };
            if movable && free > 0.5 {
                pan = Some((from + along / free).clamp(0.0, 1.0));
            }
        }
        if response.drag_stopped() {
            self.capture.dragging = None;
        }
        // dragging and the arrows are in the frame's Info text
        let readout = if movable {
            format!("Frame {fw:.0} × {fh:.0}")
        } else if prefs.turn != Turn::None {
            "Turned, the picture fills the frame: nothing to move".into()
        } else {
            "The frame is the whole composition: nothing to move".into()
        };
        let whole = if prefs.turn == Turn::None {
            format!("Composition {} × {}", composition.0, composition.1)
        } else {
            format!("Composition {} × {}, turned to {tw} × {th}", composition.0, composition.1)
        };
        let row = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - 22.0), Pos2::new(area.right(), area.bottom() - 8.0));
        let readout = egui::text::LayoutJob::single_section(readout, egui::TextFormat::simple(mono(10.5), MUTE));
        crate::widgets::left_and_right(&painter, row, readout, &whole, mono(10.5));
        if let Some(pan) = pan {
            self.prefs.capture.pan = pan;
            if !response.dragged() {
                self.save_settings();
            }
        }
        if response.drag_stopped() {
            self.save_settings();
        }
        self.take_bar(ui, show);
    }

    /// The strip and the row of take buttons under the canvas.
    pub(super) fn take_bar(&mut self, ui: &mut Ui, show: &Show) {
        let prefs = self.prefs.capture.clone();
        let (take, buffered) = {
            let state = engine::lock(&self.capture.recorder.state);
            (state.take.clone(), state.buffered)
        };
        let title = match &take {
            Some((_, limit, true, _)) => crate::toolbar::titled("Take", &format!("Recording the next {} s", limit.as_secs()), &[]),
            Some(_) => crate::toolbar::titled("Take", "Recording", &[]),
            None => crate::toolbar::titled(
                "Take",
                prefs.format.name(),
                &[
                    &crate::widgets::size_label(prefs.size.0, prefs.size.1),
                    &format!("{} fps", prefs.fps),
                    if prefs.sound { "sound" } else { "" },
                ],
            ),
        };
        let buffer = match buffered {
            Some(seconds) => format!("Replay buffer holds {seconds:.0} s"),
            None => "Last needs the replay buffer".into(),
        };
        crate::toolbar::strip_titled(ui, title, &buffer);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(row.shrink2(Vec2::new(10.0, 8.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 4.0;
        let recording = take.is_some();
        let record = Button::new(if recording { "Stop" } else { "Record" })
            .with_icon(if recording { crate::icons::Icon::Stop } else { crate::icons::Icon::Record })
            .on(recording)
            .key("F9")
            .width(112.0)
            .show(&mut bar)
            .hint_with(ui, || {
                Info::new(
                    if recording { "Stop" } else { "Record" },
                    "Starts or stops a take of the frame, with sound if *Sound* is on. A take stops by itself after an hour.",
                )
                .key("F9", "Record / stop")
            });
        if !self.map_spot(ui, record.rect, crate::controls::Target::Capture(CaptureControl::Record), show) && record.clicked() {
            self.record(None);
        }
        let (time, limit) = match &take {
            Some((started, limit, ..)) => (started.elapsed().as_secs_f64(), limit.as_secs_f64()),
            None => (0.0, LONGEST.as_secs_f64()),
        };
        let (clock, _) = bar.allocate_exact_size(Vec2::new(150.0, ROW), Sense::hover());
        let painter = bar.painter();
        painter.rect_filled(clock, 0.0, WELL);
        if recording {
            let filled = Rect::from_min_size(clock.min, Vec2::new(clock.width() * (time / limit).min(1.0) as f32, clock.height()));
            painter.rect_filled(filled, 0.0, focus_band());
        }
        painter.rect_stroke(clock, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        painter.text(clock.left_center() + Vec2::new(7.0, 0.0), Align2::LEFT_CENTER, record::clock(time), mono(11.0), FG);
        painter.text(
            clock.right_center() - Vec2::new(7.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("/ {}", record::clock(limit)),
            mono(11.0),
            MUTE,
        );
        info_over(ui, clock, "cap-take-time");
        let rule = |bar: &mut Ui| {
            bar.add_space(6.0);
            let (rule, _) = bar.allocate_exact_size(Vec2::new(1.0, 14.0), Sense::hover());
            bar.painter().rect_filled(rule, 0.0, LINE);
            bar.add_space(6.0);
        };
        rule(&mut bar);
        bar.label(egui::RichText::new("Next").font(body(11.0)).color(MUTE));
        for (seconds, label) in LENGTHS {
            let next = Button::new(label)
                .enabled(!recording)
                .show(&mut bar)
                .hint_with(ui, || Info::new(format!("Next {seconds} s"), "Records the next seconds, then stops by itself."));
            if !self.map_spot(ui, next.rect, crate::controls::Target::Capture(CaptureControl::Next(seconds)), show) && next.clicked() {
                self.record(Some(seconds));
            }
        }
        rule(&mut bar);
        bar.label(egui::RichText::new("Last").font(body(11.0)).color(MUTE));
        for (seconds, label) in LENGTHS {
            let last = Button::new(label).enabled(prefs.buffer).show(&mut bar).hint_with(ui, || {
                Info::new(
                    format!("Last {seconds} s"),
                    "Saves what already played, so a moment that just happened can still be kept. Needs *Replay buffer* on.",
                )
            });
            if !self.map_spot(ui, last.rect, crate::controls::Target::Capture(CaptureControl::Last(seconds)), show) && last.clicked() {
                self.save_last(seconds);
            }
        }
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |bar| {
            let still = Button::new("Still").with_icon(crate::icons::Icon::Camera).key("F10").show(bar).hint(ui, "cap-still");
            if !self.map_spot(bar, still.rect, crate::controls::Target::Capture(CaptureControl::Still), show) && still.clicked() {
                self.take_still();
            }
            let copy = Button::new("Copy").show(bar).hint(ui, "cap-copy");
            if !self.map_spot(bar, copy.rect, crate::controls::Target::Capture(CaptureControl::Copy), show) && copy.clicked() {
                self.copy_still();
            }
        });
    }

    pub(super) fn capture_settings(&mut self, ui: &mut Ui, show: &Show) {
        let before = self.prefs.capture.clone();
        let recording = self.capture.recorder.recording();
        let composition = (show.width.max(1), show.height.max(1));
        let input = self.audio_input.clone().unwrap_or_else(|| "the default input".into());
        let prefs = &mut self.prefs.capture;
        let rows = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                add(ui)
            });
        };
        // "H.264 MP4" → "H.264": beside a row's name the full names don't fit three across
        let short = |format: &Format| format.name().split(' ').next().unwrap_or_default();

        // the strips' right side is what each section writes, so the column reads as a summary
        let size = crate::widgets::size_label(prefs.size.0, prefs.size.1);
        strip(ui, "Take", &format!("{}, {size}, {} fps", short(&prefs.format), prefs.fps));
        rows(ui, &mut |ui| {
            let width = ui.available_width();
            let names: Vec<&str> = Format::ALL.iter().map(short).collect();
            let at = Format::ALL.iter().position(|format| *format == prefs.format).unwrap_or(0);
            let before = ui.cursor().min;
            if let Some(picked) = crate::widgets::labelled_segmented(ui, "Format", &names, at, width) {
                prefs.format = Format::ALL[picked];
                prefs.quality = prefs.quality.min(prefs.format.qualities().len() - 1);
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-format");
            if !prefs.format.writable() {
                ui.label(egui::RichText::new(prefs.format.cannot_write()).font(body(11.0)).color(ORANGE));
            }
            let qualities = prefs.format.qualities();
            let current = qualities[prefs.quality.min(qualities.len() - 1)];
            let mut quality = prefs.quality;
            picker(ui, "Quality", current, width, |ui| {
                for (index, name) in qualities.iter().enumerate() {
                    if crate::menu::choice(ui, name, "", index == quality) {
                        quality = index;
                    }
                }
            })
            .hint(ui, "cap-quality");
            prefs.quality = quality;
            // the file's size at the frame's aspect: the frame's own pixels, or a common height under them
            let own = prefs.frame_size(composition);
            let mut options: Vec<(String, (u32, u32))> = vec![("Frame's own size".into(), own)];
            options.extend(
                (RESOLUTIONS.iter().map(|(name, short)| (name.to_string(), sized(prefs.size, *short))))
                    .filter(|(_, size)| size.0 <= own.0 && size.1 <= own.1 && *size != own),
            );
            let current = options.iter().find(|(_, size)| *size == prefs.size).map_or("Custom".to_string(), |(name, _)| name.clone());
            let mut picked = None;
            crate::widgets::picker_sized(ui, "Resolution", &current, Vec2::new(width, ROW), !recording, |ui| {
                for (index, (name, size)) in options.iter().enumerate() {
                    if crate::menu::choice(ui, name, &crate::widgets::size_label(size.0, size.1), *size == prefs.size) {
                        picked = Some(index);
                    }
                }
            })
            .hint(ui, "cap-resolution");
            if let Some(index) = picked {
                prefs.size = options[index].1;
            }
            let before = ui.cursor().min;
            if let Some(picked) =
                crate::widgets::labelled_segmented(ui, "Frame rate", &["30 fps", "60 fps"], usize::from(prefs.fps > 30), width)
            {
                prefs.fps = if picked == 0 { 30 } else { 60 };
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-fps");
            let before = ui.cursor().min;
            // the input named on the toggle, so a glance before Record shows what it hears; Button
            // doesn't shorten its text, so a long device name is cut here
            let named: String = if input.chars().count() > 26 { input.chars().take(25).chain(['…']).collect() } else { input.clone() };
            if Button::new(&format!("Record sound from {named}")).toggle(prefs.sound).width(width).show(ui).clicked() {
                prefs.sound = !prefs.sound;
            }
            crate::info::over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), || {
                Info::new("Record sound", format!("Records {input} beside the picture: the input the bands listen to (Control › Audio)."))
            });
            let before = ui.cursor().min;
            if let Some(picked) =
                crate::widgets::labelled_segmented(ui, "GIF", &["Off", "Also as GIF", "GIF only"], prefs.gif_choice(), width)
            {
                prefs.set_gif_choice(picked);
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-gif");
            let mut size = prefs.gif_size;
            let gif = prefs.gif;
            crate::widgets::picker_detailed(
                ui,
                "GIF size",
                (GIF_SIZES[size].0, &gif_label(prefs.size, size)),
                Vec2::new(width, ROW),
                gif,
                |ui| {
                    for (index, (name, ..)) in GIF_SIZES.iter().enumerate() {
                        if crate::menu::choice(ui, name, &gif_label(prefs.size, index), index == size) {
                            size = index;
                        }
                    }
                },
            )
            .hint(ui, "cap-gif-size");
            prefs.gif_size = size;
            let before = ui.cursor().min;
            if let Some(picked) =
                crate::widgets::labelled_segmented(ui, "Loop", &["Off", "Also as loop", "Loop only"], prefs.loop_choice(), width)
            {
                prefs.set_loop_choice(picked);
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-loop");
            let smooth = Button::new("Smooth the seam").toggle(prefs.loop_smooth).enabled(prefs.looped).width(width).show(ui);
            if smooth.hint(ui, "cap-loop-smooth").clicked() {
                prefs.loop_smooth = !prefs.loop_smooth;
            }
        });

        strip(ui, "Replay buffer", if prefs.buffer { "last 60 s" } else { "off" });
        rows(ui, &mut |ui| {
            let width = ui.available_width();
            let before = ui.cursor().min;
            if Button::new("Keep the last 60 s").toggle(prefs.buffer).width(width).show(ui).clicked() {
                prefs.buffer = !prefs.buffer;
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-buffer");
        });

        // the file a still makes, its scale counted
        let still = prefs.still_framing(composition).size;
        strip(ui, "Stills", &crate::widgets::size_label(still.0, still.1));
        rows(ui, &mut |ui| {
            let width = ui.available_width();
            let before = ui.cursor().min;
            let whole = usize::from(prefs.stills_whole);
            if let Some(picked) = crate::widgets::labelled_segmented(ui, "Area", &["Through frame", "Composition"], whole, width) {
                prefs.stills_whole = picked == 1;
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-stills");
            let before = ui.cursor().min;
            let labels: Vec<&str> = STILL_SCALES.iter().map(|(_, label)| *label).collect();
            let at = STILL_SCALES.iter().position(|(scale, _)| *scale == prefs.still_scale).unwrap_or(0);
            if let Some(picked) = crate::widgets::labelled_segmented(ui, "Still size", &labels, at, width) {
                prefs.still_scale = STILL_SCALES[picked].0;
            }
            info_over(ui, Rect::from_min_size(before, Vec2::new(width, ROW)), "cap-still-scale");
        });

        strip(ui, "Files", "");
        let folder = self.prefs.capture.folder();
        let default = self.prefs.capture.folder.is_none();
        let mut chosen = None;
        let mut reveal = false;
        let mut loop_of = None;
        rows(ui, &mut |ui| {
            let width = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let reveal_width = 84.0;
                // the end of the path names the folder: a long one loses its start, never its name
                let parts: Vec<String> = folder.iter().map(|part| part.to_string_lossy().into_owned()).collect();
                let shown =
                    if parts.len() > 3 { format!("…/{}", parts[parts.len() - 2..].join("/")) } else { folder.display().to_string() };
                // the same two answers as Settings › Capture › Folder
                picker(ui, "Folder", &shown, width - reveal_width - 4.0, |ui| {
                    if crate::menu::choice(ui, "Videos › Fraktvlizer", "default", default) {
                        chosen = Some(None);
                    }
                    if crate::menu::item(ui, "Choose…", "", "Pick the folder every take and still goes to.") {
                        chosen = rfd::FileDialog::new().set_directory(&folder).pick_folder().map(Some);
                    }
                })
                .hint(ui, "cap-folder");
                if Button::new("Show folder").width(reveal_width).show(ui).hint(ui, "cap-show-folder").clicked() {
                    reveal = true;
                }
            });
            if Button::new("Make a loop of a video…").width(width).show(ui).hint(ui, "cap-loop-file").clicked() {
                loop_of = rfd::FileDialog::new().add_filter("Video", &crate::clips::VIDEO_EXTENSIONS).set_directory(&folder).pick_file();
            }
        });
        if let Some(video) = loop_of {
            self.make_loop(video);
        }
        if let Some(folder) = chosen {
            self.prefs.capture.folder = folder;
        }
        if reveal {
            let _ = std::fs::create_dir_all(&folder);
            if let Err(e) = engine::program::reveal(&folder) {
                self.say(Err(format!("Could not open {}: {e}", folder.display())));
            }
        }
        if self.prefs.capture != before {
            if recording && (self.prefs.capture.size != before.size || self.prefs.capture.turn != before.turn) {
                (self.prefs.capture.size, self.prefs.capture.turn, self.prefs.capture.frame) = (before.size, before.turn, before.frame);
                self.refuse("The frame cannot change during a take: stop it first");
            }
            self.prefs.capture.mend();
            self.save_settings();
        }
        let _ = Workspace::Capture;
    }
}
