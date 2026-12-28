//! What sits under Perform's deck: the large Program picture with the seam that sizes it (user, 2026-12-24:
//! the monitor in the side column was tiny, and a floating window always covers a control) or the picked clip's
//! patch (`patch/pane.rs`), then the Audio and Composition panels, which fold to one line.

use super::lanes::lanes_height;
use super::*;
use crate::floating::View;
use crate::widgets::{caps_job, meter, strip_at, strip_room};

/// Height of the Audio and Composition panels, and of the line they fold to.
const PANELS: f32 = 172.0;
const FOLDED: f32 = 24.0;
/// What folding the panels frees; the large Program takes it, so the deck stays as it is.
const FREED: f32 = PANELS - FOLDED;
pub(super) const SEAM: f32 = 8.0;
/// Around the picture, room for its 2 px edge.
const PAD: f32 = 4.0;
/// What the large Program needs besides its picture: the seam, its strip and the pads.
const CHROME: f32 = SEAM + 24.0 + 2.0 * PAD;
/// The deck keeps this much however tall the picture is; it scrolls.
const LEAST_DECK: f32 = LANE * 2.0;
const LEAST_PROGRAM: f32 = 120.0;
/// The large picture's height until the seam is dragged, with the panels open (a guess): the first where the
/// window has room, down to the second where the deck would show fewer than `START_LAYERS`.
const START: f32 = 304.0;
const LEAST_START: f32 = 200.0;
const START_LAYERS: f32 = 2.5;
/// What the patch needs besides its canvas: the seam and its bar.
const PATCH_CHROME: f32 = SEAM + 24.0;
/// The layers left in view over the patch until its seam is dragged (the design canvas's boards).
const PATCH_LAYERS: f32 = 4.0;
/// What `Settings::program_height` may hold: below `LEAST_PROGRAM`, since it leaves out what folding adds.
pub const PROGRAM_HEIGHTS: std::ops::RangeInclusive<f32> = LEAST_PROGRAM - FREED..=4000.0;

/// The tallest 16:9 picture a middle column of `column` has room for over panels `panels` tall.
fn tallest(column: Vec2, panels: f32) -> f32 {
    ((column.x - 2.0 * PAD) * 9.0 / 16.0).min(column.y - panels - CHROME - LEAST_DECK)
}

/// The height the large picture starts at in a middle column `room` tall, with the MASTER lane or without. It
/// goes by the window, never by the show or what is folded, so the picture doesn't jump in the middle of a set.
fn start_height(room: f32, master: bool) -> f32 {
    (room - PANELS - CHROME - deck_height(master, START_LAYERS)).clamp(LEAST_START, START)
}

/// The height the patch starts at: what `PATCH_LAYERS` leave it, since nodes need all the room there is.
fn patch_start(room: f32, master: bool) -> f32 {
    (room - PANELS - PATCH_CHROME - deck_height(master, PATCH_LAYERS)).max(LEAST_START)
}

/// How tall the deck is with `layers` in view.
fn deck_height(master: bool, layers: f32) -> f32 {
    // its margin, its add buttons and column buttons (`App::lanes`)
    let head = 8.0 + ROW + 4.0 + 20.0 + GAP + 4.0;
    let master = if master { super::master::OPEN + 8.0 } else { 0.0 };
    head + master + layers * (LANE + GAP)
}

/// The patch's height where `kept` (`Settings::patch_height`, or `patch_start`) was asked for.
fn patch_height(column: Vec2, kept: f32, folded: bool) -> f32 {
    let (panels, freed) = if folded { (FOLDED, FREED) } else { (PANELS, 0.0) };
    (kept + freed).min(tallest_patch(column, panels)).max(LEAST_PROGRAM)
}

/// The tallest patch: as `tallest`, without a picture's shape to keep.
fn tallest_patch(column: Vec2, panels: f32) -> f32 {
    column.y - panels - PATCH_CHROME - LEAST_DECK
}

/// The large picture's height where `kept` (`Settings::program_height`, or `start_height`) was asked for.
fn picture_height(column: Vec2, kept: f32, folded: bool) -> f32 {
    let (panels, freed) = if folded { (FOLDED, FREED) } else { (PANELS, 0.0) };
    (kept + freed).min(tallest(column, panels)).max(LEAST_PROGRAM)
}

