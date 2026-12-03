//! The colour picker (variant B of the "Colour picker variants" design canvas, user 2026-11-23): a swatch in the colour as it is this frame, opening a popup of
//! Hue, Saturation and Brightness as value boxes, each with its wave button as every parameter has, then the
//! colours picked last and a hex field. Every colour picker in the app is this one.

use crate::icons::Icon;
use crate::info::{Hint, Info};
use crate::menu;
use crate::params::{info, modulation_row, set_source};
use crate::shell::mod_icon;
use crate::style::*;
use crate::widgets::{Button, Value, reachable};
use eframe::egui::{self, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use engine::{Colour, Reading, Signals, rgb_of};

/// The popup's width, its padding and its 1 px border included (the board's 232).
pub const POPUP_WIDTH: f32 = 232.0;
const PADDING: f32 = 8.0;
/// What is left inside the border and the padding.
const INNER: f32 = POPUP_WIDTH - 2.0 * PADDING - 2.0;
/// The hex field: "#9045FA" and the × a `widgets::field` keeps room for.
const HEX_WIDTH: f32 = 96.0;
/// How many colours Recent keeps, newest first (user, 2026-11-23).
pub const RECENT_MOST: usize = 8;
const NAMES: [&str; 3] = ["Hue", "Saturation", "Brightness"];
const ABOUT: [&str; 3] =
    ["Round the colour wheel. Modulated, it goes on round past red.", "From grey to the full colour.", "From black to the full colour."];

/// Where the colours picked last live while the app runs: egui's memory, which `App::keep_recent_colours`
/// fills from and writes back to the settings, so the picker needs no App.
pub fn recent_id() -> Id {
    Id::unique("recent colours")
}

/// What a picker offers on its channels past the values.
#[derive(Clone, Copy)]
pub struct Offers {
    /// The wave buttons and their modulation rows: show colours only, not Jam's scheme, which is no show data.
    pub modulation: bool,
    /// Map to control… in each value's menu.
    pub mapping: bool,
}

impl Offers {
    pub const ALL: Offers = Offers { modulation: true, mapping: true };
    pub const VALUES: Offers = Offers { modulation: false, mapping: false };
}

/// A swatch of `size` in `colour` as it is this frame; a click opens the picker under it. `id` keeps pickers apart.
/// Returns the channel Map to control… was chosen on (0 Hue, 1 Saturation, 2 Brightness).
pub fn colour_button(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    colour: &mut Colour,
    signals: &Signals,
    size: Vec2,
    offers: Offers,
    hint: impl FnOnce() -> Info,
) -> Option<usize> {
    colour_button_shown(ui, id, colour, signals, size, offers, None, hint)
}

/// `colour_button` for a colour whose channels are patch ports: each channel row gets the fader button that
/// shows it in Perform, as the inspector's value rows have (`shown`: Hue, Saturation, Brightness).
#[allow(clippy::too_many_arguments)]
pub fn colour_button_shown(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    colour: &mut Colour,
    signals: &Signals,
    size: Vec2,
    offers: Offers,
    in_perform: Option<&mut [bool; 3]>,
    hint: impl FnOnce() -> Info,
) -> Option<usize> {
    let id = Id::unique(("colour picker", id));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    // open state of our own, not egui's popup memory: that holds one popup at a time, so a Source picker
    // or a value's menu opened inside would close this one. It is the pass the picker was last drawn open,
    // so one whose swatch stopped drawing (another workspace, another clip) is closed, not open again later.
    let open_id = id.with("open");
    let was_open = ui.data(|data| data.get_temp::<u64>(open_id)).is_some_and(|pass| drawn_lately(ui.ctx(), pass));
    let mut open = was_open != response.clicked();
    ui.painter().rect_filled(rect, 0.0, colour32(colour.at(signals)));
    if open {
        // picked: the 2 px focus edge at the foot, over a dark line so it reads on any colour
        let foot = Rect::from_x_y_ranges(rect.x_range(), (rect.bottom() - 3.0)..=rect.bottom());
        ui.painter().rect_filled(foot, 0.0, GROUND);
        ui.painter().rect_filled(Rect::from_x_y_ranges(rect.x_range(), (rect.bottom() - 2.0)..=rect.bottom()), 0.0, focus());
    } else if response.hovered() {
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
    }
    reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Colour {}", hex(colour.rgb()))));
    let response = response.hint_with(ui, hint);
    let mut map = None;
    // a click that closed a menu opened from inside the picker leaves the picker open
    let menu_open = egui::Popup::is_any_open(ui.ctx());
    let frame = egui::Frame::popup(ui.style()).fill(PANEL).inner_margin(PADDING).corner_radius(0.0);
    let shown = egui::Popup::from_response(&response)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .frame(frame)
        .gap(4.0)
        .width(INNER)
        .show(|ui| map = panel(ui, id, colour, signals, offers, in_perform));
    if let Some(shown) = shown {
        let (clicked, at, escape) =
            ui.input(|input| (input.pointer.any_click(), input.pointer.interact_pos(), input.key_pressed(egui::Key::Escape)));
        let outside = at.is_some_and(|at| !shown.response.rect.contains(at) && !rect.contains(at));
        if (clicked && outside && !menu_open) || escape {
            open = false;
        }
    }
    // a colour joins Recent when its picker closes, so dragging through a hundred hues adds one
    if was_open && !open {
        remember(ui.ctx(), colour.rgb());
    }
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| {
        if open {
            data.insert_temp(open_id, pass);
            data.insert_temp(any_open_id(), pass);
        } else {
            data.remove::<u64>(open_id);
        }
    });
    map
}

