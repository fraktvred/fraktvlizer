//! The output setup: which screens there are and how the composition is cut
//! into slices, warped, blended and masked on each. Plain data with its
//! geometry, no GPU types: the UI edits it, `Mapper` draws it. Saved in its
//! own file, apart from the show, so a venue's mapping serves any show.
//!
//! All positions are fractions: of the composition for a slice's input, of
//! the screen (0,0 top left to 1,1 bottom right) for everything placed on it.
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The one copy of the setup, as an immutable snapshot like `engine::SharedShow`: the UI puts a
/// new one in when it changed something, the render thread takes the pointer once per frame, the
/// window loop reads which display each screen wants.
pub type SharedSetup = Arc<Mutex<Arc<Setup>>>;

/// Most points a mask can have: the mask shader holds them in a fixed array.
pub const MASK_POINTS: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Setup {
    /// One output window each, in this order. Never empty.
    pub screens: Vec<Screen>,
    /// Slices show an alignment grid instead of the composition. Not saved,
    /// like `identify`: a loaded setup must show the show.
    #[serde(skip)]
    pub test_pattern: bool,
    /// Every screen shows its number.
    #[serde(skip)]
    pub identify: bool,
    /// Locked for the gig: no slice, mask or screen can be moved or changed until it is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_mode: bool,
    /// The DMX lights; left out of the file when there are none, so setups without lights stay as
    /// they were. Out of the Agent's schema: it made the schema too long for a Windows command line
    /// (36538 of 31000 characters, 2026-11-21), so the Agent reads the rig but never writes it.
    #[serde(default, skip_serializing_if = "crate::Rig::is_empty")]
    #[schemars(skip)]
    pub rig: crate::Rig,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Screen {
    pub name: String,
    /// Index of the display it fills, in the order the system lists them.
    /// None, or a display that is not connected, leaves it a window.
    pub display: Option<usize>,
    /// The name of that display when it was picked: the order changes when a display is plugged in
    /// again or the app restarts, so a display of this name wins over the index (`display_in`).
    /// Out of the Agent's schema (it is near its size limit); `agent::changes` keeps it while the
    /// display stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub display_name: Option<String>,
    /// Sent nowhere (Send to › None): its window is hidden and nothing is drawn for it. The
    /// window is kept, not closed, because window *i* shows screen *i*.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Drawn in this order, later ones on top.
    pub slices: Vec<Slice>,
    #[serde(default)]
    pub masks: Vec<Mask>,
    /// A photo taken from the projector's place, drawn behind this screen in the editor only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// How strongly the photo shows, 0..1.
    #[serde(default = "photo_strength")]
    pub photo_strength: f32,
    /// Output processing. Drawn with 4× multisampling, which smooths the stepped edges of warped
    /// and turned slices (four times the memory of the window for its drawing, little GPU time).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub antialias: bool,
    /// How the picture is scaled onto the screen.
    #[serde(default, skip_serializing_if = "Scaling::is_smooth")]
    pub scaling: Scaling,
    /// Noise of one step of the screen's bits before the picture is cut to them, so dark
    /// gradients show no bands. Nothing on an HDR (float) window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dither: bool,
    /// As a window, kept above every other window (a display it fills is on top already).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_top: bool,
    /// A screen that is no window: mapped the same way into a picture of its own size, which goes
    /// to another program (NDI, Syphon, Spout; `send.rs`) under the screen's name. Its window is
    /// kept hidden, since window *i* shows screen *i*. Out of the Agent's schema (near its limit);
    /// `agent::changes` keeps it for a screen that stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub send: Option<crate::SendTo>,
}

/// How a slice's picture is read when it is scaled onto the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Scaling {
    /// Blended between texels; scaled down, a screen pixel averages every texel it covers, so a
    /// composition larger than its slice is drawn antialiased instead of crawling.
    #[default]
    Smooth,
    /// The nearest texel, unblended: for LED walls and pixel-exact mapping.
    Sharp,
}

impl Scaling {
    pub const ALL: [Scaling; 2] = [Scaling::Smooth, Scaling::Sharp];

    pub fn is_smooth(&self) -> bool {
        *self == Scaling::Smooth
    }

