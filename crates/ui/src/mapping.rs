//! The Output workspace, after the Output and OutputMore boards: the screens with their slices,
//! groups and masks on the left; the input selection and the output canvas in the middle; the
//! properties of the picked slice or mask on the right. Everything here edits the `Setup`; the
//! output windows follow it. What the editor does to slices is in `arrange.rs`.
//!
//! The output canvas fits the screen and every point on it (`extent`), pans (Space-drag, two
//! fingers) and zooms (⌘ scroll, pinch). Drag empty space to box select; drag a picked slice to
//! move the selection; its handles scale and turn it. A dragged point snaps to the other slices'
//! points and the screen's edges within 8 px (`arrange::SNAP`), Alt turns that off. Edit on output
//! draws the same outlines on the output windows (`output::Editing`, shared with the render thread).
use crate::App;
use crate::arrange::{self, Align};
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, Value, picker, picker_sized, reachable, strip_named};
use eframe::egui::{
    self, Align2, Color32, Key, Modifiers, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use engine::Show;
use output::{MASK_POINTS, Mask, Screen, Setup, Slice};
use std::ops::RangeInclusive;
mod canvas;
mod list;
mod points;
mod properties;
use points::*;
use properties::*;

/// What the properties column and the canvas handles edit, on the selected screen.
#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum Picked {
    Slice(usize),
    Mask(usize),
}

/// A handle on the output canvas: a corner, a mesh grid point (column, row) or a polygon point of
/// the picked slice, or a point of the picked mask.
#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum Point {
    Corner(usize),
    Mesh(usize, usize),
    Mask(usize),
    Shape(usize),
}

/// The point the arrow keys nudge, with the screen and the slice or mask it belongs to.
pub type PointAt = (usize, Picked, Point);

/// How the output canvas is zoomed and panned. Zoom 1 and no pan is "Fit": the screen and every
/// point placed on it in view.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f32,
    pub pan: Vec2,
    /// The screen it belongs to; another screen starts at Fit.
    pub screen: usize,
    /// The area Fit shows, in screen fractions. Kept while the pointer is down, so the canvas never
    /// rescales under a drag.
    pub fit: Option<Rect>,
}

impl Default for View {
    fn default() -> View {
        View { zoom: 1.0, pan: Vec2::ZERO, screen: 0, fit: None }
    }
}

/// The colour of a slice's label.
pub fn label_colour(slice: &Slice, index: usize) -> Color32 {
    let [r, g, b] = output::label(slice, index);
    Color32::from_rgb(r, g, b)
}

/// How far off the screen a corner or mask point can go, as a fraction of the screen, so no point
/// can be dragged out of reach.
const REACH: f32 = 0.5;

/// Keys the Output workspace keeps for itself, so they are not control inputs there: undo and redo
/// and the other ⌘ commands, the arrows that nudge a point, Esc, ⌫, ↵ (type the position), F (Fit),
/// S (Snap) and Space (pan).
pub fn editor_key(key: Key, modifiers: Modifiers) -> bool {
    modifiers.command
        || matches!(
            key,
            Key::Escape
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::F
                | Key::S
                | Key::Enter
                | Key::Delete
                | Key::Backspace
                | Key::Space
        )
}

/// A named value box, a full row wide, that double-click puts back to `default`.
fn field(ui: &mut Ui, name: &str, value_of: &mut f32, range: RangeInclusive<f32>, default: f32) {
    let width = ui.available_width();
    let shown = *value_of;
    Value::new(name, value_of, range)
        .default(default)
        .show(ui, width)
        .hint_with(ui, || crate::widgets::value_info(name, format!("{shown:.3}")));
}

/// Two `field`s side by side.
fn fields(ui: &mut Ui, left: (&str, &mut f32, RangeInclusive<f32>, f32), right: (&str, &mut f32, RangeInclusive<f32>, f32)) {
    let half = (ui.available_width() - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (name, value_of, range, default) in [left, right] {
            let shown = *value_of;
            Value::new(name, value_of, range).default(default).show(ui, half).hint_with(ui, || {
                Info::new(
                    format!("{name} {shown:.3}"),
                    "Input and edge blend: a fraction of the source or slice. Colour: 1 leaves it as it is.",
                )
                .key("Drag", "Change")
                .key("Click", "Type")
                .key("Double-click", "Reset")
            });
        }
    });
}

/// The properties' sections folded when the app starts: the ones most slices leave at their defaults.
const FOLDED_AT_START: [&str; 3] = ["Edge blend", "Colour", "This show"];

