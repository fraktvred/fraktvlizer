//! A workspace's toolbar in its heading strip (UI refresh Decision 5, the Toolbars board): from the
//! left the view segments, a hairline, the toggles with their lamps, a hairline, the one-shot actions
//! as quiet buttons; at the right end Fit and the zoom. Every control at ROW height in `body(12)`.
use crate::style::*;
use crate::widgets::{StripBar, strip_room};
use eframe::egui::{self, Rect, Sense, Ui, Vec2};

/// Between a toolbar's controls.
const GAP: f32 = 4.0;
/// A group's hairline adds this on each side, beyond `GAP`.
const RULE_SPACE: f32 = 6.0;

/// The controls of one toolbar. Those at the right end go in first (`end`), then the rest from the
/// left (`add`): when the strip runs out of room the last added leave first, so add the ones to keep
/// longest first.
pub struct Toolbar {
    end: StripBar,
    start: Option<StripBar>,
    /// A hairline goes before the next control added from the left.
    rule: bool,
}

impl Toolbar {
    /// The toolbar in `header`, right of its `title`.
    pub fn new(ui: &mut Ui, header: Rect, title: egui::text::LayoutJob) -> Self {
        // `strip_room` keeps 3 px off the strip's edges, 18 px; a ROW needs 1 px off its 24
        let room = strip_room(ui, header, title).expand2(Vec2::new(0.0, 2.0));
        Toolbar { end: StripBar::new(ui, room, GAP), start: None, rule: false }
    }

    /// A control at the right end, right to left: the zoom first, then Fit.
    pub fn end<R>(&mut self, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        self.end.add(salt, add)
    }

    /// A control from the left, once the end's are in; left out, with every later one, when it no
    /// longer fits. A `rule` asked for before goes in with it, so a group and its hairline leave together.
    pub fn add<R>(&mut self, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let end = &mut self.end;
        let start = self.start.get_or_insert_with(|| {
            // up to the end's last control and a gap
            let room = end.ui.available_rect_before_wrap();
            let room = Rect::from_min_max(room.min, egui::pos2((room.right() - GAP).max(room.left()), room.bottom()));
            let mut ui = end.ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)));
            ui.spacing_mut().item_spacing.x = GAP;
            StripBar { ui, full: end.full }
        });
        let rule = std::mem::take(&mut self.rule);
        start.add(salt, |ui| {
            if rule {
                hairline(ui);
            }
            add(ui)
        })
    }

    /// Ends a group: a hairline before the next control added from the left.
    pub fn rule(&mut self) {
        self.rule = true;
    }
}

/// A strip's title as `widgets::named` writes it, then more readouts in MUTE, each `META_GAP` after
/// the one before, never joined by "·": "FRAME  Reel  9:16".
pub fn titled(kind: &str, name: &str, more: &[&str]) -> egui::text::LayoutJob {
    let mut job = crate::widgets::named(kind, name);
    for part in more.iter().filter(|part| !part.is_empty()) {
        // a number ("1920 × 1080", "60 fps") in mono, as every readout's numbers
        let font_id = if part.starts_with(|c: char| c.is_ascii_digit()) { mono(11.5) } else { body(11.5) };
        job.append(part, META_GAP, egui::TextFormat { font_id, color: MUTE, ..Default::default() });
    }
    job
}

/// A 24 px heading strip titled by `title` (`titled`), as `widgets::strip_named` draws one.
pub fn strip_titled(ui: &mut Ui, title: egui::text::LayoutJob, right: &str) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, PANEL);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, LINE));
    crate::widgets::left_and_right(painter, rect, title, &crate::keys::os(right), body(11.0));
    rect
}

/// A LINE hairline as tall as a row, with a group's space on each side: a toolbar laid out by hand
/// (Patch's) ends its groups with it.
pub fn hairline(ui: &mut Ui) {
    ui.add_space(RULE_SPACE);
    let (rule, _) = ui.allocate_exact_size(Vec2::new(1.0, ROW), Sense::hover());
    ui.painter().rect_filled(rule, 0.0, LINE);
    ui.add_space(RULE_SPACE);
}
