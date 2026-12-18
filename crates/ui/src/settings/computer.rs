//! The categories of This computer: `files::Settings`, applied and written as they change.
use super::{CONTROL_WIDTH, Rows, choose, counted, pick, status, status_parts};
use crate::App;
use crate::files::{InfoView, Settings, Thumbnails};
use crate::info::Hint;
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, Value, beat_lamp, field, picker, segmented, swatch_tile};
use eframe::egui::{self, Ui};
use engine::program::{Program, available};
use std::sync::{Arc, Mutex};

/// Autosave choices in seconds; 0 = off.
const AUTOSAVES: [(u32, &str); 4] = [(0, "Off"), (30, "30 s"), (60, "1 min"), (300, "5 min")];
const ZOOMS: [(f32, &str); 5] = [(0.8, "80 %"), (0.9, "90 %"), (1.0, "100 %"), (1.1, "110 %"), (1.25, "125 %")];
/// Seconds of audio Auto tempo looks back at; at most `control::MAX_WINDOW`.
const AUTO_WINDOWS: [(f32, &str); 3] = [(4.0, "4 s"), (8.0, "8 s"), (16.0, "16 s")];
const CAMERA_HEIGHTS: [(Option<u32>, &str); 3] = [(None, "Its own"), (Some(720), "720p"), (Some(480), "480p")];
/// The control window's dimmest brightness: still readable in a dark booth.
pub const DIMMEST: f32 = 0.3;
const BAR_BEATS: [(u32, &str); 6] = [(3, "3"), (4, "4"), (5, "5"), (6, "6"), (7, "7"), (8, "8")];
const AUTOSAVES_KEPT: [(usize, &str); 3] = [(1, "1"), (5, "5"), (crate::files::MOST_AUTOSAVES, "20")];
const UNDO_STEPS: [(usize, &str); 3] = [(50, "50"), (crate::patch::HISTORY, "200"), (1000, "1000")];
const PREVIEW_RATES: [(f32, &str); 3] = [(15.0, "15"), (output::PREVIEW_RATE, "30"), (60.0, "60")];
const THUMBNAILS: [(Thumbnails, &str); 3] = [(Thumbnails::Live, "Live"), (Thumbnails::Hover, "On hover"), (Thumbnails::Still, "Still")];
const INFO_VIEWS: [(InfoView, &str); 2] = [(InfoView::Rises, "Rises on hover"), (InfoView::Open, "Always open")];
const TAP_WINDOWS: [(f32, &str); 3] = [(4.0, "4 s"), (control::TAP_WINDOW as f32, "8 s"), (16.0, "16 s")];
/// What `claude --model` takes, and its name in the panel.
const MODELS: [(&str, &str); 3] = [("haiku", "Haiku"), ("sonnet", "Sonnet"), ("opus", "Opus")];

/// Settings › Theme (design canvas "Accent Themes", user 2026-11-23): the accents as tiles to click,
/// then a preview of what the accent colours, drawn by the real widgets over values nothing keeps.
pub(super) fn theme_settings(ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
    rows.row(ui, "Accent", "set-accent", |ui| {
        ui.label(egui::RichText::new(accent().name).font(body(12.0)).color(DIM));
    });
    // a search shows the row alone; its Open button brings the tiles
    if !rows.words.is_empty() {
        return;
    }
    ui.add_space(10.0);
    let gap = 4.0;
    let width = ((ui.available_width() - gap * (ACCENTS.len() - 1) as f32) / ACCENTS.len() as f32).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for choice in ACCENTS {
            if swatch_tile(ui, choice, accent().name == choice.name, egui::Vec2::new(width, 64.0)).hint(ui, "set-accent").clicked() {
                prefs.accent = choice.name.into();
            }
        }
    });
    rows.heading(ui, "Preview");
    accent_preview(ui);
}

/// The controls the accent colours, one kind a line, and what never changes with it.
fn accent_preview(ui: &mut Ui) {
    let shown = egui::Frame::new().fill(WELL).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::Grid::new("accent preview").num_columns(2).spacing(egui::Vec2::new(16.0, 8.0)).show(ui, |ui| {
            ui.label(caps("On"));
            ui.horizontal(|ui| {
                Button::new("Auto").on(true).show(ui);
                Button::new("Snap").toggle(true).show(ui);
                Button::new("Downbeat").show(ui);
            });
            ui.end_row();
            ui.label(caps("Picked"));
            ui.horizontal(|ui| {
                segmented(ui, &["Classic", "Jam"], 0, Some(150.0));
                Button::new("Deck 2").quiet().picked(true).show(ui);
                let (row, _) = ui.allocate_exact_size(egui::Vec2::new(110.0, ROW), egui::Sense::hover());
                crate::widgets::picked_row(ui.painter(), row);
                ui.painter().text(row.left_center() + egui::vec2(9.0, 0.0), egui::Align2::LEFT_CENTER, "Solid", body(12.0), FG);
            });
            ui.end_row();
            ui.label(caps("Modulation"));
            let mut opacity = 0.62;
            Value::new("Opacity", &mut opacity, 0.0..=1.0).modulated((0.4, 0.76), 0.62).show(ui, 220.0);
            ui.end_row();
            ui.label(caps("Playing"));
            beat_lamp(ui, 2.0);
            ui.end_row();
            // the slot's own painting is inline in `view/slots.rs`; this is its tint and text alone
            ui.label(caps("Drop"));
            let (slot, _) = ui.allocate_exact_size(egui::Vec2::new(110.0, 2.0 * ROW), egui::Sense::hover());
            ui.painter().rect_filled(slot, 0.0, drop_tint());
            ui.painter().text(slot.center(), egui::Align2::CENTER_CENTER, "Drop here", body(10.5), focus());
            ui.end_row();
            ui.label(caps("Dialog"));
            ui.horizontal(|ui| {
                Button::new("Cancel").show(ui);
                Button::new("Save").key("↵").default().show(ui);
            });
            ui.end_row();
            ui.label(caps("Never change"));
            ui.horizontal(|ui| {
                Button::new("Test pattern").toggle(true).not_the_show().show(ui);
                Button::new("Delete").danger().show(ui);
                ui.label(egui::RichText::new("Missing file").font(body(12.0)).color(RED));
            });
            ui.end_row();
        });
    });
    // laid over the samples last, so it takes every click and hover: they show the accent and do nothing
    ui.interact(shown.response.rect, ui.scope_id().with("accent preview cover"), egui::Sense::click_and_drag());
}

