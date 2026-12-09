//! Edit on output: outlines in slice colours, names, handles and a crosshair drawn large on the
//! output itself, over the picture dimmed, so a slice can be fitted while looking at the wall.
//! The UI says what to draw (`Editing`, shared like the setup); `overlay` turns it into coloured
//! triangles the mapper draws last. Names use a 5 × 7 pixel font, so no font file is needed here.
use crate::setup::{Screen, Setup, Slice};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The label colours a slice can carry, in the order the editor offers them (RGB).
pub const LABELS: [[u8; 3]; 5] = [[0x2b, 0xb3, 0xa3], [0x5b, 0x8d, 0xef], [0xc8, 0x6b, 0xd1], [0xa3, 0xc2, 0x4a], [0xe0, 0xb3, 0x41]];

/// The colour of slice `index` of a screen: its own, or one by its place.
pub fn label(slice: &Slice, index: usize) -> [u8; 3] {
    LABELS[slice.colour.map_or(index, usize::from) % LABELS.len()]
}

/// What the editor wants on the outputs. Not part of the setup: it changes with every pick, and
/// is not an edit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editing {
    /// On every screen, or only on these.
    pub all: bool,
    pub screens: Vec<usize>,
    /// The picked slice as (screen, slice), and the point being moved as (screen, position).
    pub picked: Option<(usize, usize)>,
    pub point: Option<(usize, [f32; 2])>,
    /// One screen showing its number (the screen menu's Identify this screen).
    pub identify: Option<usize>,
    /// The screen that came to cover the control window, and when: it says how Esc gets out for
    /// `ESC_HINT` (`Output::hint_escape`), since nothing else is in sight then.
    pub esc_hint: Option<(usize, Instant)>,
}

/// How long a screen covering the control window says Esc makes it a window again.
pub const ESC_HINT: Duration = Duration::from_secs(5);

pub type SharedEditing = Arc<Mutex<Editing>>;

impl Editing {
    pub fn on(&self, screen: usize) -> bool {
        self.all || self.screens.contains(&screen)
    }
}

/// A triangle corner: screen fraction x, y, then straight RGBA.
pub type Vertex = [f32; 6];

/// Builds triangles in screen fractions from sizes in output pixels.
struct Draw {
    size: (f32, f32),
    vertices: Vec<Vertex>,
}

impl Draw {
    fn px(&self, x: f32, y: f32) -> [f32; 2] {
        [x / self.size.0, y / self.size.1]
    }

    fn triangle(&mut self, [a, b, c]: [[f32; 2]; 3], [r, g, bl, al]: [f32; 4]) {
        for [x, y] in [a, b, c] {
            self.vertices.push([x, y, r, g, bl, al]);
        }
    }

    /// A rectangle, given in screen fractions.
    fn rect(&mut self, min: [f32; 2], max: [f32; 2], colour: [f32; 4]) {
        self.triangle([min, [max[0], min[1]], max], colour);
        self.triangle([min, max, [min[0], max[1]]], colour);
    }

    /// A rectangle `w` × `h` output pixels with its top left at `at` (a screen fraction).
    fn box_px(&mut self, at: [f32; 2], w: f32, h: f32, colour: [f32; 4]) {
        let d = self.px(w, h);
        self.rect(at, [at[0] + d[0], at[1] + d[1]], colour);
    }

    /// A line `width` output pixels thick from `a` to `b` (screen fractions).
    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, colour: [f32; 4]) {
        let (ax, ay, bx, by) = (a[0] * self.size.0, a[1] * self.size.1, b[0] * self.size.0, b[1] * self.size.1);
        let length = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt().max(1e-3);
        let (nx, ny) = (-(by - ay) / length * width / 2.0, (bx - ax) / length * width / 2.0);
        let corner = |x: f32, y: f32| [x / self.size.0, y / self.size.1];
        let (p, q, r, s) = (corner(ax + nx, ay + ny), corner(bx + nx, by + ny), corner(bx - nx, by - ny), corner(ax - nx, ay - ny));
        self.triangle([p, q, r], colour);
        self.triangle([p, r, s], colour);
    }

    fn polyline(&mut self, points: &[[f32; 2]], width: f32, colour: [f32; 4]) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, colour);
        }
    }

    /// `text` in capitals, each font pixel `scale` output pixels, its top left at `at`. Returns its width in pixels.
    fn text(&mut self, at: [f32; 2], text: &str, scale: f32, colour: [f32; 4]) -> f32 {
        let mut x = 0.0;
        for c in text.chars().flat_map(char::to_uppercase) {
            for (row, bits) in glyph(c).iter().enumerate() {
                for column in 0..5 {
                    if bits & (0x10 >> column) != 0 {
                        let d = self.px(x + column as f32 * scale, row as f32 * scale);
                        self.box_px([at[0] + d[0], at[1] + d[1]], scale, scale, colour);
                    }
                }
            }
            x += 6.0 * scale;
        }
        x
    }
}

