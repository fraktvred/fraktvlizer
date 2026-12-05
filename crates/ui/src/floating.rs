//! Monitors in windows of their own (design canvas "Fraktvlizer window manager", user 2026-12-05):
//! Program or Preview in a window with no system frame, for a second display or a monitor wall.
//! The strip is ours: what it shows, Fit or Fill, On top, Close; it fades once the pointer leaves
//! (the name too, user: never over the picture at rest), and every edge resizes. A floating view
//! is a monitor only: no screen, the mapper never sees it, and closing it changes nothing in the show.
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Scale {
    /// The whole picture, black bars where the window's shape differs.
    #[default]
    Fit,
    /// The window covered, the picture's edges cut.
    Fill,
}

/// One floating window.
#[derive(Clone, Debug)]
pub(crate) struct Float {
    /// Names its viewport, never reused in a run.
    id: u64,
    pub(crate) view: View,
    scale: Scale,
    on_top: bool,
    /// Until when (egui's clock) the name shows over the picture; None: from the next frame on.
    named_until: Option<f64>,
}

/// The floating windows, in the order they opened.
#[derive(Default)]
pub(crate) struct Floats {
    pub(crate) open: Vec<Float>,
    next: u64,
}

impl Floats {
    pub(crate) fn open(&mut self, view: View) {
        self.next += 1;
        self.open.push(Float { id: self.next, view, scale: Scale::Fit, on_top: true, named_until: None });
    }

    pub(crate) fn shows(&self, view: View) -> bool {
        self.open.iter().any(|float| float.view == view)
    }

    /// Opens a window for `view`, or closes the ones it has.
    pub(crate) fn toggle(&mut self, view: View) {
        if self.shows(view) {
            self.open.retain(|float| float.view != view);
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

    /// Draws every floating window, from the control window's frame.
    pub(crate) fn floating_windows(&mut self, ctx: &egui::Context, show: &Show) {
        let mut closed = Vec::new();
        for index in 0..self.floating.open.len() {
            let float = self.floating.open[index].clone();
            let builder = egui::ViewportBuilder::default()
                .with_title(float.view.name())
                .with_decorations(false)
                .with_inner_size(NEW_SIZE)
                .with_min_inner_size([240.0, 135.0])
                .with_window_level(if float.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal });
            let id = egui::ViewportId::from_hash_of(("floating", float.id));
            let asked = ctx.show_viewport_immediate(id, builder, |ui, _| {
                // a scope per window: the same widgets drawn in two windows would share their ids
                ui.push_id(float.id, |ui| self.floating_window(ui, &float, show)).inner
            });
            let float = &mut self.floating.open[index];
            if let Some(view) = asked.view {
                (float.view, float.named_until) = (view, None);
            }
            if asked.close {
                closed.push(float.id);
            }
        }
        self.floating.open.retain(|float| !closed.contains(&float.id));
    }

    fn floating_window(&mut self, ui: &mut Ui, float: &Float, show: &Show) -> Asked {
        let mut asked = Asked::default();
        let window = ui.max_rect();
        let now = ui.input(|input| input.time);
        let named_until = *self.floating_named(float.id).get_or_insert(now + NAME_STAYS);
        ui.painter().rect_filled(window, 0.0, Color32::BLACK);
        let shape = show.width as f32 / show.height.max(1) as f32;
        let (rect, uv) = placed(window, shape, float.scale);
        match float.view {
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
        if show.master.blackout && float.view == View::Program {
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
        } else if now < named_until && !(show.master.blackout && float.view == View::Program) {
            let name = ui.painter().layout_no_wrap(float.view.name().into(), body(TYPE_TEXT), FG);
            let back = Rect::from_min_size(window.min + Vec2::new(6.0, 6.0), name.size() + Vec2::new(14.0, 6.0));
            ui.painter().rect_filled(back, 0.0, PANEL.gamma_multiply(0.94));
            ui.painter().galley(back.min + Vec2::new(7.0, 3.0), name, FG);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(named_until - now));
        }
        // the edges resize: no system frame does it for us
        if let Some(at) = pointer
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
        // the strip's bare ground moves the window
        let ground = ui.interact(strip, egui::Id::unique(("floating strip", float.id)), Sense::click_and_drag());
        if ground.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ground.hint(ui, "float-strip");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(strip.shrink2(Vec2::new(4.0, 1.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 4.0;
        let picker = Button::new(float.view.name()).menu().show(&mut bar).hint(&bar, "float-view");
        egui::Popup::menu(&picker).width(menu::WIDTH).show(|ui| {
            for view in View::ALL {
                if menu::choice(ui, view.name(), "", view == float.view) {
                    asked.view = Some(view);
                }
            }
        });
        let float = &mut self.floating.open.iter_mut().find(|open| open.id == float.id).expect("drawn while open");
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |bar| {
            if Button::icon(Icon::Cross, "Close").quiet().show(bar).hint(bar, "float-close").clicked() {
                asked.close = true;
            }
            if Button::new("On top").toggle(float.on_top).show(bar).hint(bar, "float-top").clicked() {
                float.on_top = !float.on_top;
            }
            let picked = if float.scale == Scale::Fit { 1 } else { 0 };
            // right to left: Fill is laid first so it reads Fit, Fill
            if let Some(picked) = segmented(bar, &["Fill", "Fit"], picked, None) {
                float.scale = if picked == 1 { Scale::Fit } else { Scale::Fill };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Rect, b: Rect) -> bool {
        (a.min - b.min).length() < 1e-3 && (a.max - b.max).length() < 1e-3
    }

    #[test]
    fn fit_shows_the_whole_picture_with_bars() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 800.0));
        let (rect, uv) = placed(window, 16.0 / 9.0, Scale::Fit);
        assert!(close(rect, Rect::from_center_size(Pos2::new(400.0, 400.0), Vec2::new(800.0, 450.0))));
        assert!(close(uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
    }

    #[test]
    fn fill_covers_the_window_and_cuts_the_sides() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 900.0));
        let (rect, uv) = placed(window, 16.0 / 9.0, Scale::Fill);
        assert!(close(rect, window));
        // a square window shows 9/16 of the picture's width, centred, all its height
        assert!(close(uv, Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(9.0 / 16.0, 1.0))));
        // a wide strip: the picture at the window's width is 900 tall, of which 400 show
        let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 400.0));
        let (_, uv) = placed(wide, 16.0 / 9.0, Scale::Fill);
        assert!(close(uv, Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(1.0, 4.0 / 9.0))));
    }

    #[test]
    fn the_edges_and_corners_resize() {
        let size = Vec2::new(400.0, 300.0);
        assert!(matches!(edge(Pos2::new(2.0, 2.0), size), Some(ResizeDirection::NorthWest)));
        assert!(matches!(edge(Pos2::new(398.0, 150.0), size), Some(ResizeDirection::East)));
        assert!(matches!(edge(Pos2::new(200.0, 298.0), size), Some(ResizeDirection::South)));
        assert!(edge(Pos2::new(200.0, 150.0), size).is_none());
    }
}
