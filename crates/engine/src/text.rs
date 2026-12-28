//! Text clips and a patch's Text nodes: typed lines drawn in one of the app's fonts. The glyphs are
//! rasterized on the CPU into a texture (`raster`), cached by what they depend on, and a pass places
//! it on the composition, or on the patch's media: size, tracking and position are the clip's or
//! node's parameters (`TEXT_PARAMS`), so they can be modulated and mapped like a generator's;
//! scrolling and flashing follow the beat.
use crate::Signals;
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _, VariableFont as _};
use serde::{Deserialize, Serialize};

mod depth;
mod font_file;
pub use font_file::font_file_failed;
pub(crate) use font_file::{FontFile, font_file};

/// A text clip's parameters, in `Clip::params` order, with their defaults: size (a line is this
/// share of the composition's height, halved), tracking (extra space between letters), where
/// its anchor sits across and down, outline (0 filled letters, 1 a thin line round them) and line
/// spacing (`line_pitch`). Shows store them by position: new ones go at the end, and in the same
/// place in the Text node's `uniform` lines (`patch::OPERATORS`).
pub const TEXT_PARAMS: [(&str, f32); 6] =
    [("Size", 0.35), ("Tracking", 0.1), ("X", 0.5), ("Y", 0.5), ("Outline", 0.0), ("Line spacing", 0.5)];

/// Lines are rasterized this many pixels high and scaled on the GPU.
const LINE_PIXELS: f32 = 128.0;

/// The largest side of a text's texture, which every GPU takes.
const MOST_PIXELS: u32 = 8192;

/// The lines drawn at once: what fits `MOST_PIXELS`.
pub(crate) const MOST_LINES: usize = 60;

/// How far apart lines sit at a Line spacing of `value`, in the font's own line heights: half to one and
/// a half, the font's own in the middle. Never near 0: the shader reads every line that overlaps a pixel.
pub(crate) fn line_pitch(value: f32) -> f32 {
    0.5 + value.clamp(0.0, 1.0)
}

// `//` on its variants, never `///`: a documented variant is an object of its own in the Agent's schema, which
// has no room for them
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Font {
    Inter,
    #[default]
    RussoOne,
    GeistMono,
    Anton,
    ArchivoBlack,
    // drawn at Black, the heaviest weight of its variable file, as 3D text draws it
    PlayfairDisplay,
    UnifrakturCook,
    BebasNeue,
    // drawn at Black (900), as Unbounded; Syne at ExtraBold (800), its heaviest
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

    /// The font ready to draw, a variable one at its weight.
    pub(crate) fn face(self) -> FontRef<'static> {
        let mut face = FontRef::try_from_slice(self.bytes()).expect("a bundled font is valid");
        if let Some(weight) = self.weight() {
            assert!(face.set_variation(b"wght", weight), "a bundled variable font has a weight axis");
        }
        face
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

/// What shows: all lines at once, or one line or one word at a time, the next on every beat or bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Advance {
    #[default]
    All,
    Beat,
    Bar,
    WordBeat,
    WordBar,
}

impl Advance {
    pub const ALL: [Advance; 5] = [Advance::All, Advance::Beat, Advance::Bar, Advance::WordBeat, Advance::WordBar];