/// The 5 × 7 pixels of a character, row by row, the left pixel in bit 4. Unknown ones are blank.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        '-' => [0, 0, 0, 0x1f, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0x0c, 0x0c],
        '·' => [0, 0, 0, 0x0c, 0x0c, 0, 0],
        ':' => [0, 0x0c, 0x0c, 0, 0x0c, 0x0c, 0],
        '/' => [0, 0x01, 0x02, 0x04, 0x08, 0x10, 0],
        _ => [0; 7],
    }
}

fn rgba([r, g, b]: [u8; 3], alpha: f32) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, alpha]
}

const WHITE: [f32; 4] = [0.97, 0.96, 0.95, 1.0];
const VIOLET: [f32; 4] = [0.54, 0.42, 1.0, 1.0];
const ORANGE: [u8; 3] = [0xff, 0x9e, 0x66];
const INK: [f32; 4] = [0.055, 0.067, 0.086, 1.0];

/// The outline of a slice on its screen, following its warp: each side in 16 steps.
pub fn outline(slice: &Slice) -> Vec<[f32; 2]> {
    let mut points = slice.outline();
    points.push(points[0]);
    points
}

/// The triangles to draw over screen `index`, `size` output pixels: while editing on it, and the
/// Esc hint while it has; empty otherwise.
pub fn overlay(setup: &Setup, editing: &Editing, index: usize, size: (u32, u32)) -> Vec<Vertex> {
    let mut draw = Draw { size: (size.0.max(1) as f32, size.1.max(1) as f32), vertices: Vec::new() };
    let scale = (draw.size.1 / 360.0).clamp(2.0, 6.0);
    if let Some(screen) = setup.screens.get(index).filter(|_| editing.on(index)) {
        edited(&mut draw, screen, index, editing, scale);
    }
    if editing.esc_hint.is_some_and(|(on, since)| on == index && since.elapsed() < ESC_HINT) {
        let label = "PRESS ESC TO LEAVE FULL SCREEN";
        let (width, height) = ((label.chars().count() as f32 * 6.0 + 6.0) * scale, 13.0 * scale);
        let at = [0.5 - width / 2.0 / draw.size.0, 0.5 - height / 2.0 / draw.size.1];
        draw.box_px(at, width, height, [INK[0], INK[1], INK[2], 0.9]);
        let inset = draw.px(3.0 * scale, 3.0 * scale);
        draw.text([at[0] + inset[0], at[1] + inset[1]], label, scale, WHITE);
    }
    draw.vertices
}

