//! The look of the control window: colours, type and egui's own widget colours, after the
//! "Console" redesign (direction A, locked with the user 2026-11-11). Every painted control in `widgets.rs` uses these.
use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Shadow, Stroke, Vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const GROUND: Color32 = Color32::from_rgb(0x0e, 0x11, 0x16);
/// Panels and strips.
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x18, 0x1f);
/// A button or menu at rest.
pub const CONTROL: Color32 = Color32::from_rgb(0x1b, 0x1f, 0x27);
/// A button hovered, a key chip, an unlit beat square.
pub const RAISED: Color32 = Color32::from_rgb(0x25, 0x2a, 0x34);
/// The inside of a value box or text field.
pub const WELL: Color32 = Color32::from_rgb(0x0a, 0x0c, 0x10);
/// An empty clip slot.
pub const SLOT: Color32 = Color32::from_rgb(0x11, 0x14, 0x1a);
/// The filled part of a value box, and while it is dragged.
pub const FILL: Color32 = Color32::from_rgb(0x32, 0x38, 0x44);
pub const FILL_ACTIVE: Color32 = Color32::from_rgb(0x3d, 0x44, 0x52);
/// A value box's fill at rest: FILL at about 56 %, so the labels lead; dragging brings FILL_ACTIVE.
pub const FILL_QUIET: Color32 = Color32::from_rgba_premultiplied(28, 32, 38, 143);
pub const FG: Color32 = Color32::from_rgb(0xf8, 0xf5, 0xf2);
pub const DIM: Color32 = Color32::from_rgb(0xc9, 0xc4, 0xbe);
pub const MUTE: Color32 = Color32::from_rgb(0x9a, 0x94, 0x8e);
/// Line numbers, free keys, a menu's key column: the faintest text, 4.5:1 on PANEL.
pub const FAINT: Color32 = Color32::from_rgb(0x85, 0x80, 0x7a);
/// The parchment at 10%, 28% and 6%: hairlines, a hovered border, row separators.
pub const LINE: Color32 = Color32::from_rgba_premultiplied(25, 25, 24, 26);
pub const LINE_STRONG: Color32 = Color32::from_rgba_premultiplied(69, 69, 68, 71);
pub const LINE_FAINT: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);

/// The accent: a pair of colours with one job each. `on` fills what is switched on (a lit toggle,
/// Auto, Snap, Record; white text on it); picked is RAISED + a `focus` edge, never `on`. `focus` marks
/// focus, picked, playing and modulation, light enough for text and outlines on the ground.
/// Everything else (ground, text, ORANGE, RED, the Patch and Lights colours) never changes with it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Accent {
    /// Saved in the settings file by this name, so reordering `ACCENTS` keeps everyone's choice.
    pub name: &'static str,
    pub on: Color32,
    pub focus: Color32,
}

/// The accents to pick (Settings › Theme); the first is the default, and what an unknown name means.
/// No amber, yellow or red pair: those read as ORANGE or RED (`accents_stay_readable_and_clear_of_warnings`).
/// The four after Violet are first values, the user to judge from screenshots (2026-11-23).
pub const ACCENTS: &[Accent] = &[
    Accent { name: "Violet", on: Color32::from_rgb(0x47, 0x0f, 0xf4), focus: Color32::from_rgb(0x8a, 0x6c, 0xff) },
    Accent { name: "Blue", on: Color32::from_rgb(0x1d, 0x4e, 0xd8), focus: Color32::from_rgb(0x6f, 0x9c, 0xff) },
    Accent { name: "Cyan", on: Color32::from_rgb(0x00, 0x70, 0x8c), focus: Color32::from_rgb(0x4c, 0xc9, 0xec) },
    Accent { name: "Green", on: Color32::from_rgb(0x0f, 0x7a, 0x45), focus: Color32::from_rgb(0x4f, 0xd0, 0x8a) },
    Accent { name: "Magenta", on: Color32::from_rgb(0xa8, 0x12, 0x8f), focus: Color32::from_rgb(0xee, 0x6f, 0xdc) },
];

