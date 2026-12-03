//! A panel's heading strip, its title and right text, and the bar of controls inside it.
use super::*;

/// The 24 px heading strip of a panel: a section name in capitals on the left, plain text on the right.
pub fn strip(ui: &mut Ui, left: &str, right: &str) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    strip_at(ui, rect, left, right);
    rect
}

pub fn strip_at(ui: &Ui, rect: Rect, left: &str, right: &str) {
    strip_job(ui, rect, caps_job(left), right);
}

/// A strip titled by what a thing is and which one (`named`).
pub fn strip_named(ui: &mut Ui, kind: &str, name: &str, right: &str) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    strip_job(ui, rect, named(kind, name), right);
    rect
}

/// A title that says what a thing is and which one: the kind in mute capitals, the name after it
/// in plain text. The change of type tells them apart, so no separator glyph goes between.
pub fn named(kind: &str, name: &str) -> egui::text::LayoutJob {
    let mut job = caps_job(kind);
    job.append(name, 6.0, egui::TextFormat { font_id: body(11.5), color: DIM, ..Default::default() });
    job
}

fn strip_job(ui: &Ui, rect: Rect, title: egui::text::LayoutJob, right: &str) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, PANEL);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    left_and_right(painter, rect, title, &crate::keys::os(right), body(11.0));
}

/// The space between a strip's title and whatever sits right of it.
const STRIP_GAP: f32 = 16.0;

/// How wide a row's left and right text may be in `width` (between the 10 px insets): the left
/// wins and shortens only past the row itself; the right gets what is left after a gap, or is
/// left out when that is too little to read.
pub(super) fn strip_fit(width: f32, left: f32, right: f32) -> (f32, Option<f32>) {
    let left = left.min(width.max(0.0));
    let room = width - left - if left > 0.0 { STRIP_GAP } else { 0.0 };
    (left, (right > 0.0 && room >= right.min(40.0)).then_some(right.min(room)))
}

/// One line of `job` at most `max_width` wide, cut with "…".
pub fn one_line(mut job: egui::text::LayoutJob, max_width: f32) -> egui::text::LayoutJob {
    job.wrap = egui::text::TextWrapping { max_width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    job
}

/// Paints `left` from `row`'s left and `right` against its right, 10 px in, each centred on the
/// row: narrow, the right one shortens with "…" or goes, so the two never overlap.
pub fn left_and_right(painter: &egui::Painter, row: Rect, left: egui::text::LayoutJob, right: &str, font: egui::FontId) {
    let right = egui::text::LayoutJob::single_section(right.to_string(), egui::TextFormat::simple(font, MUTE));
    let left_galley = painter.layout_job(left.clone());
    let natural = if right.text.is_empty() { 0.0 } else { painter.layout_job(right.clone()).size().x };
    let (left_width, right_width) = strip_fit(row.width() - 20.0, left_galley.size().x, natural);
    let left_galley = if left_width < left_galley.size().x { painter.layout_job(one_line(left, left_width)) } else { left_galley };
    painter.galley(Pos2::new(row.left() + 10.0, row.center().y - left_galley.size().y / 2.0), left_galley, MUTE);
    if let Some(width) = right_width {
        let galley = painter.layout_job(one_line(right, width));
        painter.galley(Pos2::new(row.right() - 10.0 - galley.size().x, row.center().y - galley.size().y / 2.0), galley, MUTE);
    }
}

/// The part of a strip titled `title` its own controls may use: right of the title and a gap,
/// to 10 px from its right end, 3 px in from top and bottom. Controls placed outside it would
/// cover the title.
pub fn strip_room(ui: &Ui, rect: Rect, title: egui::text::LayoutJob) -> Rect {
    let width = ui.painter().layout_job(title).size().x;
    let left = (rect.left() + 10.0 + width + STRIP_GAP).min(rect.right() - 10.0);
    Rect::from_min_max(Pos2::new(left, rect.top() + 3.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 3.0))
}

/// `strip_room` for a `strip` titled `left` with `right` (a count) at its right end: the room
/// ends 8 px before that text, so controls sit between the title and the count.
pub fn strip_room_before(ui: &Ui, rect: Rect, left: &str, right: &str) -> Rect {
    let mut room = strip_room(ui, rect, caps_job(left));
    let right = ui.painter().layout_no_wrap(right.to_string(), body(11.0), MUTE).size().x;
    room.max.x = (room.max.x - right - 8.0).max(room.min.x);
    room
}

/// A row of controls in `strip_room`, right to left, that leaves out the first control that no
/// longer fits and every one after it, instead of drawing them over the title or each other:
/// add the ones to keep longest first.
pub struct StripBar {
    pub ui: Ui,
    /// A control has been left out, so every later one is too.
    pub full: bool,
}

impl StripBar {
    pub fn new(ui: &mut Ui, room: Rect, spacing: f32) -> Self {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)));
        ui.spacing_mut().item_spacing.x = spacing;
        StripBar { ui, full: false }
    }

    /// `add` if it still fits; `salt` names it among the bar's controls.
    pub fn add<R>(&mut self, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        if self.full {
            return None;
        }
        // a control not yet measured is no reason to leave out the rest: they measure in the same frame
        let measured = last_width(&self.ui, salt).is_some();
        let shown = if_fits(&mut self.ui, salt, add);
        self.full = shown.is_none() && measured;
        shown
    }
}

fn last_width(ui: &Ui, salt: &str) -> Option<f32> {
    ui.data(|data| data.get_temp(ui.scope_id().with(("fits", salt))))
}

/// `add` in `ui` if it fits the width left there, judged by its width last frame (kept under
/// `salt`): its size isn't known before it is laid out, so its very first frame lays it out
/// unseen and returns None.
pub fn if_fits<R>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let id = ui.scope_id().with(("fits", salt));
    let known = last_width(ui, salt);
    if known.is_some_and(|width| width > ui.available_width() + 0.5) {
        return None;
    }
    let builder = egui::UiBuilder::new().id_salt(("fits", salt));
    let shown = ui.scope_builder(if known.is_some() { builder } else { builder.invisible() }, add);
    ui.data_mut(|data| data.insert_temp(id, shown.response.rect.width()));
    known.map(|_| shown.inner)
}

pub(crate) fn caps_job(text: &str) -> egui::text::LayoutJob {
    egui::text::LayoutJob::single_section(
        text.to_uppercase(),
        egui::TextFormat { font_id: semibold(TYPE_CAPS), color: MUTE, extra_letter_spacing: CAPS_SPACING, ..Default::default() },
    )
}