fn any_open_id() -> Id {
    Id::unique("a colour picker open")
}

/// Drawn in this pass or the one before.
fn drawn_lately(ctx: &egui::Context, pass: u64) -> bool {
    pass + 1 >= ctx.cumulative_pass_nr()
}

/// Whether a colour picker was open in the last pass: keys that act on the show wait while one is, as
/// while egui's own popups are (`popup_open`).
pub fn any_open(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<u64>(any_open_id())).is_some_and(|pass| drawn_lately(ctx, pass))
}

/// Any popup open, egui's or a colour picker: what every key handler checks before acting.
pub fn popup_open(ctx: &egui::Context) -> bool {
    egui::Popup::is_any_open(ctx) || any_open(ctx)
}

impl crate::App {
    /// Once a frame, after drawing: the first frame hands the settings' recent colours to the pickers, any
    /// later one that changed them writes them back (one write a closed picker).
    pub(crate) fn keep_recent_colours(&mut self, ctx: &egui::Context) {
        match ctx.data(|data| data.get_temp::<Vec<[f32; 3]>>(recent_id())) {
            None => _ = ctx.data_mut(|data| data.insert_temp(recent_id(), self.prefs.recent_colours.clone())),
            Some(recent) if recent != self.prefs.recent_colours => {
                self.prefs.recent_colours = recent;
                self.save_settings();
            }
            Some(_) => {}
        }
    }
}

/// Puts `rgb` first among the recent colours, once.
pub fn remember(ctx: &egui::Context, rgb: [f32; 3]) {
    ctx.data_mut(|data| {
        let recent = data.get_temp_mut_or_default::<Vec<[f32; 3]>>(recent_id());
        let key = hex(rgb);
        recent.retain(|kept| hex(*kept) != key);
        recent.insert(0, rgb);
        recent.truncate(RECENT_MOST);
    });
}

fn panel(ui: &mut Ui, id: Id, colour: &mut Colour, signals: &Signals, offers: Offers, mut shown: Option<&mut [bool; 3]>) -> Option<usize> {
    ui.spacing_mut().item_spacing = Vec2::splat(4.0);
    let width = INNER;
    let mut map = None;
    for channel in 0..3 {
        let shown = shown.as_deref_mut().map(|shown| &mut shown[channel]);
        if channel_row(ui, id, colour, channel, signals, width, offers, shown) {
            map = Some(channel);
        }
    }
    ui.add_space(2.0);
    recent_row(ui, colour);
    hex_row(ui, id, colour);
    map
}

/// One channel: its value box with the colours it runs through along the foot, its wave button, and under
/// them the modulation row while that is open. True when Map to control… was chosen.
#[allow(clippy::too_many_arguments)]
fn channel_row(
    ui: &mut Ui,
    id: Id,
    colour: &mut Colour,
    channel: usize,
    signals: &Signals,
    width: f32,
    offers: Offers,
    shown: Option<&mut bool>,
) -> bool {
    let [h, s, b] = [colour.hue.value, colour.saturation.value, colour.brightness.value];
    let strip = move |f: f32| {
        colour32(match channel {
            0 => rgb_of(f, 1.0, 1.0),
            1 => rgb_of(h, f, b),
            _ => rgb_of(h, s, f),
        })
    };
    // the hue's band and live tick go round; the others stop at their ends as every value does
    let live = match channel {
        0 => (h + colour.hue.moved(signals)).rem_euclid(1.0),
        _ => colour.channels()[channel].at(signals),
    };
    let open_id = id.with(("open", channel));
    let mut open = ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
    let mut map = false;
    let param = colour.channels_mut().into_iter().nth(channel).expect("three channels");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let band = param.modulation.as_ref().map(|m| {
            let end = param.value + m.amount;
            (param.value, if channel == 0 { end } else { end.clamp(0.0, 1.0) })
        });
        let reading = if channel == 0 { Reading::Range { min: 0.0, max: 360.0 } } else { Reading::Plain };
        let default = [0.0, 1.0, 1.0][channel];
        let mut value = Value::new(NAMES[channel], &mut param.value, 0.0..=1.0).default(default).strip(&strip);
        value = if channel == 0 { value.degrees().round() } else { value.percent() };
        if let Some(band) = band {
            value = value.modulated(band, live);
        }
        let buttons = [offers.modulation, shown.is_some()].iter().filter(|button| **button).count() as f32;
        let response = value.show(ui, width - buttons * (ROW + 4.0));
        let at_rest = param.clone();
        let response = response.hint_with(ui, || info(NAMES[channel], &at_rest, (default, reading, ABOUT[channel]), channel > 0, signals));
        if offers.mapping {
            menu::context(&response, |ui| {
                if menu::item(ui, "Map to control…", "", "The next knob, pad or key you move drives this value.") {
                    map = true;
                }
            });
        }
        if offers.modulation {
            let wave = mod_icon(ui, param.modulation.is_some(), open);
            if wave.clicked() {
                open = !open;
            }
            // a right-click turns the modulation off, as on every parameter; the row closes with it
            if wave.secondary_clicked() {
                set_source(param, None);
                open = false;
            }
        }
        if let Some(shown) = shown {
            let fader = Button::icon(Icon::Fader, if *shown { "Shown in Perform" } else { "Show in Perform" }).on(*shown).show(ui);
            if fader.hint(ui, "patch-expose").clicked() {
                *shown = !*shown;
            }
        }
    });
    if open {
        modulation_row(ui, param, width, false);
    }
    ui.data_mut(|data| data.insert_temp(open_id, open));
    map
}