/// The index into `ACCENTS` in use. Process-wide so the 150-odd painting sites need no `ctx`.
#[cfg(not(test))]
static CURRENT: AtomicUsize = AtomicUsize::new(0);
// one per test thread: tests run in parallel, and one switching the accent would change the
// colours another compares (a lights test reads focus() twice)
#[cfg(test)]
thread_local! { static CURRENT: AtomicUsize = const { AtomicUsize::new(0) }; }

/// Use the accent named `name` (the first one when no accent has that name). Call `visuals` after it,
/// so egui's own selection, cursor and active border follow.
pub fn set_accent(name: &str) {
    let index = ACCENTS.iter().position(|accent| accent.name == name).unwrap_or(0);
    #[cfg(not(test))]
    CURRENT.store(index, Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|current| current.store(index, Ordering::Relaxed));
}
pub fn accent() -> Accent {
    #[cfg(not(test))]
    let index = CURRENT.load(Ordering::Relaxed);
    #[cfg(test)]
    let index = CURRENT.with(|current| current.load(Ordering::Relaxed));
    ACCENTS[index.min(ACCENTS.len() - 1)]
}
/// The accent's fill for what is on, and nothing else.
pub fn on() -> Color32 {
    accent().on
}
/// The accent's colour for focus, picked, playing and modulation; also the edge of a picked option
/// (`widgets::picked_tab`, `widgets::picked_row`), `PICKED_EDGE_WIDTH` wide on RAISED.
pub fn focus() -> Color32 {
    accent().focus
}
pub const PICKED_EDGE_WIDTH: f32 = 2.0;
/// The modulation range in a value box, the Map mode tint, Autopilot's next column: focus at 18 %.
pub fn focus_band() -> Color32 {
    focus().gamma_multiply(0.18)
}
/// A dialog's default answer (`Button::default`).
pub fn default_tint() -> Color32 {
    glow(CONTROL, 0.38, 0.256)
}
/// The ↵ chip on the default answer.
pub fn default_key() -> Color32 {
    glow(CONTROL, 0.74, 0.338)
}
/// An empty clip slot something is dragged over.
pub fn drop_tint() -> Color32 {
    glow(SLOT, 0.02, 0.16)
}
/// `base` darkened to `keep` plus `focus` at `strength`: the Violet board's hand-mixed tints, fitted as
/// one recipe so they follow the accent (a plain mix of `base` and `focus` came out up to 6 levels off).
fn glow(base: Color32, keep: f32, strength: f32) -> Color32 {
    let mix = |base: u8, focus: u8| (base as f32 * keep + focus as f32 * strength).round().min(255.0) as u8;
    let focus = focus();
    Color32::from_rgb(mix(base.r(), focus.r()), mix(base.g(), focus.g()), mix(base.b(), focus.b()))
}
/// A destructive button or menu item under the pointer: its red text on a dark red ground.
pub const DANGER_HOVER: Color32 = Color32::from_rgb(0x3a, 0x17, 0x14);
/// A destructive button held down.
pub const DANGER_PRESSED: Color32 = Color32::from_rgb(0x2a, 0x10, 0x0e);
/// The ground under a canvas or monitor area in a middle column (Patch's board, the Lights canvas).
pub const STAGE: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x11);
/// An input's activity lamp while nothing comes in (Control's input rows and mapping table). The toggle
/// button's lamp is its own, `FAINT` dimmed, on a button's fill.
pub const LAMP_OFF: Color32 = Color32::from_rgb(0x3a, 0x40, 0x4b);
/// The dimming over the window while a modal dialog asks (GROUND at 50 %), everywhere but the Program
/// and Preview monitors: the show is never hidden by a question.
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(7, 8, 11, 128);
/// A warning, and "the output is not the show" (Blackout, Test pattern, Editing on output).
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x9e, 0x66);
/// The ground of a button armed by a first click.
pub const ARMED: Color32 = Color32::from_rgb(0x2a, 0x1d, 0x14);
/// An error, a destructive menu item.
pub const RED: Color32 = Color32::from_rgb(0xff, 0x5f, 0x52);
/// An audio meter's fine range, quiet to loud: muted steel blue, so only ORANGE (hot) and RED
/// (clipping) draw the eye (user, 2026-11-15: "informative, not flashy, but not black and white").
pub const METER_LOW: Color32 = Color32::from_rgb(0x4a, 0x5a, 0x6b);
pub const METER_HIGH: Color32 = Color32::from_rgb(0x8f, 0xa3, 0xb5);