    pub fn name(self) -> &'static str {
        match self {
            Scaling::Smooth => "Smooth",
            Scaling::Sharp => "Sharp",
        }
    }
}

fn photo_strength() -> f32 {
    0.6
}

/// A region of the composition placed on a screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Slice {
    pub name: String,
    /// Input selection: x, y, width, height of the composition.
    pub input: [f32; 4],
    /// Where its corners land on the screen: top left, top right, bottom
    /// right, bottom left. Any four points give a perspective warp.
    pub corners: [[f32; 2]; 4],
    /// Bends the slice further, on top of the perspective warp.
    pub mesh: Mesh,
    /// Edge blend: width of the fade to black at the left, top, right and
    /// bottom edge, as a fraction of the slice. 0 is no fade.
    pub blend: [f32; 4],
    /// Gamma of the projector the edge blend compensates for.
    pub gamma: f32,
    /// Colour correction; 1 leaves the picture as it is.
    pub brightness: f32,
    pub contrast: f32,
    pub gain: [f32; 3],
    /// Quarter turns clockwise of the input, then whether it is mirrored across and down: for a
    /// projector hung upside down or a rear projection.
    pub rotate: u8,
    pub flip: [bool; 2],
    /// Its label colour in the editor and while editing on the output (an index into the editor's
    /// palette); None takes one by its place in the list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
    /// The slice group it belongs to, by name; slices of a group are moved, hidden and locked together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Cannot be moved or reshaped in the editor.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Not drawn on the output.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Its outline within its own (s, t) space: the whole quad, an ellipse or a polygon.
    #[serde(skip_serializing_if = "crate::Shape::is_quad")]
    pub shape: crate::Shape,
    /// What it shows: the composition, or one layer or group of the show on its own.
    #[serde(skip_serializing_if = "SliceSource::is_composition")]
    pub source: SliceSource,
}

/// The picture a slice cuts its input from. Layers and groups are named by position, as mappings
/// name them, so a setup fits any show built the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum SliceSource {
    #[default]
    Composition,
    Layer(usize),
    Group(usize),
}

impl SliceSource {
    pub fn is_composition(&self) -> bool {
        *self == SliceSource::Composition
    }

    /// The engine's part this source shows; None for the whole composition.
    pub fn part(&self) -> Option<engine::Part> {
        match *self {
            SliceSource::Composition => None,
            SliceSource::Layer(layer) => Some(engine::Part::Layer(layer)),
            SliceSource::Group(group) => Some(engine::Part::Group(group)),
        }
    }
}

/// A grid of control points over a slice, each moved by an offset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Mesh {
    /// Cells across and down; 1 by 1 is no mesh.
    pub columns: usize,
    pub rows: usize,
    /// Offset of each control point on the screen, row by row, `columns + 1`
    /// per row. Missing ones count as zero.
    pub offsets: Vec<[f32; 2]>,
}

/// A shape on a screen that is drawn black.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Mask {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The outline, 3 to `MASK_POINTS` points.
    pub points: Vec<[f32; 2]>,
    /// Width of the soft edge, as a fraction of the screen's height.
    pub feather: f32,
    /// Black outside the shape instead of inside.
    pub invert: bool,
    /// The points the outline bends smoothly through, by index; the rest are corners.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curved: Vec<usize>,
}

impl Default for Setup {
    /// One windowed screen showing the whole composition.
    fn default() -> Setup {
        Setup { screens: vec![Screen::new("Screen 1")], test_pattern: false, identify: false, show_mode: false, rig: crate::Rig::default() }
    }
}

impl Screen {
    pub fn new(name: &str) -> Screen {
        Screen {
            name: name.into(),
            display: None,
            display_name: None,
            off: false,
            slices: vec![Slice::default()],
            masks: Vec::new(),
            photo: None,
            photo_strength: photo_strength(),
            antialias: true,
            scaling: Scaling::Smooth,
            dither: true,
            on_top: false,
            send: None,
        }
    }

    /// Whether its window stays hidden: sent nowhere, or sent to another program.
    pub fn windowless(&self) -> bool {
        self.off || self.send.is_some()
    }

