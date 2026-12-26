//! What the taste profile has learnt, in words for Settings › Jam ("keeps Thermal lifted", "rarely keeps Strobe"). The features stay the
//! profile's names; only the page says them this way.

use super::profile::Profile;
use super::taste::{NOT_OFFERED, PLAIN};

/// Lessons listed each way, strongest first.
const SHOWN: usize = 6;
/// A lesson's strength (its weight, shrunk where little was seen of it) closer to nothing than
/// this is worth no line. A guess.
const WORTH_SAYING: f32 = 0.15;
/// Evidence at which a weight counts half towards its strength: on 2026-11-19's log weights near
/// +0.7 stood on as little as 5 choices' worth, beside others on 300. A guess.
const SURE_AT: f32 = 8.0;

/// How far the profile has come, by the choices it remembers (`STEERS_FROM` is 20).
pub fn maturity(profile: &Profile) -> &'static str {
    match profile.choices.len() {
        0..20 => "new: the house taste leads",
        20..200 => "learning",
        200..1000 => "settling",
        _ => "settled",
    }
}

/// Lessons as (feature, strength), strongest first.
pub type Lessons = Vec<(String, f32)>;

/// The strongest likes and dislikes, each as (feature, strength), strongest first. `offered` and
/// Heat are how Jam was set up, not taste.
pub fn lessons(profile: &Profile) -> (Lessons, Lessons) {
    let mut all: Vec<(String, f32)> = (profile.features.iter())
        .filter(|(feature, _)| *feature != "offered" && !feature.starts_with("heat:") && !never_offered(feature))
        .map(|(feature, learnt)| (feature.clone(), learnt.weight * learnt.evidence / (learnt.evidence + SURE_AT)))
        .filter(|(_, strength)| strength.abs() >= WORTH_SAYING)
        .collect();
    all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let likes = all.iter().filter(|(_, weight)| *weight > 0.0).take(SHOWN).cloned().collect();
    let dislikes = all.iter().filter(|(_, weight)| *weight < 0.0).take(SHOWN).cloned().collect();
    (likes, dislikes)
}

/// Whether a feature names an effect or source Jam never offers (a Strobe learnt before
/// 2026-11-22): its weight stays in the profile, but a line about it would be noise.
fn never_offered(feature: &str) -> bool {
    let feature = feature.split_once('|').map_or(feature, |(_, rest)| rest);
    let Some((_, what)) = feature.split_once(':') else { return false };
    // "fx.pair:A>B", "mod:LFO>Strobe.Rate", "mod.target:Strobe.Rate": each name before its value
    what.split('>')
        .map(|part| part.split_once('.').map_or(part, |(name, _)| name))
        .any(|name| NOT_OFFERED.contains(&name) || PLAIN.contains(&name))
}

/// "Tunnel.Speed" as "Tunnel’s Speed", "Shapes.Size" as "Shapes’ Size".
fn possessive(value: &str) -> String {
    match value.split_once('.') {
        Some((owner, what)) if owner.ends_with('s') => format!("{owner}’ {what}"),
        Some((owner, what)) => format!("{owner}’s {what}"),
        None => value.into(),
    }
}

/// A feature as a few words: "fx.pair:Exposure>Thermal" is "Thermal after Exposure". One the
/// words don't know yet is said as it is named.
pub fn said(feature: &str) -> String {
    if let Some((vibe, rest)) = feature.split_once('|') {
        return format!("{} on a {vibe}", said(rest));
    }
    let Some((kind, what)) = feature.split_once(':') else {
        return match feature {
            "colour.changed" => "new colours".into(),
            "source.leaves_folder" => "a source from another folder".into(),
            "palette.dark_slot" => "a dark colour in the palette".into(),
            "mod.speed:slow" => "slow movement".into(),
            other => other.into(),
        };
    };
    match kind {
        "source" => format!("{what} as the source"),
        "source.folder" => format!("sources from {what}"),
        "fx+" => format!("adding {what}"),
        "fx-" => format!("taking {what} out"),
        "fx" => format!("{what} in the chain"),
        "fx.swap" => what.split_once('>').map_or_else(|| what.into(), |(old, new)| format!("{new} in place of {old}")),
        "fx.pair" => what.split_once('>').map_or_else(|| what.into(), |(first, then)| format!("{then} after {first}")),
        "fx.count" => format!("{what} effects in the chain"),
        // "FFGL Aurora (Aurora.bundle)>Width:high"
        "plugin.value" => match what.rsplit_once(':').and_then(|(value, third)| Some((value.rsplit_once('>')?, third))) {
            Some(((kind, name), third)) => format!("{third} {name} on {}", crate::plugins::shown(kind)),
            None => feature.into(),
        },
        "kind" => format!("{what} tiles"),
        "vibe" => format!("{what} tiles"),
        "hue" => format!("{} colours", what.to_lowercase()),
        "palette.hues" => format!("{what}-colour palettes"),
        "mod.on" => format!("movement on the {what}"),
        "mod.speed" => format!("{what} movement"),
        "mod.random" => format!("Random ({what})"),
        "mod.target" => format!("moving {}", possessive(what)),
        "mod" => match what.split_once('>') {
            // what a favourite carries: the source moving one value
            Some((source, value)) => format!("{source} moving {}", possessive(value)),
            None => {
                let mut parts = what.split('/');
                let source = parts.next().unwrap_or(what);
                match (parts.next(), parts.next()) {
                    (Some(shape), Some(beats)) => format!("{source} ({shape}, {beats} beats)"),
                    _ => format!("{source} movement"),
                }
            }
        },
        _ => feature.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_feature_reads_as_words() {
        for (feature, words) in [
            ("fx.pair:Exposure>Thermal", "Thermal after Exposure"),
            ("fx+:Thermal", "adding Thermal"),
            ("Drop|colour.changed", "new colours on a Drop"),
            ("mod:LFO/Sine/8", "LFO (Sine, 8 beats)"),
            ("mod.target:Tunnel.Speed", "moving Tunnel’s Speed"),
            ("hue:Blue", "blue colours"),
            ("mod.speed:slow", "slow movement"),
            ("mod.random:Loop", "Random (Loop)"),
            ("mod.target:Shapes.Size", "moving Shapes’ Size"),
            ("mod:LFO>Shapes.Size", "LFO moving Shapes’ Size"),
            ("plugin.value:FFGL Aurora (Aurora.bundle)>Width:high", "high Width on Aurora"),
        ] {
            assert_eq!(said(feature), words);
        }
    }

    #[test]
    fn what_jam_never_offers_is_left_out() {
        for feature in ["fx+:Strobe", "Drop|fx+:Strobe", "fx.pair:Exposure>Strobe", "mod.target:Strobe.Rate", "source:Solid"] {
            assert!(never_offered(feature), "{feature}");
        }
        for feature in ["fx+:Thermal", "fx.pair:Exposure>Thermal", "mod.target:Tunnel.Speed", "mod:LFO/Sine/8", "colour.changed"] {
            assert!(!never_offered(feature), "{feature}");
        }
    }
}