/// Patch node categories: generate, filter, operate, shader, output, live (from outside the app).
pub const GEN: Color32 = Color32::from_rgb(0x2b, 0xb3, 0xa3);
pub const FX: Color32 = Color32::from_rgb(0x5b, 0x8d, 0xef);
pub const OP: Color32 = Color32::from_rgb(0xc8, 0x6b, 0xd1);
pub const WGSL: Color32 = Color32::from_rgb(0xa3, 0xc2, 0x4a);
pub const OUT: Color32 = Color32::from_rgb(0xc9, 0xc4, 0xbe);
pub const LIVE: Color32 = Color32::from_rgb(0x5c, 0xcf, 0xf0);

/// DMX lights by kind: par, pixel bar, strobe, mover (Lights plan P1). Kept apart from the Patch colours
/// and from orange and red; checked in deuteranopia and protanopia simulation (2026-11-21: the board's mint
/// read as the cream, so the bar is lime). Never the only cue: the grid numbers each light.
pub const LIGHT_PAR: Color32 = Color32::from_rgb(0xe8, 0x89, 0xb5);
pub const LIGHT_BAR: Color32 = Color32::from_rgb(0xe8, 0xff, 0x19);
pub const LIGHT_STROBE: Color32 = Color32::from_rgb(0xe6, 0xdf, 0xc8);
pub const LIGHT_MOVER: Color32 = Color32::from_rgb(0x6f, 0xb3, 0xff);
/// Foggers and hazers: a cool grey, lighter than FAINT so it never reads as a missing light.
pub const LIGHT_FOG: Color32 = Color32::from_rgb(0xa8, 0xb4, 0xbf);
/// LED panels: a magenta, at least 25 (CIELAB) from every light colour, the accents, orange and red in
/// Machado deuteranopia and protanopia simulation (2026-12-05: a teal fell onto the par's pink).
pub const LIGHT_PANEL: Color32 = Color32::from_rgb(0xbf, 0x26, 0xa8);

/// Window width under which the side columns stack under the middle one.
pub const NARROW: f32 = 1000.0;
/// The middle column's least width beside both side columns; under it (from `NARROW`) the left
/// column folds into the right one. At 464 px (1024 wide) Output's toolbar ran off its left edge,
/// Capture's footer printed over itself and Control's Target column showed five letters.
pub const MIDDLE_MIN: f32 = 640.0;
/// Every row, button and value box.
pub const ROW: f32 = 22.0;
/// Between readouts side by side (`meta::Meta`): the space alone tells them apart.
pub const META_GAP: f32 = 16.0;
/// Between a readout's label in capitals and its value, and a key chip and what it does.
pub const META_KEY_GAP: f32 = 6.0;
/// A `meta::Meta` row's height.
pub const META_HEIGHT: f32 = 16.0;

