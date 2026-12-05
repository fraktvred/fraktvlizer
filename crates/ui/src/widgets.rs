//! The painted controls every workspace uses, after the Components board: flat filled buttons, the
//! one value box for every slider and number, pickers with one drawn chevron, segmented tabs,
//! strips, the beat lamp. Use these, not one-off paint, in new UI.
use crate::icons::{Icon, chevron};
use crate::info::{self, Info};
use crate::style::*;
use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

mod button;
mod empty;
mod fields;
mod labels;
mod strips;
#[cfg(test)]
mod tests;
mod value;
pub use button::*;
pub use empty::*;
pub use fields::*;
pub use labels::*;
pub use strips::*;
pub use value::*;

/// The 2 px violet ring of a control with keyboard focus, and its name for screen readers. The ring
/// sits 1 px inside the control, so rings of buttons side by side never overlap.
pub fn reachable(ui: &Ui, response: &Response, info: impl Fn() -> WidgetInfo) {
    response.widget_info(info);
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.shrink(1.0), 0.0, Stroke::new(2.0, focus()), StrokeKind::Inside);
    }
}

/// The ground of a picked segment or tab: RAISED with the focus() edge along its bottom.
pub fn picked_tab(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, RAISED);
    let edge = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - PICKED_EDGE_WIDTH), rect.max);
    painter.rect_filled(edge, 0.0, focus());
}

/// The ground of a picked list row: RAISED with the focus() edge along its left. Its text goes FG.
pub fn picked_row(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, RAISED);
    let edge = Rect::from_min_max(rect.min, Pos2::new(rect.left() + PICKED_EDGE_WIDTH, rect.bottom()));
    painter.rect_filled(edge, 0.0, focus());
}

/// One accent to pick (Settings › Theme): its `on` and `focus` side by side, its name under them.
/// Picked is RAISED with the 2 px edge in the tile's own focus, so every tile shows its own colour.
pub fn swatch_tile(ui: &mut Ui, accent: &Accent, picked: bool, size: Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let lit = picked || response.hovered();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, if lit { RAISED } else { CONTROL });
    if picked {
        let edge = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - PICKED_EDGE_WIDTH), rect.max);
        painter.rect_filled(edge, 0.0, accent.focus);
    }
    let square = Vec2::new(28.0, 22.0);
    let first = Rect::from_min_size(rect.min + Vec2::splat(10.0), square);
    painter.rect_filled(first, 0.0, accent.on);
    painter.rect_filled(first.translate(Vec2::new(square.x + 4.0, 0.0)), 0.0, accent.focus);
    let name = Pos2::new(rect.left() + 10.0, rect.bottom() - 10.0);
    painter.text(name, Align2::LEFT_BOTTOM, accent.name, body(12.0), if lit { FG } else { DIM });
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, accent.name));
    response
}

/// How a key shows beside its label (user, 2026-11-24, the Keybind board's "Mixed"): `Tint` on a
/// button, `Bare` in a field or on a toggle row. Neither has a colour of its own: both are the
/// label's colour at a fraction, so a key goes orange on Blackout and white on a lit button.
#[derive(Clone, Copy, PartialEq)]
pub enum KeyLook {
    /// The key alone at half the label's colour.
    Bare,
    /// A 13% wash of the label's colour behind the key, 5 px a side.
    Tint,
}

fn map_mode_id() -> egui::Id {
    egui::Id::unique("map mode shows badges")
}

/// Set once a frame: in Map mode each control's mapping shows as a badge on its right edge, so a
/// control's own key hint steps aside there and no key reads twice ("Blackout B [B]").
pub fn set_map_mode(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(map_mode_id(), on));
}

pub fn key_hints_hidden(ui: &Ui) -> bool {
    ui.data(|data| data.get_temp(map_mode_id())).unwrap_or(false)
}

/// A Map mode badge: the source a control is mapped to, inside its right edge, in the key hints'
/// font and pill, filled `focus()`. Every mappable control gets it in the same place; a control
/// too narrow for its label and the badge gets the badge over its middle.
pub fn map_badge(painter: &egui::Painter, rect: Rect, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), key_font(), GROUND);
    let size = Vec2::new(galley.size().x + 10.0, 16.0);
    let centre = if rect.width() < size.x + 24.0 {
        rect.center()
    } else if rect.height() > 2.0 * ROW {
        // a clip slot: its top right, clear of the name along its foot
        Pos2::new(rect.right() - 4.0 - size.x / 2.0, rect.top() + 4.0 + size.y / 2.0)
    } else {
        Pos2::new(rect.right() - 4.0 - size.x / 2.0, rect.center().y)
    };
    let pill = Rect::from_center_size(centre, size);
    painter.rect_filled(pill, 3.0, focus());
    painter.galley(pill.center() - galley.size() / 2.0, galley, GROUND);
}

