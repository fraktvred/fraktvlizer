//! What the Output workspace does to slices, apart from drawing them: snapping a dragged point,
//! moving, scaling and turning several slices together, lining them up, copying a warp from one
//! slice to others, slice groups. Everything is in screen fractions.
use output::{Mesh, Screen, Slice};

/// How close, in canvas points, a dragged point must come to something to snap to it (user,
/// 2026-11-11: about 8 px, Alt turns it off).
pub const SNAP: f32 = 8.0;

/// What a point snaps to on `screen`: the other slices' corners and edge midpoints and the mask
/// points, then the screen's edges as lines. `except` is the slice the point belongs to.
pub fn targets(screen: &Screen, except: Option<usize>) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    for slice in screen.slices.iter().enumerate().filter(|(index, slice)| Some(*index) != except && !slice.hidden).map(|(_, slice)| slice) {
        points.extend(slice.corners);
        points.extend([(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)].map(|(s, t)| slice.place(s, t)));
    }
    points.extend(screen.masks.iter().flat_map(|mask| mask.points.iter().copied()));
    points
}

/// `point` snapped to the nearest target within `reach` (a screen fraction across and down), and
/// each coordinate to a screen edge within reach; unchanged when nothing is near.
pub fn snap(point: [f32; 2], targets: &[[f32; 2]], reach: [f32; 2]) -> [f32; 2] {
    let near = |a: [f32; 2]| ((a[0] - point[0]) / reach[0]).hypot((a[1] - point[1]) / reach[1]);
    if let Some(target) = targets.iter().copied().filter(|t| near(*t) <= 1.0).min_by(|a, b| near(*a).total_cmp(&near(*b))) {
        return target;
    }
    let edge = |value: f32, reach: f32| [0.0, 1.0].into_iter().find(|edge: &f32| (value - edge).abs() <= reach).unwrap_or(value);
    [edge(point[0], reach[0]), edge(point[1], reach[1])]
}

/// The box around slices' corners: left, top, right, bottom.
pub fn bounds<'a>(slices: impl Iterator<Item = &'a Slice>) -> Option<[f32; 4]> {
    let corners: Vec<[f32; 2]> = slices.flat_map(|slice| slice.corners).collect();
    if corners.is_empty() {
        return None;
    }
    let fold = |pick: fn(&[f32; 2]) -> f32, min: bool| {
        corners.iter().map(pick).fold(if min { f32::INFINITY } else { f32::NEG_INFINITY }, if min { f32::min } else { f32::max })
    };
    Some([fold(|c| c[0], true), fold(|c| c[1], true), fold(|c| c[0], false), fold(|c| c[1], false)])
}

/// Move the slices `picked` (not the locked ones) by `by`.
pub fn shift(screen: &mut Screen, picked: &[usize], by: [f32; 2]) {
    for slice in movable(screen, picked) {
        for corner in &mut slice.corners {
            (corner[0], corner[1]) = (corner[0] + by[0], corner[1] + by[1]);
        }
    }
}

/// Scale the slices `picked` about `pivot` by `factor` across and down.
pub fn scale(screen: &mut Screen, picked: &[usize], pivot: [f32; 2], factor: [f32; 2]) {
    for slice in movable(screen, picked) {
        for corner in &mut slice.corners {
            *corner = [pivot[0] + (corner[0] - pivot[0]) * factor[0], pivot[1] + (corner[1] - pivot[1]) * factor[1]];
        }
    }
}

/// Turn the slices `picked` about `pivot` by `angle` radians; `aspect` (width / height) keeps the
/// turn round on a screen that is not square.
pub fn rotate(screen: &mut Screen, picked: &[usize], pivot: [f32; 2], angle: f32, aspect: f32) {
    let (sin, cos) = angle.sin_cos();
    for slice in movable(screen, picked) {
        for corner in &mut slice.corners {
            let (x, y) = ((corner[0] - pivot[0]) * aspect, corner[1] - pivot[1]);
            *corner = [pivot[0] + (x * cos - y * sin) / aspect, pivot[1] + x * sin + y * cos];
        }
    }
}

