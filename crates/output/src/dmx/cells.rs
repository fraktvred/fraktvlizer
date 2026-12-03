//! Where on the composition each light's cells take their colour: one `Cell` per pixel of a bar,
//! one per par, in fixture order.
use super::*;
use crate::{Feature, Fixture, Mode, Sample, Take};

/// One sampled spot: x, y, width, height in fractions of the composition, and how its picture
/// becomes one colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub rect: [f32; 4],
    pub take: Take,
}

/// How big a point's box is at Spread 1, as a fraction of the composition.
const POINT_BOX: f32 = 0.1;

/// Cells a mode has: one per pixel its colour channels name, at least one.
pub(crate) fn cell_count(mode: &Mode) -> usize {
    let colour = |f: &Feature| matches!(f, Feature::Red | Feature::Green | Feature::Blue | Feature::White | Feature::Dimmer);
    mode.channels.iter().filter(|c| colour(&c.feature)).map(|c| c.cell as usize + 1).max().unwrap_or(1)
}

/// Every light's cells, in fixture order; a light whose definition is missing has none.
pub fn cells(rig: &Rig) -> Vec<Cell> {
    let mut cells = Vec::new();
    for fixture in &rig.fixtures {
        if let Some((_, mode)) = rig.mode_of(fixture) {
            fixture_cells(fixture, cell_count(mode), &mut cells);
        }
    }
    cells
}

fn fixture_cells(fixture: &Fixture, count: usize, cells: &mut Vec<Cell>) {
    let take = fixture.take;
    let spread = fixture.spread;
    match fixture.sample {
        Sample::Point([x, y]) => {
            let side = spread * POINT_BOX;
            let cell = Cell { rect: [x - side / 2.0, y - side / 2.0, side, side], take };
            cells.extend(std::iter::repeat_n(cell, count));
        }
        Sample::Area(rect) => cells.extend(std::iter::repeat_n(Cell { rect, take }, count)),
        Sample::Line { from, to } => {
            let length = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
            let side = length / count as f32 * spread;
            for i in 0..count {
                let t = (i as f32 + 0.5) / count as f32;
                let (x, y) = (from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t);
                cells.push(Cell { rect: [x - side / 2.0, y - side / 2.0, side, side], take });
            }
        }
    }
}
