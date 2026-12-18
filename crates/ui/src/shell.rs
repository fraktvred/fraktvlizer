//! What every workspace shares: the 40 px top bar, the 24 px status bar, and the three columns
//! (220 px left with the Info View at its bottom, the middle, 340 px right) the boards lay every
//! workspace out in. Where the middle would get less than `MIDDLE_MIN` the left column folds into
//! the right one behind a switch; below `NARROW` the columns stack and the page scrolls.
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, Value, beat_lamp, picker, reachable, segmented};
use crate::{App, Workspace};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Role, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo};
use engine::Show;
use output::Setup;
use std::collections::VecDeque;

/// The seams between the left, middle and right columns: GROUND and PANEL are close, and at LINE
/// the columns blurred together (UI refresh Decision 8). Every other hairline stays LINE.
const SEAM: Color32 = LINE_STRONG;
use std::time::Instant;

mod status_bar;
#[cfg(test)]
mod tests;
mod top_bar;
pub use status_bar::*;
pub(crate) use top_bar::blackout_at_rest;

/// Height of the Info View at the bottom of the left column.
pub(crate) const INFO_HEIGHT: f32 = 200.0;
pub const LEFT: f32 = 220.0;
pub const RIGHT: f32 = 340.0;

impl App {
    /// The whole window: the bars, the Agent pane where it goes, then the open workspace.
    pub fn draw(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        profiling::scope!("draw");
        let bar = egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(12, 0));
        egui::Panel::top("bar").exact_size(40.0).frame(bar).show(ui, |ui| {
            profiling::scope!("top bar");
            self.top_bar(ui, show, setup)
        });
        egui::Panel::bottom("status").exact_size(24.0).frame(bar).show(ui, |ui| {
            profiling::scope!("status bar");
            self.status_bar(ui, show, setup)
        });
        // its own column at the right in every workspace, pushing the workspace's columns left
        if self.agent.open {
            let width = (ui.available_width() * 0.4).min(RIGHT);
            egui::Panel::right("agent")
                .exact_size(width)
                .resizable(false)
                .frame(egui::Frame::new().fill(PANEL))
                .show(ui, |ui| self.chat(ui, show, setup));
        }
        match self.workspace {
            Workspace::Perform => self.perform(ui, show, setup),
            Workspace::Patch => self.patching(ui, show),
            Workspace::ThreeD => self.three_d(ui, show),
            Workspace::Output => self.mapping(ui, show, setup),
            Workspace::Lights => self.lighting(ui, show, setup),
            Workspace::Capture => self.capturing(ui, show),
            Workspace::Control => self.controlling(ui, show),
        }
    }
}

/// The icon of a value that something moves: lit violet. Used by `params.rs`.
pub fn mod_icon(ui: &mut Ui, on: bool, open: bool) -> egui::Response {
    Button::icon(Icon::Wave, if on { "Modulation on" } else { "Modulation off" }).on(on || open).show(ui).hint(ui, "mod")
}

/// What a workspace's side columns are called on the switch that shows one at a time when the
/// window is too narrow for both, and which comes first there and on the stacked page.
pub struct Sides {
    pub left: &'static str,
    pub right: &'static str,
    pub left_first: bool,
    /// Stacked, the left column comes right after the middle one (Lights: the picture, then its lights).
    pub left_second: bool,
}

impl Sides {
    pub fn new(left: &'static str, right: &'static str) -> Sides {
        Sides { left, right, left_first: false, left_second: false }
    }

    /// For a workspace whose first action lives in the left column (3D's New).
    pub fn left_first(self) -> Sides {
        Sides { left_first: true, ..self }
    }

    /// For a workspace whose left column lists what the middle shows, and the right one edits a pick of it.
    pub fn left_second(self) -> Sides {
        Sides { left_second: true, ..self }
    }
}