impl App {
    pub(super) fn general_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.row(ui, "Open at start", "set-start", |ui| pick(ui, &["Welcome show", "Last show"], &mut prefs.open_last));
        rows.row(ui, "Ask before quitting", "set-quit", |ui| pick(ui, &["Off", "On"], &mut prefs.ask_before_quit));
        rows.row(ui, "Autosave", "set-autosave", |ui| choose(ui, &AUTOSAVES, &mut prefs.autosave));
        rows.row(ui, "Autosaves kept", "set-autosave-keep", |ui| choose(ui, &AUTOSAVES_KEPT, &mut prefs.autosaves_kept));
        rows.row(ui, "Undo steps", "set-undo", |ui| choose(ui, &UNDO_STEPS, &mut prefs.undo_steps));
        rows.row(ui, "Effect changes", "set-effect-changes", |ui| {
            if let Some(edit) = crate::transitions::compact(ui, &prefs.effect_transition, 85.0, false) {
                edit.apply(&mut prefs.effect_transition, &mut None);
            }
        });
        rows.row(ui, "Master layer", "set-master-layer", |ui| pick(ui, &["Off", "On"], &mut prefs.master_layer));
    }

    pub(super) fn interface_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.row(ui, "Interface size", "set-scale", |ui| choose(ui, &ZOOMS, &mut prefs.zoom));
        rows.row(ui, "Previews in the background", "set-slow", |ui| pick(ui, &["Full rate", "Slow"], &mut prefs.slow_previews));
        rows.row(ui, "Preview rate", "set-preview-rate", |ui| choose(ui, &PREVIEW_RATES, &mut prefs.preview_rate));
        rows.row(ui, "Thumbnails", "set-thumbnails", |ui| choose(ui, &THUMBNAILS, &mut prefs.thumbnails));
        rows.row(ui, "3D thumbnails", "set-thumbnails-3d", |ui| choose(ui, &THUMBNAILS, &mut prefs.thumbnails_3d));
        rows.row(ui, "Info View", "set-info-view", |ui| choose(ui, &INFO_VIEWS, &mut prefs.info_view));
        rows.row(ui, "Hover help", "set-hover-help", |ui| pick(ui, &["Off", "On"], &mut prefs.hover_help));
        rows.row(ui, "Booth dimming", "set-dim", |ui| {
            let mut percent = prefs.brightness * 100.0;
            Value::new("Brightness, %", &mut percent, DIMMEST * 100.0..=100.0).default(100.0).integer().show(ui, CONTROL_WIDTH);
            prefs.brightness = (percent / 100.0).clamp(DIMMEST, 1.0);
        });
    }

    /// Settings › Output's Benchmark and Jam offers (design V2): the Run button opens the dialog
    /// (`benchmark.rs`), the status' hover is the results' chart (V3).
    fn benchmark_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings, show: &engine::Show) {
        let recording = self.capture.recorder.recording();
        // None: never measured; else whether the results are out of date
        let stale = self.benchmark.results.as_ref().map(|results| results.computer.changed(&self.computer()).is_some());
        let mut run = false;
        let mut status = None;
        rows.row(ui, "Benchmark", "set-benchmark", |ui| {
            let label = if stale.is_some() { "Run again…" } else { "Run…" };
            if Button::new(label).enabled(!recording).show(ui).clicked() {
                run = true;
            }
            let words = |text: &str, colour| egui::text::LayoutJob::simple_singleline(text.into(), body(12.0), colour);
            let text = match (&self.benchmark.results, stale) {
                _ if recording => words("Not during a take", ORANGE),
                (Some(_), Some(true)) => words("Out of date", ORANGE),
                (Some(results), _) => counted(results.too_heavy(show), " too heavy", MUTE),
                (None, _) => words("Not measured", MUTE),
            };
            status = Some(ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::hover())));
        });
        // after the row, which says its own text over the whole of it, so the status' hover is the chart
        if let (Some(status), Some(results)) = (status, &self.benchmark.results) {
            status.hint_with(ui, || results.info(show, &self.computer()));
        }
        if run {
            self.benchmark.dialog = Some(crate::benchmark::Dialog::Offer);
        }
        rows.row(ui, "Jam offers", "set-jam-fits", |ui| {
            // What fits needs a run: until one, Jam offers everything whatever the setting says
            let picked = usize::from(prefs.jam_fits && stale.is_some());
            let off = stale.is_none().then_some(1);
            let labels = ["Everything", "What fits"];
            if let Some(index) = crate::widgets::segmented_off(ui, &labels, picked, Some(CONTROL_WIDTH), ROW, off)
                && stale.is_some()
            {
                prefs.jam_fits = index == 1;
            }
        });
        // under the row: at the full width the control leaves no room beside it
        if prefs.jam_fits && stale == Some(true) {
            rows.row(ui, "", "set-jam-fits", |ui| super::status(ui, "Paused until the next run", MUTE));
        }
    }

    pub(super) fn output_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings, show: &engine::Show) {
        rows.row(ui, "Outputs at start", "set-dark-start", |ui| pick(ui, &["Playing", "Dark"], &mut prefs.dark_at_start));
        rows.row(ui, "Screens at start", "set-screens-start", |ui| {
            pick(ui, &["Where they were", "Nowhere"], &mut prefs.screens_nowhere_at_start)
        });
        rows.row(ui, "Heavy looks", "set-heavy", |ui| pick(ui, &["Full size", "Half size"], &mut prefs.heavy_at_half));
        rows.row(ui, "Over budget", "set-lower", |ui| pick(ui, &["Keep size", "Draw smaller"], &mut prefs.lower_over_budget));
        self.benchmark_settings(ui, rows, prefs, show);
        rows.row(ui, "HDR output", "set-hdr", |ui| pick(ui, &["Off", "On"], &mut prefs.hdr_output));
        if self.prefs.hdr_output {
            let drawing = engine::lock(&self.preview).hdr.clone();
            let (text, colour) = hdr_status(&engine::lock(&self.setup), &drawing);
            rows.row(ui, "", "set-hdr", |ui| status_parts(ui, &text, colour));
        }
        rows.row(ui, "Pointer on outputs", "set-cursor", |ui| pick(ui, &["Shown", "Hidden"], &mut prefs.hide_cursor));
        rows.row(ui, "Sync to display", "set-vsync", |ui| pick(ui, &["Off", "On"], &mut prefs.sync_display));
        rows.row(ui, "GPU", "set-gpu", |ui| self.gpu_setting(ui, &mut prefs.gpu));
    }

    pub(super) fn audio_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.heading(ui, "Audio");
        rows.row(ui, "Audio input", "set-audio", |ui| self.audio_setting(ui, &mut prefs.audio_input));
        rows.row(ui, "Band split", "set-bands", |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let [mut bass, mut high] = prefs.crossovers;
            Value::new("Bass to, Hz", &mut bass, 40.0..=600.0)
                .default(control::CROSSOVERS[0])
                .integer()
                .show(ui, (CONTROL_WIDTH - 5.0) / 2.0);
            Value::new("High from, Hz", &mut high, 1000.0..=8000.0)
                .default(control::CROSSOVERS[1])
                .integer()
                .show(ui, (CONTROL_WIDTH - 5.0) / 2.0);
            prefs.crossovers = [bass.round(), high.round()];
        });
        rows.heading(ui, "Tempo");
        rows.row(ui, "Beats per bar", "set-bar", |ui| choose(ui, &BAR_BEATS, &mut prefs.beats_per_bar));
        rows.row(ui, "Tap listens to the last", "set-tap", |ui| choose(ui, &TAP_WINDOWS, &mut prefs.tap_window));
        rows.heading(ui, "Auto tempo");
        let auto = &mut prefs.auto_tempo;
        rows.row(ui, "Range", "set-auto-range", |ui| {
            let name = |(min, max): (f32, f32)| format!("{min:.0}–{max:.0} BPM");
            // a range from an older settings file shows as it is until one of the list is picked
            let mut chosen = None;
            picker(ui, "", &name((auto.min, auto.max)), CONTROL_WIDTH, |ui| {
                for (i, range) in control::TEMPO_RANGES.into_iter().enumerate() {
                    let side = if i == control::DEFAULT_RANGE { "default" } else { "" };
                    if menu::choice(ui, &name(range), side, range == (auto.min, auto.max)) {
                        chosen = Some(range);
                    }
                }
            });
            if let Some((min, max)) = chosen {
                (auto.min, auto.max) = (min, max);
            }
        });
        rows.row(ui, "Listens to the last", "set-auto-window", |ui| choose(ui, &AUTO_WINDOWS, &mut auto.window));
        rows.row(ui, "Whole BPM", "set-auto-whole", |ui| pick(ui, &["Off", "On"], &mut auto.whole));
        rows.row(ui, "Follows", "set-auto-phase", |ui| pick(ui, &["Tempo", "Tempo and beats"], &mut auto.phase));
        rows.row(ui, "Beat offset", "set-auto-offset", |ui| {
            Value::new("ms", &mut auto.offset, -250.0..=250.0).default(0.0).integer().show(ui, CONTROL_WIDTH);
        });
    }

    pub(super) fn input_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.heading(ui, "MIDI");
        rows.row(ui, "MIDI devices", "set-midi", |ui| self.midi_setting(ui, &mut prefs.midi_off));
        rows.row(ui, "Knobs and faders", "set-pickup", |ui| pick(ui, &["Jump", "Pick up"], &mut prefs.pickup));
        rows.heading(ui, "OSC");
        let osc_row = ui.cursor().top();
        rows.row(ui, "OSC port", "set-osc", |ui| self.osc_setting(ui, &mut prefs.osc_port));
        // after the row, which says its own text over the whole of it: a refusal shows the system's words
        if let Some((words, _)) = self.osc_refused() {
            let row = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), osc_row..=ui.cursor().top());
            let why = format!("{words}. The system says: {}", self.osc_status);
            crate::info::over(ui, row, || crate::info::Info::new("OSC port", crate::info::literal(&why)).error());
        }
        rows.row(ui, "OSC from", "set-osc-from", |ui| pick(ui, &["The network", "This computer"], &mut prefs.osc_local));
        rows.row(ui, "OSC back to", "set-osc-back", |ui| self.osc_echo_setting(ui, &mut prefs.osc_echo));
        rows.heading(ui, "Camera");
        rows.row(ui, "Camera", "set-camera", |ui| self.camera_setting(ui, &mut prefs.camera));
        rows.row(ui, "Camera size", "set-camera-size", |ui| choose(ui, &CAMERA_HEIGHTS, &mut prefs.camera_height));
    }

    /// Settings › Phone remote (`companion.rs`): the switch, the phones, then the pairing code as a
    /// QR code with New code beside it, high enough on its own page to show without scrolling.
    pub(super) fn phone_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.row(ui, "Phone remote", "set-phone", |ui| pick(ui, &["Off", "On"], &mut prefs.phone));
        if !prefs.phone {
            return;
        }
        if prefs.phone_token.is_empty() {
            prefs.phone_token = crate::companion::new_token();
        }
        let address = crate::companion::local_address();
        let server = self.companion.server.as_ref();
        rows.row(ui, "Phones", "set-phone-status", |ui| match (&self.companion.problem, server, address) {
            (Some(problem), _, _) => status(ui, problem, RED),
            (None, None, _) => status(ui, "Starting…", MUTE),
            (None, Some(_), None) => status(ui, "No network: join a Wi-Fi or a phone's hotspot", ORANGE),
            (None, Some(server), Some(ip)) => {
                let phones = match server.phones() {
                    0 => "None connected".to_string(),
                    1 => "1 connected".to_string(),
                    n => format!("{n} connected"),
                };
                let colour = if server.phones() > 0 { focus() } else { MUTE };
                status_parts(ui, &[phones, std::net::SocketAddr::new(ip, server.port()).to_string()], colour);
            }
        });
        let (Some(server), Some(ip), true) = (server, address, rows.words.is_empty()) else { return };
        let url = crate::companion::url(ip, server.port(), &prefs.phone_token);
        let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else { return };
        ui.add_space(10.0);
        let (block, _) = ui.allocate_exact_size(egui::Vec2::new(ui.available_width(), 172.0), egui::Sense::hover());
        crate::info::over(ui, block, || crate::info::text("set-phone-code"));
        // light cells on white with a quiet zone of two, as a phone's camera reads a code best
        let side = 168.0;
        let cells = code.width() + 4;
        let cell = (side / cells as f32).floor();
        let paper =
            egui::Rect::from_min_size(egui::pos2(block.right() - CONTROL_WIDTH, block.top()), egui::Vec2::splat(cell * cells as f32));
        let painter = ui.painter();
        painter.rect_filled(paper, 2.0, egui::Color32::WHITE);
        for (at, colour) in code.to_colors().into_iter().enumerate() {
            if colour == qrcode::Color::Dark {
                let (x, y) = ((at % code.width() + 2) as f32, (at / code.width() + 2) as f32);
                let min = paper.min + egui::vec2(x * cell, y * cell);
                painter.rect_filled(egui::Rect::from_min_size(min, egui::Vec2::splat(cell)), 0.0, egui::Color32::BLACK);
            }
        }
        let words = egui::Rect::from_min_max(block.min, egui::pos2(paper.left() - 16.0, block.bottom()));
        let mut text = ui.new_child(egui::UiBuilder::new().max_rect(words).layout(egui::Layout::top_down(egui::Align::Min)));
        text.label(egui::RichText::new("Scan with the phone's camera.").font(body(12.0)).color(FG));
        text.add_space(4.0);
        text.label(
            egui::RichText::new("The phone must be on this computer's Wi-Fi, or this computer on the phone's hotspot.")
                .font(body(11.0))
                .color(MUTE),
        );
        text.add_space(10.0);
        if Button::new("New code").show(&mut text).hint(&text, "set-phone-code").clicked() {
            prefs.phone_token = crate::companion::new_token();
        }
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(&url).font(mono(10.0)).color(DIM)).wrap());
    }

    pub(super) fn jam_settings(&mut self, ui: &mut Ui, rows: &mut Rows) {
        let mut steer = !self.taste.profile.off;
        rows.row(ui, "Steer the tiles", "set-steer", |ui| pick(ui, &["Off", "On"], &mut steer));
        if steer == self.taste.profile.off {
            self.jam_toggle_steer();
        }
        let mut learning = !self.taste.profile.paused;
        rows.row(ui, "Learn from Jam", "set-learn", |ui| pick(ui, &["Off", "On"], &mut learning));
        if learning == self.taste.profile.paused {
            self.jam_learning(learning);
        }
        let mut house = self.taste.profile.shape.house;
        rows.row(ui, "House taste", "set-house", |ui| pick(ui, &["Off", "On"], &mut house));
        if house != self.taste.profile.shape.house {
            self.jam_house(house);
        }
        let choices = self.taste.profile.choices.len();
        let learnt = counted(choices, if choices == 1 { " choice learnt" } else { " choices learnt" }, MUTE);
        let mut forget = false;
        rows.row(ui, "Taste profile", "set-taste", |ui| {
            // a second press within a few seconds, since there is no undo
            let asked = egui::Id::unique("forget taste asked");
            let now = ui.input(|input| input.time);
            let armed = ui.data(|data| data.get_temp::<f64>(asked)).is_some_and(|at| now - at < 4.0);
            if Button::new(if armed { "Sure? Forget" } else { "Forget" }).danger().show(ui).clicked() {
                if armed {
                    forget = true;
                    ui.data_mut(|data| data.remove::<f64>(asked));
                } else {
                    ui.data_mut(|data| data.insert_temp(asked, now));
                }
            }
            ui.label(learnt);
        });
        if forget {
            self.jam_forget();
        }
        self.taste_lessons(ui, rows);
    }

    /// What the profile has learnt, strongest first, each lesson with its Unlearn.
    fn taste_lessons(&mut self, ui: &mut Ui, rows: &mut Rows) {
        use crate::jam::words;
        let profile = &self.taste.profile;
        let (likes, dislikes) = words::lessons(profile);
        let steering = if profile.off { "not steering" } else { "steering the tiles" };
        let taste = [words::maturity(profile).to_string(), steering.to_string()];
        rows.heading(ui, "What Jam learnt");
        // lit while it steers, as the Phones row is while a phone is connected
        rows.row(ui, "Your taste", "set-learnt", |ui| status_parts(ui, &taste, if profile.off { MUTE } else { focus() }));
        let mut unlearn = None;
        let refused: Vec<(String, f32)> = profile.refused().into_iter().map(|feature| (feature, 0.0)).collect();
        for (way, lessons) in [("Likes", likes), ("Rarely picks", dislikes), ("Never offers", refused)] {
            for (feature, _) in lessons {
                rows.row(ui, &format!("{way} {}", words::said(&feature)), "set-learnt", |ui| {
                    if Button::new("Unlearn").show(ui).clicked() {
                        unlearn = Some(feature.clone());
                    }
                });
            }
        }
        if let Some(feature) = unlearn {
            self.jam_unlearn(&feature);
        }
    }

    pub(super) fn agent_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.row(ui, "Model", "set-model", |ui| {
            let mut model = prefs.model.as_str();
            choose(ui, &MODELS, &mut model);
            prefs.model = model.to_string();
        });
        rows.row(ui, "Look check", "set-look-check", |ui| pick(ui, &["Off", "On"], &mut prefs.look_check));
        rows.row(ui, "Sends the program picture", "set-agent-sees", |ui| pick(ui, &["Off", "On"], &mut prefs.send_picture));
        let (claude, colour) = tool_status(self.tools_found().map(|[_, claude]| claude), "the Agent works", "the Agent cannot answer");
        rows.row(ui, "Claude Code", "set-claude", |ui| status(ui, &claude, colour));
    }

    pub(super) fn system_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        let (ffmpeg, colour) = tool_status(self.tools_found().map(|[ffmpeg, _]| ffmpeg), "videos play", "only HAP videos play");
        rows.row(ui, "ffmpeg", "set-ffmpeg", |ui| status(ui, &ffmpeg, colour));
        rows.row(ui, "ffmpeg program", "set-ffmpeg-path", |ui| ffmpeg_setting(ui, &mut prefs.ffmpeg));
        rows.row(ui, "Settings folder", "set-folder", |ui| {
            let folder = self.settings.as_ref().map_or_else(|| "None".to_string(), |dir| dir.display().to_string());
            if Button::new("Show").enabled(self.settings.is_some()).show(ui).clicked() {
                self.show_settings_folder();
            }
            ui.add(egui::Label::new(egui::RichText::new(folder).font(mono(11.0)).color(MUTE)).truncate());
        });
        let mut carry = None;
        // an import brings another frame size, and a take drops every frame of another size than its own
        let recording = self.capture.recorder.recording();
        rows.row(ui, "Move to another computer", "set-move", |ui| {
            if Button::new("Export…").enabled(self.settings.is_some()).show(ui).clicked() {
                carry = Some(false);
            }
            if Button::new("Import…").enabled(self.settings.is_some() && !recording).show(ui).clicked() {
                carry = Some(true);
            }
            if recording {
                status(ui, "Not during a take", ORANGE);
            }
        });
        match carry {
            Some(false) => self.export_settings(),
            Some(true) => self.import_settings(ui.ctx()),
            None => {}
        }
        rows.row(ui, "Recent shows", "set-recent", |ui| {
            if Button::new("Clear").enabled(!self.recent.is_empty()).show(ui).clicked() {
                self.recent.clear();
                self.write_recent();
            }
            let count = self.recent.len();
            ui.label(counted(count, if count == 1 { " show" } else { " shows" }, MUTE));
        });
    }

    /// Put `prefs` in place: apply what differs from the settings in use, then write the file.
    pub(crate) fn set_prefs(&mut self, ctx: &egui::Context, prefs: Settings) {
        if prefs.zoom != self.prefs.zoom {
            ctx.set_zoom_factor(prefs.zoom);
        }
        if prefs.accent != self.prefs.accent {
            crate::style::set_accent(&prefs.accent);
            crate::style::visuals(ctx);
        }
        // remembers itself in `self.prefs`
        if prefs.osc_port != self.prefs.osc_port || prefs.osc_local != self.prefs.osc_local {
            self.listen_osc(prefs.osc_port, prefs.osc_local);
        }
        if prefs.osc_echo != self.prefs.osc_echo {
            match self.echo.osc_to(&prefs.osc_echo) {
                Ok(()) if prefs.osc_echo.is_empty() => self.say(Ok("OSC goes back nowhere".into())),
                Ok(()) => self.say(Ok(format!("Mapped values go back to {} over OSC", prefs.osc_echo))),
                Err(e) => self.say(Err(format!("Can't send OSC to {e}: type it as host:port, e.g. 192.168.1.20:9000"))),
            }
        }
        if prefs.camera_height != self.prefs.camera_height {
            engine::choose_camera_size(prefs.camera_height);
        }
        if prefs.ffmpeg != self.prefs.ffmpeg {
            engine::program::choose_ffmpeg(prefs.ffmpeg.clone());
            self.tools_found = None; // look again with the new one
        }
        if prefs.auto_tempo != self.prefs.auto_tempo {
            self.levels.set_auto_tempo(prefs.auto_tempo);
        }
        if prefs.camera != self.prefs.camera {
            engine::choose_camera(prefs.camera.clone());
        }
        if prefs.people_at_start && !self.prefs.people_at_start {
            engine::people::load();
        }
        if prefs.hdr_output != self.prefs.hdr_output
            && let Some(output) = &self.output
        {
            output.borrow().set_hdr(prefs.hdr_output);
        }
        if prefs.hide_cursor != self.prefs.hide_cursor
            && let Some(output) = &self.output
        {
            output.borrow().set_cursor_hidden(prefs.hide_cursor);
        }
        if prefs.crossovers != self.prefs.crossovers {
            self.levels.set_crossovers(prefs.crossovers);
        }
        if prefs.tap_window != self.prefs.tap_window {
            engine::lock(&self.tempo).tap_window = prefs.tap_window as f64;
        }
        if prefs.beats_per_bar != self.prefs.beats_per_bar {
            engine::set_beats_per_bar(prefs.beats_per_bar);
            engine::lock(&self.tempo).beats_per_bar = engine::beats_per_bar() as f64;
        }
        if prefs.audio_input != self.prefs.audio_input {
            self.open_audio(prefs.audio_input.clone());
        }
        let midi_changed = prefs.midi_off != self.prefs.midi_off;
        self.prefs = prefs;
        if midi_changed {
            self.rescan_midi();
        }
        self.save_settings();
    }

    /// The MIDI devices as a picker of ticks: each one found, on unless left out. The list is
    /// what the last scan found (Control › Rescan, or a change here).
    fn midi_setting(&mut self, ui: &mut Ui, off: &mut Vec<String>) {
        let names: Vec<String> = self.midi_inputs.iter().map(|listed| control::device_name(listed).to_string()).collect();
        let on = names.iter().filter(|name| !off.contains(name)).count();
        let current = match (names.len(), on) {
            (0, _) => "None found".to_string(),
            (all, on) if on == all => format!("All devices ({all})"),
            (all, on) => format!("{on} of {all}"),
        };
        let mut flipped = None;
        picker(ui, "", &current, CONTROL_WIDTH, |ui| {
            for name in &names {
                if menu::choice(ui, name, "", !off.contains(name)) {
                    flipped = Some(name.clone());
                }
            }
            if names.is_empty() {
                menu::disabled(ui, "No MIDI input found", "", "Plug a controller in, then Control › Rescan MIDI.");
            }
        });
        if let Some(name) = flipped {
            if let Some(at) = off.iter().position(|left| *left == name) {
                off.remove(at);
            } else {
                off.push(name);
            }
        }
    }

    /// The GPU picker: the GPUs there are, by name, the new one opened at the next start.
    fn gpu_setting(&mut self, ui: &mut Ui, gpu: &mut Option<String>) {
        let (using, names) = &self.gpus;
        let current = match gpu {
            Some(name) if !names.contains(name) => format!("Not found: {name}"),
            Some(name) => name.clone(),
            None => "Fastest".into(),
        };
        let mut chosen = None;
        picker(ui, "", &current, CONTROL_WIDTH, |ui| {
            if menu::choice(ui, "Fastest", "", gpu.is_none()) {
                chosen = Some(None);
            }
            for name in names {
                let note = if name == using { "in use" } else { "" };
                if menu::choice(ui, name, note, gpu.as_ref() == Some(name)) {
                    chosen = Some(Some(name.clone()));
                }
            }
        });
        if let Some(name) = chosen {
            if name.as_deref().is_some_and(|name| name != using) || (name.is_none() && gpu.is_some()) {
                self.say(Ok("The GPU changes at the next start.".into()));
            }
            *gpu = name;
        }
    }

    /// The audio input picker; the list is read again when it opens. A remembered input that
    /// was not there at start says so (the default one listens meanwhile) and is tried again when picked.
    fn audio_setting(&mut self, ui: &mut Ui, input: &mut Option<String>) {
        let current = match input {
            Some(name) if self.audio_input.as_ref() != Some(name) => format!("Not found: {name}"),
            Some(name) => name.clone(),
            None => "Default input".into(),
        };
        let mut chosen = None;
        let response = picker(ui, "", &current, CONTROL_WIDTH, |ui| {
            if menu::choice(ui, "Default input", "", input.is_none()) {
                chosen = Some(None);
            }
            for name in &self.audio_inputs {
                if menu::choice(ui, name, "", input.as_ref() == Some(name)) {
                    chosen = Some(Some(name.clone()));
                }
            }
        });
        if response.clicked() {
            self.audio_inputs = control::audio_inputs();
        }
        if let Some(name) = chosen {
            if name == *input && name != self.audio_input {
                self.open_audio(name.clone());
            }
            *input = name;
        }
    }

    /// The camera picker (why a camera gives no picture shows in its clip's inspector). The list
    /// is looked up when the view first shows and again when the picker opens.
    fn camera_setting(&mut self, ui: &mut Ui, camera: &mut Option<String>) {
        if !self.cameras_asked {
            self.look_for_cameras();
        }
        let found = engine::lock(&self.cameras).clone();
        let current = camera.clone().unwrap_or_else(|| "First camera".into());
        let mut chosen = None;
        let response = picker(ui, "", &current, CONTROL_WIDTH, |ui| {
            if menu::choice(ui, "First camera", "", camera.is_none()) {
                chosen = Some(None);
            }
            match &found {
                None => menu::disabled(ui, "Looking…", "", "ffmpeg is listing the cameras."),
                Some(names) if names.is_empty() => menu::disabled(ui, "No camera found", "", "None is connected, or ffmpeg is missing."),
                Some(names) => {
                    for name in names {
                        if menu::choice(ui, name, "", camera.as_ref() == Some(name)) {
                            chosen = Some(Some(name.clone()));
                        }
                    }
                }
            }
        });
        if response.clicked() {
            self.look_for_cameras();
        }
        if let Some(name) = chosen {
            *camera = name;
        }
    }

    pub(crate) fn look_for_cameras(&mut self) {
        self.cameras_asked = true;
        let (answer, wake) = (self.cameras.clone(), self.wake.clone());
        let started = std::thread::Builder::new().name("camera list".into()).spawn(move || {
            *engine::lock(&answer) = Some(engine::cameras());
            if let Some(wake) = wake {
                wake();
            }
        });
        if started.is_err() {
            *engine::lock(&self.cameras) = Some(Vec::new());
        }
    }

    /// The OSC port, typed and taken on Enter or when the field loses focus, with whether it listens.
    fn osc_setting(&mut self, ui: &mut Ui, port: &mut u16) {
        let id = egui::Id::unique("settings osc port");
        let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| port.to_string());
        let typed = field(ui, &mut draft, "Port", 72.0);
        if typed.lost_focus() {
            match draft.trim().parse::<u16>() {
                Ok(typed) if typed > 0 => *port = typed,
                _ => self.refuse(format!("{draft} is not a UDP port (1 to 65535)")),
            }
            ui.data_mut(|data| data.remove::<String>(id));
        } else if typed.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, draft));
        }
        match self.osc_refused() {
            None => status(ui, "Listening", focus()),
            Some((words, _)) => status(ui, words, RED),
        }
    }

    /// Where OSC echoes go, typed as "host:port" and taken when the field is left (a host name is
    /// looked up then, not on every key).
    fn osc_echo_setting(&mut self, ui: &mut Ui, to: &mut String) {
        let id = egui::Id::unique("settings osc echo");
        let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| to.clone());
        let typed = field(ui, &mut draft, "host:port", 160.0);
        if typed.lost_focus() {
            *to = draft.trim().to_string();
            ui.data_mut(|data| data.remove::<String>(id));
        } else if typed.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, draft));
        }
    }

    /// Whether ffmpeg and claude run here: looked up once, on a thread, the first time a view asks.
    fn tools_found(&mut self) -> Option<[bool; 2]> {
        let found = self.tools_found.get_or_insert_with(|| {
            let found: Arc<Mutex<Option<[bool; 2]>>> = Default::default();
            let (answer, wake) = (found.clone(), self.wake.clone());
            let started = std::thread::Builder::new().name("tool check".into()).spawn(move || {
                *engine::lock(&answer) = Some([available(Program::Ffmpeg), available(Program::Claude)]);
                if let Some(wake) = wake {
                    wake();
                }
            });
            if started.is_err() {
                *engine::lock(&found) = Some([false, false]);
            }
            found
        });
        *engine::lock(found)
    }

    /// Settings, favourites, Jam's taste and log and the patch templates into one file the user picks.
    fn export_settings(&mut self) {
        let Some(dir) = self.settings.clone() else { return };
        let Some(file) = rfd::FileDialog::new()
            .set_title("Export settings")
            .set_file_name(format!("my.{}", super::carry::EXTENSION))
            .add_filter("Fraktvlizer settings", &[super::carry::EXTENSION])
            .save_file()
        else {
            return;
        };
        // the settings, favourites and taste still waiting for the writer go out with the rest
        self.writer.flush();
        let written = super::carry::export(&dir).and_then(|text| engine::write_whole(&file, &text).map_err(|e| e.to_string()));
        self.say(written.map(|()| format!("Exported settings, favourites and Jam's taste to {}", file.display())));
    }

    /// An exported file's settings, favourites, Jam's taste and log and templates in place of
    /// these, which are kept beside them; this computer's own devices stay.
    fn import_settings(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.settings.clone() else { return };
        let Some(file) =
            rfd::FileDialog::new().set_title("Import settings").add_filter("Fraktvlizer settings", &[super::carry::EXTENSION]).pick_file()
        else {
            return;
        };
        // a write still waiting would land over what the import puts there
        self.writer.flush();
        let put = std::fs::read_to_string(&file).map_err(|e| e.to_string()).and_then(|text| super::carry::import(&dir, &text, &self.prefs));
        match put {
            Ok(put) => {
                let prefs = Settings::read(Some(&dir));
                self.set_prefs(ctx, prefs);
                self.read_kept();
                self.say(Ok(format!("Imported {}; what was here is kept beside it as .before-import", put.join(", "))));
            }
            Err(problem) => {
                // files written before the failure stay in place: take them up, or the next save
                // writes the settings from before over an imported settings.json
                let prefs = Settings::read(Some(&dir));
                self.set_prefs(ctx, prefs);
                self.read_kept();
                self.say(Err(format!("Could not import {}: {problem}", file.display())));
            }
        }
    }

    pub(crate) fn show_settings_folder(&mut self) {
        let Some(dir) = self.settings.clone() else { return };
        if let Err(e) = engine::program::reveal(&dir) {
            self.say(Err(format!("Could not open {}: {e}", dir.display())));
        }
    }
}

