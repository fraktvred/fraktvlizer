//! Monitors in windows of their own (design canvas "Fraktvlizer window manager", user 2026-12-05):
//! Program or Preview in a window with no system frame, for a second display or a monitor wall.
//! The strip is ours: what it shows, Fit or Fill, Full screen, On top, Close; it fades once the
//! pointer leaves (the name too, user: never over the picture at rest), and every edge resizes. A
//! floating view is a monitor only: no screen, the mapper never sees it, and closing it changes
//! nothing in the show.
//!
//! The windows are kept in this computer's settings by display name (`Kept`), so they open where
//! they were at the next start. A window whose display goes away comes to the control window's,
//! and goes back when that display returns. Where the system places windows itself (Wayland, no
//! `outer_rect`), they go where it puts them (user: those systems don't benefit).
//!
//! Each window is an egui immediate viewport, drawn inside the control window's frame, so it shares
//! the frame's `App` and the previews' textures. shortcut: while the control window draws no frames
//! (minimised) the floating views stand still too; draw them from a frame of their own if that bites.
//! Keys typed in one go to the control window (`start.rs`), as an output window's do.
use crate::icons::Icon;
use crate::info::Hint;
use crate::style::*;
use crate::widgets::{Button, segmented};
use crate::{App, menu};
use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, ResizeDirection, Sense, Ui, Vec2, ViewportCommand};
use engine::Show;
use serde::{Deserialize, Serialize};

mod place;
#[cfg(test)]
mod tests;

use place::*;

/// The strip's height, as a panel's.
const STRIP: f32 = 24.0;
/// How long the strip stays after the pointer leaves the window or stops moving over it (the board's 1.5 s).
const STRIP_STAYS: f64 = 1.5;
/// How long the name shows over the picture after the window opens or its view changes.
const NAME_STAYS: f64 = 2.0;
/// The band along each edge that resizes the window.
const EDGE: f32 = 6.0;
/// A new window's picture, 16:9.
const NEW_SIZE: Vec2 = Vec2::new(640.0, 360.0);
/// How long a window's place must hold still before it counts as settled: snapped and kept. The
/// system moves and resizes the window itself, so no frame says when a drag ends.
const SETTLES: f64 = 0.3;
/// macOS window levels: the floating level egui's On top sets, and one over the menu bar
/// (NSMainMenuWindowLevel 24 + 1), as a filling output window takes off the main display.
const LEVEL_ON_TOP: isize = 3;
const LEVEL_OVER_MENU_BAR: isize = 25;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) enum View {
    Program,
    Preview,
}

impl View {
    pub(crate) const ALL: [View; 2] = [View::Program, View::Preview];

    pub(crate) fn name(self) -> &'static str {
        match self {
            View::Program => "Program",
            View::Preview => "Preview",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(crate) enum Scale {
    /// The whole picture, black bars where the window's shape differs.
    #[default]
    Fit,
    /// The window covered, the picture's edges cut.
    Fill,
}

/// A floating window as this computer's settings keep it (`files::Settings::floating`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub view: View,
    pub scale: Scale,
    pub on_top: bool,
    /// It fills its display.
    pub full: bool,
    /// Where it last settled as a window; None until it first did.
    pub home: Option<Home>,
}

/// A window's place by its display's own name, in desktop units (`output::DisplayPlace`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Home {
    pub display: String,
    /// From the display's top left corner.
    pub at: [f32; 2],
    pub size: [f32; 2],
}

impl Home {
    fn on(&self, display: &output::DisplayPlace) -> Rect {
        Rect::from_min_size(desk(display).min + Vec2::from(self.at), Vec2::from(self.size))
    }

    /// Finite numbers in a size a window can have, for a hand-edited or imported settings file.
    pub(crate) fn mend(&mut self) {
        let finite = |value: f32, fallback: f32| if value.is_finite() { value } else { fallback };
        self.at = self.at.map(|value| finite(value, 0.0));
        self.size = self.size.map(|value| finite(value, 360.0).clamp(160.0, 16384.0));
    }
}