/// The keys' font: Inter, which has ⌘ ⌥ ⌃ (Geist Mono has not), a step under the 12 px label.
pub fn key_font() -> egui::FontId {
    body(10.5)
}

impl KeyLook {
    /// The width a key laid out in `key_font` takes.
    pub fn width(self, key: &egui::Galley) -> f32 {
        key.size().x + if self == KeyLook::Tint { 10.0 } else { 0.0 }
    }

    /// Paints `key` (laid out in `key_font`, `Color32::PLACEHOLDER`) from `left`, centred on `y`,
    /// beside a label of `colour`. Returns its right edge.
    pub fn paint(self, painter: &egui::Painter, key: std::sync::Arc<egui::Galley>, left: f32, y: f32, colour: Color32) -> f32 {
        let right = left + self.width(&key);
        let top = y - key.size().y / 2.0;
        match self {
            KeyLook::Bare => painter.galley(Pos2::new(left, top), key, colour.gamma_multiply(0.5)),
            KeyLook::Tint => {
                let pill = Rect::from_min_max(Pos2::new(left, y - 8.0), Pos2::new(right, y + 8.0));
                painter.rect_filled(pill, 3.0, colour.gamma_multiply(0.13));
                painter.galley(Pos2::new(left + 5.0, top), key, colour.gamma_multiply(0.78));
            }
        }
        right
    }
}

/// A folder's heading row in a list: a chevron, its name as a group inside the panel (sentence case,
/// as `group_heading`; user, 2026-11-24: capitals stay for the panel's strip) and how many it holds.
/// A click folds or unfolds it (the caller keeps the state).
pub fn folder(ui: &mut Ui, name: &str, count: usize, open: bool) -> Response {
    ui.add_space(2.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 0.0, CONTROL);
    }
    painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE_FAINT));
    // 10 px in, like the panel's heading strip, so no heading sits on the window's edge
    let (icon, size) = if open { (Icon::Down, Vec2::new(8.0, 5.0)) } else { (Icon::Right, Vec2::new(5.0, 8.0)) };
    icon.paint(painter, Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), size), MUTE);
    let galley = painter.layout_no_wrap(name.to_string(), medium(TYPE_GROUP), DIM);
    painter.galley(Pos2::new(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, DIM);
    painter.text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, count.to_string(), mono(11.0), MUTE);
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, open, name));
    response
}

/// The lists' search: every word of `query` must be in `name` or its `folder`, or be the name's
/// letters in order from the start of a word ("tun bd" finds "Tunnel bend"). Letters in order stay
/// inside the name, or "chase" would find Chromatic aberration through Stylize's s and e.
pub fn fuzzy(query: &str, name: &str, folder: &str) -> bool {
    let (query, text, folder) = (query.to_lowercase(), name.to_lowercase(), folder.to_lowercase());
    let in_order = |word: &str, rest: &str| {
        let mut letters = rest.chars();
        word.chars().all(|c| letters.any(|t| t == c))
    };
    query.split_whitespace().all(|word| {
        text.contains(word)
            || folder.contains(word)
            || text.char_indices().any(|(at, c)| {
                let word_start = text[..at].chars().next_back().is_none_or(|before| !before.is_alphanumeric());
                word_start && word.starts_with(c) && in_order(word, &text[at..])
            })
    })
}

/// A group heading with nothing at its right (`group_heading`).
pub fn section(ui: &mut Ui, text: &str) {
    group_heading(ui, text, "");
}

/// A group heading that says what a thing is and which one: the kind as a `group_heading`, the
/// name after it in MUTE, the change of colour telling them apart.
pub fn section_named(ui: &mut Ui, kind: &str, name: &str) {
    ui.add_space(6.0);
    let mut job = egui::text::LayoutJob::single_section(kind.into(), egui::TextFormat::simple(medium(TYPE_GROUP), DIM));
    job.append(name, META_KEY_GAP, egui::TextFormat::simple(body(TYPE_GROUP), MUTE));
    ui.label(one_line(job, ui.available_width()));
    ui.add_space(2.0);
}

