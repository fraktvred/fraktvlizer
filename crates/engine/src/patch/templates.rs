//! The built-in templates New patch offers: finished looks to play at once, and two starters (the camera, a shader).
//! In the engine so the render tests can draw each by name (`FRAKTVLIZER_NODE`).
//!
//! Most are the user's own Jam favourites as patches (`crates/engine/templates/*.json`, picked by the user from
//! renders of every favourite, 2026-12-02): the clip's generator and effects in order, its own colours baked into a
//! Shader node (a patch has no own colours), as a strip into the generator's
//! colour input or by brightness where a Colourise or Thermal was. The rest are built here.

use super::*;

const COLUMN: f32 = 176.0;
const ROW: f32 = 150.0;

/// A template being put together: values as stored (0..1), not in the units the sliders show.
struct Build(Patch);

impl Build {
    fn new(columns: usize) -> Build {
        Build(Patch { nodes: vec![Node::new(1, OUTPUT, [40.0 + columns as f32 * COLUMN, 120.0])], ..Patch::default() })
    }

    fn node(&mut self, kind: &str, (column, row): (usize, usize), values: &[(&str, f32)]) -> u32 {
        let id = self.0.add(kind, [40.0 + column as f32 * COLUMN, 40.0 + row as f32 * ROW]);
        for (name, value) in values {
            self.port(id, name).param.value = *value;
        }
        id
    }

    fn port(&mut self, id: u32, name: &str) -> &mut Port {
        let node = self.0.nodes.iter_mut().find(|node| node.id == id).expect("added");
        let params = node.params();
        let at = params.iter().position(|(param, _)| param == name).unwrap_or_else(|| panic!("{} has no {name}: {params:?}", node.kind));
        &mut node.ports[at]
    }

    /// Shows these values in Perform.
    fn shown(&mut self, id: u32, names: &[&str]) -> &mut Build {
        for name in names {
            self.port(id, name).exposed = true;
        }
        self
    }

    fn wire(&mut self, from: u32, to: u32, input: usize) -> &mut Build {
        self.0.connect(from, to, input);
        self
    }

    /// Each node into the next one's first input, the last into the output.
    fn chain(&mut self, ids: &[u32]) -> &mut Build {
        for pair in ids.windows(2) {
            self.0.connect(pair[0], pair[1], 0);
        }
        self.0.connect(*ids.last().expect("a chain"), 1, 0);
        self
    }

    fn set(&mut self, id: u32, name: &str, value: f32) -> &mut Build {
        self.port(id, name).param.value = value;
        self
    }

    fn code(&mut self, id: u32, code: &str) -> &mut Build {
        self.0.nodes.iter_mut().find(|node| node.id == id).expect("added").set_code(code.into());
        self
    }

    /// Stores the values as they are as snapshot A, lets `b` change them for B, starts at A with only the fader in
    /// Perform: moving it rewrites every stored value, so a slider beside it would be overwritten.
    fn snapshots(&mut self, b: impl FnOnce(&mut Build)) {
        self.0.store(false);
        b(self);
        self.0.store(true);
        self.0.go_to(0.0);
        if let Some(snapshots) = &mut self.0.snapshots {
            snapshots.blend.exposed = true;
        }
    }
}

/// A favourite saved as patch JSON, its ports brought in line with the nodes as they are now (a value added to a
/// generator since gets its default).
fn saved(json: &str) -> Patch {
    let mut patch: Patch = serde_json::from_str(json).expect("a template's JSON is a patch");
    patch.nodes.iter_mut().for_each(Node::sync);
    patch
}

/// The templates: name, a few words on the look for the tile (they must fit its one line), the patch.
/// Built once and lent out: New patch asks every frame, where parsing or copying them each time made the page lag.
pub fn templates() -> &'static [(&'static str, &'static str, Patch)] {
    static ALL: std::sync::LazyLock<Vec<(&'static str, &'static str, Patch)>> = std::sync::LazyLock::new(built);
    &ALL
}