/// Settings › Capture: how takes and stills are written, the same fields the Capture workspace
/// edits (`capture::Prefs`); the frame stays there, where the picture shows what it holds.
pub(super) fn capture_settings(ui: &mut Ui, rows: &mut Rows, prefs: &mut crate::capture::Prefs) {
    use crate::capture::Format;
    let formats = [(Format::H264, "H.264"), (Format::ProRes, "ProRes"), (Format::Hap, "HAP")];
    rows.heading(ui, "Takes");
    rows.row(ui, "Format", "set-cap-format", |ui| choose(ui, &formats, &mut prefs.format));
    if !prefs.format.writable() {
        rows.row(ui, "", "set-cap-format", |ui| status(ui, &format!("The ffmpeg in use cannot write {}", prefs.format.name()), ORANGE));
    }
    rows.row(ui, "Quality", "set-cap-quality", |ui| {
        let qualities: Vec<(usize, &str)> = prefs.format.qualities().iter().copied().enumerate().collect();
        choose(ui, &qualities, &mut prefs.quality);
    });
    rows.row(ui, "Frame rate", "set-cap-fps", |ui| choose(ui, &[(30, "30 fps"), (60, "60 fps")], &mut prefs.fps));
    rows.row(ui, "Sound", "set-cap-sound", |ui| pick(ui, &["Off", "Record sound"], &mut prefs.sound));
    rows.row(ui, "Replay buffer", "set-cap-buffer", |ui| pick(ui, &["Off", "Keep the last 60 s"], &mut prefs.buffer));
    rows.row(ui, "GIF", "set-cap-gif", |ui| {
        let mut choice = prefs.gif_choice();
        choose(ui, &[(0, "Off"), (1, "Also as GIF"), (2, "GIF only")], &mut choice);
        prefs.set_gif_choice(choice);
    });
    rows.row(ui, "GIF size", "set-cap-gif-size", |ui| {
        let sizes: Vec<(usize, &str)> = crate::capture::GIF_SIZES.iter().map(|(name, ..)| *name).enumerate().collect();
        choose(ui, &sizes, &mut prefs.gif_size);
    });
    rows.row(ui, "Loop", "set-cap-loop", |ui| {
        let mut choice = prefs.loop_choice();
        choose(ui, &[(0, "Off"), (1, "Also as loop"), (2, "Loop only")], &mut choice);
        prefs.set_loop_choice(choice);
    });
    rows.row(ui, "Loop seam", "set-cap-loop-smooth", |ui| pick(ui, &["Off", "Smooth the seam"], &mut prefs.loop_smooth));
    rows.heading(ui, "Stills and files");
    rows.row(ui, "Stills", "set-cap-stills", |ui| pick(ui, &["Through frame", "Composition"], &mut prefs.stills_whole));
    rows.row(ui, "Still size", "set-cap-still-scale", |ui| choose(ui, &crate::capture::STILL_SCALES, &mut prefs.still_scale));
    rows.row(ui, "Folder", "set-cap-folder", |ui| {
        let current = prefs.folder().display().to_string();
        let mut chosen = None;
        picker(ui, "", &current, CONTROL_WIDTH, |ui| {
            if menu::choice(ui, "Videos › Fraktvlizer", "default", prefs.folder.is_none()) {
                chosen = Some(None);
            }
            if menu::item(ui, "Choose…", "", "Pick the folder every take and still goes to.") {
                chosen = rfd::FileDialog::new().set_directory(prefs.folder()).pick_folder().map(Some);
            }
        });
        if let Some(folder) = chosen {
            prefs.folder = folder;
        }
    });
}

