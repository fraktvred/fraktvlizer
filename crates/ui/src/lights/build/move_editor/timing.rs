//! An Own move's points in time: where each key sits in the loop, a key dragged along the timeline, and a
//! point added at the playhead. Pure, so the rules are tested without a window.
use super::*;

/// Where each point's key sits in the loop, in beats: the holds and glides before it added up.
pub(super) fn starts(points: &[MovePoint]) -> Vec<f32> {
    let mut t = 0.0;
    points
        .iter()
        .map(|p| {
            let at = t;
            t += p.hold_beats + p.glide_beats;
            at
        })
        .collect()
}

/// Point `j`'s key moved to `to` beats, snapped to `snap` beats (0: no snap), every other key left where it
/// is: the glide into it grows or shrinks by as much as its own glide shrinks or grows, its hold stays. The
/// first key starts the loop and stays.
pub(super) fn key_moved(points: &[MovePoint], j: usize, to: f32, snap: f32) -> Vec<MovePoint> {
    let mut out = points.to_vec();
    if j == 0 || j >= points.len() {
        return out;
    }
    let at = starts(points);
    let earliest = at[j - 1] + points[j - 1].hold_beats;
    let latest = at[j] + points[j].glide_beats;
    let snapped = if snap > 0.0 { (to / snap).round() * snap } else { to };
    let by = snapped.clamp(earliest, latest) - at[j];
    out[j - 1].glide_beats = (out[j - 1].glide_beats + by).max(0.0);
    out[j].glide_beats = (out[j].glide_beats - by).max(0.0);
    out
}

/// A point aimed at `preset` put in at `t` beats into the loop, the loop as long as before: after the point
/// whose hold or glide `t` falls in. In a glide, the glide ends there and the new point glides on to the
/// next; in a hold, the hold is cut there and the new point holds the rest. Returns the points and where the
/// new one is.
pub(super) fn point_added_at(points: &[MovePoint], t: f32, preset: u32) -> (Vec<MovePoint>, usize) {
    let fresh = MovePoint { preset, hold_beats: 1.0, glide_beats: 1.0, way_round: output::WayRound::Shortest };
    if points.is_empty() {
        return (vec![fresh], 0);
    }
    let at = starts(points);
    let j = (0..points.len()).rev().find(|j| at[*j] <= t).unwrap_or(0);
    let (start, hold, glide) = (at[j], points[j].hold_beats, points[j].glide_beats);
    let held_until = start + hold;
    let end = held_until + glide;
    let t = t.clamp(start, end);
    let mut out = points.to_vec();
    let new = if t >= held_until {
        out[j].glide_beats = t - held_until;
        MovePoint { hold_beats: 0.0, glide_beats: end - t, ..fresh }
    } else {
        (out[j].hold_beats, out[j].glide_beats) = (t - start, 0.0);
        MovePoint { hold_beats: held_until - t, glide_beats: glide, ..fresh }
    };
    out.insert(j + 1, new);
    (out, j + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(preset: u32, hold: f32, glide: f32) -> MovePoint {
        MovePoint { preset, hold_beats: hold, glide_beats: glide, way_round: output::WayRound::Shortest }
    }

    #[test]
    fn keys_start_where_the_holds_and_glides_before_them_end() {
        assert_eq!(starts(&[point(1, 1.0, 1.0), point(2, 0.5, 2.0), point(3, 1.0, 1.0)]), [0.0, 2.0, 4.5]);
    }

    #[test]
    fn a_dragged_key_snaps_and_leaves_the_others_where_they_are() {
        let points = [point(1, 1.0, 1.0), point(2, 1.0, 1.0), point(3, 1.0, 1.0)];
        // key 2 from beat 2 towards 2.6 snaps to 3 on a beat grid
        let moved = key_moved(&points, 1, 2.6, 1.0);
        assert_eq!(starts(&moved), [0.0, 3.0, 4.0]);
        assert_eq!((moved[0].glide_beats, moved[1].glide_beats, moved[1].hold_beats), (2.0, 0.0, 1.0));
        // never before the hold before it ends, never past its own glide; the loop keeps its length
        assert_eq!(starts(&key_moved(&points, 1, -5.0, 0.0)), [0.0, 1.0, 4.0]);
        assert_eq!(starts(&key_moved(&points, 1, 9.0, 0.0)), [0.0, 3.0, 4.0]);
        assert_eq!(key_moved(&points, 0, 1.5, 0.0), points.to_vec(), "the first key stays");
    }

    #[test]
    fn a_point_at_the_playhead_splits_a_glide_or_a_hold_and_keeps_the_length() {
        let points = [point(1, 1.0, 2.0), point(2, 1.0, 1.0)];
        let length = |p: &[MovePoint]| p.iter().map(|p| p.hold_beats + p.glide_beats).sum::<f32>();
        // in the first glide (beats 1 to 3)
        let (added, at) = point_added_at(&points, 2.0, 9);
        assert_eq!((at, added[1].preset), (1, 9));
        assert_eq!(starts(&added), [0.0, 2.0, 3.0]);
        assert_eq!((added[0].glide_beats, added[1].hold_beats, added[1].glide_beats), (1.0, 0.0, 1.0));
        // in the second hold (beats 3 to 4)
        let (added, at) = point_added_at(&points, 3.5, 9);
        assert_eq!(at, 2);
        assert_eq!(starts(&added), [0.0, 3.0, 3.5]);
        assert_eq!((added[1].hold_beats, added[1].glide_beats, added[2].hold_beats, added[2].glide_beats), (0.5, 0.0, 0.5, 1.0));
        assert!([&added].iter().all(|p| length(p) == length(&points)));
        assert_eq!(point_added_at(&[], 3.0, 9).0.len(), 1);
    }
}