/// The three columns. `left` gets the left column above the Info View, `right` the right
/// column, `middle` the rest; each is handed `data` in turn.
pub fn columns<S, T>(
    state: &mut S,
    ui: &mut Ui,
    data: &mut T,
    sides: Sides,
    left: impl FnOnce(&mut S, &mut Ui, &mut T),
    right: impl FnOnce(&mut S, &mut Ui, &mut T),
    middle: impl FnOnce(&mut S, &mut Ui, &mut T),
) {
    if ui.available_width() < NARROW {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
            // a solid bar, always shown: the side columns are a page down and nothing else says so
            // (egui's floating bar is invisible until pointed at; its handle's own fill is the track's WELL)
            let solid = egui::style::ScrollStyle { foreground_color: true, ..egui::style::ScrollStyle::solid() };
            let floating = std::mem::replace(&mut ui.spacing_mut().scroll, solid);
            egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
                ui.spacing_mut().scroll = floating;
                ui.set_min_width(ui.available_width());
                if sides.left_first {
                    left(state, ui, data);
                    middle(state, ui, data);
                    right(state, ui, data);
                } else if sides.left_second {
                    middle(state, ui, data);
                    left(state, ui, data);
                    right(state, ui, data);
                } else {
                    middle(state, ui, data);
                    right(state, ui, data);
                    left(state, ui, data);
                }
                // open whatever Settings › Info View says: a scrolling page has no foot for a card to rise from
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), INFO_HEIGHT), Sense::hover());
                info::view(ui, rect);
            });
        });
        return;
    }
    if ui.available_width() < LEFT + RIGHT + MIDDLE_MIN {
        egui::Panel::right("right").exact_size(RIGHT).resizable(false).frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
            let full = ui.max_rect();
            // kept per workspace by its names; true shows the left column's content
            let shown = egui::Id::unique(("side shown", sides.left, sides.right));
            let mut on_left = ui.data(|data| data.get_temp::<bool>(shown)).unwrap_or(sides.left_first);
            let picked = segmented(ui, &[sides.left, sides.right], if on_left { 0 } else { 1 }, Some(full.width()));
            if let Some(picked) = picked {
                on_left = picked == 0;
                ui.data_mut(|data| data.insert_temp(shown, on_left));
            }
            // the Info View belongs to the left column; under the right one it hid the inspector's last rows
            let info = if on_left { info::foot_height(ui.ctx()) } else { 0.0 };
            let content = Rect::from_min_max(Pos2::new(full.left() + 1.0, full.top() + ROW), Pos2::new(full.right(), full.bottom() - info));
            let mut child = ui.new_child(UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
            child.set_clip_rect(content);
            {
                profiling::scope!("side column");
                if on_left {
                    left(state, &mut child, data);
                } else {
                    right(state, &mut child, data);
                }
            }
            if on_left {
                info::foot(ui, Rect::from_min_max(Pos2::new(full.left() + 1.0, full.bottom() - info), full.max));
            }
            ui.painter().vline(full.left() + 0.5, full.y_range(), Stroke::new(1.0, SEAM));
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
            profiling::scope!("middle column");
            middle(state, ui, data)
        });
        return;
    }
    egui::Panel::left("left").exact_size(LEFT).resizable(false).frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
        let full = ui.max_rect();
        ui.painter().vline(full.right() - 0.5, full.y_range(), Stroke::new(1.0, SEAM));
        // folded to a line, the lists get the height back; the card rises over them at the frame's end
        let info = info::foot_height(ui.ctx());
        let content = Rect::from_min_max(full.min, Pos2::new(full.right() - 1.0, full.bottom() - info));
        let mut child = ui.new_child(UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(content);
        {
            profiling::scope!("left column");
            left(state, &mut child, data);
        }
        profiling::scope!("info view");
        info::foot(ui, Rect::from_min_max(Pos2::new(full.left(), full.bottom() - info), Pos2::new(full.right() - 1.0, full.bottom())));
    });
    egui::Panel::right("right").exact_size(RIGHT).resizable(false).frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
        let full = ui.max_rect();
        {
            profiling::scope!("right column");
            right(state, ui, data);
        }
        // drawn after the column, or its edge-to-edge heading strips cover half the border
        ui.painter().vline(full.left() + 0.5, full.y_range(), Stroke::new(1.0, SEAM));
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(GROUND)).show(ui, |ui| {
        profiling::scope!("middle column");
        middle(state, ui, data)
    });
}
