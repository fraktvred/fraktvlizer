//! Text clips: typed lines drawn in one of the app's fonts. The glyphs are rasterized on the CPU
//! into a texture (`raster`), cached by what they depend on, and a pass places it on the
//! composition: size, tracking and position are the clip's parameters (`TEXT_PARAMS`), so they
//! can be modulated and mapped like a generator's; scrolling and flashing follow the beat.
use crate::Signals;
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _, VariableFont as _};
use serde::{Deserialize, Serialize};

/// A text clip's parameters, in `Clip::params` order, with their defaults: size (a line is this
/// share of the composition's height, halved), tracking (extra space between letters), and where
/// its anchor sits across and down.
pub const TEXT_PARAMS: [(&str, f32); 4] = [("Size", 0.35), ("Tracking", 0.1), ("X", 0.5), ("Y", 0.5)];

/// Lines are rasterized this many pixels high and scaled on the GPU.
const LINE_PIXELS: f32 = 128.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Font {
    Inter,
    #[default]
    RussoOne,
    GeistMono,
    Anton,
    ArchivoBlack,
    /// Drawn at Black, the heaviest weight of its variable file, as 3D text draws it.
    PlayfairDisplay,
    UnifrakturCook,
    BebasNeue,
    /// Drawn at Black (900), as Unbounded; Syne at ExtraBold (800), its heaviest.
    Orbitron,
    Unbounded,
    Monoton,
    Audiowide,
    Syne,
    PressStart2P,
}

impl Font {
    /// The picker's order; show files name a font by its variant, so new ones go anywhere.
    pub const ALL: [Font; 14] = [
        Font::RussoOne,
        Font::Inter,
        Font::GeistMono,
        Font::Anton,
        Font::BebasNeue,
        Font::ArchivoBlack,
        Font::Unbounded,
        Font::Syne,
        Font::Orbitron,
        Font::Audiowide,
        Font::Monoton,
        Font::PressStart2P,
        Font::PlayfairDisplay,
        Font::UnifrakturCook,
    ];

    /// Also the name 3D text stores (`extrude::FONTS`).
    pub fn name(self) -> &'static str {
        match self {
            Font::Inter => "Inter",
            Font::RussoOne => "Russo One",
            Font::GeistMono => "Geist Mono",
            Font::Anton => "Anton",
            Font::ArchivoBlack => "Archivo Black",
            Font::PlayfairDisplay => "Playfair Display Black",
            Font::UnifrakturCook => "UnifrakturCook",
            Font::BebasNeue => "Bebas Neue",
            Font::Orbitron => "Orbitron Black",
            Font::Unbounded => "Unbounded Black",
            Font::Monoton => "Monoton",
            Font::Audiowide => "Audiowide",
            Font::Syne => "Syne ExtraBold",
            Font::PressStart2P => "Press Start 2P",
        }
    }

    // the fonts the app bundles, with their OFL licences beside them in crates/ui/fonts; the UI
    // registers them too, to show each name in its own font
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Font::Inter => include_bytes!("../../ui/fonts/Inter-SemiBold.ttf"),
            Font::RussoOne => include_bytes!("../../ui/fonts/RussoOne-Regular.ttf"),
            Font::GeistMono => include_bytes!("../../ui/fonts/GeistMono-Medium.ttf"),
            Font::Anton => include_bytes!("../../ui/fonts/Anton-Regular.ttf"),
            Font::ArchivoBlack => include_bytes!("../../ui/fonts/ArchivoBlack-Regular.ttf"),
            Font::PlayfairDisplay => include_bytes!("../../ui/fonts/PlayfairDisplay-Variable.ttf"),
            Font::UnifrakturCook => include_bytes!("../../ui/fonts/UnifrakturCook-Bold.ttf"),
            Font::BebasNeue => include_bytes!("../../ui/fonts/BebasNeue-Regular.ttf"),
            Font::Orbitron => include_bytes!("../../ui/fonts/Orbitron-Variable.ttf"),
            Font::Unbounded => include_bytes!("../../ui/fonts/Unbounded-Variable.ttf"),
            Font::Monoton => include_bytes!("../../ui/fonts/Monoton-Regular.ttf"),
            Font::Audiowide => include_bytes!("../../ui/fonts/Audiowide-Regular.ttf"),
            Font::Syne => include_bytes!("../../ui/fonts/Syne-Variable.ttf"),
            Font::PressStart2P => include_bytes!("../../ui/fonts/PressStart2P-Regular.ttf"),
        }
    }

    /// How much a letter covers, in ems: an H's height times a–z's mean advance. A picker sizes its
    /// names by it (egui sizes by the em), so narrow Bebas Neue reads as large as wide Unbounded;
    /// height alone left the narrow fonts small.
    pub fn letter_area(self) -> f32 {
        let font = FontRef::try_from_slice(self.bytes()).expect("a bundled font is valid");
        let em = font.units_per_em().unwrap_or(1000.0);
        let cap = font.outline(font.glyph_id('H')).map_or(0.7 * em, |outline| outline.bounds.max.y - outline.bounds.min.y);
        let width = ('a'..='z').map(|c| font.h_advance_unscaled(font.glyph_id(c))).sum::<f32>() / 26.0;
        cap * width / (em * em)
    }

    /// The weight a variable font is drawn at (its file holds all its weights): the heaviest.
    pub fn weight(self) -> Option<f32> {
        match self {
            Font::PlayfairDisplay | Font::Orbitron | Font::Unbounded => Some(900.0),
            Font::Syne => Some(800.0),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Align {
    Left,
    #[default]
    Centre,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Motion {
    #[default]
    Still,
    ScrollLeft,
    ScrollRight,
    ScrollUp,
    ScrollDown,
}

impl Motion {
    pub const ALL: [Motion; 5] = [Motion::Still, Motion::ScrollLeft, Motion::ScrollRight, Motion::ScrollUp, Motion::ScrollDown];

    pub fn name(self) -> &'static str {
        match self {
            Motion::Still => "Still",
            Motion::ScrollLeft => "Scroll left",
            Motion::ScrollRight => "Scroll right",
            Motion::ScrollUp => "Scroll up",
            Motion::ScrollDown => "Scroll down",
        }
    }
}

/// Which lines show: all at once, or one at a time, the next on every beat or bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Advance {
    #[default]
    All,
    Beat,
    Bar,
}

impl Advance {
    pub const ALL: [Advance; 3] = [Advance::All, Advance::Beat, Advance::Bar];

    pub fn name(self) -> &'static str {
        match self {
            Advance::All => "All lines",
            Advance::Beat => "Every beat",
            Advance::Bar => "Every bar",
        }
    }

    /// Beats a line shows for; None shows every line.
    fn beats(self) -> Option<f32> {
        match self {
            Advance::All => None,
            Advance::Beat => Some(1.0),
            Advance::Bar => Some(crate::beats_per_bar()),
        }
    }
}

