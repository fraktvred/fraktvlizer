//! Draw's curve editor (board "Draw: editing the curve"), ported from its prototype: one cycle on a grid from
//! the rate, points (square a corner, round beside a Smooth segment), a diamond in the middle of each Line or
//! Bend segment dragged up or down to bend it, the picked point's slope handles beside a Smooth one; a toolbar
//! and the picked point's panel under it. Every change is the value's, so undo is the show's.

use super::*;
use crate::info::Hint;
use crate::style::{CONTROL, DIM, FG, LINE_FAINT, ROW, TYPE_GROUP, TYPE_TAG, WELL, body, medium, mono};
use crate::widgets::{Button, Value, segmented};
use engine::lfo::{MOST_POINTS, MOST_SLOPE, Point, Segment};

/// Half a handle's reach, in cycles, as the board draws it.
const HANDLE: f32 = 0.06;
/// Points closer than this keep apart while dragged.
const APART: f32 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Point(usize),
    Handle(usize, f32),
    Bend(usize),
    Pencil,
}

/// The curve editor's own state: never in the show.
#[derive(Clone, Debug)]
pub(crate) struct Curve {
    pub picked: Option<usize>,
    pub pencil: bool,
    pub snap: bool,
    /// Join ends: the first and last point keep one value, so the cycle loops without a jump.
    pub join: bool,
    /// Grid steps a beat: 2, 4 or 8.
    pub grid: u32,
    /// The curve editor shows in place of the wave; Done leaves it, the drawn wave still playing.
    pub editing: bool,
    drag: Option<Drag>,
}

impl Default for Curve {
    fn default() -> Curve {
        Curve { picked: None, pencil: false, snap: true, join: false, grid: 4, editing: true, drag: None }
    }
}

fn refuse_more(ctx: &egui::Context) {
    ask(ctx, Ask::Refuse(format!("{MOST_POINTS} points at most: delete one to add another.")));
}

/// The grid's place `snapped`, unless a point already holds it: then `x` itself, so Snap never swallows a
/// double-click between two grid lines whose nearest already has a point.
pub(crate) fn free_x(points: &[Point], snapped: f32, x: f32) -> f32 {
    if points.iter().any(|p| (p.x - snapped).abs() < APART) { x } else { snapped }
}

/// ⌥-drag on a segment (Ableton's way): the pointer `up` (heights; down below 0) bulges the line that way,
/// a Line or Smooth segment becoming a Bend. Hold and flat segments don't bend.
pub(crate) fn bend_by(a: &mut Point, b: &Point, up: f32) {
    let dy = b.y - a.y;
    if a.after == Segment::Hold || dy.abs() <= 0.02 {
        return;
    }
    if a.after != Segment::Bend {
        (a.after, a.bend) = (Segment::Bend, 0.0);
    }
    // a bend above 0 starts slow, which sags a rising line and lifts a falling one; a full height is the whole range
    a.bend = (a.bend - up * 2.0 * dy.signum()).clamp(-1.0, 1.0);
}

/// One grid step in cycles: a beat's share on the beat, a sixteenth of a cycle in hertz.
fn grid_step(curve: &Curve, lfo: &Lfo, beats: f32) -> f32 {
    match lfo.hz() {
        Some(_) => 1.0 / 16.0,
        None => 1.0 / (lfo.period(beats) * curve.grid as f32),
    }
}

fn snap_x(curve: &Curve, step: f32, x: f32, fine: bool) -> f32 {
    if curve.snap && !fine { (x / step).round() * step } else { x }
}

fn snap_y(curve: &Curve, y: f32, fine: bool) -> f32 {
    if curve.snap && !fine { (y * 16.0).round() / 16.0 } else { y }
}

/// Moves point `i` to (x, y): inside its neighbours, the ends fixed in x, both ends together with Join ends.
pub(crate) fn move_point(points: &mut [Point], i: usize, x: f32, y: f32, join: bool) {
    let n = points.len();
    if i > 0 && i + 1 < n {
        points[i].x = x.clamp(points[i - 1].x + APART, points[i + 1].x - APART);
    }
    points[i].y = y.clamp(0.0, 1.0);
    if join && (i == 0 || i + 1 == n) {
        let y = points[i].y;
        points[0].y = y;
        points[n - 1].y = y;
    }
}

