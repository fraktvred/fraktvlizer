//! The text sources (user, 2026-12-29): a name on screen in one drag and typing, with room to go from a plain
//! event title to a cheesy logo. Each is an ordinary Text clip with one of the engine's effects made for it, so
//! every value can be moved, modulated and mapped; `LOOKS` are three settings of it to start from.
//!
//! An Image clip wears the same looks as a logo (`apply_logo`; user, 2026-12-29: a client's logo in as few clicks as a
//! name, dark ones too).
use engine::{Advance, Clip, Effect, Font, Logo, Param, Text};

/// The sources by name (`clips::CUSTOM` lists them too), the effect that draws each, and what the browser says about it.
const SOURCES: [(&str, &str, &str); 4] = [
    ("Text backdrop", "Backdrop", "Your words on a moving ground: glow, lines, dots, or a burst on the beat. Type them in the inspector."),
    ("Text surface", "Surface", "Your words with light on the letters: a sheen, two colours, chrome or neon. Type them in the inspector."),
    ("Text copies", "Copies", "Your words with copies behind: outlines, a shadow or a rainbow trail. Type them in the inspector."),
    ("Text motion", "Motion", "Your words moving: a slow drift, a sliced cut or a glitch. Type them in the inspector."),
];

/// The settings each source offers, from one that can stay on screen for hours to one that hits on every beat.
pub const LOOKS: [&str; 3] = ["Plain", "Bolder", "Cheesy"];

const WHITE: [f32; 3] = [1.0; 3];

/// What the browser says about the source called `name`; None for any other source.
pub fn about(name: &str) -> Option<&'static str> {
    if name == "Logo" {
        return Some("A logo from a file, on a moving ground. Pick another look in the inspector. Works best on a see-through PNG.");
    }
    SOURCES.iter().find(|(source, ..)| *source == name).map(|(.., about)| *about)
}

/// The effect that draws the source called `name`; "" for any other source, which has no looks.
fn kind_of(name: &str) -> &'static str {
    SOURCES.iter().find(|(source, ..)| *source == name).map_or("", |(_, kind, _)| kind)
}

/// The source called `name`, ready to play in its plain look; None for any other source.
pub fn source(name: &str) -> Option<Clip> {
    let (source, ..) = SOURCES.iter().find(|(source, ..)| *source == name)?;
    let text = Text { lines: "Your Event".into(), ..Text::default() };
    let mut clip = Clip { text: Some(text), generator: (*source).into(), ..Clip::text() };
    apply(&mut clip, 0);
    Some(clip)
}

/// The Logo source: an Image clip of the picture at `path` in the first look, Backdrop at Plain.
pub fn logo(path: &std::path::Path) -> Clip {
    let mut clip = Clip::video(path);
    apply_logo(&mut clip, 1, 0);
    clip
}

/// Give a clip of one of these sources look `index`: its font, size, tracking, colour and advance, and its effects.
/// The words, their place and any effect the user added stay.
pub fn apply(clip: &mut Clip, index: usize) {
    let Some(look) = look(kind_of(&clip.generator), index) else { return };
    let Some(text) = &mut clip.text else { return };
    (text.font, text.font_file, text.advance, text.colour) = (look.font, None, look.advance, look.colour.into());
    // Size and Tracking; one a modulator moved starts at rest
    for (param, value) in clip.params.iter_mut().zip([look.size, look.tracking]) {
        *param = Param::new(value);
    }
    let added = std::mem::take(&mut clip.effects).into_iter().filter(|effect| !look.effects.iter().any(|own| own.kind == effect.kind));
    clip.effects = look.effects.iter().cloned().chain(added).collect();
}

/// Which look a clip's effects are at; None for another source, or once a value was moved.
pub fn picked(clip: &Clip) -> Option<usize> {
    let kind = kind_of(&clip.generator);
    (0..LOOKS.len()).find(|index| look(kind, *index).is_some_and(|look| clip.effects.starts_with(&look.effects)))
}

/// Whether `clip` is one of these sources, so its inspector offers `LOOKS`.
pub fn has_looks(clip: &Clip) -> bool {
    clip.text.is_some() && about(&clip.generator).is_some()
}