/// A flash that is bright on the beat (or the bar) and fades until the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Flash {
    #[default]
    Off,
    Beat,
    Bar,
}

impl Flash {
    pub const ALL: [Flash; 3] = [Flash::Off, Flash::Beat, Flash::Bar];

    pub fn name(self) -> &'static str {
        match self {
            Flash::Off => "Off",
            Flash::Beat => "On beat",
            Flash::Bar => "On bar",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Text {
    /// One line per line; with Advance on, one shows at a time.
    pub lines: String,
    pub font: Font,
    pub align: Align,
    pub colour: crate::Colour,
    pub motion: Motion,
    /// Beats one scroll across takes.
    pub every: f32,
    pub advance: Advance,
    pub flash: Flash,
    /// The local time `{left}` counts down to, "HH:MM".
    pub until: String,
}

impl Default for Text {
    fn default() -> Text {
        Text {
            lines: "FRAKTVRED".into(),
            font: Font::RussoOne,
            align: Align::Centre,
            colour: crate::Colour::from([0.973, 0.961, 0.949]),
            motion: Motion::Still,
            every: 4.0,
            advance: Advance::All,
            flash: Flash::Off,
            until: "00:00".into(),
        }
    }
}

impl Text {
    /// The lines that show now, with their tokens (`TOKENS`) filled in.
    pub fn shown(&self, signals: &Signals) -> Vec<String> {
        let lines: Vec<&str> = self.lines.lines().collect();
        let lines = match self.advance.beats() {
            Some(beats) if !lines.is_empty() => {
                vec![lines[((signals.beat / beats).floor() as i64).rem_euclid(lines.len() as i64) as usize]]
            }
            _ => lines,
        };
        lines.into_iter().map(|line| self.fill(line, signals)).collect()
    }

    fn fill(&self, line: &str, signals: &Signals) -> String {
        if !line.contains('{') {
            return line.to_string();
        }
        let now = signals.clock.max(0.0) as u32;
        let left = until_seconds(&self.until).map_or(0, |until| {
            let left = (until + DAY - now % DAY) % DAY;
            // a time that has passed reads 0:00 for half a day, not as a count to it tomorrow
            if left > DAY / 2 { 0 } else { left }
        });
        let (h, m, s) = (left / 3600, left / 60 % 60, left % 60);
        let left = if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") };
        line.replace("{time}", &format!("{:02}:{:02}", now / 3600 % 24, now / 60 % 60))
            .replace("{left}", &left)
            .replace("{bpm}", &format!("{:.0}", signals.bpm))
    }

    /// How bright the text is at `beat`, 0..1.
    pub fn brightness(&self, beat: f32) -> f32 {
        match self.flash {
            Flash::Off => 1.0,
            Flash::Beat => 1.0 - beat.rem_euclid(1.0),
            Flash::Bar => 1.0 - (beat / crate::beats_per_bar()).rem_euclid(1.0),
        }
    }

    /// How far through one scroll across it is at `beat`, 0..1.
    pub fn scrolled(&self, beat: f32) -> f32 {
        (beat / self.every.max(0.25)).rem_euclid(1.0)
    }
}

/// What a text's lines may say to show something live: the local time, the time left until
/// `Text::until`, the tempo.
pub const TOKENS: [&str; 3] = ["{time}", "{left}", "{bpm}"];

const DAY: u32 = 24 * 3600;

/// "HH:MM" (or "H:MM", "HH.MM") as seconds since midnight; None when it is no time.
pub fn until_seconds(until: &str) -> Option<u32> {
    let (h, m) = until.trim().split_once([':', '.'])?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 3600 + m * 60)
}

/// Text nodes draw from one atlas of glyphs, bound to every patch (`GLYPHS` in wgsl.rs): a patch is
/// one shader with no texture of its own, so its words are baked into the node's WGSL as places in
/// this atlas. Each glyph sits in a square cell, its pen `GLYPH_PAD` px in from the cell's left
/// and its baseline `GLYPH_PAD` px plus the ascent down from its top.
const GLYPH_CELL: u32 = 128;
const GLYPH_PX: f32 = 88.0;
const GLYPH_PAD: f32 = 20.0;
const GLYPH_COLUMNS: u32 = 16;
/// Printable ASCII and Latin-1 (umlauts, accents): 191 cells, 12 rows.
const GLYPH_ROWS: u32 = 12;
/// shortcut: Russo One only and Latin-1 only (no €), the font the Text clip starts with; a font
/// choice needs an atlas per font and the advances of each baked into the node.
const NODE_FONT: Font = Font::RussoOne;
/// shortcut: every pixel loops over the node's glyphs, so a long text gets slow; past this many
/// the rest is left out. A pass of its own per Text node would lift it.
const MOST_GLYPHS: usize = 256;

/// The atlas cell of `c`, None for a space; a character it lacks draws as `?`.
fn glyph_slot(c: char) -> Option<u32> {
    match c as u32 {
        n @ 33..=126 => Some(n - 32),
        n @ 161..=255 => Some(n - 161 + 95),
        _ if c.is_whitespace() => None,
        _ => glyph_slot('?'),
    }
}

/// The glyph atlas as RGBA rows, and its size; drawn once a run.
pub(crate) fn glyph_atlas() -> &'static (Vec<u8>, (u32, u32)) {
    static ATLAS: std::sync::OnceLock<(Vec<u8>, (u32, u32))> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        let font = FontRef::try_from_slice(NODE_FONT.bytes()).expect("a bundled font is valid");
        let scaled = font.as_scaled(PxScale::from(GLYPH_PX));
        let (width, height) = (GLYPH_COLUMNS * GLYPH_CELL, GLYPH_ROWS * GLYPH_CELL);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for c in (33..=126u32).chain(161..=255).filter_map(char::from_u32) {
            let Some(slot) = glyph_slot(c) else { continue };
            let (left, top) = ((slot % GLYPH_COLUMNS * GLYPH_CELL) as f32, (slot / GLYPH_COLUMNS * GLYPH_CELL) as f32);
            let at = ab_glyph::point(left + GLYPH_PAD, top + GLYPH_PAD + scaled.ascent());
            let Some(outline) = font.outline_glyph(scaled.glyph_id(c).with_scale_and_position(PxScale::from(GLYPH_PX), at)) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let (px, py) = (bounds.min.x as i64 + gx as i64, bounds.min.y as i64 + gy as i64);
                let inside = |p: i64, start: f32| p >= start as i64 && p < start as i64 + GLYPH_CELL as i64;
                if inside(px, left) && inside(py, top) {
                    let v = (coverage.min(1.0) * 255.0).round() as u8;
                    let at = ((py as u32 * width + px as u32) * 4) as usize;
                    pixels[at..at + 4].copy_from_slice(&[v, v, v, 255]);
                }
            });
        }
        (pixels, (width, height))
    })
}