impl App {
    fn panels_height(&self) -> f32 {
        if self.prefs.dock_folded { FOLDED } else { PANELS }
    }

    /// Settles, before the columns draw, whether the large Program has room this frame: the side column
    /// draws first and must know. Classic only (user, 2026-12-24), so Jam's tiles keep their size.
    pub(crate) fn find_program_room(&mut self, page: Vec2, wide: bool) {
        let above = 24.0 + if self.autopilot_on() { crate::autopilot::BAR } else { 0.0 };
        let column = Vec2::new(page.x - crate::shell::LEFT - crate::shell::RIGHT, page.y - above);
        self.program_room = wide && !self.jam.on && tallest(column, self.panels_height()) >= LEAST_PROGRAM;
    }

    /// Whether Program is under the deck now rather than in the side column.
    pub(crate) fn program_is_large(&self) -> bool {
        self.under_the_deck() && !self.prefs.patch_under
    }

    /// Whether the picked clip's patch is under the deck now (`patch/pane.rs`).
    pub(crate) fn patch_is_under(&self) -> bool {
        self.under_the_deck() && self.prefs.patch_under
    }

    fn under_the_deck(&self) -> bool {
        self.program_room && self.prefs.program_large && !self.jam.on
    }

    /// With the patch there, Program takes its place.
    pub(crate) fn toggle_large_program(&mut self) {
        let large = self.prefs.program_large && !self.prefs.patch_under;
        (self.prefs.program_large, self.prefs.patch_under) = (!large, false);
        self.save_settings();
    }