/// The type scale: the sizes words and numbers are set in. New text takes one of these, so "which size?" has
/// one answer; older call sites with a bare number move over a workspace at a time.
/// Rows, buttons, names, egui's Body.
pub const TYPE_TEXT: f32 = 12.0;
/// A group inside a panel (`widgets::group_heading`).
pub const TYPE_GROUP: f32 = 11.5;
/// Notes, side text, Info View sentences.
pub const TYPE_NOTE: f32 = 11.0;
/// A panel's strip in capitals (`caps`), and the least size for words (app-design: "nothing below 10.5 px
/// for words"), held by `no_words_below_the_floor`.
pub const TYPE_CAPS: f32 = 10.5;
/// Tags and key chips, in Geist Mono (`widgets::tag`).
pub const TYPE_TAG: f32 = 10.0;
/// A dialog's or page's title.
pub const TYPE_TITLE: f32 = 13.0;
/// An empty middle column's title, sentence and landing line (`widgets::Stage`; Patch's board
/// "No patch in the show yet", 2026-11-24): the one place type is set large, a page with nothing else on it.
pub const TYPE_EMPTY_TITLE: f32 = 21.0;
pub const TYPE_EMPTY_BODY: f32 = 15.0;
pub const TYPE_EMPTY_LANDS: f32 = 13.0;

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
/// Numbers that change while you watch, so they never jitter in width.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-medium".into()))
}
/// Russo One, for the wordmark only.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

/// A bundled text font by its name (`engine::FONTS`), to show the name in its own font, sized so its
/// letters cover as much as Inter's at a menu row's 12 px (`Font::letter_area`; at 12 px narrow Bebas
/// Neue was hard to read, wide Press Start 2P loud); None for anything else (a font file of the
/// show's), which stays in Inter.
pub fn font_face(name: &str) -> Option<FontId> {
    static SIZES: std::sync::OnceLock<Vec<(&'static str, f32)>> = std::sync::OnceLock::new();
    let sizes = SIZES.get_or_init(|| {
        let inter = engine::Font::Inter.letter_area();
        let size = |font: engine::Font| (12.0 * (inter / font.letter_area()).sqrt()).clamp(10.0, 15.0);
        engine::Font::ALL.iter().map(|font| (font.name(), size(*font))).collect()
    });
    let (_, size) = sizes.iter().find(|(font, _)| *font == name)?;
    Some(FontId::new(*size, FontFamily::Name(name.into())))
}

/// The letter spacing of capitals (`caps`, `widgets::caps_job`): without it they read cramped.
pub const CAPS_SPACING: f32 = 0.84;

/// A section name: 10.5 px capitals, spaced, in mute.
pub fn caps(text: &str) -> RichText {
    RichText::new(text.to_uppercase()).font(semibold(TYPE_CAPS)).color(MUTE).extra_letter_spacing(CAPS_SPACING)
}

/// A group's name inside a panel, as a label: `widgets::group_heading`'s sentence case, medium, DIM.
pub fn group_label(text: &str) -> RichText {
    RichText::new(text).font(medium(TYPE_GROUP)).color(DIM)
}

/// The font files the app draws with, also embedded in the patch sheet's PDF.
pub const INTER: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM: &[u8] = include_bytes!("../fonts/Inter-Medium.ttf");
pub const GEIST_MONO: &[u8] = include_bytes!("../fonts/GeistMono-Regular.ttf");

/// Points Geist Mono is drawn lower than laid out, so mono numbers share Inter's baseline in mixed
/// readouts ("Screen 1 1920 × 1080"). A guess, judged on `render_mixed_baselines`.
pub const MONO_NUDGE: f32 = 0.5;

/// Fonts and egui's own widget colours (`visuals`), once at start. Inter for words, Geist Mono for live
/// numbers; egui's bundled fonts stay behind them for symbols neither has.
pub fn theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("inter", INTER),
        ("inter-medium", INTER_MEDIUM),
        ("inter-semibold", include_bytes!("../fonts/Inter-SemiBold.ttf")),
        ("geist-mono", GEIST_MONO),
        ("geist-mono-medium", include_bytes!("../fonts/GeistMono-Medium.ttf")),
        ("russo", include_bytes!("../fonts/RussoOne-Regular.ttf")),
    ] {
        let data = egui::FontData::from_static(bytes);
        // Geist Mono sits higher than Inter on a shared line: nudged down to one baseline (UI refresh, decision 17)
        let data =
            if name.starts_with("geist-mono") { data.tweak(egui::FontTweak { y_offset: MONO_NUDGE, ..Default::default() }) } else { data };
        fonts.font_data.insert(name.into(), Arc::new(data));
    }
    // Inter behind every family: Geist Mono has no ⌘ ⌥ ⌃, which the key chips show
    let fallback: Vec<String> =
        std::iter::once("inter".to_string()).chain(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default()).collect();
    let family =
        |first: &str| std::iter::once(first.to_string()).chain(fallback.iter().filter(|name| *name != first).cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family("inter"));
    fonts.families.insert(FontFamily::Monospace, family("geist-mono"));
    for (name, first) in
        [("medium", "inter-medium"), ("semibold", "inter-semibold"), ("mono-medium", "geist-mono-medium"), ("display", "russo")]
    {
        fonts.families.insert(FontFamily::Name(name.into()), family(first));
    }
    // the text fonts shows offer, each a family of its own named as the font is, so a font picker can
    // show every name in its font (`font_face`); a variable one at the weight it draws at
    for font in engine::Font::ALL {
        let mut data = egui::FontData::from_static(font.bytes());
        if let Some(weight) = font.weight() {
            data =
                data.tweak(egui::FontTweak { coords: egui::epaint::text::VariationCoords::new([(b"wght", weight)]), ..Default::default() });
        }
        fonts.font_data.insert(format!("text:{}", font.name()), Arc::new(data));
        fonts.families.insert(FontFamily::Name(font.name().into()), family(&format!("text:{}", font.name())));
    }
    ctx.set_fonts(fonts);
    // the interface size is a setting (File › Settings…); egui's own ⌘+ ⌘− ⌘0 would change it behind
    // the setting's back, and ⌘0 is the patch canvas's Zoom 100%
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    visuals(ctx);
}