/// The looks an Image clip's inspector offers for a logo: none, then the effects of `SOURCES` in the browser's order.
pub const LOGO_KINDS: [&str; 5] = ["None", "Backdrop", "Copies", "Motion", "Surface"];

/// How large a picture still at its whole size becomes with its first look: room for copies, a bounce and the ground.
const LOGO_SIZE: f32 = 0.35;

fn logo_kind(index: usize) -> Option<&'static str> {
    LOGO_KINDS.get(index).copied().filter(|_| index > 0)
}

/// Which of `LOGO_KINDS` an Image clip wears, and which of `LOOKS` its effects are at (None once a value was moved).
pub fn logo_worn(clip: &Clip) -> (usize, Option<usize>) {
    let worn = |index: &usize| logo_kind(*index).is_some_and(|kind| clip.effects.iter().any(|effect| effect.kind == kind));
    let Some(index) = (1..LOGO_KINDS.len()).find(worn) else { return (0, None) };
    let kind = logo_kind(index).unwrap_or_default();
    let at = |look: &usize| {
        [Logo::Opaque, Logo::Light, Logo::Dark].iter().any(|logo| clip.effects.starts_with(&logo_effects(kind, *look, *logo)))
    };
    (index, (0..LOOKS.len()).find(at))
}

/// Give an Image clip look `look` of the `LOGO_KINDS` at `kind`, set for the logo it shows, or take its look off (0).
/// Any effect the user added stays.
pub fn apply_logo(clip: &mut Clip, kind: usize, look: usize) {
    // the look worn goes, and the Bloom that came with it
    if let Some(at) = clip.effects.iter().position(|effect| LOGO_KINDS[1..].contains(&effect.kind.as_str())) {
        let glows = logo_effects(&clip.effects[at].kind, 0, Logo::Light).len() > 1;
        clip.effects.remove(at);
        if glows && clip.effects.get(at).is_some_and(|effect| effect.kind == "Bloom") {
            clip.effects.remove(at);
        }
    }
    let (Some(kind), Some(path)) = (logo_kind(kind), &clip.video) else { return };
    let effects = logo_effects(kind, look, engine::logo(path));
    clip.effects.splice(0..0, effects);
    // see-through, as the look goes by the logo's shape; Size only where nobody set it
    if let Some(size) = clip.params.get_mut(0).filter(|size| **size == Param::new(engine::IMAGE_PARAMS[0].1)) {
        size.value = LOGO_SIZE;
    }
    if let Some(background) = clip.params.get_mut(5) {
        *background = Param::new(0.0);
    }
}

/// The effects of look `index` of `kind`, set for a logo: by its shape where it has one, and a dark one on a light
/// ground, or with its dark colours raised where the look is made of light. Guesses, set from stills.
fn logo_effects(kind: &str, index: usize, logo: Logo) -> Vec<Effect> {
    let Some(mut effects) = look(kind, index).map(|look| look.effects) else { return Vec::new() };
    let light_ground = logo == Logo::Dark && index < 2;
    if light_ground {
        // colours made for black are too pale on white
        let deep: &[[f32; 3]] = match (kind, index) {
            ("Surface", 1) => &[[0.0, 0.35, 0.85], [0.6, 0.0, 0.7]],
            ("Copies", 1) => &[[0.0, 0.55, 0.4]],
            _ => &[],
        };
        if !deep.is_empty() {
            effects[0].colours = deep.iter().map(|colour| (*colour).into()).collect();
        }
    }
    if let Some(matte) = effects[0].params.last_mut() {
        matte.value = match logo {
            Logo::Opaque => 0.0,
            Logo::Light => 0.375,
            Logo::Dark if light_ground => 0.625,
            Logo::Dark => 0.875,
        };
    }
    if let Some(bloom) = effects.get_mut(1) {
        // a light ground would glow whole, and a logo's areas are larger than letters
        bloom.enabled &= !light_ground;
        bloom.params[0].value *= 0.5;
    }
    effects
}

struct Look {
    font: Font,
    size: f32,
    tracking: f32,
    colour: [f32; 3],
    advance: Advance,
    effects: Vec<Effect>,
}