/// One floating window.
#[derive(Clone, Debug)]
pub(crate) struct Float {
    /// Names its viewport, never reused in a run.
    id: u64,
    pub(crate) kept: Kept,
    /// Until when (egui's clock) the name shows over the picture; None: from the next frame on.
    named_until: Option<f64>,
    /// Its home's display is gone and it waits on the control window's display.
    away: bool,
    /// Its kept place was put back once the window existed.
    placed: bool,
    /// Whether it last filled its display; None: not since it was placed.
    filled: Option<bool>,
    /// Its place (desktop units) last frame, at its last settle, and when it settles if it holds still.
    last: Option<Rect>,
    settled: Option<Rect>,
    settles_at: Option<f64>,
}

impl Float {
    fn title(&self) -> String {
        // unique: macOS finds the window by it (`output::set_level_of`)
        format!("Fraktvlizer {} {}", self.kept.view.name(), self.id)
    }
}

/// The floating windows, in the order they opened.
#[derive(Default)]
pub(crate) struct Floats {
    pub(crate) open: Vec<Float>,
    next: u64,
    /// The settings' windows were opened (once, at the first frame).
    restored: bool,
    /// The plain output windows' moves settling, by screen index (`snap_outputs`).
    outputs: std::collections::HashMap<usize, Settling>,
}

/// An output window's place last frame, at its last settle, and when it settles if it holds still.
#[derive(Clone, Copy, Default)]
struct Settling {
    last: Option<Rect>,
    settled: Option<Rect>,
    settles_at: Option<f64>,
}

/// An output window among `Around::others`, apart from the floating windows' ids, which count up from 1.
fn output_id(screen: usize) -> u64 {
    u64::MAX - screen as u64
}

impl Floats {
    fn open_kept(&mut self, kept: Kept) {
        self.next += 1;
        let float = Float {
            id: self.next,
            kept,
            named_until: None,
            away: false,
            placed: false,
            filled: None,
            last: None,
            settled: None,
            settles_at: None,
        };
        self.open.push(float);
    }

    pub(crate) fn open(&mut self, view: View) {
        self.open_kept(Kept { view, scale: Scale::Fit, on_top: true, full: false, home: None });
    }

    pub(crate) fn shows(&self, view: View) -> bool {
        self.open.iter().any(|float| float.kept.view == view)
    }

    /// Opens a window for `view`, or closes the ones it has.
    pub(crate) fn toggle(&mut self, view: View) {
        if self.shows(view) {
            self.open.retain(|float| float.kept.view != view);
        } else {
            self.open(view);
        }
    }
}

/// What the window's strip asked for this frame.
#[derive(Default)]
struct Asked {
    close: bool,
    view: Option<View>,
}

/// The displays this frame, and the one the control window is on.
struct Around {
    displays: Vec<output::DisplayPlace>,
    control: Option<output::DisplayPlace>,
    /// The floating windows' and plain output windows' places, to snap to.
    others: Vec<(u64, Rect)>,
}

/// What a window's placing saw happen to its display.
enum Moved {
    Away(String),
    Back(String),
}

/// Where `picture` (of the composition's `shape`) lands in `window`, and the part of the texture
/// shown there: Fit shows all of it inside the window, Fill covers the window and cuts the rest.
pub(crate) fn placed(window: Rect, shape: f32, scale: Scale) -> (Rect, Rect) {
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let wide = window.width() / window.height().max(1.0) > shape;
    let fit = if wide { Vec2::new(window.height() * shape, window.height()) } else { Vec2::new(window.width(), window.width() / shape) };
    match scale {
        Scale::Fit => (Rect::from_center_size(window.center(), fit), whole),
        Scale::Fill => {
            // the share of the picture's width (or height) the window shows, centred
            let (u, v) = if wide { (1.0, fit.y / (window.width() / shape)) } else { (fit.x / (window.height() * shape), 1.0) };
            (window, Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(u, v)))
        }
    }
}

/// The edge or corner under `at` in a window of `size`, within `EDGE` of it.
pub(crate) fn edge(at: Pos2, size: Vec2) -> Option<ResizeDirection> {
    let (west, east) = (at.x < EDGE, at.x > size.x - EDGE);
    let (north, south) = (at.y < EDGE, at.y > size.y - EDGE);
    Some(match (north, south, west, east) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        (.., true) => ResizeDirection::East,
        _ => return None,
    })
}