/// The wave's height at `x` on the drawn points.
pub(crate) fn height_at(points: &[Point], x: f32) -> f32 {
    let i = points.iter().position(|p| p.x > x).unwrap_or(points.len() - 1).max(1);
    let (a, b) = (&points[i - 1], &points[i]);
    let t = if b.x > a.x { ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0) } else { 0.0 };
    engine::lfo::segment(a, b, t)
}

/// Adds a point on the curve at `x` (the shape unchanged), its segment the one it splits. None past
/// `MOST_POINTS` (refused, said in orange) or outside the ends.
pub(crate) fn add_at(points: &mut Vec<Point>, x: f32, ctx: &egui::Context) -> Option<usize> {
    if points.len() >= MOST_POINTS {
        refuse_more(ctx);
        return None;
    }
    let i = points.iter().position(|p| p.x > x)?;
    if i == 0 || (points[i].x - x).abs() < APART || (x - points[i - 1].x).abs() < APART {
        return None;
    }
    let prev = points[i - 1];
    let y = height_at(points, x);
    points.insert(i, Point { x, y, slope: 0.0, after: prev.after, bend: prev.bend });
    Some(i)
}

/// Flip: upside down.
pub(crate) fn flip(points: &mut [Point]) {
    for p in points {
        p.y = 1.0 - p.y;
        p.slope = -p.slope;
    }
}

/// Reverse: back to front, each segment keeping its kind and its bend turned round.
pub(crate) fn reverse(points: &mut Vec<Point>) {
    let before = points.clone();
    let n = before.len();
    *points = before.iter().rev().map(|p| Point { x: 1.0 - p.x, slope: -p.slope, ..*p }).collect();
    for i in 0..n - 1 {
        let from = before[n - 2 - i];
        points[i].after = from.after;
        points[i].bend = -from.bend;
    }
    points[n - 1].after = Segment::Line;
}

/// Smooth all: every segment Smooth, each inner point's slope from its neighbours, the ends flat.
pub(crate) fn smooth_all(points: &mut [Point]) {
    let n = points.len();
    let copy = points.to_vec();
    for (i, p) in points.iter_mut().enumerate() {
        p.after = Segment::Smooth;
        let (a, b) = (copy[i.saturating_sub(1)], copy[(i + 1).min(n - 1)]);
        p.slope = if i == 0 || i + 1 == n || b.x <= a.x { 0.0 } else { ((b.y - a.y) / (b.x - a.x)).clamp(-MOST_SLOPE, MOST_SLOPE) };
    }
}

/// The shapes of the picked segment: one row that both shows its kind and sets it (user, 2026-12-13: the kind
/// switch and a row of stamps beside it said Bend and Hold twice). Exp and Log are a Bend either way; Peak is
/// no shape but adds a point, so it sits apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fill {
    Line,
    Exp,
    Log,
    Smooth,
    Hold,
    Peak,
}

const SHAPES: [(Fill, &str); 5] =
    [(Fill::Line, "Line"), (Fill::Exp, "Exp"), (Fill::Log, "Log"), (Fill::Smooth, "Smooth"), (Fill::Hold, "Hold")];

/// The shape a segment shows as: a Bend by which way it bends.
fn shape_of(p: &Point) -> Fill {
    match p.after {
        Segment::Line => Fill::Line,
        Segment::Bend if p.bend < 0.0 => Fill::Log,
        Segment::Bend => Fill::Exp,
        Segment::Smooth => Fill::Smooth,
        Segment::Hold => Fill::Hold,
    }
}

/// Fills segment `i` (from point i to i + 1); Peak adds a point at its top, so it is refused at `MOST_POINTS`.
/// Exp and Log keep a bend already their way; Smooth starts as an S with both ends flat.
/// Returns the point to pick after.
pub(crate) fn fill(points: &mut Vec<Point>, i: usize, fill: Fill, ctx: &egui::Context) -> usize {
    if i + 1 >= points.len() || (fill != Fill::Peak && shape_of(&points[i]) == fill) {
        return i;
    }
    let a = &mut points[i];
    match fill {
        Fill::Line => a.after = Segment::Line,
        Fill::Hold => a.after = Segment::Hold,
        Fill::Exp => (a.after, a.bend) = (Segment::Bend, if a.bend > 0.0 { a.bend } else { 0.6 }),
        Fill::Log => (a.after, a.bend) = (Segment::Bend, if a.bend < 0.0 { a.bend } else { -0.6 }),
        Fill::Smooth => {
            (a.after, a.slope) = (Segment::Smooth, 0.0);
            points[i + 1].slope = 0.0;
        }
        Fill::Peak => {
            if points.len() >= MOST_POINTS {
                refuse_more(ctx);
                return i;
            }
            let x = (points[i].x + points[i + 1].x) / 2.0;
            points[i].after = Segment::Line;
            points.insert(i + 1, Point { x, y: 1.0, slope: 0.0, after: Segment::Line, bend: 0.0 });
            return i + 1;
        }
    }
    i
}