/// Look `index` of the effect `name`. Every value is a guess, set from stills.
fn look(name: &str, index: usize) -> Option<Look> {
    let plain = |size, effects| Look { font: Font::Inter, size, tracking: 0.03, colour: WHITE, advance: Advance::All, effects };
    let loud = |font, size, effects| Look { font, tracking: 0.1, ..plain(size, effects) };
    Some(match (name, index) {
        ("Backdrop", 0) => plain(0.5, vec![effect(name, &[0.125, 0.125, 0.75], &[[0.2, 0.52, 1.0], [0.2, 0.9, 1.0]])]),
        ("Backdrop", 1) => loud(Font::ArchivoBlack, 0.44, vec![effect(name, &[0.376, 0.376, 0.85], &[[1.0, 0.2, 0.87], [1.0, 0.2, 0.3]])]),
        ("Backdrop", 2) => Look {
            advance: Advance::WordBeat,
            ..loud(Font::Anton, 0.8, vec![effect(name, &[0.627, 0.125, 1.0, 0.0, 0.0, 0.0, 1.0], &[WHITE])])
        },
        ("Surface", 0) => plain(0.5, vec![effect(name, &[], &[]), bloom(None)]),
        ("Surface", 1) => {
            let colours = [[0.4, 0.9, 1.0], [0.95, 0.4, 1.0]];
            loud(Font::Unbounded, 0.4, vec![effect(name, &[0.15, 0.5, 1.0, 0.35], &colours), bloom(Some([0.1, 0.0, 0.5]))])
        }
        ("Surface", 2) => Look {
            colour: [1.0, 0.2, 0.65],
            ..loud(Font::Monoton, 0.5, vec![effect(name, &[0.15, 0.5, 0.0, 0.0, 0.125, 0.0, 0.4], &[]), bloom(Some([0.9, 0.0, 0.6]))])
        },
        ("Copies", 0) => plain(0.42, vec![effect(name, &[], &[])]),
        ("Copies", 1) => {
            // 6 copies
            let values = [0.423, 0.27, 0.125, 1.0, 0.45, 0.0, 0.5];
            loud(Font::ArchivoBlack, 0.44, vec![effect(name, &values, &[[0.25, 1.0, 0.77]])])
        }
        ("Copies", 2) => {
            // 10 copies
            loud(Font::ArchivoBlack, 0.42, vec![effect(name, &[0.731, 0.0, 0.25, 0.0, 0.3, 0.0, 0.0, 1.0, 1.0], &[])])
        }
        ("Motion", 0) => plain(0.5, vec![effect(name, &[], &[[0.2, 0.45, 1.0]]), bloom(None)]),
        ("Motion", 1) => {
            // 2 slices
            let values = [0.0, 0.0, 0.125, 0.065, 0.26, 0.0, 0.0, 0.45];
            loud(Font::Anton, 0.7, vec![effect(name, &values, &[[1.0, 0.3, 0.2]]), bloom(None)])
        }
        ("Motion", 2) => {
            // 7 slices
            let values = [0.0, 0.0, 0.125, 0.283, 0.55, 0.6, 0.0, 0.0];
            loud(Font::Anton, 0.7, vec![effect(name, &values, &[]), bloom(Some([0.3, 0.0, 0.5]))])
        }
        _ => return None,
    })
}

/// The effect `kind` with its first values set, the rest at their defaults, in its own `colours`.
fn effect(kind: &str, values: &[f32], colours: &[[f32; 3]]) -> Effect {
    let mut effect = Effect::new(kind).expect("a text look's effect exists");
    for (param, value) in effect.params.iter_mut().zip(values) {
        param.value = *value;
    }
    effect.colours = colours.iter().map(|colour| (*colour).into()).collect();
    effect
}