/// A section heading that folds: a chevron, its name, and at its right the quiet actions while open
/// or `summary` (what it holds; readouts apart by tabs, `meta::Meta::split`) while folded, so a
/// changed value shows without opening it. The fold
/// is kept by name in `folded`, not per slice, so a folded section stays folded on every slice.
/// Returns whether the section is open.
pub(crate) fn section(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    name: &'static str,
    summary: &str,
    actions: impl FnOnce(&mut Ui),
) -> bool {
    section_titled(ui, folded, name, name, summary, actions)
}

/// `section` headed by `title`, which may change from frame to frame (the Lights inspector's picked
/// feature), while its fold is still kept by `name`. A tab in `title` starts its detail, drawn after
/// the name in MUTE ("Pan  Fixed").
pub(crate) fn section_titled(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    name: &'static str,
    title: &str,
    summary: &str,
    actions: impl FnOnce(&mut Ui),
) -> bool {
    // a group inside the panel, so sentence case as `widgets::group_heading` draws it
    let (head, detail) = title.split_once('\t').unwrap_or((title, ""));
    let mut job = egui::text::LayoutJob::single_section(head.into(), egui::TextFormat::simple(medium(TYPE_GROUP), DIM));
    if !detail.is_empty() {
        job.append(detail, META_KEY_GAP, egui::TextFormat::simple(body(TYPE_GROUP), MUTE));
    }
    let spoken = if detail.is_empty() { head.to_string() } else { format!("{head}, {detail}") };
    fold_heading(ui, folded, name, job, &spoken, summary, actions)
}

/// `section` with its name in capitals: Control's BUILT-IN KEYS, which Decision 6 of the UI
/// refresh names so.
pub(crate) fn section_caps(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    name: &'static str,
    summary: &str,
    actions: impl FnOnce(&mut Ui),
) -> bool {
    fold_heading(ui, folded, name, crate::widgets::caps_job(name), name, summary, actions)
}

fn fold_heading(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    name: &'static str,
    job: egui::text::LayoutJob,
    title: &str,
    summary: &str,
    actions: impl FnOnce(&mut Ui),
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    let open = !folded.contains(&name);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, if response.hovered() { CONTROL } else { PANEL });
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    // the chevron as `widgets::folder` draws it, so folding looks the same everywhere
    let (icon, size) = if open { (Icon::Down, Vec2::new(8.0, 5.0)) } else { (Icon::Right, Vec2::new(5.0, 8.0)) };
    icon.paint(painter, Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), size), MUTE);
    let galley = painter.layout_job(job);
    painter.galley(Pos2::new(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, DIM);
    if open {
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 2.0;
        actions(&mut bar);
    } else {
        // a part that is a number ("1920 × 1080", "60 fps") in mono, as every readout's numbers
        let part = |meta: crate::meta::Meta, part: &str| {
            let font = if part.starts_with(|c: char| c.is_ascii_digit()) { mono(11.0) } else { body(11.0) };
            meta.value(None, part, font, FAINT)
        };
        summary.split('\t').fold(crate::meta::Meta::new(), part).paint(
            painter,
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
        );
    }
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, open, title));
    if response.hint_with(ui, || Info::new(title, "Folds or unfolds the section; folded, it says what it holds.")).clicked() {
        match open {
            true => folded.push(name),
            false => folded.retain(|f| *f != name),
        }
    }
    open
}

/// A reset action that stays in its place, dimmed and inert while there is nothing to reset, so it
/// can always be found.
fn reset(ui: &mut Ui, text: &str, active: bool) -> bool {
    Button::new(text).quiet().enabled(active).height(18.0).show(ui).hint(ui, "out-reset").clicked()
}