    /// The strip under the seam with its two tabs; returns the room right of them.
    pub(crate) fn under_tabs(&mut self, ui: &mut Ui, header: Rect, show: &Show) -> Rect {
        strip_at(ui, header, "", "");
        // a ROW 1 px off the 24 px strip's edges, as every toolbar (`toolbar::Toolbar`)
        let room = header.shrink2(Vec2::new(4.0, 1.0));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut tabs = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(layout).id_salt("under tabs"));
        let picked = segmented_sized(&mut tabs, &["Program", "Patch"], usize::from(self.prefs.patch_under), None, ROW);
        info::over(ui, tabs.min_rect(), || info::text("under-tabs"));
        if let Some(patch) = picked.map(|picked| picked == 1).filter(|patch| *patch != self.prefs.patch_under) {
            (self.prefs.patch_under, self.pane_clicked) = (patch, patch);
            self.save_settings();
            if patch {
                self.follow_picked_patch(show);
            }
        }
        room.with_min_x(tabs.min_rect().right() + 8.0)
    }

    pub(crate) fn toggle_panels(&mut self) {
        self.prefs.dock_folded = !self.prefs.dock_folded;
        self.save_settings();
    }

    /// Lit while Program is under the deck: an icon as quiet as the window button beside it (user,
    /// 2026-12-24: a worded toggle broke the caption's row).
    pub(crate) fn large_button(&mut self, ui: &mut Ui, show: &Show) {
        let button = Button::icon(Icon::Large, "Large Program").on(self.program_is_large()).quiet().height(18.0).width(18.0);
        let button = button.show(ui).hint(ui, "program-large");
        if !self.map_spot(ui, button.rect, Target::LargeProgram, show) && button.clicked() {
            self.toggle_large_program();
        }
    }

    /// Splits `full`, the middle column under its strips, into the deck, which it returns, and what is under it.
    pub(crate) fn split_middle(&self, show: &Show, full: Rect, wide: bool) -> (Rect, Option<Rect>, Rect) {
        let panels = self.panels_height();
        // turning Autopilot on takes its bar from the deck, not from the picture
        let room = full.height() + if self.autopilot_on() { crate::autopilot::BAR } else { 0.0 };
        let (master, folded) = (self.prefs.master_layer, self.prefs.dock_folded);
        let program = if self.patch_is_under() {
            let kept = self.prefs.patch_height.unwrap_or_else(|| patch_start(room, master));
            Some(patch_height(full.size(), kept, folded) + PATCH_CHROME)
        } else {
            let kept = self.prefs.program_height.unwrap_or_else(|| start_height(room, master));
            self.program_is_large().then(|| picture_height(full.size(), kept, folded) + CHROME)
        };
        // `wide` is the window's width, as the shell stacks by it: this column alone is under
        // `NARROW` in any window short of full screen, and the dock then left the bottom
        let deck = if wide { (full.height() - panels - program.unwrap_or(0.0)).max(LEAST_DECK) } else { lanes_height(show) + 60.0 };
        let row = |top: f32, height: f32| Rect::from_min_size(Pos2::new(full.left(), top), Vec2::new(full.width(), height));
        let deck = row(full.top(), deck);
        let program = program.map(|height| row(deck.bottom(), height));
        (deck, program, row(program.map_or(deck.bottom(), |rect| rect.bottom()), panels))
    }

    /// Program under the deck in `rect`: the seam, its strip, the picture. `column` is the middle column's size.
    pub(crate) fn large_program(&mut self, ui: &mut Ui, show: &Show, rect: Rect, column: Vec2) {
        // an id space of its own: it comes and goes above the panels (crates/ui/CLAUDE.md, ids)
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect).scope_id(Id::unique("large program")));
        let ui = &mut panel;
        let height = rect.height() - CHROME;
        let width = height * 16.0 / 9.0;
        self.under_seam(ui, Rect::from_min_size(rect.min, Vec2::new(rect.width(), SEAM)), column, height);

        let header = Rect::from_min_size(rect.min + Vec2::new(0.0, SEAM), Vec2::new(rect.width(), 24.0));
        let room = self.under_tabs(ui, header, show);
        let room = room.with_max_x(room.right() - 6.0);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(layout));
        buttons.spacing_mut().item_spacing.x = 4.0;
        self.float_button(&mut buttons, View::Program);
        self.large_button(&mut buttons, show);
        let left = buttons.min_rect().left() - 12.0;
        // a composition of another shape fills only part of the 16:9 monitor
        let frame = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
        let pixels = composition_in(frame, show).size() * ui.pixels_per_point();
        crate::meta::Meta::new()
            .number(crate::widgets::size_label(show.width, show.height), MUTE)
            .item(format!("shown at {:.0} × {:.0}", pixels.x, pixels.y), MUTE)
            .fit(ui.painter(), left - room.left())
            .place(ui, Pos2::new(left, header.center().y), Align2::RIGHT_CENTER);

        let stage = Rect::from_min_max(header.left_bottom(), rect.max);
        ui.painter().rect_filled(stage, 0.0, STAGE);
        let picture = Rect::from_center_size(stage.center(), Vec2::new(width, height));
        let mut picture_ui = ui.new_child(egui::UiBuilder::new().max_rect(picture));
        self.program(&mut picture_ui, width).hint(ui, "monitor");
        // the side column's picture is soft at this size
        let wanted = self.wanted.get_mut();
        (wanted.large, wanted.view_program) = (true, width * ui.pixels_per_point() > output::LARGE_PROGRAM.0 as f32);
    }

    /// The patch under the deck in `rect`: its seam, then the pane.
    pub(crate) fn patch_under(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect, column: Vec2) {
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect).scope_id(Id::unique("patch under the deck")));
        let ui = &mut panel;
        self.under_seam(ui, rect.with_max_y(rect.top() + SEAM), column, rect.height() - PATCH_CHROME);
        let below = rect.with_min_y(rect.top() + SEAM);
        let mut pane = ui.new_child(egui::UiBuilder::new().max_rect(below));
        pane.set_clip_rect(below.intersect(ui.clip_rect()));
        self.patch_pane(&mut pane, show);
    }

    /// The bar over what is under the deck, dragged up for more of it (`height` now).
    fn under_seam(&mut self, ui: &mut Ui, rect: Rect, column: Vec2, height: f32) {
        let seam = ui.interact(rect, ui.scope_id().with("seam"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
        ui.painter().rect_filled(rect, 0.0, if seam.hovered() || seam.dragged() { RAISED } else { CONTROL });
        ui.painter().rect_filled(Rect::from_center_size(rect.center(), Vec2::new(48.0, 2.0)), 0.0, focus());
        let mut taller = if seam.dragged() { -seam.drag_delta().y } else { 0.0 };
        if seam.has_focus() {
            // as `Value` does: the arrows move the seam instead of the focus
            let filter = egui::EventFilter { vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(seam.id, filter));
            taller += 8.0 * ui.input(|input| f32::from(input.key_pressed(Key::ArrowUp)) - f32::from(input.key_pressed(Key::ArrowDown)));
        }
        let freed = if self.prefs.dock_folded { FREED } else { 0.0 };
        let patch = self.prefs.patch_under;
        let most = if patch { tallest_patch } else { tallest }(column, self.panels_height()).max(LEAST_PROGRAM);
        let kept = if patch { &mut self.prefs.patch_height } else { &mut self.prefs.program_height };
        if taller != 0.0 {
            *kept = Some((height + taller).clamp(LEAST_PROGRAM, most) - freed);
        }
        if seam.double_clicked() {
            *kept = None;
        }
        // a drag is written once, as it ends
        if seam.drag_stopped() || seam.double_clicked() || taller != 0.0 && !seam.dragged() {
            self.save_settings();
        }
        let (label, hint) = if patch { ("Patch height", "patch-seam") } else { ("Program height", "program-seam") };
        reachable(ui, &seam, || WidgetInfo::slider(true, f64::from(height), label));
        seam.hint(ui, hint);
    }

    /// Audio and Composition in `rect`, or the line they fold to.
    pub(crate) fn panels(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        // id spaces of their own: the large Program above comes and goes, and so do they
        let child = |ui: &mut Ui, rect: Rect, salt: &str| {
            ui.new_child(egui::UiBuilder::new().max_rect(rect).scope_id(Id::unique(("panels under the deck", salt))))
        };
        let audio = rect.with_max_x(rect.left() + rect.width() / 2.3);
        let composition = rect.with_min_x(audio.right());
        if self.prefs.dock_folded {
            let mut line = child(ui, rect, "folded");
            self.folded_panels(&mut line, show, audio, composition);
            ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, LINE));
            return;
        }
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, LINE));
        ui.painter().vline(audio.right(), rect.y_range(), Stroke::new(1.0, LINE));
        let mut audio_ui = child(ui, audio.shrink(0.5), "audio");
        {
            profiling::scope!("audio panel");
            let gain = self.audio(&mut audio_ui, show);
            self.map_spot(ui, gain, Target::AudioGain, show);
        }
        let mut composition_ui = child(ui, composition.shrink(0.5), "composition");
        let (spots, settings, dark) = {
            profiling::scope!("composition panel");
            // last frame's setup: the dock only asks whether there is a rig and lights its lamp
            let setup = engine::lock(&self.setup).clone();
            let lights = self.lights_lamp(show, &setup).map(|lamp| LightsRow { dark: engine::lock(&self.lights).dark, lamp });
            composition_panel(&mut composition_ui, show, self.map_mode, lights)
        };
        if settings {
            self.inspect = Inspect::Composition;
        }
        if dark {
            self.lights_control(crate::controls::LightsControl::Dark, 1.0);
        }
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        let fold = Rect::from_min_size(Pos2::new(composition.right() - 4.0 - FOLD, composition.top() + 3.0), Vec2::splat(FOLD));
        self.panels_button(&mut composition_ui, show, fold);
    }

    /// The arrow that folds the panels, or brings them back.
    fn panels_button(&mut self, ui: &mut Ui, show: &Show, at: Rect) {
        let (icon, label) =
            if self.prefs.dock_folded { (Icon::Up, "Show Audio and Composition") } else { (Icon::Down, "Hide Audio and Composition") };
        let button = ui.put(at, |ui: &mut Ui| Button::icon(icon, label).quiet().height(at.height()).width(at.width()).show(ui));
        let button = button.hint(ui, "panels-fold");
        if !self.map_spot(ui, button.rect, Target::Panels, show) && button.clicked() {
            self.toggle_panels();
        }
    }

    /// The panels as one line: the levels, Kick and Hats, then the crossfader's value and Strobe.
    fn folded_panels(&mut self, ui: &mut Ui, show: &mut Show, audio: Rect, composition: Rect) {
        strip_at(ui, audio.union(composition), "Audio", "");
        let (bands, spectrum) = (self.levels.bands(), self.levels.spectrum());
        let mut x = strip_room(ui, audio, caps_job("Audio")).left();
        for (level, band) in bands.into_iter().zip(["BASS", "MID", "HIGH"]) {
            let name = ui.painter().layout_no_wrap(band.into(), mono(TYPE_TAG), MUTE);
            let bar = Rect::from_min_size(Pos2::new(x + name.size().x + 5.0, audio.center().y - 4.0), Vec2::new(27.0, 8.0));
            if bar.right() > audio.right() - 8.0 {
                break;
            }
            ui.painter().galley(Pos2::new(x, audio.center().y - name.size().y / 2.0), name, MUTE);
            meter(ui, bar, level, 0.0);
            x = bar.right() + 10.0;
        }
        let signals = Signals { bands, spectrum, ..Signals::default() };
        for (name, (low, high)) in [("KICK", engine::KICK_HZ), ("HATS", engine::HATS_HZ)] {
            let spot = Rect::from_min_size(Pos2::new(x, audio.top()), Vec2::new(48.0, audio.height()));
            if spot.right() <= audio.right() {
                lamp(ui, spot, name, signals.loudest(low, high));
            }
            x = spot.right() + 8.0;
        }

        let fold = Rect::from_center_size(Pos2::new(composition.right() - 4.0 - FOLD / 2.0, composition.center().y), Vec2::splat(FOLD));
        self.panels_button(ui, show, fold);
        let strobe = Rect::from_min_size(Pos2::new(fold.left() - 4.0 - 72.0, composition.top() + 1.0), Vec2::new(72.0, ROW));
        let strobing = show.master.strobe || show.master.strobe_auto;
        let button = ui.put(strobe, |ui: &mut Ui| {
            let button = if strobing { Button::new("STROBE").chip() } else { Button::new("Strobe") };
            button.key("S").width(strobe.width()).height(ROW).show(ui).hint(ui, "strobe")
        });
        if !self.map_spot(ui, button.rect, Target::StrobeToggle, show) && button.clicked() {
            (show.master.strobe, show.master.strobe_auto) = (!strobing, false);
        }
        let fader = Rect::from_min_size(Pos2::new(strobe.left() - 4.0 - 104.0, strobe.top()), Vec2::new(104.0, ROW));
        let value = ui.put(fader, |ui: &mut Ui| {
            Value::new("A / B", &mut show.crossfader.position, 0.0..=1.0).default(0.5).show(ui, fader.width()).hint(ui, "xfade")
        });
        self.map_spot(ui, value.rect, Target::Crossfader, show);
        let title = ui.painter().layout_job(caps_job("Composition"));
        let at = Pos2::new(composition.left() + 10.0, composition.center().y - title.size().y / 2.0);
        if at.x + title.size().x + 8.0 <= fader.left() {
            ui.painter().galley(at, title, MUTE);
        }
    }
}

