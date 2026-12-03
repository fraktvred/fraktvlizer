//! One-line text fields and the × that clears them.
use super::*;

/// A plain text field in a well, 22 px high, with a × that clears it.
pub fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let edit = egui::TextEdit::singleline(text)
        .hint_text(egui::RichText::new(hint).color(MUTE))
        .font(body(12.0))
        .desired_width(width - 7.0 - CLEARABLE)
        .margin(clearable_margin());
    let mut response = ui.add_sized(Vec2::new(width, ROW), edit);
    clear_button(ui, &mut response, text);
    response
}

/// A search or filter field, drawn unlike a value box's well so it never reads as one: GROUND
/// inside a LINE_STRONG edge (focus() while typed in), a magnifier at the left, and at the right its
/// `key` chip ("" for none) while empty, the × that clears it once typed in. `size.y` is ROW, or 18
/// in a strip's bar.
pub fn search_field(ui: &mut Ui, text: &mut String, id: egui::Id, hint: &str, key: &str, size: Vec2) -> Response {
    let key = crate::keys::os(key);
    let chip = (!key.is_empty()).then(|| ui.painter().layout_no_wrap(key.into_owned(), key_font(), Color32::PLACEHOLDER));
    let right = chip.as_ref().map_or(CLEARABLE, |galley| (KeyLook::Bare.width(galley) + 10.0 + 7.0).max(CLEARABLE));
    let tight = if size.y < ROW { 1 } else { 4 };
    let margin = egui::Margin { left: 24, right: right as i8, top: tight, bottom: tight };
    // the ground goes under the text, but its rect is known only once the field is laid out
    let ground = ui.painter().add(egui::Shape::Noop);
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(MUTE))
        .font(body(12.0))
        // egui reads a given frame's own margin and ignores `.margin()`
        .frame(egui::Frame::NONE.inner_margin(margin))
        .desired_width(size.x - 24.0 - right);
    let mut response = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size.y = size.y;
            ui.add_sized(size, edit)
        })
        .inner;
    let rect = response.rect;
    let edge = if response.has_focus() { focus() } else { LINE_STRONG };
    ui.painter().set(ground, egui::epaint::RectShape::new(rect, 0.0, GROUND, Stroke::new(1.0, edge), StrokeKind::Inside));
    Icon::Search.paint(ui.painter(), Rect::from_center_size(Pos2::new(rect.left() + 12.0, rect.center().y), Vec2::splat(10.0)), MUTE);
    match chip {
        Some(galley) if text.is_empty() => {
            // a field is already a box: its key stays bare, so no box sits inside it
            let left = rect.right() - 7.0 - KeyLook::Bare.width(&galley);
            KeyLook::Bare.paint(ui.painter(), galley, left, rect.center().y, FG);
        }
        _ => clear_button(ui, &mut response, text),
    }
    response
}

/// A `field` for a draft that is only there while it is typed in (a port, a name): it takes the
/// focus when it appears. Returns whether the typing ended (Enter, Escape, a click elsewhere).
pub fn draft_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> bool {
    let field = field(ui, text, hint, width);
    if !field.has_focus() && !field.lost_focus() {
        field.request_focus();
    }
    field.lost_focus()
}

/// Room kept at the right of a clearable field for its ×.
pub const CLEARABLE: f32 = 20.0;

/// The margin of a single-line field with a × at its right end: text never runs under it.
pub fn clearable_margin() -> egui::Margin {
    egui::Margin { left: 7, right: CLEARABLE as i8, top: 4, bottom: 4 }
}

/// The × at the right end of a single-line field (`field` is its response) while it holds text: a
/// click empties the field. It is a spot inside the field, not a widget of its own, so the click
/// lands on the field and focus stays there: a rename or port draft that commits when its field
/// loses focus isn't committed half-cleared.
pub fn clear_button(ui: &Ui, field: &mut Response, text: &mut String) {
    if text.is_empty() {
        return;
    }
    let spot = Rect::from_center_size(Pos2::new(field.rect.right() - CLEARABLE / 2.0, field.rect.center().y), Vec2::splat(16.0));
    let over = field.hovered() && ui.input(|input| input.pointer.hover_pos()).is_some_and(|at| spot.contains(at));
    if over {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        info::set(ui.ctx(), info::text("more-clear"));
        if ui.input(|input| input.pointer.primary_clicked()) {
            text.clear();
            field.mark_changed();
            field.request_focus();
            ui.ctx().request_repaint();
            return;
        }
    }
    Icon::Cross.paint(ui.painter(), spot, if over { FG } else { MUTE });
}