    /// The display it fills among the connected ones (`names`, in the system's order, as
    /// `Output::display_names`): the one of its `display_name`, else the one at `display` (a setup
    /// from another venue, or from before names were kept); None leaves it a window.
    pub fn display_in(&self, names: &[String]) -> Option<usize> {
        let display = self.display?;
        let named = |index: &usize| self.display_name.as_ref().is_some_and(|name| names.get(*index) == Some(name));
        if named(&display) {
            return Some(display);
        }
        (0..names.len()).find(named).or((display < names.len()).then_some(display))
    }

    /// Send it to display `display` of `names` (None: a window), keeping that display's name.
    pub fn send_to(&mut self, display: Option<usize>, names: &[String]) {
        self.display = display;
        self.display_name = display.and_then(|display| names.get(display)).filter(|name| !name.is_empty()).cloned();
        self.send = None;
    }

    /// Send its picture to another program (`SEND_KINDS`) instead of a window: at the size it had
    /// if it sent already, else at `size` (the composition's).
    pub fn send_out(&mut self, kind: &str, size: (u32, u32)) {
        let size = self.send.as_ref().map_or(size, crate::SendTo::size);
        self.send = Some(crate::SendTo::new(kind, size));
        (self.off, self.display, self.display_name) = (false, None, None);
    }
}

impl Default for Slice {
    /// The whole composition on the whole screen.
    fn default() -> Slice {
        Slice {
            name: "Slice".into(),
            input: [0.0, 0.0, 1.0, 1.0],
            corners: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            mesh: Mesh::default(),
            blend: [0.0; 4],
            gamma: 2.2,
            brightness: 1.0,
            contrast: 1.0,
            gain: [1.0; 3],
            rotate: 0,
            flip: [false; 2],
            colour: None,
            group: None,
            locked: false,
            hidden: false,
            shape: crate::Shape::Quad,
            source: SliceSource::Composition,
        }
    }
}

impl Default for Mesh {
    fn default() -> Mesh {
        Mesh { columns: 1, rows: 1, offsets: Vec::new() }
    }
}

impl Default for Mask {
    /// A square in the middle of the screen.
    fn default() -> Mask {
        Mask {
            name: String::new(),
            points: vec![[0.4, 0.4], [0.6, 0.4], [0.6, 0.6], [0.4, 0.6]],
            feather: 0.02,
            invert: false,
            curved: Vec::new(),
        }
    }
}

impl Mesh {
    fn index(&self, column: usize, row: usize) -> usize {
        row * (self.columns + 1) + column
    }

    pub fn point(&self, column: usize, row: usize) -> [f32; 2] {
        self.offsets.get(self.index(column, row)).copied().unwrap_or_default()
    }

    /// Every control point back to where the perspective warp puts it; the grid size stays.
    pub fn flatten(&mut self) {
        self.offsets.clear();
    }

    /// The offset of one control point, to move it.
    pub fn point_mut(&mut self, column: usize, row: usize) -> &mut [f32; 2] {
        self.offsets.resize((self.columns + 1) * (self.rows + 1), [0.0; 2]);
        let index = self.index(column, row);
        &mut self.offsets[index]
    }

    /// The offset at `(s, t)` of the slice, 0..1 across and down: a Catmull-Rom spline through the
    /// control points, so a bend is smooth through every point (user, 2026-11-11: always smooth).
    pub fn at(&self, s: f32, t: f32) -> [f32; 2] {
        let (columns, rows) = (self.columns.max(1), self.rows.max(1));
        let (x, y) = (s * columns as f32, t * rows as f32);
        let (column, row) = ((x as usize).min(columns - 1), (y as usize).min(rows - 1));
        let (fx, fy) = (x - column as f32, y - row as f32);
        // past the edge the end point repeats, so the curve ends flat
        let at = |c: isize, r: isize| self.point(c.clamp(0, columns as isize) as usize, r.clamp(0, rows as isize) as usize);
        let spline = |p: [[f32; 2]; 4], f: f32| {
            [0, 1].map(|i| {
                let (a, b, c, d) = (p[0][i], p[1][i], p[2][i], p[3][i]);
                0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f * f * f)
            })
        };
        let (column, row) = (column as isize, row as isize);
        let across = |r: isize| spline([at(column - 1, r), at(column, r), at(column + 1, r), at(column + 2, r)], fx);
        spline([across(row - 1), across(row), across(row + 1), across(row + 2)], fy)
    }

    /// Change the grid, keeping the bend it already has as well as the new grid can hold it.
    pub fn resize(&mut self, columns: usize, rows: usize) {
        let (columns, rows) = (columns.max(1), rows.max(1));
        let offsets = (0..=rows)
            .flat_map(|row| (0..=columns).map(move |column| (column as f32 / columns as f32, row as f32 / rows as f32)))
            .map(|(s, t)| self.at(s, t))
            .collect();
        *self = Mesh { columns, rows, offsets };
    }
}