fn built() -> Vec<(&'static str, &'static str, Patch)> {
    vec![
        ("Kick corridor", "Corridor seen through rings", kick_corridor()),
        ("Prism burst", "Laser star split into colour", saved(include_str!("../../templates/prism_burst.json"))),
        ("White rush", "Skewed corridor, zoom blur", saved(include_str!("../../templates/white_rush.json"))),
        ("Neon petals", "Green knot in a tunnel", saved(include_str!("../../templates/neon_petals.json"))),
        ("Rainbow loops", "Arcs in a moving rainbow", saved(include_str!("../../templates/rainbow_loops.json"))),
        ("Pentagon pop", "Checker turned to pentagons", saved(include_str!("../../templates/pentagon_pop.json"))),
        ("Sun in the web", "Cells mirrored round a sun", saved(include_str!("../../templates/sun_in_the_web.json"))),
        ("Ring dive", "Orange and cyan rings, diving", saved(include_str!("../../templates/ring_dive.json"))),
        ("Bulb grid", "Strudel in cube tiles", saved(include_str!("../../templates/bulb_grid.json"))),
        ("Halftone riot", "Glitch dots; fader to calm", halftone_riot()),
        ("Feedback cube", "4D cube trailing round a loop", feedback_cube()),
        ("Camera ghost", "Camera edges in cold blue", camera_ghost()),
        ("Shader starter", "Spiral rings in WGSL to edit", shader_starter()),
    ]
}

/// Mostly black: the corridor's edges show only inside rings running out from the middle, white with a cold edge.
fn kick_corridor() -> Patch {
    let mut b = Build::new(6);
    let corridor = b.node("Corridor", (0, 0), &[("Grid", 0.55), ("Kick", 0.8)]);
    let edges = b.node("Edges", (1, 0), &[("Thickness", 0.2), ("Gain", 0.35)]);
    let distance = b.node("Distance", (1, 1), &[]);
    let rings = b.node("Bands", (2, 1), &[("count", 0.2), ("speed", 0.7), ("width", 0.08), ("soft", 0.15)]);
    let mask = b.node("Mask", (3, 0), &[]);
    let ramp = b.node(RAMP_NODE, (4, 0), &[("hue_2", 0.553), ("saturation_2", 0.264), ("brightness_2", 0.961)]);
    let bloom = b.node("Bloom", (5, 0), &[("Amount", 0.4)]);
    b.chain(&[corridor, edges]).wire(edges, mask, 0).chain(&[distance, rings]).wire(rings, mask, 1).chain(&[mask, ramp, bloom]);
    b.shown(corridor, &["Kick"]).shown(rings, &["count"]).shown(ramp, &["hue_2"]);
    b.0
}

/// A: metaballs and a glitch screened together, pushed hard by noise into fine cyan dots (the look the user picked,
/// so it loads first). B: the metaballs alone, barely pushed, in big magenta dots.
fn halftone_riot() -> Patch {
    let mut b = Build::new(6);
    let blobs = b.node("Metaballs", (0, 0), &[]);
    let glitch = b.node("Glitch", (0, 1), &[("Amount", 0.8)]);
    let screen = b.node("Screen", (1, 0), &[]);
    let noise = b.node("Noise", (1, 1), &[]);
    let displace = b.node("Displace", (2, 0), &[("Amount", 0.5)]);
    let halftone = b.node("Halftone", (3, 0), &[("Size", 0.3), ("Colour", 0.0)]);
    let ramp = b.node(RAMP_NODE, (4, 0), &[("hue_2", 0.5), ("saturation_2", 1.0), ("brightness_2", 0.75)]);
    b.wire(blobs, screen, 0).wire(glitch, screen, 1).wire(noise, displace, 1).chain(&[screen, displace, halftone, ramp]);
    b.snapshots(|b| {
        b.set(halftone, "Size", 0.95).set(glitch, "Amount", 0.0).set(displace, "Amount", 0.15);
        b.set(ramp, "hue_2", 0.883).set(ramp, "saturation_2", 0.975).set(ramp, "brightness_2", 0.864);
    });
    b.0
}

