//! The text sources (user, 2026-12-29): a name on screen in one drag and typing, with room to go from a plain
//! event title to a cheesy logo. Each is an ordinary Text clip with the engine's effect of the same name on it, so
//! every value can be moved, modulated and mapped; `LOOKS` are three settings of it to start from.
use engine::{Advance, Clip, Effect, Font, Param, Text};

/// The sources by name (`clips::CUSTOM` lists them too), each also the effect that draws it, with what the browser
/// says about it.
const SOURCES: [(&str, &str); 4] = [
    ("Text backdrop", "Your words on a moving ground: glow, lines, dots, or a burst on the beat. Type them in the inspector."),
    ("Text surface", "Your words with light on the letters: a sheen, two colours, chrome or neon. Type them in the inspector."),
    ("Text copies", "Your words with copies behind: outlines, a shadow or a rainbow trail. Type them in the inspector."),
    ("Text motion", "Your words moving: a slow drift, a sliced cut or a glitch. Type them in the inspector."),
];

/// The settings each source offers, from one that can stay on screen for hours to one that hits on every beat.
pub const LOOKS: [&str; 3] = ["Plain", "Bolder", "Cheesy"];

const WHITE: [f32; 3] = [1.0; 3];

/// What the browser says about the source called `name`; None for any other source.
pub fn about(name: &str) -> Option<&'static str> {
    SOURCES.iter().find(|(source, _)| *source == name).map(|(_, about)| *about)
}

/// The source called `name`, ready to play in its plain look; None for any other source.
pub fn source(name: &str) -> Option<Clip> {
    let (kind, _) = SOURCES.iter().find(|(source, _)| *source == name)?;
    let text = Text { lines: "Your Event".into(), ..Text::default() };
    let mut clip = Clip { text: Some(text), generator: (*kind).into(), ..Clip::text() };
    apply(&mut clip, 0);
    Some(clip)
}

/// Give a clip of one of these sources look `index`: its font, size, tracking, colour and advance, and its effects.
/// The words, their place and any effect the user added stay.
pub fn apply(clip: &mut Clip, index: usize) {
    let Some(look) = look(&clip.generator, index) else { return };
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
    (0..LOOKS.len()).find(|index| look(&clip.generator, *index).is_some_and(|look| clip.effects.starts_with(&look.effects)))
}

/// Whether `clip` is one of these sources, so its inspector offers `LOOKS`.
pub fn has_looks(clip: &Clip) -> bool {
    clip.text.is_some() && about(&clip.generator).is_some()
}

struct Look {
    font: Font,
    size: f32,
    tracking: f32,
    colour: [f32; 3],
    advance: Advance,
    effects: Vec<Effect>,
}

/// Look `index` of the source `name`. Every value is a guess, set from stills.
fn look(name: &str, index: usize) -> Option<Look> {
    let plain = |size, effects| Look { font: Font::Inter, size, tracking: 0.03, colour: WHITE, advance: Advance::All, effects };
    let loud = |font, size, effects| Look { font, tracking: 0.1, ..plain(size, effects) };
    Some(match (name, index) {
        ("Text backdrop", 0) => plain(0.5, vec![effect(name, &[0.125, 0.125, 0.75], &[[0.2, 0.52, 1.0], [0.2, 0.9, 1.0]])]),
        ("Text backdrop", 1) => {
            loud(Font::ArchivoBlack, 0.44, vec![effect(name, &[0.376, 0.376, 0.85], &[[1.0, 0.2, 0.87], [1.0, 0.2, 0.3]])])
        }
        ("Text backdrop", 2) => Look {
            advance: Advance::WordBeat,
            ..loud(Font::Anton, 0.8, vec![effect(name, &[0.627, 0.125, 1.0, 0.0, 0.0, 0.0, 1.0], &[WHITE])])
        },
        ("Text surface", 0) => plain(0.5, vec![effect(name, &[], &[]), bloom(None)]),
        ("Text surface", 1) => {
            let colours = [[0.4, 0.9, 1.0], [0.95, 0.4, 1.0]];
            loud(Font::Unbounded, 0.4, vec![effect(name, &[0.15, 0.5, 1.0, 0.35], &colours), bloom(Some([0.1, 0.0, 0.5]))])
        }
        ("Text surface", 2) => Look {
            colour: [1.0, 0.2, 0.65],
            ..loud(Font::Monoton, 0.5, vec![effect(name, &[0.15, 0.5, 0.0, 0.0, 0.125, 0.0, 0.4], &[]), bloom(Some([0.9, 0.0, 0.6]))])
        },
        ("Text copies", 0) => plain(0.42, vec![effect(name, &[], &[])]),
        ("Text copies", 1) => {
            // 6 copies
            let values = [0.423, 0.27, 0.125, 1.0, 0.45, 0.0, 0.5];
            loud(Font::ArchivoBlack, 0.44, vec![effect(name, &values, &[[0.25, 1.0, 0.77]])])
        }
        ("Text copies", 2) => {
            // 10 copies
            loud(Font::ArchivoBlack, 0.42, vec![effect(name, &[0.731, 0.0, 0.25, 0.0, 0.3, 0.0, 0.0, 1.0, 1.0], &[])])
        }
        ("Text motion", 0) => plain(0.5, vec![effect(name, &[], &[[0.2, 0.45, 1.0]]), bloom(None)]),
        ("Text motion", 1) => {
            // 2 slices
            let values = [0.0, 0.0, 0.125, 0.065, 0.26, 0.0, 0.0, 0.45];
            loud(Font::Anton, 0.7, vec![effect(name, &values, &[[1.0, 0.3, 0.2]]), bloom(None)])
        }
        ("Text motion", 2) => {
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
        for (name, _) in SOURCES {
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

    /// Writes a show with every look in a column of its own, a row per source, to `FRAKTVLIZER_SHOW`, to look at
    /// (`cargo shot`, `cargo show-perf`).
    #[test]
    #[ignore = "writes a show file"]
    fn write_a_show_of_every_look() {
        let Ok(path) = std::env::var("FRAKTVLIZER_SHOW") else { return };
        let mut show = engine::Show::new();
        show.layers = (SOURCES.iter().zip(1..))
            .map(|((name, _), number)| {
                let clips = (0..LOOKS.len()).map(|index| {
                    let mut clip = source(name)?;
                    apply(&mut clip, index);
                    Some(clip)
                });
                engine::Layer { clips: clips.collect(), playing: Some(0), ..engine::Layer::new(name, number) }
            })
            .collect();
        show.save(path.as_ref()).unwrap();
    }
}