    pub fn name(self) -> &'static str {
        match self {
            Advance::All => "All lines",
            Advance::Beat => "Line a beat",
            Advance::Bar => "Line a bar",
            Advance::WordBeat => "Word a beat",
            Advance::WordBar => "Word a bar",
        }
    }

    /// Beats a line or word shows for; None shows every line.
    fn beats(self) -> Option<f32> {
        match self {
            Advance::All => None,
            Advance::Beat | Advance::WordBeat => Some(1.0),
            Advance::Bar | Advance::WordBar => Some(crate::beats_per_bar()),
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
    /// A font file of the user's, drawn instead of `font`; while it can't be read `font` stands in. It is
    /// media: relink, Collect and the missing mark follow it (`clip_paths` in the UI).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_file: Option<String>,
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
            font_file: None,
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
    /// What a patch's Text node starts with: `lines` in pure white, so they mask and tint cleanly.
    pub(crate) fn white(lines: String) -> Text {
        Text { lines, colour: [1.0; 3].into(), ..Text::default() }
    }

    /// `Show::mend`'s part: its colour within 0..1, no NaN.
    pub(crate) fn mend(&mut self) {
        self.colour.mend();
        if !self.every.is_finite() {
            self.every = Text::default().every;
        }
        self.font_file.take_if(|path| path.is_empty());
    }

    /// Whether its font file is still being read, so it can't be drawn yet.
    pub(crate) fn font_loading(&self) -> bool {
        self.font_file.as_deref().is_some_and(|path| matches!(font_file(path), FontFile::Loading))
    }

    /// The lines that show now (or the one line or word), with their tokens (`TOKENS`) filled in.
    pub fn shown(&self, signals: &Signals) -> Vec<String> {
        let lines: Vec<&str> = match self.advance {
            Advance::WordBeat | Advance::WordBar => self.lines.split_whitespace().collect(),
            _ => self.lines.lines().collect(),
        };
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

/// Lines drawn by `raster`: RGBA rows (red how much of the pixel a letter covers, green how deep inside it the
/// pixel is, 0..1 of `deepest`), their size, and the deepest pixel's distance to its letter's edge in pixels (0
/// where no depth was asked for).
pub(crate) struct Raster {
    pub(crate) pixels: Vec<u8>,
    pub(crate) size: (u32, u32),
    pub(crate) deepest: f32,
}

/// `lines` drawn `LINE_PIXELS` a line, every line as high as the next, aligned, with `tracking` (0..1, a share of
/// the line's height) between letters, and their depth if they will be `outlined`. An empty text is 1 × 1.
pub(crate) fn raster(lines: &[&str], font: &impl ab_glyph::Font, align: Align, tracking: f32, outlined: bool) -> Raster {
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
        return Raster { pixels: vec![0; 4], size: (1, 1), deepest: 0.0 };
    }
    let (width, height) = (width.min(MOST_PIXELS), height.min(MOST_PIXELS));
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
    let depths = if outlined { depth::depths(&coverage, width as usize) } else { Vec::new() };
    let deepest = depths.iter().copied().fold(0.0, f32::max);
    let byte = |v: f32| (v * 255.0).round() as u8;
    let pixels = (coverage.iter().enumerate())
        .flat_map(|(at, c)| [byte(*c), depths.get(at).map_or(0, |depth| byte(depth / deepest.max(1e-3))), 0, 255])
        .collect();
    Raster { pixels, size: (width, height), deepest }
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
        let draw = |lines: &[&str], tracking| raster(lines, &Font::RussoOne.face(), Align::Centre, tracking, false);
        let Raster { pixels, size: (width, height), .. } = draw(&["I"], 0.0);
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        assert!(pixels.chunks(4).any(|p| p[0] == 255), "the letter is drawn");
        assert!(draw(&["II"], 1.0).size.0 > draw(&["II"], 0.0).size.0, "tracking spaces the letters");
        assert_eq!(draw(&[], 0.0).size, (1, 1));
        let most = draw(&["I"; MOST_LINES], 0.0).size.1;
        assert!(most < MOST_PIXELS && most.is_multiple_of(MOST_LINES as u32), "every line has its row, none cut: {most}");
    }

    #[test]
    fn words_advance_across_lines_and_none_show_nothing() {
        let at = |beat| Signals { beat, bpm: 174.0, ..Signals::default() };
        let text = Text { lines: "MAKE  SOME\n\nNOISE {bpm}".into(), advance: Advance::WordBeat, ..Text::default() };
        let words = [0.0, 1.0, 2.0, 3.0, 4.0].map(|beat| text.shown(&at(beat)).join("|"));
        assert_eq!(words, ["MAKE", "SOME", "NOISE", "174", "MAKE"]);
        let by_bar = Text { advance: Advance::WordBar, ..text.clone() };
        assert_eq!((by_bar.shown(&at(3.9)), by_bar.shown(&at(4.0))), (vec!["MAKE".to_string()], vec!["SOME".to_string()]));
        assert!(Text { lines: " \n ".into(), ..text }.shown(&at(1.0)).is_empty());
    }

    /// Every bundled font draws (a variable one's weight is set, or `raster` panics), and they are
    /// the fonts 3D text offers, in the same order.
    #[test]
    fn every_font_draws_and_3d_text_has_the_same() {
        let lit = |font: Font| {
            let drawn = raster(&["Fraktvred"], &font.face(), Align::Centre, 0.0, false);
            drawn.pixels.chunks(4).filter(|p| p[0] > 127).count()
        };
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