/// Edit on output's dimmed picture, outlines, point and chip.
fn edited(draw: &mut Draw, screen: &Screen, index: usize, editing: &Editing, scale: f32) {
    // the picture keeps playing, dimmed, so the fit can be seen
    draw.rect([0.0, 0.0], [1.0, 1.0], [0.0, 0.0, 0.0, 0.45]);
    shapes(draw, screen, index, editing, scale);
    if let Some((on, [x, y])) = editing.point
        && on == index
    {
        draw.line([x, 0.0], [x, 1.0], 1.5, [WHITE[0], WHITE[1], WHITE[2], 0.7]);
        draw.line([0.0, y], [1.0, y], 1.5, [WHITE[0], WHITE[1], WHITE[2], 0.7]);
        let r = 6.0 * scale;
        let ring: Vec<[f32; 2]> = (0..=32)
            .map(|i| {
                let a = i as f32 / 32.0 * std::f32::consts::TAU;
                [x + a.cos() * r / draw.size.0, y + a.sin() * r / draw.size.1]
            })
            .collect();
        draw.polyline(&ring, 3.0, WHITE);
        let half = draw.px(3.0 * scale, 3.0 * scale);
        draw.rect([x - half[0], y - half[1]], [x + half[0], y + half[1]], WHITE);
    }
    // the reminder that the audience sees this
    let chip = draw.px(8.0 * scale, 8.0 * scale);
    let label = "EDITING. ESC HIDES";
    let width = (label.chars().count() as f32 * 6.0 + 6.0) * scale * 0.9;
    draw.box_px(chip, width, 13.0 * scale * 0.9, rgba(ORANGE, 1.0));
    let inset = draw.px(3.0 * scale, 3.0 * scale);
    draw.text([chip[0] + inset[0], chip[1] + inset[1]], label, scale * 0.9, INK);
}

fn shapes(draw: &mut Draw, screen: &Screen, index: usize, editing: &Editing, scale: f32) {
    for (number, slice) in screen.slices.iter().enumerate().filter(|(_, slice)| !slice.hidden) {
        let picked = editing.picked == Some((index, number));
        let colour = if picked { VIOLET } else { rgba(label(slice, number), 1.0) };
        draw.polyline(&outline(slice), if picked { 4.0 } else { 3.0 } * scale / 2.0, colour);
        // the name, on a dark box, inside the top left corner
        let at = slice.place(0.0, 0.0);
        let at = [at[0] + 6.0 * scale / draw.size.0, at[1] + 6.0 * scale / draw.size.1];
        let name = if slice.locked { format!("{}: LOCKED", slice.name) } else { slice.name.clone() };
        let width = name.chars().count() as f32 * 6.0 * scale + 4.0 * scale;
        draw.box_px(at, width, 11.0 * scale, [INK[0], INK[1], INK[2], 0.75]);
        draw.text([at[0] + 2.0 * scale / draw.size.0, at[1] + 2.0 * scale / draw.size.1], &name, scale, WHITE);
        if picked && !slice.locked {
            for corner in slice.corners {
                let half = draw.px(4.0 * scale, 4.0 * scale);
                draw.rect([corner[0] - half[0], corner[1] - half[1]], [corner[0] + half[0], corner[1] + half[1]], WHITE);
            }
        }
    }
    for mask in &screen.masks {
        let mut points = mask.points.clone();
        if let Some(first) = points.first().copied() {
            points.push(first);
        }
        draw.polyline(&points, scale, [WHITE[0], WHITE[1], WHITE[2], 0.45]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_is_drawn_only_on_screens_edited_on() {
        let mut setup = Setup::default();
        setup.screens.push(Screen::new("Two"));
        let editing = Editing { screens: vec![1], picked: Some((1, 0)), point: Some((1, [0.5, 0.5])), ..Editing::default() };
        assert!(overlay(&setup, &editing, 0, (1920, 1080)).is_empty());
        let drawn = overlay(&setup, &editing, 1, (1920, 1080));
        assert!(drawn.len() > 100 && drawn.len().is_multiple_of(3));
        // the first triangles dim the whole screen
        assert_eq!(drawn[0][5], 0.45);
        setup.screens[1].slices[0].hidden = true;
        assert!(overlay(&setup, &editing, 1, (1920, 1080)).len() < drawn.len(), "a hidden slice has no outline");
        assert_eq!(label(&Slice::default(), 6), LABELS[1]);
    }

    #[test]
    fn the_esc_hint_shows_on_the_covering_screen_for_a_while() {
        let mut setup = Setup::default();
        setup.screens.push(Screen::new("Two"));
        let editing = Editing { esc_hint: Some((1, Instant::now())), ..Editing::default() };
        assert!(overlay(&setup, &editing, 0, (1920, 1080)).is_empty());
        assert!(!overlay(&setup, &editing, 1, (1920, 1080)).is_empty());
        let over = Editing { esc_hint: Instant::now().checked_sub(ESC_HINT).map(|since| (1, since)), ..Editing::default() };
        assert!(overlay(&setup, &over, 1, (1920, 1080)).is_empty());
    }
}