fn cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
    }
}

/// Moves and sizes the window being drawn to `rect` (desktop units, `per_point` of them a point).
fn put(ui: &Ui, rect: Rect, per_point: f32) {
    ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition((rect.min.to_vec2() / per_point).to_pos2()));
    ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(rect.size() / per_point));
}

impl App {
    /// A monitor's caption in Perform with its window button: lit while the view has a window,
    /// a click opens one (or closes the ones it has).
    pub(crate) fn monitor_caption(&mut self, ui: &mut Ui, view: View, colour: Color32, note: &str) {
        let shown = self.floating.shows(view);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let words = Vec2::new(ui.available_width() - 18.0 - 4.0, 18.0);
            ui.allocate_ui(words, |ui| crate::view::caption(ui, view.name(), colour, note));
            if Button::icon(Icon::Detach, "Open in a window")
                .on(shown)
                .quiet()
                .height(18.0)
                .width(18.0)
                .show(ui)
                .hint(ui, "float-open")
                .clicked()
            {
                self.floating.toggle(view);
            }
        });
    }

    /// Draws every floating window, from the control window's frame, and keeps them in the settings.
    pub(crate) fn floating_windows(&mut self, ctx: &egui::Context, show: &Show) {
        if !self.floating.restored {
            self.floating.restored = true;
            for kept in self.prefs.floating.clone() {
                self.floating.open_kept(kept);
            }
        }
        let displays = self.output.as_ref().map(|output| output.borrow().display_places()).unwrap_or_default();
        // read outside `input`: the context is locked inside its closure
        let zoom = ctx.zoom_factor();
        let control = ctx.input(|input| {
            let viewport = input.viewport();
            let per_point = units_per_point(viewport.native_pixels_per_point.unwrap_or(1.0), zoom);
            viewport.outer_rect.and_then(|outer| display_at(&displays, scaled(outer, per_point).center()).cloned())
        });
        let outputs: Vec<(usize, Rect)> = self
            .output
            .as_ref()
            .map(|output| output.borrow().window_places())
            .unwrap_or_default()
            .into_iter()
            .map(|(screen, at, size)| (screen, Rect::from_min_size(Pos2::from(at), Vec2::from(size))))
            .collect();
        let others = self
            .floating
            .open
            .iter()
            .filter_map(|float| Some((float.id, float.last?)))
            .chain(outputs.iter().map(|(screen, rect)| (output_id(*screen), *rect)))
            .collect();
        let around = Around { displays, control, others };
        self.snap_outputs(ctx, &around, &outputs);
        let (mut closed, mut moved) = (Vec::new(), Vec::new());
        for index in 0..self.floating.open.len() {
            let float = self.floating.open[index].clone();
            let builder = egui::ViewportBuilder::default()
                .with_title(float.title())
                .with_decorations(false)
                .with_inner_size(NEW_SIZE)
                .with_min_inner_size([360.0, 203.0])
                .with_window_level(if float.kept.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal });
            let id = egui::ViewportId::from_hash_of(("floating", float.id));
            let (asked, happened) = ctx.show_viewport_immediate(id, builder, |ui, _| {
                // a scope per window: the same widgets drawn in two windows would share their ids
                ui.push_id(float.id, |ui| {
                    let happened = self.place_floating(ui, float.id, index, &around);
                    (self.floating_window(ui, &float, show), happened)
                })
                .inner
            });
            moved.extend(happened);
            let float = &mut self.floating.open[index];
            if let Some(view) = asked.view {
                (float.kept.view, float.named_until) = (view, None);
            }
            if asked.close {
                closed.push(float.id);
            }
        }
        self.floating.open.retain(|float| !closed.contains(&float.id));
        // one line for all the windows a display took with it, or brought back
        if let Some(Moved::Away(display)) = moved.iter().find(|moved| matches!(moved, Moved::Away(_))) {
            self.say(Ok(format!("{display} went away: its floating windows came to this display. They go back when it returns.")));
        } else if let Some(Moved::Back(display)) = moved.first() {
            self.say(Ok(format!("{display} is back: its floating windows went back to it.")));
        }
        let kept: Vec<Kept> = self.floating.open.iter().map(|float| float.kept.clone()).collect();
        if kept != self.prefs.floating {
            self.prefs.floating = kept;
            self.save_settings();
        }
    }

    /// Applies what the output windows' strips asked (`output::StripAsk`) to the frame's setup,
    /// which only the UI writes, so each is an Output undo step like the same click in Output.
    pub(crate) fn output_strip_asks(&mut self, setup: &mut output::Setup) {
        let Some(output) = &self.output else { return };
        let (asks, names) = {
            let mut output = output.borrow_mut();
            (output.take_asks(), output.display_names().to_vec())
        };
        for ask in asks {
            // Esc's way back from Full screen works in Show mode too, as Esc on the control window does (keys.rs)
            if let output::StripAsk::Window(index) = ask {
                if let Some(screen) = setup.screens.get_mut(index)
                    && screen.display.is_some()
                {
                    (screen.display, screen.display_name) = (None, None);
                    self.say(Ok(format!("{} is a window again", screen.name)));
                }
                continue;
            }
            if setup.show_mode {
                self.say(Err("Show mode locks the output setup: turn it off in Output to change a screen.".into()));
                continue;
            }
            match ask {
                output::StripAsk::OnTop(index) => {
                    if let Some(screen) = setup.screens.get_mut(index) {
                        screen.on_top = !screen.on_top;
                    }
                }
                output::StripAsk::FullScreen(index, display) => {
                    if let Some(screen) = setup.screens.get_mut(index) {
                        screen.send_to(Some(display), &names);
                    }
                }
                output::StripAsk::Window(_) => {}
            }
        }
    }

    /// Snaps each plain output window (Send to › Window, user 2026-12-05) once its move or resize
    /// settles, as a floating window is. Its place is not kept: that is the system's, as before.
    fn snap_outputs(&mut self, ctx: &egui::Context, around: &Around, outputs: &[(usize, Rect)]) {
        let Some(output) = &self.output else { return };
        let now = ctx.input(|input| input.time);
        self.floating.outputs.retain(|screen, _| outputs.iter().any(|(shown, _)| shown == screen));
        for &(screen, here) in outputs {
            let settling = self.floating.outputs.entry(screen).or_default();
            if settling.last != Some(here) {
                (settling.last, settling.settles_at) = (Some(here), Some(now + SETTLES));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLES));
            } else if settling.settles_at.is_some_and(|at| now >= at) {
                settling.settles_at = None;
                let Some(display) = display_at(&around.displays, here.center()) else { continue };
                let others: Vec<Rect> =
                    around.others.iter().filter(|(other, _)| *other != output_id(screen)).map(|(_, rect)| *rect).collect();
                let rest = snapped(here, settling.settled.unwrap_or(here), desk(display), &others, SNAP_REACH);
                if rest != here {
                    output.borrow().place_window(screen, [rest.min.x, rest.min.y], [rest.width(), rest.height()]);
                }
                settling.settled = Some(rest);
            }
        }
    }

    /// Puts the window being drawn where it belongs: its kept place once it exists, the control
    /// window's display while its own is gone, its display whole while Full screen, and snapped and
    /// kept once a move or resize settles.
    fn place_floating(&mut self, ui: &Ui, id: u64, nth: usize, around: &Around) -> Option<Moved> {
        let (outer, native) = ui.input(|input| (input.viewport().outer_rect, input.viewport().native_pixels_per_point));
        // a system that places windows itself says nothing of where they are: it decides
        let outer = outer?;
        let per_point = units_per_point(native.unwrap_or(1.0), ui.ctx().zoom_factor());
        let here = scaled(outer, per_point);
        let now = ui.input(|input| input.time);
        let float = self.floating.open.iter_mut().find(|float| float.id == id)?;
        let title = float.title();
        let named = |name: &str| around.displays.iter().find(|display| display.name == name);
        let home_display = float.kept.home.as_ref().map(|home| named(&home.display).cloned());
        if !float.placed {
            float.placed = true;
            match (&float.kept.home, home_display) {
                (Some(home), Some(Some(display))) => {
                    put(ui, if float.kept.full { desk(&display) } else { home.on(&display) }, per_point);
                }
                // its display isn't here: it waits where the system put it
                (Some(_), Some(None)) if !around.displays.is_empty() => float.away = true,
                _ => {}
            }
            return None;
        }
        match (&float.kept.home, home_display) {
            (Some(home), Some(None)) if !float.away && !around.displays.is_empty() => {
                let gone = home.display.clone();
                if let Some(control) = &around.control {
                    put(ui, refuge(Vec2::from(home.size), desk(control), nth), per_point);
                }
                output::set_level_of(&title, if float.kept.on_top { LEVEL_ON_TOP } else { 0 });
                (float.away, float.filled, float.last) = (true, None, None);
                return Some(Moved::Away(gone));
            }
            (Some(home), Some(Some(_))) if float.away => {
                let back = home.display.clone();
                // Full screen or its place are put back below, as for a window just opened
                (float.away, float.placed, float.filled, float.last) = (false, false, None, None);
                return Some(Moved::Back(back));
            }
            _ => {}
        }
        if float.away {
            return None;
        }
        if float.filled != Some(float.kept.full) {
            let display = display_at(&around.displays, here.center()).cloned();
            if float.kept.full
                && let Some(display) = &display
            {
                put(ui, desk(display), per_point);
                output::set_level_of(&title, if display.main { LEVEL_ON_TOP } else { LEVEL_OVER_MENU_BAR });
            } else if !float.kept.full && float.filled == Some(true) {
                if let Some(home) = &float.kept.home
                    && let Some(display) = named(&home.display)
                {
                    put(ui, home.on(display), per_point);
                }
                output::set_level_of(&title, if float.kept.on_top { LEVEL_ON_TOP } else { 0 });
            }
            (float.filled, float.last, float.settles_at) = (Some(float.kept.full), None, None);
            return None;
        }
        if float.kept.full {
            return None;
        }
        if float.last != Some(here) {
            (float.last, float.settles_at) = (Some(here), Some(now + SETTLES));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(SETTLES));
        } else if float.settles_at.is_some_and(|at| now >= at) {
            float.settles_at = None;
            let display = display_at(&around.displays, here.center())?;
            let others: Vec<Rect> = around.others.iter().filter(|(other, _)| *other != id).map(|(_, rect)| *rect).collect();
            let rest = snapped(here, float.settled.unwrap_or(here), desk(display), &others, SNAP_REACH);
            if rest != here {
                put(ui, rest, per_point);
            }
            float.settled = Some(rest);
            let at = rest.min - desk(display).min;
            float.kept.home = Some(Home { display: display.name.clone(), at: [at.x, at.y], size: [rest.width(), rest.height()] });
        }
        None
    }

    fn floating_window(&mut self, ui: &mut Ui, float: &Float, show: &Show) -> Asked {
        let mut asked = Asked::default();
        let window = ui.max_rect();
        let now = ui.input(|input| input.time);
        let named_until = *self.floating_named(float.id).get_or_insert(now + NAME_STAYS);
        ui.painter().rect_filled(window, 0.0, Color32::BLACK);
        let shape = show.width as f32 / show.height.max(1) as f32;
        let (rect, uv) = placed(window, shape, float.kept.scale);
        match float.kept.view {
            View::Program => {
                if let Some(texture) = self.monitor() {
                    ui.painter().with_clip_rect(window).image(texture, rect, uv, Color32::WHITE);
                }
            }
            View::Preview => {
                if let Some(cue) = self.cue {
                    // live, whatever Settings › Thumbnails says: this is a monitor, not a slot
                    self.wanted.get_mut().slots.push(cue);
                    if let Some((texture, cell)) = self.shown_picture(cue) {
                        let part = Rect::from_min_max(cell.lerp_inside(uv.min.to_vec2()), cell.lerp_inside(uv.max.to_vec2()));
                        ui.painter().with_clip_rect(window).image(texture, rect, part, Color32::WHITE);
                    }
                }
            }
        }
        // the show is never hidden by the strip, and Blackout never by its absence (live-performance check)
        let blackout = show.master.blackout && float.kept.view == View::Program;
        if blackout {
            chip(ui, window, "BLACKOUT");
        }
        let (pointer, still_for, closing) = ui.input(|input| {
            (input.pointer.hover_pos(), f64::from(input.pointer.time_since_last_movement()), input.viewport().close_requested())
        });
        asked.close |= closing;
        let over = pointer.is_some_and(|at| window.contains(at));
        let menu_open = egui::Popup::is_any_open(ui.ctx());
        if (over && still_for < STRIP_STAYS) || menu_open {
            self.floating_strip(ui, float, window, &mut asked);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(STRIP_STAYS));
        } else if now < named_until && !blackout {
            let name = ui.painter().layout_no_wrap(float.kept.view.name().into(), body(TYPE_TEXT), FG);
            let back = Rect::from_min_size(window.min + Vec2::new(6.0, 6.0), name.size() + Vec2::new(14.0, 6.0));
            ui.painter().rect_filled(back, 0.0, PANEL.gamma_multiply(0.94));
            ui.painter().galley(back.min + Vec2::new(7.0, 3.0), name, FG);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(named_until - now));
        }
        // the edges resize: no system frame does it for us; a window filling its display has none
        if !float.kept.full
            && let Some(at) = pointer
            && let Some(direction) = edge(at - window.min.to_vec2(), window.size())
        {
            ui.ctx().set_cursor_icon(cursor(direction));
            if ui.input(|input| input.pointer.primary_pressed()) {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
        asked
    }

    /// The window's own strip, over the top of its picture.
    fn floating_strip(&mut self, ui: &mut Ui, float: &Float, window: Rect, asked: &mut Asked) {
        let strip = Rect::from_min_size(window.min, Vec2::new(window.width(), STRIP));
        ui.painter().rect_filled(strip, 0.0, PANEL.gamma_multiply(0.94));
        ui.painter().hline(strip.x_range(), strip.bottom() - 0.5, egui::Stroke::new(1.0, LINE));
        // the strip's bare ground moves the window, a double-click fills its display or leaves it
        let ground = ui.interact(strip, egui::Id::unique(("floating strip", float.id)), Sense::click_and_drag());
        if ground.drag_started() && !float.kept.full {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let full_by_click = ground.double_clicked();
        ground.hint(ui, "float-strip");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(strip.shrink2(Vec2::new(4.0, 1.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 4.0;
        let picker = Button::new(float.kept.view.name()).menu().show(&mut bar).hint(&bar, "float-view");
        egui::Popup::menu(&picker).width(menu::WIDTH).show(|ui| {
            for view in View::ALL {
                if menu::choice(ui, view.name(), "", view == float.kept.view) {
                    asked.view = Some(view);
                }
            }
        });
        let float = &mut self.floating.open.iter_mut().find(|open| open.id == float.id).expect("drawn while open").kept;
        if full_by_click {
            float.full = !float.full;
        }
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |bar| {
            if Button::icon(Icon::Cross, "Close").quiet().show(bar).hint(bar, "float-close").clicked() {
                asked.close = true;
            }
            if Button::new("On top").toggle(float.on_top).show(bar).hint(bar, "float-top").clicked() {
                float.on_top = !float.on_top;
            }
            if Button::new("Full screen").toggle(float.full).show(bar).hint(bar, "float-full").clicked() {
                float.full = !float.full;
            }
            if let Some(picked) = segmented(bar, &["Fit", "Fill"], usize::from(float.scale == Scale::Fill), None) {
                float.scale = if picked == 1 { Scale::Fill } else { Scale::Fit };
            }
        });
    }

    fn floating_named(&mut self, id: u64) -> &mut Option<f64> {
        &mut self.floating.open.iter_mut().find(|float| float.id == id).expect("drawn while open").named_until
    }
}

/// An "the output is not the show" chip in the picture's corner.
fn chip(ui: &Ui, window: Rect, words: &str) {
    let text = ui.painter().layout_no_wrap(words.into(), semibold(TYPE_CAPS), GROUND);
    let back = Rect::from_min_size(window.min + Vec2::new(6.0, 6.0), text.size() + Vec2::new(12.0, 4.0));
    ui.painter().rect_filled(back, 0.0, ORANGE);
    ui.painter().galley(back.min + Vec2::new(6.0, 2.0), text, GROUND);
}