impl Slice {
    /// Corners for the largest rect of its input's shape (`composition`'s pixels, after its quarter
    /// turns) centred on a screen of `screen` pixels, so the picture keeps its shape: bars, never a stretch.
    pub fn fitted_corners(&self, composition: (u32, u32), screen: [f32; 2]) -> [[f32; 2]; 4] {
        let [_, _, w, h] = self.input;
        let mut aspect = composition.0.max(1) as f32 * w.max(1e-3) / (composition.1.max(1) as f32 * h.max(1e-3));
        if self.rotate % 2 == 1 {
            aspect = 1.0 / aspect;
        }
        let screen_aspect = screen[0].max(1.0) / screen[1].max(1.0);
        let (fw, fh) = if aspect < screen_aspect { (aspect / screen_aspect, 1.0) } else { (1.0, screen_aspect / aspect) };
        let (l, t) = ((1.0 - fw) / 2.0, (1.0 - fh) / 2.0);
        [[l, t], [l + fw, t], [l + fw, t + fh], [l, t + fh]]
    }

    /// Where the point `(s, t)` of the slice (0..1 across and down) lands on the screen.
    pub fn place(&self, s: f32, t: f32) -> [f32; 2] {
        let [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = self.corners;
        // unit square to quadrilateral (Heckbert 1989); g and h are zero for a parallelogram
        let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
        let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let den = dx1 * dy2 - dx2 * dy1;
        let [ox, oy] = self.mesh.at(s, t);
        let (g, h) = if den.abs() < 1e-9 { (0.0, 0.0) } else { ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den) };
        // w is linear in (s, t), so it is positive over the slice when it is at the four corners.
        // It is not for corners on one line or a concave quad, which no perspective can make: points
        // inside went off to infinity and took the editor's view with them (user, 2026-11-14), so
        // those blend the corners instead
        if den.abs() < 1e-9 || [g, h, g + h].iter().any(|w| 1.0 + w <= 1e-6) {
            let blend = |i: usize| {
                let c = &self.corners;
                c[0][i] * (1.0 - s) * (1.0 - t) + c[1][i] * s * (1.0 - t) + c[2][i] * s * t + c[3][i] * (1.0 - s) * t
            };
            return [blend(0) + ox, blend(1) + oy];
        }
        let w = g * s + h * t + 1.0;
        [((x1 - x0 + g * x1) * s + (x3 - x0 + h * x3) * t + x0) / w + ox, ((y1 - y0 + g * y1) * s + (y3 - y0 + h * y3) * t + y0) / w + oy]
    }

    /// The point of the input shown at `(s, t)` of the slice, after its flips and quarter turns.
    pub fn turned(&self, s: f32, t: f32) -> [f32; 2] {
        let (s, t) = (if self.flip[0] { 1.0 - s } else { s }, if self.flip[1] { 1.0 - t } else { t });
        match self.rotate % 4 {
            1 => [t, 1.0 - s],
            2 => [1.0 - s, 1.0 - t],
            3 => [1.0 - t, s],
            _ => [s, t],
        }
    }