/// A line of plain text.
/// Small mute text (11 px), for notes the boards print beside a control.
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text).font(body(11.0)).color(MUTE));
}

/// A square per beat of the bar (`engine::beats_per_bar`), the current one violet.
pub fn beat_lamp(ui: &mut Ui, beat: f32) -> Response {
    let bar = engine::beats_per_bar();
    let squares = bar as usize;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(squares as f32 * 13.0 - 3.0, 10.0), Sense::hover());
    let current = beat.rem_euclid(bar) as usize;
    for square in 0..squares {
        let colour = if square == current { focus() } else { RAISED };
        ui.painter().rect_filled(Rect::from_min_size(rect.min + Vec2::new(square as f32 * 13.0, 0.0), Vec2::splat(10.0)), 0.0, colour);
    }
    response
}

/// The audio input's three bands, BASS, MID and HIGH, each its name and a `meter` to its `peak`, the width
/// of the column: Perform's Audio panel and Control's Inputs draw them alike. At 10 px apart the names
/// touched (Control, 2026-11-24), so 14.
pub fn band_meters(ui: &mut Ui, bands: [f32; 3], peaks: [f32; 3]) -> Response {
    const PITCH: f32 = 14.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0 * PITCH), Sense::hover());
    for (row, ((level, peak), band)) in bands.into_iter().zip(peaks).zip(["BASS", "MID", "HIGH"]).enumerate() {
        let y = rect.top() + row as f32 * PITCH + 2.0;
        ui.painter().text(Pos2::new(rect.left(), y + 5.0), Align2::LEFT_CENTER, band, mono(TYPE_NOTE), MUTE);
        // no number beside it: at the meters' speed it changed too fast to read (user, 2026-11-15)
        let bar = Rect::from_min_max(Pos2::new(rect.left() + 42.0, y), Pos2::new(rect.right(), y + 10.0));
        meter(ui, bar, level, peak);
    }
    response
}

/// A level meter (audio band): a bar segmented every 4 px, `level` 0..1 lit.
pub fn meter(ui: &Ui, rect: Rect, level: f32, peak: f32) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, WELL);
    // 3 px segments, 1 px apart
    let count = ((rect.width() + 1.0) / 4.0).floor().max(1.0) as usize;
    let held = ((peak.clamp(0.0, 1.0) * count as f32) as usize).min(count - 1);
    for i in 0..count {
        let at = (i as f32 + 0.5) / count as f32;
        let colour = if at < level {
            meter_colour(at)
        } else if i == held && peak > 0.02 {
            FG
        } else {
            CONTROL
        };
        let x = rect.left() + i as f32 * 4.0;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new((x + 3.0).min(rect.right()), rect.bottom())),
            0.0,
            colour,
        );
    }
}

/// The colour of an audio level `t` (0..1): steel blue brightening while fine, orange near the top, red at clipping.
pub fn meter_colour(t: f32) -> Color32 {
    if t >= 0.97 {
        RED
    } else if t >= 0.85 {
        ORANGE
    } else {
        METER_LOW.lerp_to_gamma(METER_HIGH, t / 0.85)
    }
}

/// A plain level bar (a mapping's value): `level` 0..1 lit.
pub fn meter_plain(ui: &Ui, rect: Rect, level: f32) {
    ui.painter().rect_filled(rect, 0.0, CONTROL);
    ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width() * level.clamp(0.0, 1.0), rect.height())), 0.0, DIM);
}

/// A row of options in a well; the picked one RAISED with the focus() edge under it (`picked_tab`).
/// Returns the option clicked.
pub fn segmented(ui: &mut Ui, options: &[&str], picked: usize, width: Option<f32>) -> Option<usize> {
    segmented_sized(ui, options, picked, width, ROW)
}

/// `picked` out of range lights no option: the values it stands for differ.
pub fn segmented_sized(ui: &mut Ui, options: &[&str], picked: usize, width: Option<f32>, height: f32) -> Option<usize> {
    segmented_off(ui, options, picked, width, height, None)
}