/// The glow after the letters. Off where a look has none, so a mapping onto an effect behind it keeps its place
/// when the look changes.
fn bloom(values: Option<[f32; 3]>) -> Effect {
    Effect { enabled: values.is_some(), ..effect("Bloom", &values.unwrap_or([0.3, 0.0, 0.5]), &[]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_keeps_the_words_and_added_effects_and_mend_leaves_it_alone() {
        for (name, ..) in SOURCES {
            assert!(crate::clips::CUSTOM.contains(&name), "{name}");
            let mut clip = source(name).unwrap();
            assert_eq!((clip.title(), picked(&clip)), (name.into(), Some(0)));
            clip.text.as_mut().unwrap().lines = "ANNA".into();
            clip.params[3].value = 0.8;
            clip.effects.push(Effect::new("Hue").unwrap());
            for index in [1, 2, 0] {
                apply(&mut clip, index);
                assert_eq!(picked(&clip), Some(index), "{name}");
                assert_eq!((clip.text.as_ref().unwrap().lines.as_str(), clip.params[3].value), ("ANNA", 0.8), "{name}");
                assert_eq!(clip.effects.iter().filter(|effect| effect.kind == "Hue").count(), 1, "{name}");
                let mut show = engine::Show::new();
                show.layers = vec![engine::Layer { clips: vec![Some(clip.clone())], ..engine::Layer::new("Text", 1) }];
                show.mend();
                assert_eq!(show.layers[0].clips[0].as_ref(), Some(&clip), "{name} {index}");
            }
            clip.effects[0].params[0].value = 0.9;
            assert_eq!(picked(&clip), None, "a moved value is no look");
        }
        assert!(!has_looks(&Clip::text()));
    }

    #[test]
    fn a_logo_wears_one_look_at_a_time_and_keeps_added_effects() {
        let mut clip = logo("/gone/logo.png".as_ref());
        assert_eq!(logo_worn(&clip), (1, Some(0)));
        clip.effects = vec![Effect::new("Hue").unwrap()];
        for kind in [4, 1, 3, 2] {
            for look in [2, 0, 1] {
                apply_logo(&mut clip, kind, look);
                assert_eq!(logo_worn(&clip), (kind, Some(look)));
            }
        }
        assert_eq!(clip.params[0].value, LOGO_SIZE);
        clip.params[0].value = 0.6;
        apply_logo(&mut clip, 4, 2);
        assert_eq!(clip.params[0].value, 0.6, "a size set by hand stays");
        apply_logo(&mut clip, 0, 0);
        assert_eq!((logo_worn(&clip), clip.effects.len(), clip.effects[0].kind.as_str()), ((0, None), 1, "Hue"));
        for kind in SOURCES.map(|(_, kind, _)| kind) {
            for look in 0..LOOKS.len() {
                for logo in [Logo::Opaque, Logo::Light, Logo::Dark] {
                    let effects = logo_effects(kind, look, logo);
                    let def = engine::EFFECTS.iter().find(|def| def.name == kind).unwrap();
                    assert_eq!((effects[0].params.len(), def.params.last().unwrap().0), (def.params.len(), "Matte"), "{kind}");
                }
            }
        }
    }

    /// Writes a show with every look in a column of its own, a row per source, to `FRAKTVLIZER_SHOW`, to look at
    /// (`cargo shot`, `cargo show-perf`). `FRAKTVLIZER_LOGO` a picture's path: on that picture instead of words.
    #[test]
    #[ignore = "writes a show file"]
    fn write_a_show_of_every_look() {
        let Ok(path) = std::env::var("FRAKTVLIZER_SHOW") else { return };
        let logo = std::env::var("FRAKTVLIZER_LOGO").ok();
        let mut show = engine::Show::new();
        show.layers = (SOURCES.iter().zip(1..))
            .map(|((name, effect, _), number)| {
                let clips = (0..LOOKS.len()).map(|index| {
                    let mut clip = source(name)?;
                    apply(&mut clip, index);
                    if let Some(logo) = &logo {
                        clip = Clip::video(logo.as_ref());
                        let kind = (0..LOGO_KINDS.len()).find(|kind| logo_kind(*kind) == Some(*effect))?;
                        apply_logo(&mut clip, kind, index);
                    }
                    Some(clip)
                });
                engine::Layer { clips: clips.collect(), playing: Some(0), ..engine::Layer::new(name, number) }
            })
            .collect();
        show.save(path.as_ref()).unwrap();
    }
}