/// The ffmpeg program: the bundled one (or the PATH's), or one picked by hand.
fn ffmpeg_setting(ui: &mut Ui, chosen: &mut Option<std::path::PathBuf>) {
    let current = chosen.as_ref().map_or_else(|| "Bundled, else the PATH".to_string(), |path| path.display().to_string());
    let mut pick = None;
    picker(ui, "", &current, CONTROL_WIDTH, |ui| {
        if menu::choice(ui, "Bundled, else the PATH", "", chosen.is_none()) {
            pick = Some(None);
        }
        if menu::item(ui, "Choose…", "", "Pick an ffmpeg program, say one with a codec the bundled one lacks.") {
            pick = rfd::FileDialog::new().set_title("The ffmpeg program").pick_file().map(Some);
        }
    });
    if let Some(path) = pick {
        *chosen = path;
    }
}

/// A program's status line: still looking, found, or missing.
fn tool_status(found: Option<bool>, yes: &str, no: &str) -> (String, egui::Color32) {
    match found {
        None => ("Looking…".to_string(), FAINT),
        Some(true) => (format!("Found, {yes}"), focus()),
        Some(false) => (format!("Not on the PATH, {no}"), ORANGE),
    }
}

/// Which screens draw in HDR and which do not, by name, for the HDR output row. Screens at None
/// are left out: nobody sees them.
fn hdr_status(setup: &output::Setup, drawing: &[bool]) -> (Vec<String>, egui::Color32) {
    // a Send screen draws in 8 bits for its sender, never HDR: left out too
    let shown = || setup.screens.iter().enumerate().filter(|(_, screen)| !screen.windowless());
    let names = |hdr: bool| {
        shown()
            .filter(|(index, _)| drawing.get(*index).copied().unwrap_or(false) == hdr)
            .map(|(_, screen)| screen.name.as_str())
            .collect::<Vec<_>>()
    };
    let (hdr, sdr) = (names(true), names(false));
    match (hdr.is_empty(), sdr.is_empty()) {
        (true, true) => (vec!["No screen is shown".into()], FAINT),
        (false, true) => (vec![format!("HDR on {}", hdr.join(", "))], focus()),
        (false, false) => (vec![format!("HDR on {}", hdr.join(", ")), format!("SDR on {}", sdr.join(", "))], focus()),
        (true, false) if sdr.len() == 1 => (vec![format!("SDR on {}: its display has no HDR", sdr[0])], ORANGE),
        (true, false) => (vec![format!("SDR on {}: their displays have no HDR", sdr.join(", "))], ORANGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hdr_row_names_the_screens() {
        let mut setup = output::Setup { screens: ["Main", "Side", "Projector"].map(output::Screen::new).to_vec(), ..Default::default() };
        assert_eq!(hdr_status(&setup, &[true, true, false]).0, ["HDR on Main, Side", "SDR on Projector"]);
        assert_eq!(hdr_status(&setup, &[false]).0, ["SDR on Main, Side, Projector: their displays have no HDR"]);
        setup.screens[2].off = true;
        assert_eq!(hdr_status(&setup, &[true, true]).0, ["HDR on Main, Side"]);
        setup.screens.truncate(1);
        assert_eq!(hdr_status(&setup, &[]).0, ["SDR on Main: its display has no HDR"]);
        setup.screens[0].off = true;
        assert_eq!(hdr_status(&setup, &[]).0, ["No screen is shown"]);
    }

    /// Last show's setup and mappings: a file on the disk is remembered, a missing one keeps the one before.
    #[test]
    fn the_setup_and_mappings_in_use_are_remembered_while_they_exist() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-rig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let setup = dir.join("venue.json");
        std::fs::write(&setup, "{}").unwrap();
        let mut app = crate::test_app(crate::Workspace::Perform);
        app.prefs.last_mappings = Some("/before/mappings.json".into());
        app.setup_path = setup.clone();
        app.remember_files();
        assert_eq!(app.prefs.last_setup, Some(setup));
        assert_eq!(app.prefs.last_mappings, Some("/before/mappings.json".into()), "unused-mappings.json is not on the disk");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A settings file from before the Settings window still loads, keeping what it said.
    #[test]
    fn an_old_settings_file_keeps_its_setting_and_gets_the_new_defaults() {
        let old: Settings = serde_json::from_str(r#"{"ask_before_quit": true}"#).unwrap();
        assert_eq!(old, Settings { ask_before_quit: true, ..Settings::default() });
        let new = Settings { open_last: false, autosave: 0, zoom: 1.25, model: "opus".into(), ..Settings::default() };
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
    }

    /// The views' choices are the defaults' too, so a fresh start shows one of each picked.
    #[test]
    fn the_defaults_are_among_the_choices() {
        let fresh = Settings::default();
        assert!(AUTOSAVES.iter().any(|(s, _)| *s == fresh.autosave));
        assert!(ZOOMS.iter().any(|(z, _)| *z == fresh.zoom));
        assert!(MODELS.iter().any(|(m, _)| *m == fresh.model));
        assert!(AUTO_WINDOWS.iter().any(|(w, _)| *w == fresh.auto_tempo.window));
        assert!(control::TEMPO_RANGES.contains(&(fresh.auto_tempo.min, fresh.auto_tempo.max)));
        assert!(UNDO_STEPS.iter().any(|(s, _)| *s == fresh.undo_steps));
        assert!(PREVIEW_RATES.iter().any(|(r, _)| *r == fresh.preview_rate));
        assert!(TAP_WINDOWS.iter().any(|(w, _)| *w == fresh.tap_window));
        assert!(CAMERA_HEIGHTS.iter().any(|(h, _)| *h == fresh.camera_height));
        assert!(BAR_BEATS.iter().any(|(b, _)| *b == fresh.beats_per_bar));
        assert!(AUTOSAVES_KEPT.iter().any(|(k, _)| *k == fresh.autosaves_kept));
    }
}