fn movable<'a>(screen: &'a mut Screen, picked: &'a [usize]) -> impl Iterator<Item = &'a mut Slice> {
    screen.slices.iter_mut().enumerate().filter(move |(index, slice)| picked.contains(index) && !slice.locked).map(|(_, slice)| slice)
}

/// How slices line up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Top,
    Distribute,
}

/// Line the slices `picked` up: their left edges, their centres across, their tops, or spread
/// evenly between the outermost ones.
pub fn align(screen: &mut Screen, picked: &[usize], how: Align) {
    let Some([left, top, right, _]) = bounds(screen.slices.iter().enumerate().filter(|(i, _)| picked.contains(i)).map(|(_, s)| s)) else {
        return;
    };
    let boxes: Vec<(usize, [f32; 4])> =
        picked.iter().filter_map(|i| Some((*i, bounds(std::iter::once(screen.slices.get(*i)?))?))).collect();
    let mut order = boxes.clone();
    order.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let widths: f32 = boxes.iter().map(|(_, b)| b[2] - b[0]).sum();
    let gap = if boxes.len() > 1 { (right - left - widths) / (boxes.len() - 1) as f32 } else { 0.0 };
    let mut x = left;
    for (index, b) in order {
        let by = match how {
            Align::Left => [left - b[0], 0.0],
            Align::Centre => [(left + right) / 2.0 - (b[0] + b[2]) / 2.0, 0.0],
            Align::Top => [0.0, top - b[1]],
            Align::Distribute => {
                let by = [x - b[0], 0.0];
                x += b[2] - b[0] + gap;
                by
            }
        };
        shift(screen, &[index], by);
    }
}

/// What Copy warp keeps: the corners and the bend.
pub type Warp = ([[f32; 2]; 4], Mesh);

pub fn copy_warp(slice: &Slice) -> Warp {
    (slice.corners, slice.mesh.clone())
}

/// Give the slices `picked` (not the locked ones) the copied warp.
pub fn paste_warp(screen: &mut Screen, picked: &[usize], (corners, mesh): &Warp) {
    for slice in movable(screen, picked) {
        (slice.corners, slice.mesh) = (*corners, mesh.clone());
    }
}

/// A copy of slice `index` beside it (a little right and down), not locked; returns its index.
pub fn duplicate(screen: &mut Screen, index: usize) -> Option<usize> {
    let mut copy = screen.slices.get(index)?.clone();
    for corner in &mut copy.corners {
        (corner[0], corner[1]) = (corner[0] + 0.03, corner[1] + 0.03);
    }
    (copy.name, copy.locked) = (format!("{} copy", copy.name), false);
    screen.slices.insert(index + 1, copy);
    Some(index + 1)
}

/// Put the slices `picked` into a new group, named after the first free "Group N"; returns its name.
pub fn group(screen: &mut Screen, picked: &[usize]) -> Option<String> {
    if picked.len() < 2 {
        return None;
    }
    let name = (1..).map(|n| format!("Group {n}")).find(|name| !screen.slices.iter().any(|s| s.group.as_ref() == Some(name)))?;
    for (index, slice) in screen.slices.iter_mut().enumerate() {
        if picked.contains(&index) {
            slice.group = Some(name.clone());
        }
    }
    Some(name)
}

pub fn ungroup(screen: &mut Screen, picked: &[usize]) {
    let groups: Vec<String> = picked.iter().filter_map(|i| screen.slices.get(*i)?.group.clone()).collect();
    for slice in &mut screen.slices {
        if slice.group.as_ref().is_some_and(|g| groups.contains(g)) {
            slice.group = None;
        }
    }
}