/// The fold arrow's side.
pub(crate) const FOLD: f32 = 18.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// The design canvas's sizes at 1440 × 900: folding hands its room to the picture, which stops at the
    /// column's width and never squeezes the deck out.
    #[test]
    fn the_large_program_takes_what_folding_frees_and_leaves_the_deck_room() {
        let column = Vec2::new(880.0, 814.0);
        assert_eq!(picture_height(column, START, false), 304.0);
        assert_eq!(picture_height(column, START, true), 304.0 + FREED);
        assert_eq!(picture_height(column, 4000.0, false), 814.0 - PANELS - CHROME - LEAST_DECK);
        assert_eq!(picture_height(column, 4000.0, true), 872.0 * 9.0 / 16.0);
        assert_eq!(picture_height(column, *PROGRAM_HEIGHTS.start(), true), LEAST_PROGRAM);
        assert!(tallest(Vec2::new(880.0, 400.0), PANELS) < LEAST_PROGRAM, "a low window keeps the small monitor");
    }

    /// A small laptop's deck keeps two and a half layers in view under the open MASTER lane; a larger window
    /// starts at the full size.
    #[test]
    fn the_large_program_starts_smaller_where_the_deck_is_short() {
        let laptop = start_height(796.0, true);
        assert!((240.0..START).contains(&laptop), "{laptop}");
        assert_eq!(start_height(796.0, false), START, "without the MASTER lane there is room");
        assert_eq!(start_height(900.0, true), START);
        assert_eq!(start_height(600.0, true), LEAST_START);
    }
}