    /// The slice as triangles. Each vertex is its place on the screen, the
    /// point of the composition shown there, and its `(s, t)` on the slice.
    // shortcut: the warp is exact at the vertices and straight between them; 32 cells a side hides that, raise it if a strong perspective
    // looks faceted
    pub fn vertices(&self) -> Vec<[f32; 6]> {
        // a whole number of cells per mesh cell, so the mesh's bends fall on vertices
        let cells = |mesh: usize| mesh.max(1) * 32usize.div_ceil(mesh.max(1));
        let (across, down) = (cells(self.mesh.columns), cells(self.mesh.rows));
        let vertex = |(i, j): (usize, usize)| {
            let (s, t) = (i as f32 / across as f32, j as f32 / down as f32);
            let [x, y] = self.place(s, t);
            let [u, v] = self.turned(s, t);
            [x, y, self.input[0] + u * self.input[2], self.input[1] + v * self.input[3], s, t]
        };
        (0..down)
            .flat_map(|j| (0..across).flat_map(move |i| [(i, j), (i + 1, j), (i + 1, j + 1), (i, j), (i + 1, j + 1), (i, j + 1)]))
            .map(vertex)
            .collect()
    }
}

/// Most cells a side a mesh may have (the editor offers 8): a slice is drawn as at least this many
/// cells times 32 a side, so a huge number from a file would fill the memory.
pub const MESH_CELLS: usize = 64;

impl Setup {
    /// Bring what a file or the Agent wrote within what the mapper can draw.
    pub fn mend(&mut self) {
        for slice in self.screens.iter_mut().flat_map(|screen| &mut screen.slices) {
            (slice.mesh.columns, slice.mesh.rows) = (slice.mesh.columns.clamp(1, MESH_CELLS), slice.mesh.rows.clamp(1, MESH_CELLS));
        }
        // a Send screen fills no display: a file or an answer naming one would warn of it missing
        for screen in self.screens.iter_mut().filter(|screen| screen.send.is_some()) {
            screen.send.as_mut().map(crate::SendTo::mend);
            (screen.display, screen.display_name) = (None, None);
        }
        self.rig.mend();
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        engine::write_whole(path, &serde_json::to_string_pretty(self)?)
    }

    pub fn load(path: &Path) -> std::io::Result<Setup> {
        let mut value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        engine::fit_in_f32(&mut value);
        let mut setup: Setup = serde_json::from_value(value)?;
        // every screen is a window, and the render thread needs one to start
        if setup.screens.is_empty() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the setup has no screens"));
        }
        setup.mend();
        Ok(setup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: [f32; 2], want: [f32; 2]) {
        assert!((got[0] - want[0]).abs() < 1e-4 && (got[1] - want[1]).abs() < 1e-4, "got {got:?}, want {want:?}");
    }

    #[test]
    fn a_fitted_slice_keeps_the_composition_s_shape() {
        let mut slice = Slice::default();
        let (portrait, wide) = ((1080, 1350), [1920.0, 1080.0]);
        let fitted = slice.fitted_corners(portrait, wide);
        // 0.8 wide on a 16:9 screen is 0.8 / 1.778 = 0.45 of its width, centred
        near(fitted[0], [0.275, 0.0]);
        near(fitted[2], [0.725, 1.0]);
        assert_eq!(slice.fitted_corners((1920, 1080), wide), Slice::default().corners, "same shape fills the screen");
        slice.rotate = 1;
        near(slice.fitted_corners((1920, 1080), [1080.0, 1920.0])[2], [1.0, 1.0]);
        slice.input = [0.0, 0.0, 0.5, 1.0];
        slice.rotate = 0;
        // the left half of 16:9 is 8:9 on a square screen
        near(slice.fitted_corners((1920, 1080), [1080.0, 1080.0])[0], [0.5 / 9.0, 0.0]);
    }

    #[test]
    fn a_slice_lands_on_its_corners_and_bends_with_its_mesh() {
        let mut slice = Slice::default();
        near(slice.place(0.3, 0.7), [0.3, 0.7]); // untouched: the screen is the slice
        slice.corners = [[0.1, 0.2], [0.9, 0.0], [1.0, 1.0], [0.0, 0.8]];
        for (corner, (s, t)) in slice.corners.into_iter().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
            near(slice.place(s, t), corner);
        }
        // perspective keeps straight lines straight: the centre is where the diagonals cross
        let centre = slice.place(0.5, 0.5);
        let on_line = |a: [f32; 2], b: [f32; 2]| ((b[0] - a[0]) * (centre[1] - a[1]) - (b[1] - a[1]) * (centre[0] - a[0])).abs() < 1e-4;
        assert!(on_line(slice.corners[0], slice.corners[2]) && on_line(slice.corners[1], slice.corners[3]));