/// A Text node's WGSL in the node convention: `words` white on black, one line per row, centred
/// on X and Y, with the Text clip's Size and Tracking (`TEXT_PARAMS`).
pub(crate) fn text_node(words: &str) -> String {
    let scaled = FontRef::try_from_slice(NODE_FONT.bytes()).expect("a bundled font is valid").into_scaled(PxScale::from(GLYPH_PX));
    let line = scaled.height();
    let rows: Vec<&str> = words.lines().collect();
    // per glyph: pen x without tracking and the letters from the line's middle (both in lines), row top, cell
    let mut glyphs = Vec::new();
    for (row, text) in rows.iter().enumerate() {
        let (mut x, mut previous, mut placed) = (0.0, None, Vec::new());
        let count = text.chars().count();
        for (index, c) in text.chars().enumerate() {
            let shown = if (c as u32) <= 255 || c.is_whitespace() { c } else { '?' };
            let id = scaled.glyph_id(shown);
            if let Some(previous) = previous {
                x += scaled.kern(previous, id);
            }
            placed.push((glyph_slot(shown), x, index));
            x += scaled.h_advance(id);
            previous = Some(id);
        }
        for (slot, pen, index) in placed {
            if let Some(slot) = slot {
                let middle = index as f32 - (count as f32 - 1.0) / 2.0;
                glyphs.push([(pen - x / 2.0) / line, middle, row as f32 - rows.len() as f32 / 2.0, slot as f32]);
            }
        }
    }
    glyphs.truncate(MOST_GLYPHS);
    let params =
        TEXT_PARAMS.iter().map(|(name, default)| format!("uniform {}: f32 = {default:?};\n", name.to_lowercase())).collect::<String>();
    if glyphs.is_empty() {
        return format!("{params}fn node(uv: vec2f) -> vec3f {{ return vec3f(0.0); }}");
    }
    let list: Vec<String> = glyphs.iter().map(|[a, b, c, d]| format!("vec4f({a:?}, {b:?}, {c:?}, {d:?})")).collect();
    format!(
        "{params}fn node(uv: vec2f) -> vec3f {{
    var glyphs = array<vec4f, {count}>({list});
    let p = (uv - vec2f(x, y)) * vec2f(u.aspect, 1.0) / max(size * 0.5, 0.0001);
    var c = 0.0;
    for (var i = 0u; i < {count}u; i++) {{
        let g = glyphs[i];
        let px = (p - vec2f(g.x + g.y * tracking * 0.5, g.z)) * {line:?} + {GLYPH_PAD:?};
        if all(px >= vec2f(0.0)) && all(px < vec2f({cell:?})) {{
            let slot = u32(g.w);
            c = max(c, text_glyph(vec2f(f32(slot % {GLYPH_COLUMNS}u), f32(slot / {GLYPH_COLUMNS}u)) * {cell:?} + px));
        }}
    }}
    return vec3f(c);
}}",
        count = glyphs.len(),
        list = list.join(", "),
        cell = GLYPH_CELL as f32,
    )
}

