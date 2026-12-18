//! The show a first start opens with.

use super::*;
use crate::Text;

/// The scenes, deck by deck, eight each: the user's favourite looks, each in the deck of the Jam
/// tile vibe it was picked from, each a whole clip as it was kept (generator, values, modulation,
/// effects, colours), written as a show file writes clips.
const DECKS: &str = include_str!("welcome.json");

/// Columns in every deck: keys 1 to 8 fire them all.
const COLUMNS: usize = 8;

#[derive(Deserialize)]
struct Scenes {
    name: String,
    clips: Vec<Clip>,
}

impl Show {
    /// The show a first start opens with (user, 2026-11-13: "a nice first open"; made anew on
    /// 2026-11-16 from the user's favourites; on 2026-11-23 the favourites marked 2026-11-17 to
    /// 22, Drop's first column kept, and Drop's other seven chosen by eye from the newest
    /// favourites bright and bold enough for it, as the newest Drop ones were too dim; user). Four
    /// decks named for Jam's vibes, Drop, Build, Chill and Breakdown, of eight scenes each, the
    /// brightest first (Jam's measured light). Drop's first is
    /// already playing with the wordmark over it. Four layers, which together draw each favourite
    /// exactly as it was kept (`split`):
    /// - *Look*: the favourite's generator, with any grading its chain starts with.
    /// - *Effects*: the run of effects that shape it (a warp, kaleido, feedback) as an effect clip.
    /// - *Colour*: the rest of the chain (grading, glow, finish) as an effect clip, so a look can
    ///   be played bare, shaped only, or with another scene's effects (user, 2026-11-17 and 23).
    /// - *Top*: the wordmark on the first scene and nothing else (user, 2026-11-17), so it plays on
    ///   when another column is fired, until its layer is stopped.
    pub fn welcome() -> Show {
        let decks: Vec<Scenes> = serde_json::from_str(DECKS).expect("welcome.json reads");
        let top = |deck: usize, column: usize| {
            (deck == 0 && column == 0).then(|| Clip { text: Some(Text { lines: "FRAKTVLIZER".into(), ..Text::default() }), ..Clip::text() })
        };
        // per layer its slots
        let rows = |deck: usize, scenes: &Scenes| -> Vec<Vec<Option<Clip>>> {
            let mut rows = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            for (column, scene) in scenes.clips.iter().take(COLUMNS).cloned().enumerate() {
                let (look, shape, colour) = split(scene);
                for (row, clip) in rows.iter_mut().zip([Some(look), shape, colour, top(deck, column)]) {
                    row.push(clip);
                }
            }
            for row in &mut rows {
                row.resize(COLUMNS, None);
            }
            rows
        };
        let layer = |name: &str, blend, clips: Vec<Option<Clip>>| Layer { blend, clips, ..Layer::new(name, COLUMNS) };
        let mut first = rows(0, &decks[0]).into_iter();
        let mut next = || first.next().expect("a row per layer");
        // every layer takes the default transition, Difference over 8 beats
        let mut show = Show {
            layers: vec![
                layer("Look", Blend::Normal, next()),
                layer("Effects", Blend::Normal, next()),
                layer("Colour", Blend::Normal, next()),
                layer("Top", Blend::Add, next()),
            ],
            effects: Effect::correction(),
            ..Show::new()
        };
        show.decks = (decks.iter().enumerate())
            .map(|(at, scenes)| Deck {
                name: scenes.name.clone(),
                clips: if at == 0 { Vec::new() } else { rows(at, scenes) },
                autopilot: Vec::new(),
            })
            .collect();
        for layer in &mut show.layers {
            layer.playing = Some(0);
        }
        show.number_columns();
        show
    }
}

/// Effects that grade a look rather than shape it.
const GRADING: [&str; 5] = ["Exposure", "Brightness / contrast", "Thermal", "Colourise", "Bloom"];

