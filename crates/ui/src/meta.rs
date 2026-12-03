//! Readouts side by side: several values in one row, told apart by space, a label in mute
//! capitals or a key chip, never by a separator glyph joining them into one string.
use crate::style::*;
use eframe::egui::{self, Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use std::sync::Arc;

/// One thing in a `Meta` row.
enum Item {
    /// A value, optionally after a label in mute capitals (`KEY value`).
    Value { key: Option<String>, text: String, font: FontId, colour: Color32 },
    /// A key in a chip, then what it does: an instruction, not data.
    Key { key: String, does: String },
    /// A state that is on, as an outlined pill (`INV`).
    Chip(String),
}

/// A row of readouts. Painted where the caller lays out by hand (`paint`, or `place` to name it
/// for screen readers too), or placed in a `Ui` (`show`), where it wraps by whole items when the
/// row is too narrow. An item never breaks inside: its spaces are drawn as no-break spaces, so
/// a number keeps its unit ("60 fps", "1 px"). Screen readers get the row as one label, the
/// items joined by commas and a pair as "key: value"; the gaps are paint only.
#[derive(Default)]
pub struct Meta {
    items: Vec<Item>,
    gap: Option<f32>,
}

impl Meta {
    pub fn new() -> Self {
        Self::default()
    }

    /// Readouts that travel as one string (a fold's summary, a tree row's tag) with a tab between
    /// them, each part an item: the tab stands where a "·" would have joined them.
    pub fn split(text: &str, font: FontId, colour: Color32) -> Self {
        text.split('\t').fold(Self::new(), |meta, part| meta.value(None, part, font.clone(), colour))
    }

    /// A plain value in body text.
    pub fn item(self, text: impl Into<String>, colour: Color32) -> Self {
        self.value(None, text, body(11.0), colour)
    }

    /// A number that changes while you watch, in mono.
    pub fn number(self, text: impl Into<String>, colour: Color32) -> Self {
        self.value(None, text, mono(11.0), colour)
    }

    /// A value after its label in mute capitals, the label style of `caps`.
    pub fn keyed(self, key: &str, text: impl Into<String>, colour: Color32) -> Self {
        self.value(Some(key.to_string()), text, mono(11.0), colour)
    }

    /// Any value, in any font.
    pub fn value(mut self, key: Option<String>, text: impl Into<String>, font: FontId, colour: Color32) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.items.push(Item::Value { key, text, font, colour });
        }
        self
    }

    /// A key hint: the key in a chip (`keys::os` spelling), then what it does in mute.
    pub fn key(mut self, key: &str, does: &str) -> Self {
        self.items.push(Item::Key { key: crate::keys::os(key).to_string(), does: does.to_string() });
        self
    }

    /// A state that is on, shown as a pill; leave it out when off.
    pub fn chip(mut self, text: &str) -> Self {
        self.items.push(Item::Chip(text.to_uppercase()));
        self
    }

    /// The space between items, when `META_GAP` is too wide (a table cell).
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = Some(gap);
        self
    }

    /// What a screen reader says: the items in order, by commas.
    pub fn spoken(&self) -> String {
        let said = self.items.iter().map(|item| match item {
            Item::Value { key: Some(key), text, .. } => format!("{key}: {}", text.trim()),
            Item::Value { key: None, text, .. } => text.trim().to_string(),
            Item::Key { key, does } => format!("{key}: {does}"),
            Item::Chip(text) => text.to_lowercase(),
        });
        said.collect::<Vec<_>>().join(", ")
    }

    /// How wide the row paints.
    pub fn width(&self, painter: &Painter) -> f32 {
        self.across(&self.lay(painter))
    }

    /// The row with items left out from its end until it is at most `width` wide, perhaps none.
    pub fn fit(mut self, painter: &Painter, width: f32) -> Self {
        while !self.items.is_empty() && self.width(painter) > width {
            self.items.pop();
        }
        self
    }

    fn across(&self, laid: &[(f32, Vec<Part>)]) -> f32 {
        laid.iter().map(|(width, _)| width).sum::<f32>() + self.between() * laid.len().saturating_sub(1) as f32
    }

    /// Paints the row with `align`'s corner or edge at `at` (only the horizontal part and the
    /// vertical centre are used); returns where it went.
    pub fn paint(&self, painter: &Painter, at: Pos2, align: Align2) -> Rect {
        let laid = self.lay(painter);
        let width = self.across(&laid);
        let left = match align.x() {
            egui::Align::Min => at.x,
            egui::Align::Center => at.x - width / 2.0,
            egui::Align::Max => at.x - width,
        };
        let rect = Rect::from_min_size(Pos2::new(left, at.y - META_HEIGHT / 2.0), Vec2::new(width, META_HEIGHT));
        let mut x = left;
        for (index, (width, parts)) in laid.into_iter().enumerate() {
            if index > 0 {
                x += self.between();
            }
            for part in parts {
                part.paint(painter, x, rect.center().y);
            }
            x += width;
        }
        rect
    }

    /// `paint`, and a hover response there named for screen readers (painted rows are
    /// otherwise invisible to them).
    pub fn place(&self, ui: &Ui, at: Pos2, align: Align2) -> Response {
        let rect = self.paint(ui.painter(), at, align);
        let id = ui.scope_id().with(("meta", rect.min.x.to_bits(), rect.min.y.to_bits()));
        let response = ui.interact(rect, id, Sense::hover());
        let spoken = self.spoken();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        response
    }

    /// Places the row in `ui` as one hoverable thing, named for screen readers. Wider than the
    /// room left, it wraps between items onto more lines, `META_KEY_GAP` apart.
    pub fn show(&self, ui: &mut Ui) -> Response {
        let laid = self.lay(ui.painter());
        let lines = self.lines(&laid, ui.available_width());
        let width = lines.iter().map(|line| self.across_of(&laid, line)).fold(0.0, f32::max);
        let height = lines.len() as f32 * META_HEIGHT + lines.len().saturating_sub(1) as f32 * META_KEY_GAP;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let mut laid: Vec<_> = laid.into_iter().map(Some).collect();
        for (row, line) in lines.iter().enumerate() {
            let centre = rect.top() + row as f32 * (META_HEIGHT + META_KEY_GAP) + META_HEIGHT / 2.0;
            let mut x = rect.left();
            for (index, at) in line.iter().enumerate() {
                if index > 0 {
                    x += self.between();
                }
                let (width, parts) = laid[*at].take().expect("each item is on one line");
                for part in parts {
                    part.paint(ui.painter(), x, centre);
                }
                x += width;
            }
        }
        let spoken = self.spoken();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        response
    }

    /// The items of each line when the row may be `room` wide: as many as fit, at least one.
    fn lines(&self, laid: &[(f32, Vec<Part>)], room: f32) -> Vec<Vec<usize>> {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut used = 0.0;
        for (at, (width, _)) in laid.iter().enumerate() {
            match lines.last_mut() {
                Some(line) if used + self.between() + width <= room => {
                    line.push(at);
                    used += self.between() + width;
                }
                _ => {
                    lines.push(vec![at]);
                    used = *width;
                }
            }
        }
        lines
    }

    fn across_of(&self, laid: &[(f32, Vec<Part>)], line: &[usize]) -> f32 {
        line.iter().map(|at| laid[*at].0).sum::<f32>() + self.between() * line.len().saturating_sub(1) as f32
    }

    fn between(&self) -> f32 {
        self.gap.unwrap_or(META_GAP)
    }

    /// Each item's width and its parts, placed from the item's left edge.
    fn lay(&self, painter: &Painter) -> Vec<(f32, Vec<Part>)> {
        // no-break spaces, so nothing that ever wraps this text can part a number from its unit
        let lay = |text: &str, font: FontId, colour: Color32| painter.layout_no_wrap(text.replace(' ', "\u{a0}"), font, colour);
        self.items
            .iter()
            .map(|item| match item {
                Item::Value { key, text, font, colour } => {
                    let mut parts = Vec::new();
                    let mut x = 0.0;
                    if let Some(key) = key {
                        let galley = painter.layout_job(crate::widgets::caps_job(key));
                        x += galley.size().x + META_KEY_GAP;
                        parts.push(Part::Text(0.0, galley));
                    }
                    let galley = lay(text, font.clone(), *colour);
                    let width = x + galley.size().x;
                    parts.push(Part::Text(x, galley));
                    (width, parts)
                }
                Item::Key { key, does } => {
                    let chip = lay(key, mono(10.0), FG);
                    let chip_width = chip.size().x + 10.0;
                    let does = lay(does, body(11.0), MUTE);
                    let width = chip_width + META_KEY_GAP + does.size().x;
                    (width, vec![Part::Kbd(0.0, chip), Part::Text(chip_width + META_KEY_GAP, does)])
                }
                Item::Chip(text) => {
                    let job = egui::text::LayoutJob::single_section(
                        text.clone(),
                        egui::TextFormat { font_id: semibold(TYPE_CAPS), color: DIM, extra_letter_spacing: 0.6, ..Default::default() },
                    );
                    let galley = painter.layout_job(job);
                    (galley.size().x + 10.0, vec![Part::Pill(0.0, galley)])
                }
            })
            .collect()
    }
}