/// egui's own sizes and widget colours, the accent's among them (selection, text cursor, an active
/// border). Again after `set_accent`; unlike `theme` it leaves the fonts, which are slow to load.
pub fn visuals(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        use egui::TextStyle::*;
        style.text_styles = [
            (Body, body(TYPE_TEXT)),
            (Button, body(TYPE_TEXT)),
            (Small, body(TYPE_NOTE)),
            (Monospace, mono(11.5)),
            (Heading, semibold(TYPE_TITLE)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(4.0, 4.0);
        style.spacing.button_padding = Vec2::new(10.0, 3.0);
        style.spacing.interact_size.y = ROW;
        style.spacing.menu_margin = egui::Margin::symmetric(0, 4);
        style.spacing.menu_spacing = 0.0;
        // a selectable label takes the clicks of what it sits on: a right-click on a layer's name opened no menu
        style.interaction.selectable_labels = false;
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = GROUND;
        visuals.window_fill = CONTROL;
        visuals.extreme_bg_color = WELL;
        visuals.text_edit_bg_color = Some(GROUND);
        visuals.window_stroke = Stroke::new(1.0, LINE_STRONG);
        visuals.window_corner_radius = 0.into();
        visuals.menu_corner_radius = 0.into();
        let shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(128) };
        (visuals.popup_shadow, visuals.window_shadow) = (shadow, shadow);
        visuals.selection.bg_fill = on();
        visuals.selection.stroke = Stroke::new(1.0, FG);
        visuals.text_cursor.stroke = Stroke::new(1.5, focus());
        let widgets = &mut visuals.widgets;
        for (state, fill, border, text) in [
            (&mut widgets.noninteractive, PANEL, LINE, DIM),
            (&mut widgets.inactive, WELL, LINE, DIM),
            (&mut widgets.hovered, WELL, LINE_STRONG, FG),
            (&mut widgets.active, WELL, focus(), FG),
            (&mut widgets.open, CONTROL, LINE_STRONG, FG),
        ] {
            state.corner_radius = 0.into();
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, text);
            state.expansion = 0.0;
        }
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, DIM);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No word is set below `TYPE_CAPS` (app-design's floor): every `body(`, `medium(` and `semibold(`
    /// with a number in the UI's own files. Geist Mono (`mono(`, `mono_medium(`) has its own floor,
    /// `TYPE_TAG`: tags and chips are mono 10 by design, and no number goes smaller.
    #[test]
    fn no_words_below_the_floor() {
        fn files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    files(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        let mut small = Vec::new();
        for path in found {
            let text = std::fs::read_to_string(&path).unwrap();
            for (font, floor) in
                [("body(", TYPE_CAPS), ("medium(", TYPE_CAPS), ("semibold(", TYPE_CAPS), ("mono(", TYPE_TAG), ("mono_medium(", TYPE_TAG)]
            {
                for (at, _) in text.match_indices(font) {
                    // `mono_medium(` is not `medium(`
                    if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &text[at + font.len()..];
                    let Some(number) = rest.split(')').next().and_then(|n| n.trim().parse::<f32>().ok()) else { continue };
                    if number < floor {
                        let line = text[..at].lines().count();
                        small.push(format!("{}:{line} {font}{number})", path.display()));
                    }
                }
            }
        }
        assert!(small.is_empty(), "words below {TYPE_CAPS} px, or mono below {TYPE_TAG}:\n{}", small.join("\n"));
    }

    /// The default accent keeps the tints the Console was approved with, now worked out from it.
    #[test]
    fn violet_keeps_its_hand_mixed_tints() {
        let off = |a: Color32, b: Color32| a.to_array().iter().zip(b.to_array()).map(|(x, y)| x.abs_diff(y)).max().unwrap();
        assert_eq!(ACCENTS[0].name, "Violet");
        assert_eq!(focus_band(), Color32::from_rgba_premultiplied(25, 19, 46, 46));
        assert!(off(default_tint(), Color32::from_rgb(0x2e, 0x26, 0x50)) <= 1, "{:?}", default_tint());
        assert!(off(default_key(), Color32::from_rgb(0x43, 0x3a, 0x73)) <= 1, "{:?}", default_key());
        // the drop target was bluer than violet itself; no recipe of focus gets nearer than this
        assert!(off(drop_tint(), Color32::from_rgb(0x15, 0x10, 0x30)) <= 7, "{:?}", drop_tint());
    }

    /// A settings file without an accent, or naming one no longer in the list, gets Violet.
    #[test]
    fn an_unknown_or_missing_accent_is_violet() {
        let older: crate::files::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(older.accent, "Violet");
        set_accent("Cyan");
        assert_eq!(accent().name, "Cyan");
        set_accent("Teal");
        assert_eq!(accent().name, "Violet");
    }

    fn luminance(colour: Color32) -> f32 {
        let channel = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(colour.r()) + 0.7152 * channel(colour.g()) + 0.0722 * channel(colour.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    fn hue(colour: Color32) -> f32 {
        egui::ecolor::Hsva::from(colour).h * 360.0
    }

    /// Every accent can be read: white on its `on`, its `focus` as text on PANEL; and neither looks
    /// like a warning or an error. Names are unique, since the settings file stores the name.
    #[test]
    fn accents_stay_readable_and_clear_of_warnings() {
        for accent in ACCENTS {
            let name = accent.name;
            assert!(contrast(Color32::WHITE, accent.on) >= 4.5, "{name}: white on its on");
            assert!(contrast(accent.focus, PANEL) >= 4.5, "{name}: its focus on PANEL");
            for colour in [accent.on, accent.focus] {
                for warning in [ORANGE, RED] {
                    let apart = (hue(colour) - hue(warning)).abs();
                    assert!(apart.min(360.0 - apart) >= 30.0, "{name} too near {warning:?}");
                }
            }
            assert_eq!(ACCENTS.iter().filter(|other| other.name == name).count(), 1);
        }
    }
}
