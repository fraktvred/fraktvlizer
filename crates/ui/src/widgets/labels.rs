//! The two quiet labels inside a panel: a group's heading and a tag beside a name.
use super::*;

/// The heading of a group inside a panel, the second level under the strip's capitals: sentence
/// case, medium, DIM, with `right` (a count, mostly) in mono MUTE at its right end.
pub fn group_heading(ui: &mut Ui, name: &str, right: &str) {
    ui.add_space(6.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let name = crate::keys::os(name);
    let painter = ui.painter();
    painter.text(rect.left_center(), Align2::LEFT_CENTER, &name, medium(TYPE_GROUP), DIM);
    if !right.is_empty() {
        painter.text(rect.right_center(), Align2::RIGHT_CENTER, right, mono(11.0), MUTE);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
    ui.add_space(2.0);
}

/// A tag beside a name ("armed", "built-in", "not sent", "on"): mono 10 in MUTE, no fill.
/// Returns where it was drawn.
pub fn tag(painter: &egui::Painter, at: Pos2, align: Align2, text: &str) -> Rect {
    tag_coloured(painter, at, align, text, MUTE)
}

/// A size in pixels as every readout and picker writes it: "1920 × 1080", the × spaced. Painted through
/// `words_and_numbers` (or a `Meta` number) so the digits are mono.
pub fn size_label(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

/// A readout of words and numbers ("Difference 2 bars", "Frame 1920 × 810 at 0, 135"): each word that starts
/// with a digit in Geist Mono, the rest in Inter, so a sentence no longer runs in mono's width and the
/// numbers still read as numbers (`style::MONO_NUDGE` keeps one baseline).
pub fn words_and_numbers(text: &str, size: f32, colour: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (index, word) in text.split(' ').enumerate() {
        // the space in Inter: a mono one before a number gaped wide
        if index > 0 {
            job.append(" ", 0.0, egui::TextFormat::simple(body(size), colour));
        }
        let font = if word.starts_with(|c: char| c.is_ascii_digit()) { mono(size) } else { body(size) };
        job.append(word, 0.0, egui::TextFormat::simple(font, colour));
    }
    job
}

/// A tag coloured on purpose: the armed source and the 3D tree's "jam" are focus().
pub fn tag_coloured(painter: &egui::Painter, at: Pos2, align: Align2, text: &str, colour: Color32) -> Rect {
    painter.text(at, align, text, mono(TYPE_TAG), colour)
}
