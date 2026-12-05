//! Where floating windows go on the desktop: the units each system places windows in, snapping
//! once a move or resize settles, and where a window lands when its display goes away.
use super::*;

/// How far, in desktop units, an edge reaches for another to snap to.
pub(crate) const SNAP_REACH: f32 = 16.0;
/// How far in from its display's corner a window that came from a gone display lands, and how far
/// each next one steps on, so none hides another.
const REFUGE_STEP: f32 = 32.0;

/// A display's rectangle in desktop units (`output::DisplayPlace`).
pub(crate) fn desk(display: &output::DisplayPlace) -> Rect {
    Rect::from_min_size(Pos2::new(display.min[0], display.min[1]), Vec2::new(display.size[0], display.size[1]))
}

/// How many desktop units one of a viewport's points is. egui sends a window's place as points
/// times its pixels per point, which winit takes as pixels; on macOS it then turns those back into
/// points by the window's scale, leaving only the zoom.
pub(crate) fn units_per_point(native_pixels_per_point: f32, zoom: f32) -> f32 {
    if cfg!(target_os = "macos") { zoom } else { native_pixels_per_point * zoom }
}

pub(crate) fn scaled(rect: Rect, by: f32) -> Rect {
    Rect::from_min_max((rect.min.to_vec2() * by).to_pos2(), (rect.max.to_vec2() * by).to_pos2())
}

/// The display holding `at`, else the one nearest to it.
pub(crate) fn display_at(displays: &[output::DisplayPlace], at: Pos2) -> Option<&output::DisplayPlace> {
    displays.iter().min_by(|a, b| desk(a).distance_sq_to_pos(at).total_cmp(&desk(b).distance_sq_to_pos(at)))
}

/// `rect` with the edges a move or resize left near another edge snapped onto it: the display's
/// edges and middle lines and the other windows' edges. Moved (the size as it `was`), the whole
/// window shifts by the nearest pull on each axis; resized, each edge that moved snaps alone.
pub(crate) fn snapped(rect: Rect, was: Rect, display: Rect, others: &[Rect], reach: f32) -> Rect {
    let xs: Vec<f32> = [display.left(), display.center().x, display.right()]
        .into_iter()
        .chain(others.iter().flat_map(|other| [other.left(), other.right()]))
        .collect();
    let ys: Vec<f32> = [display.top(), display.center().y, display.bottom()]
        .into_iter()
        .chain(others.iter().flat_map(|other| [other.top(), other.bottom()]))
        .collect();
    let pull = |edge: f32, lines: &[f32]| {
        lines.iter().map(|line| line - edge).filter(|by| by.abs() <= reach).min_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    let moved = (rect.size() - was.size()).length() < 0.5;
    if moved {
        let nearest = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(a), Some(b)) => Some(if a.abs() <= b.abs() { a } else { b }),
            (a, b) => a.or(b),
        };
        let dx = nearest(pull(rect.left(), &xs), pull(rect.right(), &xs)).unwrap_or(0.0);
        let dy = nearest(pull(rect.top(), &ys), pull(rect.bottom(), &ys)).unwrap_or(0.0);
        return rect.translate(Vec2::new(dx, dy));
    }
    let edge = |now: f32, before: f32, lines: &[f32]| if (now - before).abs() > 0.5 { now + pull(now, lines).unwrap_or(0.0) } else { now };
    Rect::from_min_max(
        Pos2::new(edge(rect.left(), was.left(), &xs), edge(rect.top(), was.top(), &ys)),
        Pos2::new(edge(rect.right(), was.right(), &xs), edge(rect.bottom(), was.bottom(), &ys)),
    )
}

/// Where the `nth` window coming from a gone display lands on `display`: its own size, shrunk to
/// fit with a margin, stepped in from the top left corner.
pub(crate) fn refuge(size: Vec2, display: Rect, nth: usize) -> Rect {
    let room = (display.size() - Vec2::splat(4.0 * REFUGE_STEP)).max(Vec2::splat(1.0));
    let shrink = (room.x / size.x.max(1.0)).min(room.y / size.y.max(1.0)).min(1.0);
    let step = REFUGE_STEP * (1 + nth % 4) as f32;
    Rect::from_min_size(display.min + Vec2::splat(step), size * shrink)
}