/// Bend from where the pointer holds a segment's middle (`u` of the way from its start's value to its end's),
/// as the board's prototype works it out: 0.5 is straight.
fn bend_from(u: f32) -> f32 {
    let u = u.clamp(0.02, 0.98);
    if u <= 0.5 {
        ((u.ln() / 0.5_f32.ln() - 1.0) / 4.0).clamp(0.0, 1.0)
    } else {
        -(((1.0 - u).ln() / 0.5_f32.ln() - 1.0) / 4.0).clamp(0.0, 1.0)
    }
}

/// Draws and edits the curve in `rect`: the toolbar on top, the plot, the picked point's panel under it.
pub(super) fn show(ui: &mut Ui, rect: Rect, lfo: &mut Lfo, m: &Modulation, signals: &Signals, curve: &mut Curve) {
    if lfo.points.len() < 2 {
        lfo.points = lfo.points_from(m.amount);
    }
    let ctx = ui.ctx().clone();
    let toolbar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), ROW));
    let panel = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0 * ROW - 6.0), rect.max);
    let plot = Rect::from_min_max(Pos2::new(rect.left(), toolbar.bottom() + 6.0), Pos2::new(rect.right(), panel.top() - 8.0));
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(toolbar).id_salt("curve tools"));
        tools(&mut child, lfo, curve);
    }
    let step = grid_step(curve, lfo, m.beats);
    let painter = ui.painter_at(plot);
    painter.rect_filled(plot, 0.0, WELL);
    let inner = plot.shrink2(Vec2::new(14.0, 12.0));
    let px = |x: f32| inner.left() + x * inner.width();
    let py = |y: f32| inner.bottom() - y * inner.height();
    let at = |pos: Pos2| ((pos.x - inner.left()) / inner.width(), (inner.bottom() - pos.y) / inner.height());
    // the grid: every step, beats stronger
    let per_beat = lfo.hz().map(|_| 4).unwrap_or(curve.grid);
    let mut k = 0;
    while (k as f32) * step <= 1.0 + 1e-4 {
        let strong = k % per_beat as usize == 0;
        painter.vline(px(k as f32 * step), inner.y_range(), Stroke::new(1.0, if strong { LINE_STRONG } else { LINE_FAINT }));
        k += 1;
    }
    for y in [0.0, 0.5, 1.0] {
        painter.hline(inner.x_range(), py(y), Stroke::new(1.0, LINE));
    }
    // the background: a double-click adds a point; Pencil draws a point a grid step
    let background = ui.interact(plot, Id::unique("curve plot"), egui::Sense::click_and_drag()).hint(ui, "lfo-curve");
    let (fine, alt) = ui.input(|input| (input.modifiers.shift, input.modifiers.alt));
    if background.double_clicked()
        && !curve.pencil
        && let Some(pos) = background.interact_pointer_pos()
    {
        let (x, y) = at(pos);
        let x = free_x(&lfo.points, snap_x(curve, step, x, fine), x);
        if let Some(i) = add_at(&mut lfo.points, x, &ctx) {
            lfo.points[i].y = snap_y(curve, y, fine).clamp(0.0, 1.0);
            curve.picked = Some(i);
        }
    }
    if background.clicked() && !curve.pencil {
        curve.picked = None;
    }
    // ⌥-drag anywhere over a segment bends it
    if alt
        && !curve.pencil
        && background.drag_started()
        && let Some(pos) = background.interact_pointer_pos()
    {
        let (x, _) = at(pos);
        let i = lfo.points.iter().position(|p| p.x > x).unwrap_or(lfo.points.len() - 1).max(1) - 1;
        curve.drag = Some(Drag::Bend(i));
        curve.picked = Some(i);
    }
    if let Some(Drag::Bend(i)) = curve.drag
        && background.dragged()
        && i + 1 < lfo.points.len()
    {
        let b = lfo.points[i + 1];
        bend_by(&mut lfo.points[i], &b, -background.drag_delta().y / inner.height());
    }
    if curve.pencil && (background.drag_started() || background.clicked()) {
        curve.drag = Some(Drag::Pencil);
    }
    if curve.drag == Some(Drag::Pencil)
        && let Some(pos) = background.interact_pointer_pos().filter(|_| background.dragged() || background.clicked())
    {
        let (x, y) = at(pos);
        let (x, y) = (snap_x(curve, step, x, false).clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        match lfo.points.iter().position(|p| (p.x - x).abs() < 1e-4) {
            Some(j) => move_point(&mut lfo.points, j, x, y, curve.join),
            None => {
                if let Some(k) = add_at(&mut lfo.points, x, &ctx) {
                    lfo.points[k].y = y;
                    lfo.points[k].after = Segment::Line;
                }
            }
        }
    }
    // the curve
    let n = lfo.points.len();
    for i in 0..n - 1 {
        let (a, b) = (lfo.points[i], lfo.points[i + 1]);
        let line: Vec<Pos2> = (0..=40)
            .map(|s| {
                let t = s as f32 / 40.0;
                let t = if a.after == Segment::Hold && s == 40 { 0.9999 } else { t };
                Pos2::new(px(a.x + (b.x - a.x) * t), py(engine::lfo::segment(&a, &b, t)))
            })
            .collect();
        painter.add(Shape::line(line, Stroke::new(2.0, focus())));
    }
    // the playhead
    let place = (lfo.cycles(signals, m.beats) + lfo.phase).rem_euclid(1.0);
    painter.vline(px(place), inner.y_range(), Stroke::new(1.0, LINE_STRONG));
    // diamonds: a Line or Bend segment's middle, dragged up or down to bend it
    for i in 0..n - 1 {
        let (a, b) = (lfo.points[i], lfo.points[i + 1]);
        if matches!(a.after, Segment::Hold | Segment::Smooth) {
            continue;
        }
        let mid = Pos2::new(px((a.x + b.x) / 2.0), py(engine::lfo::segment(&a, &b, 0.5)));
        let response = ui
            .interact(Rect::from_center_size(mid, Vec2::splat(12.0)), Id::unique(("curve bend", i)), egui::Sense::drag())
            .hint(ui, "lfo-bend");
        if response.drag_started() {
            curve.drag = Some(Drag::Bend(i));
            curve.picked = Some(i);
        }
        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let dy = b.y - a.y;
            if dy.abs() > 0.02 {
                let (_, y) = at(pos);
                lfo.points[i].after = Segment::Bend;
                lfo.points[i].bend = bend_from((y - a.y) / dy);
            }
        }
        let picked = curve.picked == Some(i);
        let shape = [mid + Vec2::new(0.0, -5.0), mid + Vec2::new(5.0, 0.0), mid + Vec2::new(0.0, 5.0), mid + Vec2::new(-5.0, 0.0)];
        painter.add(Shape::convex_polygon(shape.to_vec(), if picked { focus() } else { WELL }, Stroke::new(1.0, focus())));
    }
    // the picked point's slope handles, beside a Smooth segment
    if let Some(i) = curve.picked.filter(|i| *i < n) {
        let p = lfo.points[i];
        let smooth = p.after == Segment::Smooth || (i > 0 && lfo.points[i - 1].after == Segment::Smooth);
        for side in [-1.0_f32, 1.0] {
            if !smooth || (side < 0.0 && i == 0) || (side > 0.0 && i + 1 == n) {
                continue;
            }
            let end = Pos2::new(px(p.x + side * HANDLE), py(p.y + side * HANDLE * p.slope));
            painter.line_segment([Pos2::new(px(p.x), py(p.y)), end], Stroke::new(1.0, FG));
            let response = ui
                .interact(Rect::from_center_size(end, Vec2::splat(12.0)), Id::unique(("curve handle", i, side as i8)), egui::Sense::drag())
                .hint(ui, "lfo-slope");
            if response.drag_started() {
                curve.drag = Some(Drag::Handle(i, side));
            }
            if response.dragged()
                && let Some(pos) = response.interact_pointer_pos()
            {
                let (x, y) = at(pos);
                let dx = x - p.x;
                if dx.abs() > 0.004 && dx.signum() == side {
                    lfo.points[i].slope = ((y - p.y) / dx).clamp(-MOST_SLOPE, MOST_SLOPE);
                }
            }
            painter.circle(end, 4.5, WELL, Stroke::new(1.5, FG));
        }
    }
    // the points, on top: dragged within their neighbours, ⌥-click toggles Smooth
    for i in 0..lfo.points.len() {
        let p = lfo.points[i];
        let centre = Pos2::new(px(p.x), py(p.y));
        let response = ui
            .interact(Rect::from_center_size(centre, Vec2::splat(16.0)), Id::unique(("curve point", i)), egui::Sense::click_and_drag())
            .hint(ui, "lfo-point");
        crate::widgets::reachable(ui, &response, || {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Point {} at {:.2}, {:.2}", i + 1, p.x, p.y))
        });
        if response.gained_focus() {
            curve.picked = Some(i);
        }
        if response.clicked() {
            if alt {
                let smooth = p.after != Segment::Smooth;
                lfo.points[i].after = if smooth { Segment::Smooth } else { Segment::Line };
                if i > 0 && lfo.points[i - 1].after != Segment::Smooth {
                    lfo.points[i - 1].after = lfo.points[i].after;
                }
            }
            curve.picked = Some(i);
        }
        if response.drag_started() {
            curve.drag = Some(Drag::Point(i));
            curve.picked = Some(i);
        }
        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let (x, y) = at(pos);
            move_point(&mut lfo.points, i, snap_x(curve, step, x, fine), snap_y(curve, y, fine), curve.join);
        }
        let picked = curve.picked == Some(i);
        let smooth = p.after == Segment::Smooth || (i > 0 && lfo.points[i - 1].after == Segment::Smooth);
        let fill = if picked { focus() } else { FG };
        let ring = Stroke::new(2.0, WELL);
        if smooth {
            painter.circle(centre, 6.0, fill, ring);
        } else {
            painter.rect(Rect::from_center_size(centre, Vec2::splat(12.0)), 0.0, fill, ring, egui::StrokeKind::Inside);
        }
        if picked {
            painter.circle_stroke(centre, 9.0, Stroke::new(1.0, FG));
        }
    }
    if ui.input(|input| input.pointer.any_released()) {
        curve.drag = None;
    }
    keys(ui, lfo, curve, step);
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    let beats = lfo.hz().map(|hz| format!("{:.1} s", 1.0 / hz)).unwrap_or_else(|| crate::params::rate_label(lfo.period(m.beats)));
    // under the grid, where no point can be: the curve stays inside `inner`
    let label = Pos2::new(plot.right() - 6.0, plot.bottom() - 1.0);
    painter.text(label, egui::Align2::RIGHT_BOTTOM, format!("one cycle, {beats}"), mono(TYPE_TAG), MUTE);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(panel).id_salt("curve point panel"));
    point_panel(&mut child, lfo, m, curve);
}

