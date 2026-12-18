//! The one context-menu helper: every right-click menu and every picker's list is built from these
//! rows, inside egui's own popup (`Response::context_menu`, `widgets::picker`). The order is always
//! do it or fire it, then edit, then map, then the destructive item last in red. Disabled items stay
//! visible and the Info View says why. Hovering an item feeds the Info View.
//!
//! A single bare letter, digit, ⌫ or ↵ in an item's key column works as its key while that menu is
//! open, and only then (`letter`): the live keys are paused while a menu is open (see `keys.rs`).
use crate::icons::Icon;
use crate::info::{self, Info};
use crate::style::*;
use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

/// Width of a context menu, from the boards.
pub const WIDTH: f32 = 230.0;
const HEIGHT: f32 = 24.0;

/// The key a menu row's key column names, if it is one a bare key press can trigger.
fn letter(key: &str) -> Option<Key> {
    match key {
        "⌫" => Some(Key::Backspace),
        "↵" => Some(Key::Enter),
        _ if key.chars().count() == 1 => Key::from_name(&key.to_uppercase()),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Danger,
    Disabled,
    Chosen,
}

/// What a menu row is for: an item or a choice in a picker's list, which keeps a left gutter for
/// the check of the current one.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// An item, with its icon in the menu's icon column (`icons`) if it has one.
    Item(Option<Icon>),
    Choice,
}

/// Where the left gutter's check goes and the label starts in a choice row.
const GUTTER: f32 = 16.0;
/// The icon column of a menu that has one (`icons`): every row's label starts after it, so labels line up.
const ICON_GUTTER: f32 = 20.0;

fn icons_id(ui: &Ui) -> egui::Id {
    ui.scope_id().with("menu icons")
}

/// Gives this menu an icon column, before its first row: items with an icon draw it there, and
/// every label and heading starts after it.
pub fn icons(ui: &mut Ui) {
    let id = icons_id(ui);
    ui.data_mut(|data| data.insert_temp(id, true));
}

fn has_icons(ui: &Ui) -> bool {
    ui.data(|data| data.get_temp::<bool>(icons_id(ui))).unwrap_or(false)
}

fn row(ui: &mut Ui, label: &str, key: &str, kind: Kind, submenu: bool, shape: Shape, font: egui::FontId) -> Response {
    // rows touch, as on the board: egui's 4 px between widgets stood between every row (user, 2026-11-23)
    ui.spacing_mut().item_spacing.y = 0.0;
    let icon_column = shape != Shape::Choice && has_icons(ui);
    let inset = if shape == Shape::Choice {
        12.0 + GUTTER
    } else if icon_column {
        12.0 + ICON_GUTTER
    } else {
        12.0
    };
    // keys in Inter, as on buttons; a choice's side note (a size, a count) is a number, so mono
    let key_font = if shape == Shape::Choice { mono(10.0) } else { crate::widgets::key_font() };
    let key_room = if submenu || key == "▸" {
        5.0 + 8.0
    } else if key.is_empty() {
        0.0
    } else {
        ui.painter().layout_no_wrap(crate::keys::os(key).into_owned(), key_font.clone(), MUTE).size().x + 8.0
    };
    // egui's sizing pass (a menu's first frame) measures what the rows need; taking the available
    // width there made a submenu, which sets no max width, as wide as the screen
    let width = if ui.is_sizing_pass() {
        let label_width = ui.painter().layout_no_wrap(label.to_string(), font.clone(), FG).size().x;
        (inset + label_width + 16.0 + key_room + 10.0).ceil()
    } else {
        ui.available_width()
    }
    .max(120.0);
    let sense = if kind == Kind::Disabled { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), sense);
    let hot = kind != Kind::Disabled && (response.hovered() || response.has_focus());
    // hover is raised, never on(); a destructive row stays red and warms its ground
    let (fill, colour) = match (kind, hot) {
        (Kind::Disabled, _) => (Color32::TRANSPARENT, FG.gamma_multiply(0.4)),
        (Kind::Danger, true) => (DANGER_HOVER, RED),
        (Kind::Danger, false) => (Color32::TRANSPARENT, RED),
        (_, true) => (RAISED, FG),
        (_, false) => (Color32::TRANSPARENT, FG),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, fill);
    let right = rect.right() - 10.0;
    let left = rect.left() + inset;
    if kind == Kind::Chosen {
        Icon::Check.paint(painter, Rect::from_center_size(Pos2::new(rect.left() + 16.5, rect.center().y), Vec2::new(9.0, 7.0)), focus());
    }
    if let Shape::Item(Some(icon)) = shape
        && icon_column
    {
        let tint = if kind == Kind::Disabled {
            MUTE.gamma_multiply(0.4)
        } else if hot {
            FG
        } else {
            MUTE
        };
        icon.paint(painter, Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(12.0)), tint);
    }
    // a long label (an audio device's name) ends in "…" before the key column instead of running out of the menu
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - key_room - left).max(10.0));
    let galley = painter.layout_job(job);
    painter.galley(Pos2::new(left, rect.center().y - galley.size().y / 2.0), galley, colour);
    // "▸" in the key column means a submenu: the painted chevron, never the character
    if submenu || key == "▸" {
        Icon::Right.paint(
            painter,
            Rect::from_center_size(Pos2::new(right - 2.5, rect.center().y), Vec2::new(5.0, 8.0)),
            if hot { FG } else { MUTE },
        );
    } else if !key.is_empty() {
        // keys are a quiet column in FAINT; a choice's side note (a size, a count) is read, so MUTE
        let key_colour = match (kind, shape) {
            (Kind::Danger, _) => RED,
            (_, Shape::Choice) => MUTE,
            _ => FAINT,
        };
        painter.text(
            Pos2::new(right, rect.center().y),
            Align2::RIGHT_CENTER,
            crate::keys::os(key),
            key_font,
            if kind == Kind::Disabled { key_colour.gamma_multiply(0.4) } else { key_colour },
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, kind != Kind::Disabled, label));
    response
}

