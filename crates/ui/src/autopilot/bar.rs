//! The Autopilot bar: one row under the deck strip, shown only while Autopilot is on (canvas
//! board "Autopilot bar"). The grid every bar row shares: a 72 px caps label, the controls, a
//! column of buttons on the right.
use super::*;
use crate::controls::{AutopilotControl, Target};
use crate::info::Hint;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Ui, Vec2};

/// The bar's height: a row and its padding.
pub const BAR: f32 = ROW + 12.0;
const LABEL: f32 = 72.0;
const BUTTONS: f32 = 220.0;
/// The phrase's bars as segments, this wide.
const TRACK: f32 = 112.0;
/// Segments the track shows at most; a longer phrase fills it by its share.
const MOST_SEGMENTS: u32 = 32;
/// The unit switch beside a length's number.
const UNIT: f32 = 56.0;

/// A length as a whole number of bars or seconds, typed or dragged, with its unit beside it: the bar's
/// Every, Settings › Autopilot and the clip, layer and group Autopilot rows. The number's response, for
/// a hint or a mapping spot.
pub fn length_row(ui: &mut Ui, label: &str, every: &mut u32, seconds: &mut bool, width: f32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let range = if *seconds { EVERY_SECONDS } else { EVERY };
        let mut typed = (*every).clamp(*range.start(), *range.end()) as f32;
        let default = if *seconds { 30.0 } else { 8.0 };
        let response = crate::widgets::Value::new(label, &mut typed, *range.start() as f32..=*range.end() as f32)
            .default(default)
            .integer()
            .number()
            .show(ui, width - UNIT - 4.0);
        *every = typed.round() as u32;
        if let Some(unit) = crate::widgets::segmented(ui, &["bars", "s"], *seconds as usize, Some(UNIT)) {
            *seconds = unit == 1;
            let range = if *seconds { EVERY_SECONDS } else { EVERY };
            *every = (*every).clamp(*range.start(), *range.end());
        }
        response
    })
    .inner
}

/// The colours of a section's chip: its vibe's (`jam::vibe_colours`), mute for no input.
fn chip_colours(section: Section) -> (Color32, Color32) {
    vibe_of(section).map_or((CONTROL, MUTE), crate::jam::vibe_colours)
}