/// The picked point's keys: arrows nudge a grid step (⇧ a fine one), ⌫ deletes it (not the ends), Esc lets go.
fn keys(ui: &mut Ui, lfo: &mut Lfo, curve: &mut Curve, step: f32) {
    let Some(i) = curve.picked.filter(|i| *i < lfo.points.len()) else { return };
    if ui.ctx().text_edit_focused() {
        return;
    }
    let n = lfo.points.len();
    let (left, right, up, down, delete, escape, shift) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::ArrowLeft),
            input.key_pressed(egui::Key::ArrowRight),
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::ArrowDown),
            input.key_pressed(egui::Key::Backspace) || input.key_pressed(egui::Key::Delete),
            input.key_pressed(egui::Key::Escape),
            input.modifiers.shift,
        )
    });
    let across = if shift { step * 0.25 } else { step };
    let upward = if shift { 0.01 } else { 1.0 / 16.0 };
    let p = lfo.points[i];
    if left || right {
        let x = p.x + if left { -across } else { across };
        move_point(&mut lfo.points, i, x, p.y, curve.join);
    }
    if up || down {
        let y = p.y + if down { -upward } else { upward };
        move_point(&mut lfo.points, i, p.x, y, curve.join);
    }
    if delete && i > 0 && i + 1 < n {
        lfo.points.remove(i);
        curve.picked = Some(i - 1);
    }
    if escape {
        curve.picked = None;
    }
}