/// The groups a menu runs through (do, edit, map, destroy) that get a divider before them by
/// themselves; do and edit are told apart by the menus' own `separator` calls.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    /// Any row of the do and edit groups.
    Other,
    /// Map to control….
    Map,
    /// The red destructive rows, last.
    Destroy,
    /// A divider was drawn: whatever comes next needs none.
    Divider,
}

/// Remembers, per menu (`ui`), which group the row ending where the next one starts belonged to.
fn mark(ui: &Ui, group: Group) {
    let y = ui.cursor().top();
    ui.data_mut(|data| data.insert_temp(ui.scope_id().with("menu group"), (y, group)));
}

/// Starts a row of `group`: a divider first where the row before it (in this menu) was of
/// another group and no divider was just drawn, never before a menu's first row.
fn enter(ui: &mut Ui, group: Group) {
    let y = ui.cursor().top();
    let before =
        ui.data(|data| data.get_temp::<(f32, Group)>(ui.scope_id().with("menu group"))).filter(|(at, _)| *at == y).map(|(_, group)| group);
    if group != Group::Other && before.is_some_and(|before| before != group && before != Group::Divider) {
        separator(ui);
    }
}

/// `row` inside its group: the divider before it where its group starts, then the row, marked.
fn grouped_row(ui: &mut Ui, label: &str, key: &str, kind: Kind, submenu: bool, shape: Shape) -> Response {
    grouped_row_in(ui, label, key, kind, submenu, shape, body(12.0))
}

fn grouped_row_in(ui: &mut Ui, label: &str, key: &str, kind: Kind, submenu: bool, shape: Shape, font: egui::FontId) -> Response {
    let group = match kind {
        Kind::Danger => Group::Destroy,
        // shortcut: the map group is told by its label, and do | edit dividers only where a menu calls `separator`; give
        // `item` a group argument when a menu needs dividers it can't get this way
        _ if label.starts_with("Map to control") => Group::Map,
        _ => Group::Other,
    };
    enter(ui, group);
    let response = row(ui, label, key, kind, submenu, shape, font);
    mark(ui, group);
    response
}

/// The Info View entry of a menu item: its name without the dots, what it does, its key.
fn item_info(label: &str, key: &str, body: &str) -> Info {
    let name = label.trim_end_matches('…').to_string();
    let info = Info::new(name.clone(), body);
    if key.is_empty() || key == "▸" { info } else { info.key(key, name) }
}

fn chosen(ui: &mut Ui, response: &Response, key: &str) -> bool {
    // not while a filter field in the menu is typed in: Backspace there cleared the clip ("Clear slot ⌫")
    let pressed = !ui.ctx().text_edit_focused()
        && letter(key).is_some_and(|key| ui.input(|input| input.key_pressed(key) && input.modifiers.is_none()));
    let picked = response.clicked() || pressed;
    if picked {
        ui.close();
    }
    picked
}

/// An ordinary item. Returns whether it was picked (clicked, or its letter pressed).
pub fn item(ui: &mut Ui, label: &str, key: &str, body: &str) -> bool {
    item_in(ui, None, label, key, body)
}

/// An ordinary item with `icon` in the menu's icon column (see `icons`).
pub fn item_with(ui: &mut Ui, icon: Icon, label: &str, key: &str, body: &str) -> bool {
    item_in(ui, Some(icon), label, key, body)
}

fn item_in(ui: &mut Ui, icon: Option<Icon>, label: &str, key: &str, body: &str) -> bool {
    let response = grouped_row(ui, label, key, Kind::Plain, false, Shape::Item(icon));
    if response.hovered() {
        info::set(ui.ctx(), item_info(label, key, body));
    }
    chosen(ui, &response, key)
}