/// The colours picked last, newest first; a click takes one, modulations running on from it.
fn recent_row(ui: &mut Ui, colour: &mut Colour) {
    let recent = ui.data(|data| data.get_temp::<Vec<[f32; 3]>>(recent_id())).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let (label, _) = ui.allocate_exact_size(Vec2::new(44.0, 18.0), Sense::hover());
        ui.painter().text(label.left_center(), egui::Align2::LEFT_CENTER, "Recent", body(11.0), MUTE);
        for rgb in recent {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            ui.painter().rect_filled(rect, 0.0, colour32(rgb));
            if response.hovered() {
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, FG), StrokeKind::Inside);
            }
            reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Recent colour {}", hex(rgb))));
            let response = response.hint_with(ui, || Info::new(format!("Recent {}", hex(rgb)), "Takes a colour you picked lately."));
            if response.clicked() {
                colour.set_rgb(rgb);
            }
        }
    });
}

/// The colour as it rests (no modulation), the hex to type into, and its RGB numbers.
fn hex_row(ui: &mut Ui, id: Id, colour: &mut Colour) {
    let rgb = colour.rgb();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // the app's own text field, and the tile as tall as it (user, 2026-11-23: one input style everywhere)
        let (slot, _) = ui.allocate_exact_size(Vec2::new(ROW, ROW), Sense::hover());
        let tile = ui.painter().add(egui::Shape::Noop);
        let typing_id = id.with("hex");
        let mut typed = ui.data(|data| data.get_temp::<String>(typing_id)).unwrap_or_else(|| hex(rgb));
        let field = crate::widgets::field(ui, &mut typed, "#9045FA", HEX_WIDTH).hint(ui, "more-hex");
        ui.painter().set(tile, egui::Shape::rect_filled(Rect::from_x_y_ranges(slot.x_range(), field.rect.y_range()), 0.0, colour32(rgb)));
        if field.has_focus() {
            ui.data_mut(|data| data.insert_temp(typing_id, typed.clone()));
        } else {
            if field.lost_focus()
                && let Some(typed) = parse_hex(&typed)
            {
                colour.set_rgb(typed);
            }
            ui.data_mut(|data| data.remove::<String>(typing_id));
        }
        // split by 8 points of space, as readouts side by side are
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for channel in rgb.map(byte).iter().rev() {
                ui.label(egui::RichText::new(channel.to_string()).font(mono(11.0)).color(MUTE));
            }
        });
    });
}

fn byte(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn colour32(rgb: [f32; 3]) -> Color32 {
    let [r, g, b] = rgb.map(byte);
    Color32::from_rgb(r, g, b)
}

/// "#9045FA".
pub fn hex(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(byte);
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Six hex digits, with or without the #; None for anything else.
fn parse_hex(typed: &str) -> Option<[f32; 3]> {
    let digits = typed.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok().map(|byte| byte as f32 / 255.0);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_reads_and_recent_keeps_eight_newest_first_without_repeats() {
        assert_eq!(parse_hex("#9045FA").map(hex).as_deref(), Some("#9045FA"));
        assert_eq!(parse_hex("9045fa").map(hex).as_deref(), Some("#9045FA"));
        assert_eq!(parse_hex("#9045F"), None);
        assert_eq!(parse_hex("#9045FÄ"), None);
        let ctx = egui::Context::default();
        for at in 0..10 {
            remember(&ctx, [at as f32 / 10.0, 0.0, 0.0]);
        }
        remember(&ctx, [0.5, 0.0, 0.0]);
        let recent = ctx.data(|data| data.get_temp::<Vec<[f32; 3]>>(recent_id())).unwrap();
        assert_eq!(recent.len(), RECENT_MOST);
        assert_eq!((recent[0], recent[1]), ([0.5, 0.0, 0.0], [0.9, 0.0, 0.0]));
    }
}