impl App {
    /// The bar, in `rect`; nothing while Autopilot is off.
    pub(crate) fn autopilot_bar(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, PANEL);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
        let inner = rect.shrink2(Vec2::new(10.0, 6.0));
        painter.text(Pos2::new(inner.left(), inner.center().y), Align2::LEFT_CENTER, "AUTOPILOT", semibold(10.5), FG);
        let controls = Rect::from_min_max(
            Pos2::new(inner.left() + LABEL + 8.0, inner.top()),
            Pos2::new(inner.right() - BUTTONS - 8.0, inner.bottom()),
        );
        let buttons = Rect::from_min_max(Pos2::new(inner.right() - BUTTONS, inner.top()), inner.max);
        let beat = self.beat_now();
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)));
        row.spacing_mut().item_spacing.x = 4.0;
        let jam = self.jam.on;
        let (mut every, mut seconds) = self.autopilot_every(jam);
        let every_box = length_row(&mut row, "Every", &mut every, &mut seconds, 140.0).hint(ui, "autoevery");
        self.map_spot(ui, every_box.rect, Target::Autopilot(AutopilotControl::Every), show);
        if (every, seconds) != self.autopilot_every(jam) {
            self.autopilot_set_every(every, seconds);
        }
        // the track: a segment a bar, or by its share of the phrase where that is longer than the track holds
        let segments = (self.autopilot_phrase(jam) / bar()).ceil().max(1.0) as u32;
        let per = segments.div_ceil(MOST_SEGMENTS).max(1);
        let shown = segments.div_ceil(per);
        let catch = Button::new("Catch drops").toggle(self.prefs.autopilot.catch_drops).show(&mut row).hint(ui, "autocatch");
        if !self.map_spot(ui, catch.rect, Target::Autopilot(AutopilotControl::CatchDrops), show) && catch.clicked() {
            self.prefs.autopilot.catch_drops = !self.prefs.autopilot.catch_drops;
        }
        row.add_space(8.0);
        // what the music says, in its vibe's colours; a click says it yourself
        let section = self.autopilot.section();
        let (ground, ink) = chip_colours(section);
        let (chip, response) = row.allocate_exact_size(Vec2::new(92.0, ROW), egui::Sense::click());
        row.painter().rect_filled(chip, 0.0, ground);
        let mut job = crate::widgets::caps_job(section.name());
        job.sections[0].format.color = ink;
        let galley = row.painter().layout_job(job);
        row.painter().galley(chip.center() - galley.size() / 2.0, galley, ink);
        if self.autopilot.pinned.is_some() {
            row.painter().rect_stroke(chip, 0.0, Stroke::new(2.0, focus()), egui::StrokeKind::Inside);
        }
        crate::widgets::reachable(ui, &response, || {
            egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("Section: {}", section.name()))
        });
        let mut pin = None;
        egui::Popup::menu(&response).width(crate::menu::WIDTH).show(|ui| {
            let read = self.autopilot.sections.section().name();
            if crate::menu::choice(ui, "From the music", read, self.autopilot.pinned.is_none()) {
                pin = Some(None);
            }
            for said in [Section::Drop, Section::Build, Section::Chill, Section::Breakdown] {
                if crate::menu::choice(ui, said.name(), "", self.autopilot.pinned == Some(said)) {
                    pin = Some(Some(said));
                }
            }
        });
        response.hint(ui, "automusic");
        if let Some(pinned) = pin {
            self.autopilot_pin(pinned, show);
        }
        // the phrase counted down, and what comes
        let (status, colour, waiting) = self.autopilot_status(beat);
        let well = Rect::from_min_max(row.cursor().min, Pos2::new(controls.right(), controls.bottom()));
        let well = Rect::from_min_max(
            Pos2::new(well.left(), controls.center().y - ROW / 2.0),
            Pos2::new(well.right(), controls.center().y + ROW / 2.0),
        );
        let response = row.allocate_rect(well, egui::Sense::hover());
        let painter = row.painter();
        painter.rect_filled(well, 0.0, WELL);
        painter.rect_stroke(well, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        let mut x = well.left() + 7.0;
        if waiting {
            painter.circle_filled(Pos2::new(x + 3.0, well.center().y), 3.0, focus());
            x += 12.0;
        } else {
            // a narrow deck gives the words the room: the track shrinks first
            let track = TRACK.min(well.width() - 150.0).max(40.0);
            let ap = self.autopilot.run(self.jam.on);
            let bar_now = if ap.hold { ap.held_bar } else { ap.bar_of(beat) + 1 };
            let lit = bar_now.min(segments).div_ceil(per);
            let gap = if shown > 16 { 1.0 } else { 2.0 };
            let segment = (track - gap * (shown - 1) as f32) / shown as f32;
            for at in 0..shown {
                let left = x + at as f32 * (segment + gap);
                let fill = match (ap.hold, at + 1 < lit, at + 1 == lit) {
                    (true, true, _) | (true, _, true) => FILL.gamma_multiply(0.55),
                    (true, ..) => RAISED.gamma_multiply(0.55),
                    (false, true, _) => FILL,
                    (false, _, true) => focus(),
                    _ => RAISED,
                };
                painter.rect_filled(Rect::from_min_size(Pos2::new(left, well.center().y - 6.0), Vec2::new(segment, 12.0)), 0.0, fill);
            }
            x += track + 10.0;
        }
        painter.with_clip_rect(well.shrink(1.0)).text(Pos2::new(x, well.center().y), Align2::LEFT_CENTER, &status, body(12.0), colour);
        response.hint(ui, "autostatus");
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::right_to_left(egui::Align::Center)));
        right.spacing_mut().item_spacing.x = 4.0;
        let hold = Button::new("Hold").key("H").toggle(self.autopilot.run(self.jam.on).hold).show(&mut right).hint(ui, "autohold");
        if !self.map_spot(ui, hold.rect, Target::Autopilot(AutopilotControl::Hold), show) && hold.clicked() {
            self.autopilot_hold(jam, show);
        }
        let next = Button::new("Next").key("N").show(&mut right).hint(ui, "autonext");
        if !self.map_spot(ui, next.rect, Target::Autopilot(AutopilotControl::Next), show) && next.clicked() {
            self.autopilot_next(jam, show, false);
        }
        // with nothing planned, Skip is faint text with no box: a faded box beside the well read as a stray divider
        let planned = self.autopilot.run(self.jam.on).plan.is_some();
        let skip = Button::new("Skip").key("K");
        let skip = if planned { skip } else { skip.quiet().enabled(false) };
        let skip = skip.show(&mut right).hint(ui, "autoskip");
        if !self.map_spot(ui, skip.rect, Target::Autopilot(AutopilotControl::Skip), show) && skip.clicked() {
            self.autopilot_skip(jam, show);
        }
    }

    /// What the bar's well says, in which colour, and whether Autopilot waits for the drop (the bass back).
    fn autopilot_status(&self, beat: f64) -> (String, Color32, bool) {
        let jam = self.jam.on;
        let ap = self.autopilot.run(jam);
        if ap.hold {
            return (ap.note.clone().unwrap_or_else(|| "Held".into()), MUTE, false);
        }
        if ap.waiting {
            let then = if jam {
                "a Drop tile".to_string()
            } else {
                self.autopilot_drop_column().map_or("the drop".into(), |c| format!("column {}", c + 1))
            };
            return (format!("Waiting for the drop, then {then}"), FG, true);
        }
        let when = |bars: u32| if bars == 1 { "next bar".to_string() } else { format!("in {bars} bars") };
        if let (Some(plan), Some(bars)) = (&ap.plan, ap.bars_left(beat)) {
            let what = match &plan.what {
                Planned::Tile(tile) => format!("Tile {}", tile.tile + 1),
                Planned::Column(column) => format!("Column {}", column.column + 1),
            };
            return (format!("{what} {}", when(bars)), FG, false);
        }
        if let Some(note) = &ap.note {
            let landed = note.ends_with("landed") || note.starts_with("Counting");
            return (note.clone(), if landed { focus() } else { FG }, false);
        }
        let left = ((ap.phrase_end(self.autopilot_phrase(jam)) - beat) / bar()).ceil().max(1.0) as u32;
        let what = if jam { "Pick" } else { "Next column" };
        (format!("{what} {}", when(left)), FG, false)
    }

    /// The Preview monitor while a plan exists: the look Autopilot lands next, outlined dashed in
    /// violet. Its caption, or None to show the cue as usual.
    pub(crate) fn autopilot_preview(&mut self, ui: &Ui, show: &Show, rect: Rect) -> Option<String> {
        let run = self.autopilot.run(self.jam.on);
        let plan = run.plan.clone()?;
        let when = match run.bars_left(self.beat_now()) {
            Some(1) | None => "next bar".to_string(),
            Some(bars) => format!("in {bars} bars"),
        };
        let picture = match &plan.what {
            Planned::Tile(tile) => {
                self.wanted.borrow_mut().clips.push((tile.tile, tile.clip.clone()));
                self.shown_picture((output::CLIP_SLOT, tile.tile))
            }
            // shortcut: the lowest layer's clip of the column stands for the column, which no picture composites; draw
            // the column alone if the layers above change it too much
            Planned::Column(column) => {
                let layer = show.layers.iter().position(|layer| layer.clips.get(column.column).is_some_and(Option::is_some))?;
                self.picture(ui, (layer, column.column), rect)
            }
        };
        crate::widgets::thumbnail(ui, rect, picture, Color32::WHITE);
        crate::view::dashed(ui, rect);
        Some(match &plan.what {
            Planned::Tile(tile) => format!("tile {}, {when}", tile.tile + 1),
            Planned::Column(_) => "Autopilot next".into(),
        })
    }

    /// Under the monitors in Classic while a column is planned: what each layer will play, then why
    /// that column (section 13).
    pub(crate) fn autopilot_next_panel(&mut self, ui: &mut Ui, show: &Show) {
        let Some(Plan { what: Planned::Column(planned), section, .. }) = self.autopilot.classic.plan.clone() else { return };
        let when = match self.autopilot.classic.bars_left(self.beat_now()) {
            Some(1) | None => "next bar".to_string(),
            Some(bars) => format!("in {bars} bars"),
        };
        crate::widgets::strip(ui, &format!("Next: column {}", planned.column + 1), &when);
        let row = |ui: &mut Ui, left: &str, right: &str, colour: Color32| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::hover());
            let rect = rect.shrink2(Vec2::new(10.0, 0.0));
            ui.painter().text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, left, body(12.0), MUTE);
            ui.painter().text(Pos2::new(rect.right(), rect.center().y), Align2::RIGHT_CENTER, right, body(12.0), colour);
        };
        let jams = self.jam_plays_unseen().then(|| self.jam_layer(show));
        for (index, layer) in show.layers.iter().enumerate().rev() {
            // a layer with an Autopilot of its own, or Jam autopilot's, plays on by it (`autopilot_keeps`)
            let own = own::goes_its_own_way(show, index) || jams == Some(index);
            let clip = layer.clips.get(planned.column).and_then(Option::as_ref).filter(|_| !own);
            row(
                ui,
                &layer.name,
                &clip.map_or("stays".to_string(), |clip| clip.title().to_string()),
                if clip.is_some() { FG } else { MUTE },
            );
        }
        crate::widgets::strip(ui, &format!("Why column {}", planned.column + 1), "");
        row(ui, "Order", self.prefs.autopilot.order.name(), FG);
        row(ui, "Music says", section.name(), FG);
        row(ui, "Energy wanted", &format!("{} of 4", planned.wanted), FG);
        row(ui, &format!("Column {} has", planned.column + 1), &format!("{} of 4", planned.energy), FG);
        let now = self.start.elapsed().as_secs_f64();
        let last = self.autopilot.fired.iter().rev().find(|(column, ..)| *column == planned.column).map(|(.., at)| now - at);
        let last =
            last.map_or(
                "not tonight".to_string(),
                |ago| if ago < 60.0 { "just now".into() } else { format!("{} min ago", (ago / 60.0) as u32) },
            );
        row(ui, "Last played", &last, FG);
    }

    /// Set the phrase length of the mode playing, in bars or seconds.
    pub(crate) fn autopilot_set_every(&mut self, every: u32, seconds: bool) {
        let range = if seconds { EVERY_SECONDS } else { EVERY };
        let every = every.clamp(*range.start(), *range.end());
        let prefs = &mut self.prefs.autopilot;
        if self.jam.on {
            (prefs.every_jam, prefs.seconds_jam) = (every, seconds);
        } else {
            (prefs.every_classic, prefs.seconds_classic) = (every, seconds);
        }
    }

    /// The menu of a top-bar chip of Jam's (`jam`) or Classic's: Hold, Next, Skip and Turn off, so the
    /// one playing while the other mode shows is reached from anywhere (user, 2026-12-18). Its keys are
    /// named only on the mode shown's, which they act on.
    pub(crate) fn autopilot_chip_menu(&mut self, chip: &egui::Response, jam: bool, show: &mut Show) {
        let key = |key: &'static str| if jam == self.jam.on { key } else { "" };
        let run = self.autopilot.run(jam);
        let (held, planned) = (run.hold, run.plan.is_some());
        let mut act = None;
        egui::Popup::menu(chip).width(crate::menu::WIDTH).show(|ui| {
            let hold = if held { "Let go" } else { "Hold" };
            if crate::menu::item(ui, hold, key("H"), "Nothing lands and the count stands still; letting go starts a new phrase.") {
                act = Some(AutopilotControl::Hold);
            }
            if crate::menu::item(ui, "Next now", key("N"), "Plans at once and lands on the next bar line.") {
                act = Some(AutopilotControl::Next);
            }
            if planned && crate::menu::item(ui, "Skip", key("K"), "Plans again without what it planned.") {
                act = Some(AutopilotControl::Skip);
            }
            crate::menu::separator(ui);
            if crate::menu::danger(ui, "Turn off", "", "What plays stays as it is.") {
                act = Some(AutopilotControl::Toggle);
            }
        });
        match act {
            Some(AutopilotControl::Hold) => self.autopilot_hold(jam, show),
            Some(AutopilotControl::Next) => self.autopilot_next(jam, show, false),
            Some(AutopilotControl::Skip) => self.autopilot_skip(jam, show),
            Some(AutopilotControl::Toggle) => self.autopilot_switch(jam, show),
            _ => {}
        }
    }
}