/// A segmented control whose option `off` is greyed out and can't be picked (Settings' Jam offers
/// before any Benchmark run).
pub fn segmented_off(ui: &mut Ui, options: &[&str], picked: usize, width: Option<f32>, height: f32, off: Option<usize>) -> Option<usize> {
    let font = body(if height < ROW { 11.0 } else { 12.0 });
    let widths: Vec<f32> = match width {
        Some(width) => vec![width / options.len() as f32; options.len()],
        None => options.iter().map(|option| ui.painter().layout_no_wrap(option.to_string(), font.clone(), FG).size().x + 20.0).collect(),
    };
    // the strip's own place in the layout names its parts: two strips of one scope both offering "Off" clashed (2026-11-18)
    let (rect, strip) = ui.allocate_exact_size(Vec2::new(widths.iter().sum(), height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, WELL);
    let mut clicked = None;
    let mut x = rect.left();
    for (index, (option, width)) in options.iter().zip(widths).enumerate() {
        let part = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, height));
        let enabled = off != Some(index);
        let response = ui.interact(part, strip.id.with(("segment", index)), if enabled { Sense::click() } else { Sense::hover() });
        let on = index == picked;
        let (fill, colour) = match (on, response.hovered(), enabled) {
            (true, ..) => (RAISED, FG),
            (false, _, false) => (Color32::TRANSPARENT, FAINT),
            (false, true, true) => (RAISED, FG),
            (false, false, true) => (Color32::TRANSPARENT, MUTE),
        };
        if on {
            picked_tab(ui.painter(), part);
        } else {
            ui.painter().rect_filled(part, 0.0, fill);
        }
        ui.painter().text(part.center(), Align2::CENTER_CENTER, option, font.clone(), colour);
        reachable(ui, &response, || WidgetInfo::selected(Role::Tab, enabled, on, *option));
        if enabled && response.clicked() {
            clicked = Some(index);
        }
        x += width;
    }
    clicked
}

/// How wide the name left of a `labelled_segmented` row is, so rows under each other line up.
pub const ROW_LABEL: f32 = 76.0;

/// A segmented row named by `label` in MUTE on its left (as `picker` names its value), the
/// options in the rest of `width`. Returns the option clicked.
pub fn labelled_segmented(ui: &mut Ui, label: &str, options: &[&str], picked: usize, width: f32) -> Option<usize> {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ROW_LABEL, ROW), Sense::hover());
        ui.painter().text(Pos2::new(rect.left() + 7.0, rect.center().y), Align2::LEFT_CENTER, label, body(TYPE_TEXT), MUTE);
        segmented(ui, options, picked, Some(width - ROW_LABEL))
    })
    .inner
}

/// The well every value box is drawn in.
fn well(ui: &Ui, rect: Rect, hot: bool, active: bool, ground: Color32) {
    let border = if active {
        focus()
    } else if hot {
        LINE_STRONG
    } else {
        LINE
    };
    ui.painter().rect(rect, 0.0, ground, Stroke::new(1.0, border), StrokeKind::Inside);
}

/// A picker: a box showing `current` with one drawn chevron; a click opens `items` (built with
/// `menu::choice`) under it. With a `label`, the label sits left in mute and the value right.
pub fn picker(ui: &mut Ui, label: &str, current: &str, width: f32, items: impl FnOnce(&mut Ui)) -> Response {
    picker_sized(ui, label, current, Vec2::new(width, ROW), true, items)
}

pub fn picker_sized(ui: &mut Ui, label: &str, current: &str, size: Vec2, enabled: bool, items: impl FnOnce(&mut Ui)) -> Response {
    picker_detailed(ui, label, (current, ""), size, enabled, items)
}