/// Select | Pencil, Snap, Join ends, Grid, then Flip, Reverse, Smooth all, Clear.
fn tools(ui: &mut Ui, lfo: &mut Lfo, curve: &mut Curve) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if let Some(pick) = segmented(ui, &["Select", "Pencil"], usize::from(curve.pencil), Some(130.0)) {
            curve.pencil = pick == 1;
        }
        ui.add_space(4.0);
        if Button::new("Snap").toggle(curve.snap).show(ui).hint(ui, "lfo-snap").clicked() {
            curve.snap = !curve.snap;
        }
        if Button::new("Join ends").toggle(curve.join).show(ui).hint(ui, "lfo-join").clicked() {
            curve.join = !curve.join;
            if curve.join
                && let Some(first) = lfo.points.first().copied()
            {
                let n = lfo.points.len();
                move_point(&mut lfo.points, n - 1, 1.0, first.y, true);
            }
        }
        let grids = [2, 4, 8];
        let at = grids.iter().position(|g| *g == curve.grid).unwrap_or(1);
        if let Some(pick) = segmented(ui, &["1/2", "1/4", "1/8"], at, Some(120.0)) {
            curve.grid = grids[pick];
        }
        ui.add_space(4.0);
        if Button::new("Flip").quiet().show(ui).hint(ui, "lfo-flip").clicked() {
            flip(&mut lfo.points);
        }
        if Button::new("Reverse").quiet().show(ui).hint(ui, "lfo-reverse").clicked() {
            reverse(&mut lfo.points);
            curve.picked = curve.picked.map(|i| lfo.points.len() - 1 - i);
        }
        if Button::new("Smooth all").quiet().show(ui).hint(ui, "lfo-smooth-all").clicked() {
            smooth_all(&mut lfo.points);
        }
        if Button::new("Clear").quiet().show(ui).hint(ui, "lfo-clear").clicked() {
            let end = if curve.join { 0.0 } else { 1.0 };
            lfo.points = vec![Point { x: 0.0, y: 0.0, ..Point::default() }, Point { x: 1.0, y: end, ..Point::default() }];
            curve.picked = Some(0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Button::new("Done").show(ui).hint(ui, "lfo-done").clicked() {
                curve.editing = false;
                curve.picked = None;
            }
        });
    });
}

