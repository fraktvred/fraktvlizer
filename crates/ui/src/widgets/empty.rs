//! Empty states (review card 5, design canvas "Fraktvlizer empty states", 2026-11-24): a middle column
//! with nothing to show draws a sketch of its own view, then a title, one sentence, the default button
//! and where the result lands (`Stage`); a search with no results says so in one line (`nothing_matches`).
use super::*;

/// The sketch's dashed outlines: what will be there.
pub const SKETCH_EDGE: Color32 = LINE_STRONG;
/// Space between a stage page's sketch, title, button and landing line.
const STAGE_GAP: f32 = 16.0;
/// The title, sentence, button and landing line take this much under the sketch.
const STAGE_TEXT_HEIGHT: f32 = 230.0;

/// The sketch's connections (wires, sample lines, an orbit): the accent at low strength.
pub fn sketch_line() -> Color32 {
    focus().gamma_multiply(0.45)
}

/// A dashed rectangle in `SKETCH_EDGE`, filled with `GROUND` so wires behind it stop at its edge.
pub fn sketch_box(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, GROUND);
    dashed_outline(painter, &[rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()]);
}

/// A dashed line along `points` in `SKETCH_EDGE`.
pub fn dashed_outline(painter: &egui::Painter, points: &[Pos2]) {
    painter.extend(egui::Shape::dashed_line(points, Stroke::new(1.0, SKETCH_EDGE), 3.0, 3.0));
}

/// A part of a stage page's landing line ("Goes on Look, column 9").
pub enum Lands<'a> {
    /// Plain words, FAINT.
    Words(&'a str),
    /// The name of a place in the app, DIM.
    Name(&'a str),
    /// A number, mono FAINT.
    Number(String),
}

/// What a middle column says while it has nothing to show. `idle` is the quieter form for a view
/// whose things exist but show nothing (lights while nothing plays): its title is DIM and it has no button.
pub struct Stage<'a> {
    pub title: &'a str,
    pub sentence: &'a str,
    /// The default answer, with its ↵ chip; None on an idle page.
    pub button: Option<&'a str>,
    pub lands: &'a [Lands<'a>],
    /// How tall the sketch above the title is (Patch's: 100).
    pub sketch_height: f32,
}

/// What a stage page's button did: pressed, or ↵ with nothing focused and no menu open.
pub struct StageAnswer {
    pub button: Option<Response>,
    pub pressed: bool,
    pub enter: bool,
}

impl Stage<'_> {
    /// Lays the page out centred in `area`; `sketch` paints the view's furniture into the 576 px wide
    /// rect above the title.
    pub fn show(&self, ui: &mut Ui, area: Rect, sketch: impl FnOnce(&egui::Painter, Rect)) -> StageAnswer {
        let painter = ui.painter_at(area);
        let column = Rect::from_center_size(area.center(), Vec2::new(580.0, self.sketch_height + STAGE_TEXT_HEIGHT));
        let mut page = ui.new_child(egui::UiBuilder::new().max_rect(column).layout(egui::Layout::top_down(egui::Align::Center)));
        page.spacing_mut().item_spacing.y = 8.0;
        if self.sketch_height > 0.0 {
            let (room, _) = page.allocate_exact_size(Vec2::new(576.0, self.sketch_height), Sense::hover());
            sketch(&painter, room);
            page.add_space(STAGE_GAP);
        }
        let title = if self.button.is_some() { FG } else { DIM };
        page.label(egui::RichText::new(self.title).font(medium(TYPE_EMPTY_TITLE)).color(title));
        page.scope(|ui| {
            ui.set_max_width(540.0);
            ui.label(egui::RichText::new(self.sentence).font(body(TYPE_EMPTY_BODY)).color(MUTE));
        });
        let mut answer = StageAnswer { button: None, pressed: false, enter: false };
        if let Some(label) = self.button {
            page.add_space(STAGE_GAP);
            // ↵ is the default answer here, as in a dialog; a focused field or button or an open menu keeps it
            answer.enter = ui.input(|input| input.key_pressed(Key::Enter))
                && ui.memory(|memory| memory.focused().is_none())
                && !egui::Popup::is_any_open(ui.ctx());
            let button = Button::new(label).default().key("↵").height(32.0).show(&mut page);
            answer.pressed = button.clicked();
            answer.button = Some(button);
        }
        if !self.lands.is_empty() {
            page.add_space(STAGE_GAP);
            let mut said = egui::text::LayoutJob::default();
            for part in self.lands {
                let (text, format) = match part {
                    Lands::Words(words) => (*words, egui::TextFormat::simple(body(TYPE_EMPTY_LANDS), FAINT)),
                    Lands::Name(name) => (*name, egui::TextFormat::simple(body(TYPE_EMPTY_LANDS), DIM)),
                    Lands::Number(number) => (number.as_str(), egui::TextFormat::simple(mono(TYPE_EMPTY_LANDS), FAINT)),
                };
                said.append(text, 0.0, format);
            }
            page.label(said);
        }
        answer
    }
}

/// A search that found nothing: what was typed, so a typo shows, and where there is one, a way out.
pub fn nothing_matches(ui: &mut Ui, typed: &str, way_out: Option<&str>) {
    note(ui, format!("Nothing matches \u{201c}{}\u{201d}.", typed.trim()));
    if let Some(way_out) = way_out {
        note(ui, way_out);
    }
}