/// `lines` drawn white on black, `LINE_PIXELS` a line, aligned, with `tracking` (0..1, a share of
/// the line's height) between letters: the RGBA rows and their size. An empty text is 1 × 1.
pub fn raster(lines: &[&str], font: Font, align: Align, tracking: f32) -> (Vec<u8>, (u32, u32)) {
    let weight = font.weight();
    let mut font = FontRef::try_from_slice(font.bytes()).expect("a bundled font is valid");
    if let Some(weight) = weight {
        assert!(font.set_variation(b"wght", weight), "a bundled variable font has a weight axis");
    }
    let scaled = font.as_scaled(PxScale::from(LINE_PIXELS));
    let extra = tracking.clamp(0.0, 1.0) * LINE_PIXELS * 0.5;
    let width_of = |line: &str| {
        let mut x = 0.0f32;
        let mut previous = None;
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(previous) = previous {
                x += scaled.kern(previous, id);
            }
            x += scaled.h_advance(id) + extra;
            previous = Some(id);
        }
        (x - if line.is_empty() { 0.0 } else { extra }).max(0.0)
    };
    let line_height = scaled.height().ceil();
    let width = lines.iter().map(|line| width_of(line)).fold(0.0f32, f32::max).ceil() as u32 + 4;
    let height = (line_height * lines.len() as f32).ceil() as u32;
    if lines.is_empty() || width <= 4 {
        return (vec![0; 4], (1, 1));
    }
    let (width, height) = (width.min(8192), height.min(8192));
    let mut coverage = vec![0f32; (width * height) as usize];
    for (row, line) in lines.iter().enumerate() {
        let left = match align {
            Align::Left => 2.0,
            Align::Centre => (width as f32 - width_of(line)) / 2.0,
            Align::Right => width as f32 - 2.0 - width_of(line),
        };
        let baseline = row as f32 * line_height + scaled.ascent();
        let (mut x, mut previous) = (left, None);
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(previous) = previous {
                x += scaled.kern(previous, id);
            }
            let glyph = id.with_scale_and_position(PxScale::from(LINE_PIXELS), ab_glyph::point(x, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, c| {
                    let (px, py) = (bounds.min.x as i64 + gx as i64, bounds.min.y as i64 + gy as i64);
                    if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                        let cell = &mut coverage[(py as u32 * width + px as u32) as usize];
                        *cell = (*cell + c).min(1.0);
                    }
                });
            }
            x += scaled.h_advance(id) + extra;
            previous = Some(id);
        }
    }
    let pixels = coverage
        .iter()
        .flat_map(|c| {
            let v = (c * 255.0).round() as u8;
            [v, v, v, 255]
        })
        .collect();
    (pixels, (width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_advance_flash_scroll_and_raster() {
        let at = |beat| Signals { beat, ..Signals::default() };
        let text = Text { lines: "ONE\nTWO\nTHREE".into(), ..Text::default() };
        assert_eq!(text.shown(&at(5.0)), ["ONE", "TWO", "THREE"]);
        let by_bar = Text { advance: Advance::Bar, ..text.clone() };
        assert_eq!(
            (by_bar.shown(&at(1.0)), by_bar.shown(&at(4.5)), by_bar.shown(&at(12.0))),
            (vec!["ONE".to_string()], vec!["TWO".to_string()], vec!["ONE".to_string()])
        );
        let flashing = Text { flash: Flash::Beat, ..text.clone() };
        assert_eq!((flashing.brightness(3.0), flashing.brightness(3.75)), (1.0, 0.25));
        assert_eq!(text.scrolled(6.0), 0.5);
        let (pixels, (width, height)) = raster(&["I"], Font::RussoOne, Align::Centre, 0.0);
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        assert!(pixels.chunks(4).any(|p| p[0] == 255), "the letter is drawn");
        let (wide, _) = raster(&["II"], Font::RussoOne, Align::Centre, 1.0).1;
        let (narrow, _) = raster(&["II"], Font::RussoOne, Align::Centre, 0.0).1;
        assert!(wide > narrow, "tracking spaces the letters");
        assert_eq!(raster(&[], Font::Inter, Align::Left, 0.0).1, (1, 1));
    }

    /// Every bundled font draws (a variable one's weight is set, or `raster` panics), and they are
    /// the fonts 3D text offers, in the same order.
    #[test]
    fn every_font_draws_and_3d_text_has_the_same() {
        let lit = |font: Font| raster(&["Fraktvred"], font, Align::Centre, 0.0).0.chunks(4).filter(|p| p[0] > 127).count();
        for font in Font::ALL {
            assert!(lit(font) > 1000, "{} draws", font.name());
        }
        let names: Vec<&str> = Font::ALL.iter().map(|font| font.name()).collect();
        assert_eq!(names, crate::FONTS);
    }

    #[test]
    fn tokens_show_the_time_the_time_left_and_the_tempo() {
        let text = |lines: &str, until: &str| Text { lines: lines.into(), until: until.into(), ..Text::default() };
        let now = |clock| Signals { clock, bpm: 174.4, ..Signals::default() };
        let late = now((23 * 3600 + 50 * 60 + 5) as f32); // 23:50:05
        assert_eq!(text("{time} · {bpm} BPM", "").shown(&late), ["23:50 · 174 BPM"]);
        assert_eq!(text("IN {left}", "00:30").shown(&late), ["IN 39:55"], "counts across midnight");
        assert_eq!(text("{left}", "2:00").shown(&now(0.0)), ["2:00:00"]);
        assert_eq!(text("{left}", "23:00").shown(&late), ["0:00"], "a time that has passed");
        assert_eq!(text("{left}", "soon").shown(&late), ["0:00"]);
        assert_eq!(text("{nothing}", "").shown(&late), ["{nothing}"]);
        assert_eq!((until_seconds(" 9.05 "), until_seconds("24:00"), until_seconds("12")), (Some(9 * 3600 + 300), None, None));
    }
}