/// The picked point in two captioned rows: Point (position in beats, Value, Delete point), then Segment (the
/// shape of the line after it, the one value that shape uses, Add peak).
fn point_panel(ui: &mut Ui, lfo: &mut Lfo, m: &Modulation, curve: &mut Curve) {
    let n = lfo.points.len();
    let Some(i) = curve.picked.filter(|i| *i < n) else {
        ui.painter().rect_filled(ui.max_rect(), 0.0, CONTROL);
        let words = "Pick a point. Double-click the line to add one.";
        ui.painter().text(
            ui.max_rect().left_center() + Vec2::new(10.0, 0.0),
            egui::Align2::LEFT_CENTER,
            words,
            crate::style::body(11.0),
            MUTE,
        );
        return;
    };
    let width = ui.available_width();
    let cycle_beats = lfo.hz().map(|hz| 1.0 / hz).unwrap_or_else(|| lfo.period(m.beats));
    let ends = i == 0 || i + 1 == n;
    let segment_at = if i + 1 == n { i - 1 } else { i };
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
    // each row's subject on its left, so the point's values and its segment's shape don't read as one strip
    let caption = |ui: &mut Ui, words: &str| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(CAPTION, ROW), egui::Sense::hover());
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, words, medium(TYPE_GROUP), DIM);
    };
    // a shape button is the unit; the value box is two, Add peak one and a half
    let each = (width - CAPTION - 4.0 * 7.0) / 8.5;
    ui.horizontal(|ui| {
        caption(ui, "Point");
        let p = lfo.points[i];
        let mut position = p.x * cycle_beats;
        ui.add_enabled_ui(!ends, |ui| {
            Value::new(if lfo.hz().is_some() { "Seconds" } else { "Beats" }, &mut position, 0.0..=cycle_beats)
                .decimals(2)
                .show(ui, each * 2.0)
                .hint(ui, "lfo-point-position");
        });
        let mut value = p.y;
        Value::new("Value", &mut value, 0.0..=1.0).show(ui, each * 2.0).hint(ui, "lfo-point-value");
        if position != p.x * cycle_beats || value != p.y {
            move_point(&mut lfo.points, i, position / cycle_beats, value, curve.join);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Button::new("Delete point").danger().width(each * 1.5).enabled(!ends).show(ui).hint(ui, "lfo-delete-point").clicked() {
                lfo.points.remove(i);
                curve.picked = Some(i - 1);
            }
        });
    });
    if curve.picked != Some(i) || lfo.points.len() != n {
        return;
    }
    ui.horizontal(|ui| {
        caption(ui, "Segment");
        let shown = shape_of(&lfo.points[segment_at]);
        for (kind, label) in SHAPES {
            let picked = kind == shown;
            let response = Button::new("").named(label).picked(picked).width(each).show(ui).hint(ui, "lfo-segment");
            fill_face(ui, response.rect, kind, label, picked || response.hovered() || response.has_focus());
            if response.clicked() {
                curve.picked = Some(fill(&mut lfo.points, segment_at, kind, ui.ctx()));
            }
        }
        // only the value the shape uses; Slope is the point's own, so it shows beside a Smooth segment either side
        let smooth = lfo.points[i].after == Segment::Smooth || (i > 0 && lfo.points[i - 1].after == Segment::Smooth);
        if lfo.points[segment_at].after == Segment::Bend {
            Value::new("Bend", &mut lfo.points[segment_at].bend, -1.0..=1.0)
                .default(0.0)
                .signed()
                .show(ui, each * 2.0)
                .hint(ui, "lfo-point-bend");
        } else if smooth {
            Value::new("Slope", &mut lfo.points[i].slope, -MOST_SLOPE..=MOST_SLOPE)
                .default(0.0)
                .signed()
                .show(ui, each * 2.0)
                .hint(ui, "lfo-point-slope");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let response = Button::new("").named("Add peak").quiet().width(each * 1.5).show(ui).hint(ui, "lfo-add-peak");
            fill_face(ui, response.rect, Fill::Peak, "Add peak", response.hovered() || response.has_focus());
            if response.clicked() {
                curve.picked = Some(fill(&mut lfo.points, segment_at, Fill::Peak, ui.ctx()));
            }
        });
    });
}

