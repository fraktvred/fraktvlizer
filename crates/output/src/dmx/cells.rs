//! Where on the composition each light's cells take their colour: one `Cell` per pixel of a bar or
//! panel, one per par, in fixture order.
use super::*;
use crate::{Feature, Fixture, FixtureDef, Grid, LightKind, Mode, Sample, Take};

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
        if let Some((definition, mode)) = rig.mode_of(fixture) {
            fixture_cells(fixture, definition, cell_count(mode), &mut cells);
        }
    }
    cells
}

/// The columns × rows a light's `count` cells sit in. The definition's grid where its pixels hold
/// them (a mode with fewer pixels, or one, falls back); a bar's in a row; any other light's (the
/// Lightboks' four palette colours) as square as the count allows, row by row from the top left.
fn layout(definition: &FixtureDef, count: usize) -> Grid {
    match definition.grid {
        Some(grid) if count > 1 && count <= grid.pixels() => grid,
        _ if definition.kind == LightKind::PixelBar || count < 2 => Grid::plain(count as u16, 1),
        _ => {
            let columns = (count as f32).sqrt().ceil() as usize;
            Grid::plain(columns as u16, count.div_ceil(columns) as u16)
        }
    }
}

/// A light's cells by its sample. A line puts the columns along it, each column's rows sharing its
/// spot. An area or a point's box is split into the layout, except a bar's: along an area's longer
/// side, and one spot on a point.
fn fixture_cells(fixture: &Fixture, definition: &FixtureDef, count: usize, cells: &mut Vec<Cell>) {
    let take = fixture.take;
    let grid = layout(definition, count);
    let bar = definition.kind == LightKind::PixelBar;
    let mut split = |[x, y, w, h]: [f32; 4], columns_down: bool| {
        let (columns, rows) = (grid.columns.max(1) as f32, grid.rows.max(1) as f32);
        for n in 0..count {
            let (column, row) = grid.place(n);
            let (column, row) = (column as f32, row as f32);
            let rect = if columns_down {
                // a bar standing up: its row of pixels runs top to bottom
                [x + row * w / rows, y + column * h / columns, w / rows, h / columns]
            } else {
                [x + column * w / columns, y + row * h / rows, w / columns, h / rows]
            };
            cells.push(Cell { rect, take });
        }
    };
    match fixture.sample {
        Sample::Point([x, y]) => {
            let side = fixture.spread * POINT_BOX;
            let rect = [x - side / 2.0, y - side / 2.0, side, side];
            if bar {
                cells.extend(std::iter::repeat_n(Cell { rect, take }, count));
            } else {
                split(rect, false);
            }
        }
        // shortcut: the longer side in composition fractions, not pixels, so a near-square box on a wide
        // composition can stand a bar the wrong way; pass the composition's aspect in if that bites
        Sample::Area(rect) => split(rect, bar && rect[3] > rect[2]),
        Sample::Line { from, to } => {
            // a light with no grid of its own (the Lightboks) runs all its cells along the line
            let along = if definition.grid.is_some() || bar { grid } else { Grid::plain(count as u16, 1) };
            let columns = along.columns.max(1) as usize;
            let length = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
            let side = length / columns as f32 * fixture.spread;
            for n in 0..count {
                let t = (along.place(n).0 as f32 + 0.5) / columns as f32;
                let (x, y) = (from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t);
                cells.push(Cell { rect: [x - side / 2.0, y - side / 2.0, side, side], take });
            }
        }
    }
}
