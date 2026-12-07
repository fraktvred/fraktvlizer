//! The categories of This show: show-wide fields of the show file, saved with ⌘S and undone in Perform.
use super::{CONTROL_WIDTH, Rows, counted, size_fields, size_picker};
use crate::App;
use crate::deck::RATES;
use crate::style::*;
use crate::widgets::{Button, field, segmented};
use eframe::egui::{self, Ui};
use engine::{Crossfade, Launch, Show};

impl App {
    pub(super) fn show_settings(&mut self, ui: &mut Ui, rows: &mut Rows, show: &mut Show) {
        rows.row(ui, "Name", "set-name", |ui| {
            field(ui, &mut show.name, "Untitled", CONTROL_WIDTH);
        });
        rows.row(ui, "Size", "set-size", |ui| {
            size_picker(ui, show, "", CONTROL_WIDTH, &[]);
        });
        rows.row(ui, "Width × height", "set-size", |ui| {
            size_fields(ui, show, CONTROL_WIDTH);
        });
        rows.row(ui, "Frame rate", "set-fps", |ui| {
            let rates = RATES.map(|fps| (fps, fps.to_string()));
            let labels: Vec<&str> = rates.iter().map(|(_, label)| label.as_str()).collect();
            if let Some(i) =
                segmented(ui, &labels, RATES.iter().position(|fps| *fps == show.fps).unwrap_or(usize::MAX), Some(CONTROL_WIDTH))
            {
                show.fps = RATES[i];
            }
        });
        let signals = self.signals();
        let mut map = None;
        rows.row(ui, "Background", "set-bg", |ui| {
            let size = egui::Vec2::new(40.0, ROW);
            let hint = || crate::info::text("set-bg");
            let offers = crate::colour_picker::Offers::ALL;
            map = crate::colour_picker::colour_button(ui, "settings background", &mut show.background, &signals, size, offers, hint);
            let hex = crate::colour_picker::hex(show.background.rgb());
            ui.label(egui::RichText::new(hex).font(mono(12.0)).color(MUTE));
        });
        if let Some(channel) = map {
            self.map_to(crate::controls::Target::Colour { layer: None, column: None, effect: None, colour: None, channel }, show);
        }
        let mut map = None;
        rows.row(ui, "Strobe colour", "set-strobe-colour", |ui| {
            let size = egui::Vec2::new(40.0, ROW);
            let hint = || crate::info::text("set-strobe-colour");
            let offers = crate::colour_picker::Offers::ALL;
            map = crate::colour_picker::colour_button(ui, "settings strobe", &mut show.master.strobe_colour, &signals, size, offers, hint);
            let hex = crate::colour_picker::hex(show.master.strobe_colour.rgb());
            ui.label(egui::RichText::new(hex).font(mono(12.0)).color(MUTE));
        });
        if let Some(channel) = map {
            self.map_to(crate::controls::Target::Colour { layer: None, column: None, effect: None, colour: Some(0), channel }, show);
        }
        rows.row(ui, "Strobe flashes over", "set-strobe-over", |ui| {
            let mut black = show.master.strobe_over_black;
            super::pick(ui, &["The picture", "Black"], &mut black);
            show.master.strobe_over_black = black;
        });
    }

    pub(super) fn playback_settings(&mut self, ui: &mut Ui, rows: &mut Rows, show: &mut Show) {
        rows.row(ui, "Tempo at open", "set-bpm", |ui| {
            let mut keep = show.keep_tempo;
            super::pick(ui, &["From the show", "Keep"], &mut keep);
            show.keep_tempo = keep;
        });
        rows.row(ui, "Launch", "set-launch", |ui| {
            let labels = Launch::ALL.map(Launch::label);
            let at = Launch::ALL.iter().position(|launch| *launch == show.launch).unwrap_or(usize::MAX);
            if let Some(i) = segmented(ui, &labels, at, Some(CONTROL_WIDTH)) {
                show.launch = Launch::ALL[i];
            }
        });
        rows.row(ui, "New layers' transition", "set-new-transition", |ui| {
            let mut transition = show.new_transition.unwrap_or_default();
            if let Some(edit) = crate::transitions::compact(ui, &transition, 85.0, false) {
                edit.apply(&mut transition, &mut None);
                show.new_transition = (transition != engine::Transition::default()).then_some(transition);
            }
        });
        rows.row(ui, "Crossfade curve", "set-xf", |ui| {
            let names = Crossfade::ALL.map(Crossfade::name);
            let at = Crossfade::ALL.iter().position(|curve| *curve == show.crossfader.curve).unwrap_or(usize::MAX);
            if let Some(i) = segmented(ui, &names, at, Some(CONTROL_WIDTH)) {
                show.crossfader.curve = Crossfade::ALL[i];
            }
        });
        rows.row(ui, "Composition effects", "set-fx", |ui| {
            if Button::new("Edit in the inspector").quiet().show(ui).clicked() {
                (self.workspace, self.inspect, self.settings_open) = (crate::Workspace::Perform, crate::view::Inspect::Composition, false);
            }
            let count = show.effects.len();
            ui.label(counted(count, if count == 1 { " effect" } else { " effects" }, MUTE));
        });
    }
}
