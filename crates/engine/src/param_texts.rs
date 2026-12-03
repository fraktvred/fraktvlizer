//! What each value of a generator or effect does, for people: the Info View over its value box. A def's
//! `about` says what the whole thing shows; these say what one value changes, so pointing at *Count* tells
//! what Count does. Written from each def's `look` and its WGSL. By position, as `params` are: a value
//! added to a def needs its line here (`every_value_has_a_text`).

mod of_effects;
mod of_generators;
mod of_presets;

/// What value `index` of the 3D preset named `name` (in `PRESETS`) does. A Post row is its effect: ask
/// `param_about` with the effect's name. Kept apart since a preset may share an effect's name (Strobe).
pub fn preset_param_about(name: &str, index: usize) -> Option<&'static str> {
    of_presets::TEXTS.iter().find(|(of, _)| *of == name).and_then(|(_, texts)| texts.get(index).copied())
}

/// What value `index` of the generator or effect named `kind` does; None for anything else (a patch's
/// own node, a value past the def's). Generators and effects share no name (`names_are_unique`).
pub fn param_about(kind: &str, index: usize) -> Option<&'static str> {
    of_generators::TEXTS.iter().chain(of_effects::TEXTS).find(|(name, _)| *name == kind).and_then(|(_, texts)| texts.get(index).copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EFFECTS, GENERATORS};

    /// Every generator and effect has a line per value, in its order, and no line names a def that is gone.
    #[test]
    fn every_value_has_a_text() {
        let defs = GENERATORS.iter().map(|def| (def.name, def.params.len())).chain(EFFECTS.iter().map(|def| (def.name, def.params.len())));
        let mut wrong = Vec::new();
        for (name, count) in defs {
            let texts = of_generators::TEXTS.iter().chain(of_effects::TEXTS).filter(|(of, _)| *of == name).collect::<Vec<_>>();
            match texts.as_slice() {
                [(_, texts)] if texts.len() == count => {}
                [(_, texts)] => wrong.push(format!("{name}: {} texts for {count} values", texts.len())),
                [] => wrong.push(format!("{name}: no texts")),
                _ => wrong.push(format!("{name}: listed twice")),
            }
        }
        for (name, _) in of_generators::TEXTS.iter().chain(of_effects::TEXTS) {
            if !GENERATORS.iter().any(|def| def.name == *name) && !EFFECTS.iter().any(|def| def.name == *name) {
                wrong.push(format!("{name}: no such generator or effect"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Every preset of `PRESETS` has a line per value, and no line names a preset that is gone.
    #[test]
    fn every_preset_value_has_a_text() {
        let mut wrong = Vec::new();
        for def in crate::PRESETS {
            match of_presets::TEXTS.iter().filter(|(of, _)| *of == def.name).collect::<Vec<_>>().as_slice() {
                [(_, texts)] if texts.len() == def.params.len() => {}
                [(_, texts)] => wrong.push(format!("{}: {} texts for {} values", def.name, texts.len(), def.params.len())),
                [] => wrong.push(format!("{}: no texts", def.name)),
                _ => wrong.push(format!("{}: listed twice", def.name)),
            }
        }
        for (name, _) in of_presets::TEXTS {
            if !crate::PRESETS.iter().any(|def| def.name == *name) {
                wrong.push(format!("{name}: no such preset"));
            }
        }
        let bad = of_presets::TEXTS.iter().flat_map(|(_, texts)| texts.iter()).filter(|text| text.contains("  ") || !text.ends_with('.'));
        wrong.extend(bad.map(|text| format!("not a sentence: {text}")));
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn names_are_unique() {
        assert!(!GENERATORS.iter().any(|def| EFFECTS.iter().any(|effect| effect.name == def.name)));
    }

    /// Plain sentences: not empty, no doubled spaces (a `\` continuation that lost its backslash), ending in a full stop.
    #[test]
    fn texts_are_sentences() {
        let bad: Vec<&str> = of_generators::TEXTS
            .iter()
            .chain(of_effects::TEXTS)
            .flat_map(|(_, texts)| texts.iter().copied())
            .filter(|text| text.trim().is_empty() || text.contains("  ") || !text.ends_with('.'))
            .collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
