//! Text logos: ready-made animated text sources (user, 2026-12-29), so a name on screen takes one drag and
//! typing. Each is an ordinary Text clip with effects and modulation, all of it open to change in the inspector.
use engine::{Advance, Clip, Effect, Font, Modulation, Param, Shape, Source, Text};

/// The logos by source name (`clips::CUSTOM` lists them too), with what the browser says about each.
const LOGOS: [(&str, &str); 4] = [
    ("Logo echo", "Your words bouncing on the beat with a rainbow trail. Type them in the inspector."),
    ("Logo glitch", "Your words torn into bands and colour fringes on the beat. Type them in the inspector."),
    ("Logo neon", "Your words as a glowing neon sign that flickers. Type them in the inspector."),
    ("Logo punch", "Your words one at a time, each hitting on its beat. Type them in the inspector."),
];

/// What the browser says about the logo called `name`; None for any other source.
pub fn about(name: &str) -> Option<&'static str> {
    LOGOS.iter().find(|(logo, _)| *logo == name).map(|(_, about)| *about)
}

/// The logo called `name`, ready to play; None for any other source.
pub fn logo(name: &str) -> Option<Clip> {
    // Size and Y of the words, then the look
    let (size, y, text, effects) = match name {
        "Logo echo" => (
            0.4,
            moved(0.35, 0.3, Shape::Sine, 2.0),
            Text { font: Font::ArchivoBlack, ..words([1.0, 1.0, 1.0]) },
            vec![effect("RGB delay", &[still(0.35), still(0.0), still(0.0), still(0.0), still(1.0)])],
        ),
        "Logo glitch" => (
            0.7,
            still(0.5),
            Text { font: Font::Anton, ..words([1.0, 1.0, 1.0]) },
            vec![
                effect("Slice glitch", &[still(0.3), moved(0.0, 0.2, Shape::Decay, 1.0), still(0.5), still(0.5)]),
                effect("RGB split", &[still(0.2), still(0.0), still(0.0), moved(0.0, 0.3, Shape::Decay, 2.0), still(0.75)]),
                effect("Bloom", &[still(0.3)]),
            ],
        ),
        "Logo neon" => {
            let flicker = Modulation { source: Source::Random, amount: 1.0, shape: Shape::Square, beats: 0.25, ..Modulation::default() };
            let mut text = Text { font: Font::Monoton, ..words([1.0, 0.2, 0.65]) };
            // past 1 most of the time, so it burns steadily and dips now and then
            text.colour.brightness = Param { value: 0.6, modulation: Some(flicker) };
            (0.5, still(0.5), text, vec![effect("Bloom", &[still(0.9), still(0.0), still(0.6)])])
        }
        "Logo punch" => (
            0.8,
            still(0.5),
            Text { font: Font::Anton, advance: Advance::WordBeat, ..words([1.0, 1.0, 1.0]) },
            vec![
                effect("Bump", &[still(0.6), still(0.6), still(0.33)]),
                effect("Zoom blur", &[moved(0.0, 0.5, Shape::Decay, 1.0)]),
                effect("Shake", &[still(0.3), still(0.7), still(0.33)]),
            ],
        ),
        _ => return None,
    };
    let mut clip = Clip { text: Some(text), effects, generator: name.into(), ..Clip::text() };
    clip.params[0].value = size;
    clip.params[3] = y;
    Some(clip)
}

fn words(colour: [f32; 3]) -> Text {
    Text { lines: "YOUR NAME".into(), colour: colour.into(), ..Text::default() }
}

fn still(value: f32) -> Param {
    Param::new(value)
}

/// `value` with an LFO adding up to `amount`.
fn moved(value: f32, amount: f32, shape: Shape, beats: f32) -> Param {
    Param { value, modulation: Some(Modulation { amount, shape, beats, ..Modulation::default() }) }
}

/// The effect `kind` with its first parameters set, the rest at their defaults.
fn effect(kind: &str, values: &[Param]) -> Effect {
    let mut effect = Effect::new(kind).expect("a logo's effect exists");
    effect.params[..values.len()].clone_from_slice(values);
    effect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_is_a_source_and_mend_leaves_it_alone() {
        for (name, _) in LOGOS {
            assert!(crate::clips::CUSTOM.contains(&name), "{name}");
            let clip = logo(name).unwrap();
            assert_eq!(clip.title(), name);
            let mut show = engine::Show::new();
            show.layers = vec![engine::Layer { clips: vec![Some(clip.clone())], ..engine::Layer::new("Text", 1) }];
            show.mend();
            assert_eq!(show.layers[0].clips[0].as_ref(), Some(&clip), "{name}");
        }
    }
}