/// Whether `point` is inside `outline`, by the even-odd rule, so a concave shape counts too.
pub fn inside(point: Pos2, outline: &[Pos2]) -> bool {
    let mut inside = false;
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        if (a.y > point.y) != (b.y > point.y) && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// The screen and every point placed on it, in screen fractions: what Fit shows.
pub fn extent(screen: &Screen) -> Rect {
    let mut area = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for slice in &screen.slices {
        let (columns, rows) = (slice.mesh.columns.max(1), slice.mesh.rows.max(1));
        for row in 0..=rows {
            for column in 0..=columns {
                area.extend_with(Pos2::from(slice.place(column as f32 / columns as f32, row as f32 / rows as f32)));
            }
        }
    }
    for point in screen.masks.iter().flat_map(|mask| &mask.points) {
        area.extend_with(Pos2::from(*point));
    }
    area
}

/// `point` moved `by`, kept within `REACH` of the screen.
fn moved(point: [f32; 2], by: Vec2) -> [f32; 2] {
    [(point[0] + by.x).clamp(-REACH, 1.0 + REACH), (point[1] + by.y).clamp(-REACH, 1.0 + REACH)]
}

/// What the screens list says a slice is.
fn kind(slice: &Slice) -> String {
    if !slice.shape.is_quad() {
        return slice.shape.name().to_lowercase();
    }
    if slice.mesh.columns > 1 || slice.mesh.rows > 1 {
        return format!("{}×{}", slice.mesh.columns, slice.mesh.rows);
    }
    if slice.corners != Slice::default().corners { "quad".into() } else { "1×1".into() }
}

/// A new point in the middle of the mask's longest side, where there is the most room for one.
pub fn add_point(mask: &mut Mask) {
    let count = mask.points.len();
    let side = |i: usize| (mask.points[i], mask.points[(i + 1) % count]);
    let length = |i: usize| {
        let (a, b) = side(i);
        (b[0] - a[0]).hypot(b[1] - a[1])
    };
    let Some(longest) = (0..count).max_by(|a, b| length(*a).total_cmp(&length(*b))) else { return };
    let (a, b) = side(longest);
    mask.points.insert(longest + 1, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
}

/// Where a screen goes, as the screens list's tag (`widgets::tag`).
fn place(screen: &Screen) -> String {
    if screen.off {
        // "Send to Nowhere" in the picker; "off" beside "window" / "display" read like a power switch
        return "not sent".into();
    }
    if let Some(to) = &screen.send {
        return to.kind.clone();
    }
    screen.display.map_or("window".into(), |d| format!("display {}", d + 1))
}

const ROTATIONS: [&str; 4] = ["0°", "90°", "180°", "270°"];

/// What the slice label colours (`output::LABELS`) are called, in their order.
const LABEL_NAMES: [&str; 5] = ["Teal", "Blue", "Magenta", "Green", "Yellow"];

/// The Output workspace's own state, apart from the app: the picks, the canvas's view, its undo
/// history and what Edit on output shares with the render thread. It edits the `Setup` it is
/// handed and reads the show only for slice source names; the app hands it what it needs from
/// outside each frame (`App::mapping`) and takes back what it said.
pub struct OutputEditor {
    /// Screen shown, what is picked on it, the point of it the arrows nudge, how its output
    /// canvas is zoomed.
    pub screen: usize,
    pub picked: Picked,
    pub point: Option<PointAt>,
    /// More points of the same slice or mask picked with `point` (⇧-click, ⌥-drag a box): they
    /// move with it and go with it on ⌫. `point` is the one the readout and ↵ are about.
    pub points_also: Vec<PointAt>,
    pub view: View,
    /// Why each Send screen isn't sending, by screen (`output::Previews::send_problems`, copied
    /// each frame by the app).
    pub send_problems: Vec<Option<String>>,
    /// Undo and redo of the setup. Recorded by the app at the end of the frame
    /// (`App::record_histories`), so an Agent answer, Open output setup or a top-bar chip is one
    /// step too; stepped here (⌘Z in Output).
    pub history: crate::patch::History<Setup>,
    /// What Edit on output draws on the windows, shared with the render thread.
    pub editing: output::SharedEditing,
    /// The output windows, for the display list and each screen's pixel size; None in tests.
    pub output: Option<std::rc::Rc<std::cell::RefCell<output::Output>>>,
    /// The box or ⇧ selection of slices, Snap, the venue photo shown, the canvas in outlines only,
    /// the photos read so far, the picked point's typed position.
    pub slices_picked: Vec<usize>,
    pub snap: bool,
    pub show_photo: bool,
    pub outlines: bool,
    photos: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    pub typing_point: Option<[f32; 2]>,
    /// The points of a polygon slice being drawn on the output canvas (+ Slice › Polygon…), in screen fractions.
    drawing: Option<Vec<[f32; 2]>>,
    /// What a slice can show, named from the show (Output reads the show only through this).
    slice_sources: Vec<(output::SliceSource, String)>,
    /// The composition's size, for slices that keep its shape (`fitted`).
    composition: (u32, u32),
    /// The output canvas's point handles this frame, each to carry its point's menu.
    handles: Vec<(PointAt, egui::Response)>,
    /// A copied warp, renames in place, folded groups, a drag of the selection or of a selection
    /// box, what a right-click was on, the last nudge.
    warp_clipboard: Option<arrange::Warp>,
    screen_renaming: Option<(usize, String)>,
    slice_renaming: Option<String>,
    folded: Vec<(usize, String)>,
    /// The properties' folded sections, by name (`section`).
    sections_folded: Vec<&'static str>,
    dragging_selection: bool,
    slice_box: Option<Pos2>,
    /// A selection box that picks points: where it started, whether ⇧ adds to the picked points,
    /// whether ⌥ made it one (else it picks slices while it holds none of the points or reaches
    /// another slice), and the slice or mask whose points it picks.
    point_box: Option<(Pos2, bool, bool, Picked)>,
    /// The picked point dragged or nudged this frame, which the other picked points follow.
    leading: Option<PointAt>,
    canvas_menu_at: Option<Picked>,
    pub nudged: Option<String>,
    /// How far past the canvas's edge a dragged point's pointer is this frame (canvas points), and
    /// how far the view has scrolled for it during the drag, undone when the drag ends.
    edge_push: Vec2,
    edge_panned: Vec2,
    /// Handed in by the app each frame: the program monitor's texture and whether the keyboard
    /// overview is open. Handed back: the frame's last message for the status bar.
    monitor: Option<egui::TextureId>,
    keyboard: bool,
    said: Option<Result<String, String>>,
}

impl Default for OutputEditor {
    fn default() -> OutputEditor {
        OutputEditor {
            screen: 0,
            picked: Picked::Slice(0),
            point: None,
            points_also: Vec::new(),
            view: View::default(),
            send_problems: Vec::new(),
            history: Default::default(),
            editing: Default::default(),
            output: None,
            slices_picked: Vec::new(),
            snap: true,
            show_photo: true,
            outlines: false,
            photos: Default::default(),
            typing_point: None,
            drawing: None,
            slice_sources: Vec::new(),
            composition: (1920, 1080),
            handles: Vec::new(),
            warp_clipboard: None,
            screen_renaming: None,
            slice_renaming: None,
            folded: Vec::new(),
            sections_folded: FOLDED_AT_START.to_vec(),
            dragging_selection: false,
            slice_box: None,
            point_box: None,
            leading: None,
            canvas_menu_at: None,
            nudged: None,
            edge_push: Vec2::ZERO,
            edge_panned: Vec2::ZERO,
            monitor: None,
            keyboard: false,
            said: None,
        }
    }
}

impl App {
    /// The whole workspace under the top bar.
    pub fn mapping(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        self.out.monitor = self.monitor();
        self.out.keyboard = self.keyboard;
        self.out.ui(ui, show, setup);
        if let Some(status) = self.out.said.take() {
            self.say(status);
        }
    }
}

impl OutputEditor {
    /// One that draws Edit on output through `editing` and knows the output windows.
    pub fn new(editing: output::SharedEditing, output: std::rc::Rc<std::cell::RefCell<output::Output>>) -> OutputEditor {
        OutputEditor { editing, output: Some(output), ..Default::default() }
    }

    /// Screen `index`'s pixels: a Send screen's own size, else its window's (None before it has one).
    pub(crate) fn screen_size(&self, screen: &Screen, index: usize) -> Option<[f32; 2]> {
        if let Some(to) = &screen.send {
            return Some([to.width as f32, to.height as f32]);
        }
        self.output.as_ref().and_then(|output| output.borrow().size(index))
    }

    /// Corners for `slice` on screen `index` that keep the composition's shape (user, 2026-12-03:
    /// new and reset slices fit, never stretch). shortcut: a screen with no window yet is taken as
    /// 16:9, as the canvas does; a display of another shape needs Fit composition once it is open.
    pub(crate) fn fitted(&self, slice: &Slice, screen: &Screen, index: usize) -> [[f32; 2]; 4] {
        slice.fitted_corners(self.composition, self.screen_size(screen, index).unwrap_or([1920.0, 1080.0]))
    }

    /// For the status bar; the app shows it after the frame.
    fn say(&mut self, status: Result<String, String>) {
        self.said = Some(status);
    }

    /// The whole workspace under the top bar. It edits the show only in the properties' This show section.
    pub fn ui(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        // the undo steps are recorded in `frame_ui`, so an Agent answer or a top-bar chip is one too
        self.screen = self.screen.min(setup.screens.len().saturating_sub(1));
        self.slice_sources = slice_sources(show);
        self.composition = (show.width, show.height);
        self.mapping_keys(ui, setup);
        self.slices_picked.retain(|i| setup.screens.get(self.screen).is_some_and(|screen| *i < screen.slices.len()));
        crate::shell::columns(
            self,
            ui,
            &mut (&mut *show, &mut *setup),
            crate::shell::Sides::new("Screens", "Properties"),
            |app, ui, (_, setup)| app.screens(ui, setup),
            |app, ui, (show, setup)| {
                egui::ScrollArea::vertical().id_salt("properties").show(ui, |ui| {
                    app.properties(ui, setup);
                    app.this_show(ui, show, setup);
                });
            },
            |app, ui, (show, setup)| app.canvases(ui, show, setup),
        );
        // what Edit on output draws on the windows: the pick and the point being moved
        let mut editing = engine::lock(&self.editing);
        editing.picked = match self.picked {
            Picked::Slice(i) => Some((self.screen, i)),
            Picked::Mask(_) => None,
        };
        editing.point = self.point.and_then(|at| point_position(setup, at)).map(|p| (self.screen, p));
    }

    /// Whether the setup may be changed now; says so in the status bar when it may not.
    fn editable(&mut self, setup: &Setup) -> bool {
        if setup.show_mode {
            self.say(Err("Show mode is on: the output setup is locked until you turn it off".into()));
        }
        !setup.show_mode
    }

    /// Output's own keys, unless a text field is typed in or a menu is open: ⌘Z undo, ⇧⌘Z or
    /// Ctrl+Y redo, Esc drops the picked point and hides Edit on output, F fits, S snaps, ↵ types
    /// the picked point's position, ⌫ deletes the picked slice or mask point, ⌘A selects all,
    /// ⌘D duplicates, ⌘E edits on output, ⌘L locks, ⌥⌘C ⌥⌘V copy and paste the warp, ⌘G and
    /// ⇧⌘G group and ungroup, ⌘0 is 100%.
    fn mapping_keys(&mut self, ui: &Ui, setup: &mut Setup) {
        if ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) || self.keyboard {
            return;
        }
        let pressed = |key: Key, modifiers: Modifiers| ui.input(|input| input.modifiers.matches_exact(modifiers) && input.key_pressed(key));
        let (command, shift, alt) = (Modifiers::COMMAND, Modifiers::SHIFT, Modifiers::ALT);
        if let Some(points) = self.drawing.clone() {
            if pressed(Key::Escape, Modifiers::NONE) {
                self.drawing = None;
            }
            if pressed(Key::Enter, Modifiers::NONE) {
                self.drawing = None;
                let index = self.screen;
                match setup
                    .screens
                    .get_mut(index)
                    .filter(|_| !setup.show_mode)
                    .and_then(|screen| Some((polygon_slice(&points, screen.slices.len() + 1)?, screen)))
                {
                    Some((slice, screen)) => {
                        screen.slices.push(slice);
                        self.picked = Picked::Slice(screen.slices.len() - 1);
                    }
                    None => self.say(Err("A polygon needs at least three points that are not in one line".into())),
                }
            }
            return;
        }
        if pressed(Key::Escape, Modifiers::NONE) {
            self.points_also.clear();
            if self.point.take().is_none() {
                self.slices_picked.clear();
            }
            let mut editing = engine::lock(&self.editing);
            (editing.all, editing.screens) = (false, Vec::new());
        }
        if pressed(Key::F, Modifiers::NONE) {
            self.view = View { screen: self.screen, ..View::default() };
        }
        if pressed(Key::Num0, command) {
            self.view.zoom = 1.0;
        }
        if pressed(Key::S, Modifiers::NONE) {
            self.snap = !self.snap;
        }
        if pressed(Key::E, command) {
            let mut editing = engine::lock(&self.editing);
            editing.all = !editing.all;
        }
        if pressed(Key::Enter, Modifiers::NONE)
            && let Some(at) = self.point
        {
            self.typing_point = point_position(setup, at);
        }
        let undo = pressed(Key::Z, command);
        let redo = pressed(Key::Z, command | shift) || pressed(Key::Y, Modifiers::CTRL);
        if (undo || redo) && setup.show_mode {
            // a step would change the screens mid-show, past the lock every other edit honours
            self.say(Err("Show mode is on: the output setup is locked until you turn it off".into()));
            return;
        }
        if undo || redo {
            let stepped = self.history.step(setup, redo);
            self.say(Ok(match (stepped, redo) {
                (false, false) => "Nothing to undo in Output",
                (false, true) => "Nothing to redo in Output",
                (true, false) => "Undone",
                (true, true) => "Redone",
            }
            .into()));
            return;
        }
        let selection = self.selection(setup);
        let index = self.screen;
        let Some(screen) = setup.screens.get_mut(index) else { return };
        if pressed(Key::A, command) {
            self.slices_picked = (0..screen.slices.len()).collect();
        }
        if pressed(Key::C, command | alt)
            && let Picked::Slice(i) = self.picked
            && let Some(slice) = screen.slices.get(i)
        {
            self.warp_clipboard = Some(arrange::copy_warp(slice));
        }
        if setup.show_mode {
            return;
        }
        let Some(screen) = setup.screens.get_mut(index) else { return };
        if pressed(Key::V, command | alt)
            && let Some(warp) = self.warp_clipboard.clone()
        {
            arrange::paste_warp(screen, &selection, &warp);
        }
        if pressed(Key::L, command) {
            for i in &selection {
                if let Some(slice) = screen.slices.get_mut(*i) {
                    slice.locked = !slice.locked;
                }
            }
        }
        if pressed(Key::G, command) {
            arrange::group(screen, &selection);
        }
        if pressed(Key::G, command | shift) {
            arrange::ungroup(screen, &selection);
        }
        if pressed(Key::D, command)
            && let Picked::Slice(i) = self.picked
            && let Some(copy) = arrange::duplicate(screen, i)
        {
            self.picked = Picked::Slice(copy);
        }
        if pressed(Key::Backspace, Modifiers::NONE) || pressed(Key::Delete, Modifiers::NONE) {
            match (self.point, self.picked) {
                (Some(at), _) if deletable(screen, at) => {
                    // the highest first, so the others keep their numbers; a polygon or mask keeps three
                    let mut gone: Vec<PointAt> = std::iter::once(at).chain(self.points_also.iter().copied()).collect();
                    gone.sort_by_key(|(_, _, point)| {
                        std::cmp::Reverse(match point {
                            Point::Mask(p) | Point::Shape(p) => *p,
                            _ => 0,
                        })
                    });
                    for at in gone {
                        if deletable(screen, at) {
                            delete_point(screen, at);
                        }
                    }
                    (self.point, self.points_also) = (None, Vec::new());
                }
                (_, Picked::Slice(i)) if screen.slices.len() > 1 && i < screen.slices.len() => {
                    screen.slices.remove(i);
                    self.picked = Picked::Slice(i.saturating_sub(1));
                    self.slices_picked.clear();
                }
                (_, Picked::Mask(m)) if m < screen.masks.len() => {
                    screen.masks.remove(m);
                    self.picked = Picked::Slice(0);
                }
                _ => {}
            }
        }
    }
}

impl OutputEditor {
    /// A slice source's name; one the show no longer has says so.
    fn source_name(&self, source: output::SliceSource) -> String {
        self.slice_sources.iter().find(|(s, _)| *s == source).map_or_else(|| "Missing layer or group".into(), |(_, name)| name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_follows_the_even_odd_rule_for_any_shape() {
        let square = [Pos2::new(0.0, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)];
        assert!(inside(Pos2::new(0.5, 0.5), &square));
        assert!(!inside(Pos2::new(1.5, 0.5), &square));
        // an L: the notch at the top right is outside
        let l =
            [Pos2::new(0.0, 0.0), Pos2::new(0.5, 0.0), Pos2::new(0.5, 0.5), Pos2::new(1.0, 0.5), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)];
        assert!(inside(Pos2::new(0.25, 0.25), &l));
        assert!(!inside(Pos2::new(0.75, 0.25), &l));
        assert!(inside(Pos2::new(0.75, 0.75), &l));
    }

    #[test]
    fn fit_takes_in_every_point_off_the_screen() {
        let mut screen = Screen::new("Screen");
        screen.slices[0].corners[2] = [1.3, 1.1];
        screen.masks.push(Mask { points: vec![[-0.2, 0.5], [0.1, 0.5], [0.1, 0.6]], ..Mask::default() });
        let area = extent(&screen);
        assert_eq!((area.min, area.max), (Pos2::new(-0.2, 0.0), Pos2::new(1.3, 1.1)));
    }
}