/// A laid-out piece of an item, at its x from the item's left edge.
enum Part {
    Text(f32, Arc<Galley>),
    Kbd(f32, Arc<Galley>),
    Pill(f32, Arc<Galley>),
}

impl Part {
    fn paint(self, painter: &Painter, left: f32, centre: f32) {
        match self {
            Part::Text(x, galley) => {
                let at = Pos2::new(left + x, centre - galley.size().y / 2.0);
                painter.galley(at, galley, MUTE);
            }
            // as `info::chip` draws a key: mono on the raised ground
            Part::Kbd(x, galley) => {
                let at = Pos2::new(left + x, centre - (galley.size().y + 2.0) / 2.0);
                crate::info::chip_galley(painter, at, galley);
            }
            Part::Pill(x, galley) => {
                let rect = Rect::from_center_size(
                    Pos2::new(left + x + (galley.size().x + 10.0) / 2.0, centre),
                    Vec2::new(galley.size().x + 10.0, galley.size().y + 2.0),
                );
                painter.rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, LINE_STRONG), egui::StrokeKind::Inside);
                painter.galley(rect.min + Vec2::new(5.0, 1.0), galley, DIM);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_reads_as_its_items_without_separators() {
        let meta =
            Meta::new().item("4 layers", MUTE).item("8 columns", MUTE).keyed("Screen 1", "60/60 fps", MUTE).key("Arrows", "nudge 1 px");
        assert_eq!(meta.spoken(), "4 layers, 8 columns, Screen 1: 60/60 fps, Arrows: nudge 1 px");
        assert_eq!(Meta::new().item("4 layers", MUTE).item("", MUTE).spoken(), "4 layers", "an empty value is left out");
    }

    #[test]
    fn items_sit_a_gap_apart() {
        let ctx = egui::Context::default();
        crate::style::theme(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let one = Meta::new().item("4 layers", MUTE).paint(painter, Pos2::ZERO, Align2::LEFT_CENTER);
            let two = Meta::new().item("4 layers", MUTE).item("4 layers", MUTE).paint(painter, Pos2::ZERO, Align2::LEFT_CENTER);
            assert!((two.width() - (one.width() * 2.0 + META_GAP)).abs() < 0.5);
            let right = Meta::new().item("4 layers", MUTE).paint(painter, Pos2::new(100.0, 0.0), Align2::RIGHT_CENTER);
            assert!((right.right() - 100.0).abs() < 0.01);
            // too narrow for both: they go on two lines, whole
            let narrow = ui.scope(|ui| {
                ui.set_max_width(one.width() + 1.0);
                Meta::new().item("4 layers", MUTE).item("4 layers", MUTE).show(ui).rect
            });
            assert!((narrow.inner.height() - (META_HEIGHT * 2.0 + META_KEY_GAP)).abs() < 0.5, "{:?}", narrow.inner);
            assert!((narrow.inner.width() - one.width()).abs() < 0.5);
            // the no-break space the items are drawn with is in every font they use
            for font in [body(11.0), mono(11.0), semibold(10.5)] {
                assert!(ui.ctx().fonts_mut(|fonts| fonts.has_glyph(&font, '\u{a0}')), "{font:?} lacks a no-break space");
            }
        })
        .textures_delta
        .clear();
    }
}