/// The width of a panel row's caption ("Point", "Segment").
const CAPTION: f32 = 64.0;

/// A shape button's face: a small picture of the segment it lays down, then its name, as the wave buttons have.
fn fill_face(ui: &Ui, rect: Rect, fill: Fill, name: &str, lit: bool) {
    let colour = if lit { FG } else { DIM };
    let painter = ui.painter_at(rect);
    let galley = painter.layout_no_wrap(name.to_string(), body(12.0), colour);
    let (glyph, gap) = (Vec2::new(18.0, 10.0), 6.0);
    // too narrow for its name (a narrow window): the picture alone, its name still in the Info View
    let named = glyph.x + gap + galley.size().x + 12.0 <= rect.width();
    let left = rect.center().x - if named { glyph.x + gap + galley.size().x } else { glyph.x } / 2.0;
    let picture = Rect::from_min_size(Pos2::new(left, rect.center().y - glyph.y / 2.0), glyph);
    let at = |x: f32, y: f32| Pos2::new(picture.left() + x * picture.width(), picture.bottom() - y * picture.height());
    let points: Vec<Pos2> = match fill {
        Fill::Peak => vec![at(0.0, 0.0), at(0.5, 1.0), at(1.0, 0.0)],
        Fill::Hold => vec![at(0.0, 0.0), at(0.75, 0.0), at(0.75, 1.0), at(1.0, 1.0)],
        _ => (0..=16)
            .map(|s| {
                let t = s as f32 / 16.0;
                let y = match fill {
                    Fill::Exp => t.powf(2.5),
                    Fill::Log => 1.0 - (1.0 - t).powf(2.5),
                    Fill::Smooth => t * t * (3.0 - 2.0 * t),
                    _ => t,
                };
                at(t, y)
            })
            .collect(),
    };
    painter.add(Shape::line(points, Stroke::new(1.4, colour)));
    if !named {
        return;
    }
    painter.galley(Pos2::new(picture.right() + gap, rect.center().y - galley.size().y / 2.0), galley, colour);
}