/// A tesseract's lines in one colour with a loop behind them: each frame the last one comes back a little larger,
/// turned and further round the colour wheel. In a tile, where a loop is open, the glowing cube alone.
fn feedback_cube() -> Patch {
    let mut b = Build::new(5);
    let cube = b.node("Wireframe", (0, 0), &[("Size", 0.4), ("Width", 0.2)]);
    let ramp = b.node(RAMP_NODE, (1, 0), &[("hue_2", 0.52), ("saturation_2", 0.8), ("brightness_2", 1.0)]);
    let lighten = b.node("Lighten", (2, 0), &[]);
    let last = b.node(LAST_FRAME_NODE, (3, 1), &[("fade", 0.22)]);
    let grow = b.node("Transform", (2, 1), &[("zoom", 0.506), ("rotate", 0.003)]);
    let hue = b.node("Hue", (1, 1), &[("Shift", 0.006)]);
    let bloom = b.node("Bloom", (4, 0), &[("Amount", 0.4)]);
    b.chain(&[cube, ramp, lighten, bloom]).wire(lighten, last, 0).wire(last, grow, 0).wire(grow, hue, 0).wire(hue, lighten, 1);
    b.shown(cube, &["Shape"]).shown(last, &["fade"]).shown(grow, &["zoom", "rotate"]).shown(hue, &["Shift"]);
    b.0
}

/// The camera's edges, trailing, in one cold blue to white, keyed over a quiet grid of small dots; without a camera
/// the dots play alone, so the template never loads black. Kept to one colour on purpose: over a busy favourite
/// (neon shapes) the user found it "too crazy".
fn camera_ghost() -> Patch {
    let mut b = Build::new(5);
    let dots = b.node("Dot grid", (2, 0), &[("Size", 0.15), ("Kick", 0.3)]);
    let camera = b.node(CAMERA_NODE, (0, 1), &[]);
    let edges = b.node("Edges", (1, 1), &[("Gain", 0.5)]);
    let trails = b.node("Trails", (2, 1), &[("Length", 0.6)]);
    let key = b.node("Luma key", (3, 0), &[("threshold", 0.15)]);
    let ramp = b.node(RAMP_NODE, (4, 0), &[("hue_2", 0.599), ("saturation_2", 0.262), ("brightness_2", 0.987)]);
    let bloom = b.node("Bloom", (5, 0), &[("Amount", 0.4)]);
    b.chain(&[camera, edges, trails]).wire(dots, key, 0).wire(trails, key, 1).chain(&[key, ramp, bloom]);
    b.shown(key, &["threshold"]).shown(trails, &["Length"]).shown(ramp, &["hue_2"]);
    b.0
}

const STARTER: &str = "uniform rings: f32 = 0.4;
uniform arms: f32 = 0.4;
uniform colour: f32 = 0.6;
// rings round the middle, turned into a spiral of Arms, thinning out on each beat
fn node(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = length(p);
    let a = atan2(p.y, p.x);
    let kick = pow(1.0 - fract(u.beat), 4.0);
    let s = sin(r * (8.0 + 40.0 * rings) - u.time * 2.0 + a * floor(arms * 8.0));
    let line = smoothstep(0.8 - 0.5 * kick, 1.0, s) * smoothstep(0.8, 0.05, r);
    return mix(vec3f(line), line * vivid(r * 0.6 + u.beat * 0.0625), colour);
}";

fn shader_starter() -> Patch {
    let mut b = Build::new(2);
    let shader = b.node(SHADER, (0, 0), &[]);
    let bloom = b.node("Bloom", (1, 0), &[("Amount", 0.4)]);
    b.code(shader, STARTER).chain(&[shader, bloom]).shown(shader, &["rings", "arms", "colour"]);
    b.0
}