/// A look cut into three runs of its chain, in order, so the effect layers over it draw it exactly
/// as the one clip did (moving the main effect to the end, as until 2026-11-23, changed most looks
/// past recognition): the generator with any grading in front, the shaping run from the first
/// effect that is not grading up to the next that is, and the rest. A chain of two or more always
/// gives both effect clips something.
fn split(mut look: Clip) -> (Clip, Option<Clip>, Option<Clip>) {
    let n = look.effects.len();
    let grading = |effect: &Effect| GRADING.contains(&effect.kind.as_str());
    let shaping = look.effects.iter().position(|effect| !grading(effect)).unwrap_or(n).min(n.saturating_sub(2));
    let rest = (shaping + 1..n).find(|&at| grading(&look.effects[at])).unwrap_or(n.saturating_sub(1)).max(shaping + 1).min(n);
    let colour = look.effects.split_off(rest);
    let shape = look.effects.split_off(shaping);
    let fx = |effects: Vec<Effect>| {
        (!effects.is_empty()).then(|| {
            let clip = Clip::new(&effects[0].kind);
            // the slot names every effect it holds (it elides with "…" where they don't fit)
            let name = (effects.len() > 1).then(|| effects.iter().map(|effect| effect.kind.as_str()).collect::<Vec<_>>().join(" + "));
            Clip { effects, fx: true, name, ..clip }
        })
    };
    (look, fx(shape), fx(colour))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(kinds: &[&str]) -> Clip {
        Clip { effects: kinds.iter().map(|kind| Effect::new(kind).expect(kind)).collect(), ..Clip::new("Tunnel") }
    }

    fn kinds(clip: &Option<Clip>) -> Vec<String> {
        clip.iter().flat_map(|clip| clip.effects.iter().map(|effect| effect.kind.clone())).collect()
    }

    #[test]
    fn a_split_keeps_the_chain_in_order_and_fills_both_effect_rows() {
        // the whole chain, then what the look, the Effects row and the Colour row get
        type Case<'a> = (&'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str]);
        let cases: [Case; 5] = [
            (&["Kaleido", "Slit-scan", "Exposure", "Thermal", "Bloom"], &[], &["Kaleido", "Slit-scan"], &["Exposure", "Thermal", "Bloom"]),
            (&["Exposure", "Colourise", "Neon", "RGB delay"], &["Exposure", "Colourise"], &["Neon"], &["RGB delay"]),
            (&["Exposure", "Thermal", "Oil paint"], &["Exposure"], &["Thermal"], &["Oil paint"]),
            (&["Exposure", "Thermal"], &[], &["Exposure"], &["Thermal"]),
            (&["Kaleido"], &[], &["Kaleido"], &[]),
        ];
        for (whole, look, shape, colour) in cases {
            let (l, s, c) = split(chain(whole));
            assert_eq!((kinds(&Some(l)), kinds(&s), kinds(&c)), (to(look), to(shape), to(colour)), "{whole:?}");
        }
        let (look, shape, colour) = split(chain(&[]));
        assert!(look.effects.is_empty() && shape.is_none() && colour.is_none());
    }

    fn to(kinds: &[&str]) -> Vec<String> {
        kinds.iter().map(|kind| kind.to_string()).collect()
    }

    #[test]
    fn every_deck_has_eight_scenes_each_on_four_layers() {
        let show = Show::welcome();
        assert_eq!(show.layers.len(), 4);
        assert_eq!(show.decks.len(), 4);
        let mut decks = vec![show.layers.iter().map(|layer| layer.clips.clone()).collect::<Vec<_>>()];
        decks.extend(show.decks.iter().skip(1).map(|deck| deck.clips.clone()));
        for rows in decks {
            assert_eq!(rows.len(), 4);
            assert!(rows.iter().all(|row| row.len() == COLUMNS));
            // look, shaping and colour in every column
            assert!(rows[..3].iter().all(|row| row.iter().all(Option::is_some)));
        }
    }
}