        slice.mesh.resize(2, 2);
        slice.mesh.point_mut(1, 1)[0] = 0.1; // the middle point, moved right
        near(slice.place(0.5, 0.5), [centre[0] + 0.1, centre[1]]);
        near(slice.place(0.0, 0.0), slice.corners[0]); // the corners stay
        let bent = slice.place(0.25, 0.5);
        slice.mesh.resize(4, 4); // a finer grid holds the same bend
        near(slice.place(0.25, 0.5), bent);
        assert_eq!(slice.mesh.offsets.len(), 25);
    }

    /// A corner dragged past the line of two others: no perspective fits, and every point must still
    /// land among the corners (it went to -2000 screens, and the editor's view after it).
    #[test]
    fn a_concave_or_flat_slice_stays_among_its_corners() {
        for corner in [[0.3025, 0.53], [0.25, 0.4], [0.1, 0.2]] {
            let slice = Slice { corners: [corner, [0.4, 0.2], [0.4, 0.6], [0.1, 0.6]], ..Slice::default() };
            for (s, t) in [(0.5, 0.5), (0.25, 0.75), (0.9, 0.1), (0.0, 0.0), (1.0, 1.0)] {
                let [x, y] = slice.place(s, t);
                assert!((0.09..=0.41).contains(&x) && (0.19..=0.61).contains(&y), "{corner:?} at ({s}, {t}) went to ({x}, {y})");
            }
        }
    }

    #[test]
    fn vertices_carry_the_input_selection() {
        let slice = Slice { input: [0.25, 0.5, 0.5, 0.25], mesh: Mesh { columns: 3, rows: 1, offsets: vec![] }, ..Slice::default() };
        let vertices = slice.vertices();
        assert_eq!(vertices.len(), 33 * 32 * 6); // 3 mesh columns need 33 cells to split evenly
        assert_eq!(vertices[0], [0.0, 0.0, 0.25, 0.5, 0.0, 0.0]);
        let last = vertices[vertices.len() - 2]; // bottom right
        assert_eq!(last, [1.0, 1.0, 0.75, 0.75, 1.0, 1.0]);
    }

    #[test]
    fn bends_are_smooth_through_the_points_and_the_input_turns_and_flips() {
        let mut mesh = Mesh::default();
        mesh.resize(4, 1);
        mesh.point_mut(2, 0)[1] = 0.1;
        mesh.point_mut(2, 1)[1] = 0.1;
        // through the point, and curved on either side rather than straight to it
        assert!((mesh.at(0.5, 0.0)[1] - 0.1).abs() < 1e-6);
        let quarter = mesh.at(0.375, 0.0)[1];
        assert!(quarter > 0.05 + 1e-3, "a straight line would give 0.05, the curve {quarter}");
        assert_eq!(mesh.at(0.0, 0.0), [0.0, 0.0]);

        let mut slice = Slice::default();
        assert_eq!(slice.turned(0.2, 0.1), [0.2, 0.1]);
        slice.rotate = 1;
        assert_eq!(slice.turned(0.0, 0.0), [0.0, 1.0], "a quarter turn clockwise: the top left shows the bottom left of the input");
        slice.rotate = 2;
        slice.flip = [true, false];
        near(slice.turned(0.2, 0.1), [0.2, 0.9]);
    }

    #[test]
    fn setup_file_round_trips_without_test_pattern() {
        let mut setup = Setup::default();
        setup.screens.push(Screen { display: Some(1), masks: vec![Mask::default()], ..Screen::new("Projector") });
        setup.screens[1].slices[0].mesh.resize(2, 3);
        let slice = &mut setup.screens[1].slices[0];
        (slice.rotate, slice.flip, slice.colour, slice.group, slice.locked, slice.hidden) =
            (3, [true, false], Some(2), Some("Pillars".into()), true, true);
        (setup.screens[1].photo, setup.screens[1].photo_strength, setup.screens[1].masks[0].name) =
            (Some("/venue.jpg".into()), 0.4, "Door sign".into());
        (setup.show_mode, setup.screens[1].off) = (true, true);
        setup.screens[1].masks[0].curved = vec![2];
        setup.screens[1].slices.push(Slice {
            shape: crate::Shape::Polygon { points: vec![[0.0, 0.0], [1.0, 0.5], [0.0, 1.0]], curved: vec![1] },
            ..Slice::default()
        });
        setup.screens[0].slices[0].shape = crate::Shape::Ellipse;
        setup.screens[0].slices[0].source = SliceSource::Group(1);
        setup.test_pattern = true; // not saved
        setup.identify = true;
        let path = std::env::temp_dir().join("fraktvlizer-setup-round-trip.json");
        setup.save(&path).unwrap();
        let loaded = Setup::load(&path).unwrap();
        (setup.test_pattern, setup.identify) = (false, false);
        assert_eq!(loaded, setup);
        std::fs::write(&path, r#"{"screens":[{"name":"A","display":null,"slices":[{"mesh":{"columns":900000,"rows":0,"offsets":[]}}]}]}"#)
            .unwrap();
        let mesh = Setup::load(&path).unwrap().screens[0].slices[0].mesh.clone();
        assert_eq!((mesh.columns, mesh.rows), (MESH_CELLS, 1), "a mesh too fine to draw is cut down");
        std::fs::write(&path, r#"{"screens":[]}"#).unwrap();
        assert!(Setup::load(&path).is_err());
        // a number past an f32's range would read as infinity and save as null, which won't load
        std::fs::write(&path, r#"{"screens":[{"name":"A","display":null,"slices":[],"photo_strength":1e39}]}"#).unwrap();
        let huge = Setup::load(&path).unwrap();
        huge.save(&path).unwrap();
        assert_eq!(Setup::load(&path).unwrap(), huge, "saves to a file that loads again");
        // a slice written by hand may leave out anything
        std::fs::write(&path, r#"{"screens":[{"name":"A","display":null,"slices":[{"name":"Left"}]}]}"#).unwrap();
        assert_eq!(Setup::load(&path).unwrap().screens[0].slices[0], Slice { name: "Left".into(), ..Slice::default() });
        // and a mask from before curves is all corners
        std::fs::write(
            &path,
            r#"{"screens":[{"name":"A","display":null,"slices":[],"masks":[{"points":[[0,0],[1,0],[0,1]],"feather":0,"invert":false}]}]}"#,
        )
        .unwrap();
        assert!(Setup::load(&path).unwrap().screens[0].masks[0].curved.is_empty());
    }

    /// A setup without lights is written exactly as before the rig existed.
    #[test]
    fn a_setup_without_lights_is_written_as_before() {
        let json = serde_json::to_string(&Setup::default()).unwrap();
        assert!(!json.contains("\"rig\""), "{json}");
        let mut setup = Setup::default();
        setup.rig.fixtures.push(crate::Fixture { id: crate::fresh_id(), ..crate::Fixture::default() });
        let path = std::env::temp_dir().join("fraktvlizer-setup-rig.json");
        setup.save(&path).unwrap();
        assert_eq!(Setup::load(&path).unwrap(), setup);
    }

    /// A screen sent to the projector finds it by name when the displays come in another order, and
    /// by its place when no display has that name (another venue's projector, or a setup from before).
    #[test]
    fn a_screen_finds_its_display_by_name_then_by_place() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let mut screen = Screen::new("Projector");
        screen.send_to(Some(1), &names(&["Color LCD", "LG"]));
        assert_eq!(screen.display_name.as_deref(), Some("LG"));
        assert_eq!(screen.display_in(&names(&["Color LCD", "LG"])), Some(1));
        assert_eq!(screen.display_in(&names(&["LG", "Color LCD"])), Some(0), "replugged, listed first");
        assert_eq!(screen.display_in(&names(&["Color LCD", "Epson"])), Some(1), "another venue's projector");
        assert_eq!(screen.display_in(&names(&["Color LCD"])), None, "unplugged");
        screen.display_name = None;
        assert_eq!(screen.display_in(&names(&["LG", "Color LCD"])), Some(1), "an older file goes by place");
        screen.send_to(None, &names(&["Color LCD", "LG"]));
        assert_eq!((screen.display, screen.display_name.as_deref()), (None, None));
        assert!(!serde_json::to_string(&screen).unwrap().contains("display_name"), "a window writes no name");
    }
}