/// A picker whose value has a detail beside it in mute (a size and its name: "1920 × 1080",
/// "Full HD"), the space between them and the change of colour telling them apart.
pub fn picker_detailed(
    ui: &mut Ui,
    label: &str,
    (current, detail): (&str, &str),
    size: Vec2,
    enabled: bool,
    items: impl FnOnce(&mut Ui),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    // a picker is a button (CONTROL, RAISED under the pointer), never a well: wells are for values
    // dragged and text typed
    let ground = if (response.hovered() || open) && enabled { RAISED } else { CONTROL };
    ui.painter().rect_filled(rect, 0.0, if enabled { ground } else { ground.gamma_multiply(0.4) });
    let painter = ui.painter_at(rect);
    let font = body(if size.y < ROW { 11.0 } else { 12.0 });
    let fade = |colour: Color32| if enabled { colour } else { colour.gamma_multiply(0.4) };
    let y = rect.center().y;
    // no room for both: the label goes, the Info View names the control
    let value = |colour: Color32| {
        let meta = crate::meta::Meta::new().value(None, current, font.clone(), fade(colour));
        meta.value(None, detail, font.clone(), fade(MUTE))
    };
    let value_width = value(FG).width(&painter);
    let label_width = painter.layout_no_wrap(label.to_string(), font.clone(), MUTE).size().x;
    let fits = !label.is_empty() && label_width + 12.0 + value_width + 6.0 + 8.0 + 14.0 <= rect.width();
    if fits {
        painter.text(Pos2::new(rect.left() + 7.0, y), Align2::LEFT_CENTER, label, font.clone(), fade(MUTE));
        chevron(&painter, rect.right() - 7.0, y, fade(MUTE));
        value(FG).paint(&painter, Pos2::new(rect.right() - 7.0 - 8.0 - 6.0, y), Align2::RIGHT_CENTER);
    } else if !current.is_empty() {
        value(DIM).paint(&painter, Pos2::new(rect.left() + 7.0, y), Align2::LEFT_CENTER);
        chevron(&painter, rect.right() - 7.0, y, fade(MUTE));
    }
    let spoken = value(FG).spoken();
    let name = if label.is_empty() { spoken } else { format!("{label}: {spoken}") };
    reachable(ui, &response, || WidgetInfo::labeled(Role::ComboBox, enabled, &name));
    if enabled {
        // at least a context menu's width: a small picker (the Audio header's) would cut long names off
        let width = size.x.max(crate::menu::WIDTH);
        // the list opens with its current choice over the picker (macOS), so the pointer starts on it;
        // below the picker where that would leave the window. Where the choice sits is measured as
        // the list is drawn: the first frame a popup is open is egui's unseen sizing pass, so it
        // never shows in the wrong place
        let offset_id = response.id.with("chosen offset");
        let offset = ui.data(|data| data.get_temp::<f32>(offset_id));
        let mut popup = egui::Popup::menu(&response).width(width);
        if let Some(offset) = offset {
            let over = egui::RectAlign { parent: Align2::LEFT_TOP, child: Align2::LEFT_TOP };
            popup = popup
                .anchor(rect.translate(Vec2::new(0.0, -offset)))
                .align(over)
                .gap(0.0)
                .align_alternatives(&[egui::RectAlign::BOTTOM_START]);
        }
        popup.show(|ui| {
            ui.set_min_width(width);
            let top = ui.min_rect().top();
            ui.data_mut(|data| data.remove::<f32>(crate::menu::chosen_top_id()));
            items(ui);
            let chosen = ui.data(|data| data.get_temp::<f32>(crate::menu::chosen_top_id()));
            // the popup's own top margin, and half the row's extra height so the row centres on the picker
            let margin = ui.spacing().menu_margin.top as f32 + (24.0 - size.y) / 2.0;
            ui.data_mut(|data| match chosen {
                Some(at) => {
                    data.insert_temp(offset_id, at - top + margin);
                }
                None => data.remove::<f32>(offset_id),
            });
        });
    }
    response
}

/// A clip's thumbnail (`texture`, the clip alone as the render thread last drew it, 16:9) cropped to
/// fill `rect`. Until one has arrived the area stays dark.
pub fn thumbnail(ui: &Ui, rect: Rect, picture: Option<(egui::TextureId, Rect)>, tint: Color32) {
    ui.painter().rect_filled(rect, 0.0, WELL);
    thumbnail_over(ui, rect, picture, tint);
}

/// A thumbnail painted over what is already there (no dark ground), for one picture dissolving
/// into another.
pub fn thumbnail_over(ui: &Ui, rect: Rect, picture: Option<(egui::TextureId, Rect)>, tint: Color32) {
    // the texture and the picture's place in it: the whole of it, or a cell of the pictures' atlas
    let Some((texture, place)) = picture else { return };
    // every picture a thumbnail shows is `output::THUMBNAIL_SIZE`, 16:9
    let (shown, wanted) = (output::THUMBNAIL_SIZE.0 as f32 / output::THUMBNAIL_SIZE.1 as f32, rect.aspect_ratio());
    let crop = if wanted > shown { Vec2::new(1.0, shown / wanted) } else { Vec2::new(wanted / shown, 1.0) };
    ui.painter().image(texture, rect, Rect::from_center_size(place.center(), place.size() * crop), tint);
}