/// Every slice of the group `index` belongs to (itself alone when it has none).
pub fn with_group(screen: &Screen, index: usize) -> Vec<usize> {
    match screen.slices.get(index).and_then(|slice| slice.group.clone()) {
        Some(group) => screen.slices.iter().enumerate().filter(|(_, s)| s.group.as_ref() == Some(&group)).map(|(i, _)| i).collect(),
        None => vec![index],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen_with(corners: &[[[f32; 2]; 4]]) -> Screen {
        Screen { slices: corners.iter().map(|corners| Slice { corners: *corners, ..Slice::default() }).collect(), ..Screen::new("Test") }
    }
    fn rect(x: f32, y: f32, w: f32, h: f32) -> [[f32; 2]; 4] {
        [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }

    #[test]
    fn points_snap_to_other_slices_and_the_screen_edge() {
        let screen = screen_with(&[rect(0.1, 0.1, 0.2, 0.2), rect(0.5, 0.5, 0.2, 0.2)]);
        let targets = targets(&screen, Some(1));
        let reach = [8.0 / 1920.0, 8.0 / 1080.0];
        assert_eq!(snap([0.302, 0.299], &targets, reach), [0.3, 0.1 + 0.2], "onto the first slice's corner");
        assert_eq!(snap([0.002, 0.6], &targets, reach), [0.0, 0.6], "onto the left edge");
        assert_eq!(snap([0.45, 0.6], &targets, reach), [0.45, 0.6], "nothing near");
    }

    #[test]
    fn slices_move_scale_turn_align_and_share_a_warp_but_locked_ones_stay() {
        let mut screen = screen_with(&[rect(0.1, 0.1, 0.1, 0.2), rect(0.5, 0.3, 0.1, 0.2), rect(0.8, 0.2, 0.1, 0.2)]);
        align(&mut screen, &[0, 1, 2], Align::Top);
        assert!(screen.slices.iter().all(|s| (s.corners[0][1] - 0.1).abs() < 1e-6));
        align(&mut screen, &[0, 1, 2], Align::Distribute);
        let lefts: Vec<f32> = screen.slices.iter().map(|s| s.corners[0][0]).collect();
        assert!(((lefts[1] - lefts[0]) - (lefts[2] - lefts[1])).abs() < 1e-5, "even gaps: {lefts:?}");
        screen.slices[2].locked = true;
        let locked = screen.slices[2].corners;
        shift(&mut screen, &[0, 2], [0.1, 0.0]);
        assert_eq!(screen.slices[2].corners, locked);
        assert!((screen.slices[0].corners[0][0] - 0.2).abs() < 1e-6);
        scale(&mut screen, &[0], [0.2, 0.1], [2.0, 2.0]);
        assert!((screen.slices[0].corners[2][0] - 0.4).abs() < 1e-6);
        let before = screen.slices[1].corners;
        let [l, t, r, b] = bounds(std::iter::once(&screen.slices[1])).unwrap();
        rotate(&mut screen, &[1], [(l + r) / 2.0, (t + b) / 2.0], std::f32::consts::PI, 1.0);
        assert!((screen.slices[1].corners[0][0] - before[2][0]).abs() < 1e-5, "half a turn swaps opposite corners");
        let warp = copy_warp(&screen.slices[0]);
        paste_warp(&mut screen, &[1, 2], &warp);
        assert_eq!((screen.slices[1].corners, screen.slices[2].corners), (warp.0, locked));
    }

    #[test]
    fn groups_gather_slices_and_a_duplicate_sits_beside() {
        let mut screen = screen_with(&[rect(0.0, 0.0, 0.1, 0.1), rect(0.2, 0.0, 0.1, 0.1), rect(0.4, 0.0, 0.1, 0.1)]);
        assert_eq!(group(&mut screen, &[0, 2]).as_deref(), Some("Group 1"));
        assert_eq!(with_group(&screen, 2), vec![0, 2]);
        assert_eq!(with_group(&screen, 1), vec![1]);
        ungroup(&mut screen, &[0]);
        assert!(screen.slices.iter().all(|s| s.group.is_none()));
        assert_eq!(duplicate(&mut screen, 1), Some(2));
        assert_eq!((screen.slices.len(), screen.slices[2].name.as_str()), (4, "Slice copy"));
    }
}
