//! Five generators rebuilt from the field kit (G3), as proof the kit is enough (test fixtures; New patch's templates are `templates`):
//! each a chain of kit nodes that reads every input once, so it compiles to one shader without passes.

use super::*;

/// Where the next node goes: a column per step from the left, a row per branch.
const COLUMN: f32 = 176.0;
const ROW: f32 = 150.0;

/// A patch being put together: nodes by kind, values in the units their sliders show.
struct Build(Patch);

impl Build {
    fn new(columns: usize) -> Build {
        Build(Patch { nodes: vec![Node::new(1, OUTPUT, [40.0 + columns as f32 * COLUMN, 120.0])], ..Patch::default() })
    }

    /// A `kind` node at (`column`, `row`) with the named values set in the units the node shows.
    fn node(&mut self, kind: &str, (column, row): (usize, usize), values: &[(&str, f32)]) -> u32 {
        let id = self.0.add(kind, [40.0 + column as f32 * COLUMN, 40.0 + row as f32 * ROW]);
        let node = self.0.nodes.iter_mut().find(|node| node.id == id).expect("just added");
        let (params, readings) = (node.params(), node.readings());
        for (name, units) in values {
            let at = params.iter().position(|(param, _)| param == name).unwrap_or_else(|| panic!("{kind} has no {name}"));
            node.ports[at].param.value = readings[at].from_units(*units).unwrap_or_else(|| panic!("{kind}'s {name} can't be {units}"));
        }
        id
    }

    fn wire(&mut self, from: u32, to: u32, input: usize) -> &mut Build {
        self.0.connect(from, to, input);
        self
    }
}

/// The rebuilt generators: name, the chain as New patch's tile names it, the patch.
pub fn kit_examples() -> Vec<(&'static str, &'static str, Patch)> {
    vec![
        ("Rings from fields", "Distance → Bands", rings()),
        ("Spiral from fields", "Angle → Bands", spiral()),
        ("Checker from fields", "Linear → Bands × 2 → Difference", checker()),
        ("Moire from fields", "Distance → Bands × 2 → Difference", moire()),
        ("Plasma from fields", "Linear, Distance → Bands → Mix → Ramp", plasma()),
    ]
}

fn rings() -> Patch {
    let mut b = Build::new(2);
    let distance = b.node("Distance", (0, 0), &[]);
    let bands = b.node(BANDS_NODE, (1, 0), &[("count", 6.0), ("speed", 1.0), ("width", 0.15), ("soft", 0.12)]);
    b.wire(distance, bands, 0).wire(bands, 1, 0);
    b.0
}

fn spiral() -> Patch {
    let mut b = Build::new(2);
    let angle = b.node("Angle", (0, 0), &[("twist", 0.3), ("spin", 0.4)]);
    let bands = b.node(BANDS_NODE, (1, 0), &[("count", 5.0), ("soft", 0.15)]);
    b.wire(angle, bands, 0).wire(bands, 1, 0);
    b.0
}

/// Two hard stripe patterns, across and down, whose difference is a checkerboard (one or the other white). A band's
/// Count is pairs of stripes: 4 across and 3 down are Checker's 8 by 6 squares.
fn checker() -> Patch {
    let mut b = Build::new(3);
    let across = b.node("Linear", (0, 0), &[]);
    let down = b.node("Linear", (0, 1), &[("angle", 90.0)]);
    let columns = b.node(BANDS_NODE, (1, 0), &[("count", 4.0), ("soft", 0.0)]);
    let rows = b.node(BANDS_NODE, (1, 1), &[("count", 3.0), ("soft", 0.0)]);
    let both = b.node("Difference", (2, 0), &[]);
    b.wire(across, columns, 0).wire(down, rows, 0).wire(columns, both, 0).wire(rows, both, 1).wire(both, 1, 0);
    b.0
}

/// Two ring patterns whose centres drift opposite ways; where one is white and the other not shows white.
fn moire() -> Patch {
    let mut b = Build::new(3);
    let one = b.node("Distance", (0, 0), &[("drift", 0.6)]);
    let other = b.node("Distance", (0, 1), &[("drift", -0.6)]);
    let rings = [(1, 0), (1, 1)].map(|at| b.node(BANDS_NODE, at, &[("count", 22.0), ("soft", 0.0)]));
    let both = b.node("Difference", (2, 0), &[]);
    b.wire(one, rings[0], 0).wire(other, rings[1], 0).wire(rings[0], both, 0).wire(rings[1], both, 1).wire(both, 1, 0);
    b.0
}

/// Three smooth waves moving different ways, mixed, then coloured by a Ramp round the wheel.
fn plasma() -> Patch {
    let mut b = Build::new(5);
    let across = b.node("Linear", (0, 0), &[]);
    let slant = b.node("Linear", (0, 1), &[("angle", 60.0)]);
    let round = b.node("Distance", (0, 2), &[("x", 0.8), ("y", 0.7), ("drift", 0.5)]);
    let wave = |b: &mut Build, row: usize, count: f32, speed: f32| {
        b.node(BANDS_NODE, (1, row), &[("count", count), ("speed", speed), ("soft", 1.0)])
    };
    let waves = [wave(&mut b, 0, 2.0, 0.15), wave(&mut b, 1, 3.0, -0.1), wave(&mut b, 2, 3.0, 0.2)];
    let first = b.node("Mix", (2, 0), &[]);
    let second = b.node("Mix", (3, 0), &[("amount", 0.33)]);
    // four stops, evenly spaced (Stops 4 is 2/6 of its 2..8)
    let values = [
        ("stops", 2.0 / 6.0),
        ("position_1", 0.0),
        ("hue_1", 0.0),
        ("saturation_1", 0.75),
        ("brightness_1", 1.0),
        ("position_2", 1.0 / 3.0),
        ("hue_2", 0.25),
        ("saturation_2", 0.928),
        ("brightness_2", 0.933),
        ("position_3", 2.0 / 3.0),
        ("hue_3", 0.553),
        ("saturation_3", 0.972),
        ("brightness_3", 0.872),
        ("position_4", 1.0),
        ("hue_4", 0.797),
        ("saturation_4", 0.987),
        ("brightness_4", 0.835),
    ];
    let ramp = b.node(RAMP_NODE, (4, 0), &values);
    b.wire(across, waves[0], 0).wire(slant, waves[1], 0).wire(round, waves[2], 0);
    b.wire(waves[0], first, 0).wire(waves[1], first, 1).wire(first, second, 0).wire(waves[2], second, 1);
    b.wire(second, ramp, 0).wire(ramp, 1, 0);
    b.0
}