/// The destructive item, in red, last in its menu after a divider.
pub fn danger(ui: &mut Ui, label: &str, key: &str, body: &str) -> bool {
    let response = grouped_row(ui, label, key, Kind::Danger, false, Shape::Item(None));
    if response.hovered() {
        info::set(ui.ctx(), item_info(label, key, body));
    }
    chosen(ui, &response, key)
}

/// An item that cannot be used now; the Info View says `why`.
pub fn disabled(ui: &mut Ui, label: &str, key: &str, why: &str) {
    let response = grouped_row(ui, label, key, Kind::Disabled, false, Shape::Item(None));
    if response.hovered() {
        info::set(ui.ctx(), item_info(label, key, why));
    }
}

/// Where the current choice of the list being drawn starts (its top, in points), for
/// `widgets::picker` to open the list with it over the picker.
pub(crate) fn chosen_top_id() -> egui::Id {
    egui::Id::unique("menu chosen top")
}

/// An item that can be on or off, or the current choice of a picker: a violet check in the left
/// gutter when `on`.
pub fn choice(ui: &mut Ui, label: &str, side: &str, on: bool) -> bool {
    choice_in(ui, label, side, on, body(12.0))
}

/// A choice whose label is drawn in `font`: a font picker shows each font's name in that font.
pub fn choice_in(ui: &mut Ui, label: &str, side: &str, on: bool, font: egui::FontId) -> bool {
    let response = grouped_row_in(ui, label, side, if on { Kind::Chosen } else { Kind::Plain }, false, Shape::Choice, font);
    if on {
        ui.data_mut(|data| data.insert_temp(chosen_top_id(), response.rect.top()));
    }
    let picked = response.clicked();
    if picked {
        ui.close();
    }
    picked
}

/// An item that opens `contents` beside it while hovered. Longer than 8 entries? Start `contents`
/// with `filter`.
pub fn submenu<R>(ui: &mut Ui, label: &str, body: &str, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    submenu_in(ui, None, label, body, contents)
}

/// A submenu with `icon` in the menu's icon column (see `icons`).
pub fn submenu_with<R>(ui: &mut Ui, icon: Icon, label: &str, body: &str, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    submenu_in(ui, Some(icon), label, body, contents)
}

fn submenu_in<R>(ui: &mut Ui, icon: Option<Icon>, label: &str, body: &str, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let response = grouped_row(ui, label, "", Kind::Plain, true, Shape::Item(icon));
    if response.hovered() {
        info::set(ui.ctx(), item_info(label, "", body));
    }
    egui::containers::menu::SubMenu::new()
        .show(ui, &response, |ui| {
            ui.set_min_width(170.0);
            contents(ui)
        })
        .map(|inner| inner.inner)
}

/// The filter field at the top of a long submenu. Returns the lowercased text to match.
pub fn filter(ui: &mut Ui, text: &mut String) -> String {
    ui.add_space(4.0);
    egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| {
        // as little as it needs in the sizing pass, so it never widens the menu (see `row`)
        let width = if ui.is_sizing_pass() { 120.0 } else { ui.available_width() };
        let size = Vec2::new(width, ROW);
        let id = ui.make_persistent_id("filter");
        crate::widgets::search_field(ui, text, id, "Search", "", size);
    });
    ui.add_space(4.0);
    text.trim().to_lowercase()
}

/// The divider between a menu's groups (do, edit, map, destroy): the last two come by themselves.
pub fn separator(ui: &mut Ui) {
    let width = if ui.is_sizing_pass() { 0.0 } else { ui.available_width() };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE_FAINT));
    mark(ui, Group::Divider);
}

/// A small heading inside a menu (RECENT).
pub fn heading(ui: &mut Ui, text: &str) {
    let width = if ui.is_sizing_pass() { 0.0 } else { ui.available_width() };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let galley = ui.painter().layout_job(crate::widgets::caps_job(text));
    let inset = if has_icons(ui) { 12.0 + ICON_GUTTER } else { 12.0 };
    ui.painter().galley(Pos2::new(rect.left() + inset, rect.bottom() - 2.0 - galley.size().y), galley, MUTE);
}

/// A context menu on `response` (right-click), `WIDTH` wide.
pub fn context(response: &Response, contents: impl FnOnce(&mut Ui)) {
    response.context_menu(|ui| {
        ui.set_min_width(WIDTH);
        ui.set_max_width(WIDTH);
        contents(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bare_single_keys_are_menu_letters() {
        assert_eq!(
            (letter("L"), letter("⌫"), letter("↵"), letter("3")),
            (Some(Key::L), Some(Key::Backspace), Some(Key::Enter), Some(Key::Num3))
        );
        assert_eq!((letter("⌘C"), letter("Click"), letter("")), (None, None, None));
    }
}
