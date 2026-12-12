//! How Autopilot's picks in Jam were taken, from Jam's log: per section of the music, how often it
//! rerolled and why, how many picks were a draw, and what the user did with each pick while it
//! played. A check to run by hand (the ignored `judge_autopilot`), as `replay_the_log` is for the
//! taste profile: every number in `autopilot/jam.rs` is a guess to tune from it. Settings ›
//! Autopilot shows the last night's totals from the same count (`last_night`).

use crate::jam::log::{Event, Line};
use std::collections::BTreeMap;

/// Hours before Autopilot's newest pick that still count as its night (a set with a restart in it
/// is one night).
const NIGHT_HOURS: u64 = 12;

/// Autopilot's last night in Jam: when its picks ran and how they were taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Night {
    /// The night's first and last auto pick, Unix milliseconds.
    pub first: u64,
    pub last: u64,
    pub sections: BTreeMap<String, Judged>,
    pub skips: usize,
}

impl Night {
    /// All sections' counts added up.
    pub fn total(&self) -> Judged {
        let mut total = Judged::default();
        for judged in self.sections.values() {
            total.picks += judged.picks;
            total.up += judged.up;
            total.down += judged.down;
            total.misfit += judged.misfit;
            total.back += judged.back;
            total.replaced += judged.replaced;
            total.liked += judged.liked;
            total.answered += judged.answered;
        }
        total
    }
}

/// The auto picks of the 12 hours up to the newest one; None when Autopilot never played Jam.
pub fn last_night(lines: &[Line]) -> Option<Night> {
    let auto = |line: &&Line| matches!(line.event, Event::Auto { .. });
    let last = lines.iter().rev().find(auto)?.at;
    let from = last.saturating_sub(NIGHT_HOURS * 3_600_000);
    let first = lines.iter().filter(|line| line.at >= from).find(auto).map_or(last, |line| line.at);
    let (sections, skips) = judge(lines, from);
    Some(Night { first, last, sections, skips })
}

/// When Autopilot's choosing last changed, in Unix milliseconds: the report's second column
/// counts only picks after it. Set it to now in the same commit as any change to how
/// `autopilot_plan_tile` (its rules are `jam::pick`) chooses or to a number there. Last: a look turned down (Skip, ↓, Back off
/// an auto pick) is never planned again that run, held tiles are no candidates, a source landed in
/// the last 10 minutes waits while another is on offer, no candidates at all rerolls, the "safe"
/// fallback keeps flicker out (2026-11-24, after `judge_autopilot` on 2026-11-23's night); then
/// the round a section change brings is measured before the plan draws it (`autopilot_coming`).
/// 2026-12-04: dead tiles rank last (`shape::dead`), and the refused and stepped values never come.
/// 2026-12-12: chains shed below the cap, and a long one lets a tone or glow go (`change::effects_step`).
#[cfg(test)]
const CHANGED: u64 = 1_797_037_911_000;

/// One section's auto picks and what came of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judged {
    pub picks: usize,
    /// Picks drawn among several that passed (`chance` under 1), not the one left or the fallback.
    pub drawn: usize,
    /// From the lines that say how (`log::Why`, 2026-11-24 on): picks that were a fallback ("best"
    /// or "safe"), and picks whose look or the live one's was not measured, so no look check ran.
    pub fallback: usize,
    pub unchecked: usize,
    /// Autopilot Rerolls before these picks, the candidates they judged, and each check's fails.
    pub rerolls: usize,
    pub candidates: usize,
    pub fails: BTreeMap<String, usize>,
    /// The rating standing on a pick when it was left: ↑, ↓, Wrong vibe.
    pub up: usize,
    pub down: usize,
    pub misfit: usize,
    /// Picks the user went Back from, and picks they replaced by hand before Autopilot's next.
    pub back: usize,
    pub replaced: usize,
    /// Picks kept or made a favourite.
    pub liked: usize,
    /// Picks the user did anything of the above with. The rest say nothing: Autopilot plays while
    /// the user is busy or away (the 337 logged picks without input drew no reaction at all).
    pub answered: usize,
}

impl Judged {
    /// The share the user said no to in any way, of the picks they answered: one left alone is
    /// not one accepted, so over all picks a low share may only mean nobody watched.
    #[cfg(test)]
    pub fn refused(&self) -> f32 {
        (self.down + self.misfit + self.back + self.replaced) as f32 / self.answered.max(1) as f32
    }
}

/// The auto pick that plays, until the next pick, Back or start: its section and the ratings on it.
#[derive(Default)]
struct Playing {
    section: String,
    rated: i8,
    misfit: bool,
    liked: bool,
}

/// Every section's auto picks logged from `from` on (Unix milliseconds), and the Skips among them
/// (a Skip is of a plan, which the log does not tie to a section).
pub fn judge(lines: &[Line], from: u64) -> (BTreeMap<String, Judged>, usize) {
    let mut sections: BTreeMap<String, Judged> = BTreeMap::new();
    let (mut skips, mut playing) = (0, None::<Playing>);
    // the Rerolls since the last pick, each its candidates' tiles and fails
    let mut rerolled: Vec<&[(usize, Vec<String>)]> = Vec::new();
    // a pick left: its standing ratings count, and how it was left
    let leave = |sections: &mut BTreeMap<String, Judged>, playing: &mut Option<Playing>, back: bool, replaced: bool| {
        let Some(left) = playing.take() else { return };
        let judged = sections.entry(left.section).or_default();
        judged.up += usize::from(left.rated > 0);
        judged.down += usize::from(left.rated < 0);
        judged.misfit += usize::from(left.misfit);
        judged.liked += usize::from(left.liked);
        judged.back += usize::from(back);
        judged.replaced += usize::from(replaced);
        judged.answered += usize::from(left.rated != 0 || left.misfit || left.liked || back || replaced);
    };
    for line in lines.iter().filter(|line| line.at >= from) {
        match &line.event {
            Event::Start => {
                leave(&mut sections, &mut playing, false, false);
                rerolled.clear();
            }
            Event::AutoReroll { failed, .. } => rerolled.push(failed),
            Event::Auto { section, chance, why, .. } => {
                leave(&mut sections, &mut playing, false, false);
                let judged = sections.entry(section.clone()).or_default();
                judged.picks += 1;
                judged.drawn += usize::from(why.as_ref().map_or(*chance < 0.999, |why| why.how == "drawn" && why.passing > 1));
                if let Some(why) = why {
                    judged.fallback += usize::from(why.how != "drawn");
                    judged.unchecked += usize::from(why.near.is_none());
                }
                // the Rerolls since the pick before led to this one
                for failed in rerolled.drain(..) {
                    judged.rerolls += 1;
                    judged.candidates += failed.len();
                    for fail in failed.iter().flat_map(|(_, fails)| fails) {
                        *judged.fails.entry(fail.clone()).or_default() += 1;
                    }
                }
                playing = Some(Playing { section: section.clone(), ..Playing::default() });
            }
            Event::Pick { .. } => leave(&mut sections, &mut playing, false, true),
            Event::Back { .. } => leave(&mut sections, &mut playing, true, false),
            Event::Skip { .. } => skips += 1,
            Event::Rate { vote, .. } => playing.iter_mut().for_each(|playing| playing.rated = *vote),
            Event::Misfit { vibe, .. } => playing.iter_mut().for_each(|playing| playing.misfit = vibe.is_some()),
            Event::Keep { .. } | Event::Favourite { on: true, .. } => playing.iter_mut().for_each(|playing| playing.liked = true),
            _ => {}
        }
    }
    leave(&mut sections, &mut playing, false, false);
    (sections, skips)
}

#[cfg(test)]
fn print(title: &str, (sections, skips): &(BTreeMap<String, Judged>, usize)) {
    println!("{title}: {} auto picks, {skips} Skips", sections.values().map(|judged| judged.picks).sum::<usize>());
    println!(
        "  section     picks  drawn  fallback  unchecked  rerolls/pick  cands/reroll    up  down  vibe  back  by hand  liked  no reaction  \
         refused of answered"
    );
    for (section, judged) in sections {
        let per = |count: usize, of: usize| count as f32 / of.max(1) as f32;
        println!(
            "  {section:10} {:6} {:5.0}% {:9} {:10} {:13.2} {:13.1} {:5} {:5} {:5} {:5} {:8} {:6} {:12} {:19.1}%",
            judged.picks,
            100.0 * per(judged.drawn, judged.picks),
            judged.fallback,
            judged.unchecked,
            per(judged.rerolls, judged.picks),
            per(judged.candidates, judged.rerolls),
            judged.up,
            judged.down,
            judged.misfit,
            judged.back,
            judged.replaced,
            judged.liked,
            judged.picks - judged.answered,
            100.0 * judged.refused(),
        );
        let fails: Vec<String> = judged.fails.iter().map(|(fail, count)| format!("{fail} {count}")).collect();
        if !fails.is_empty() {
            println!("             failed: {}", fails.join(", "));
        }
    }
}

#[test]
#[ignore]
fn judge_autopilot() {
    let dir =
        std::env::var_os("FRAKTVLIZER_LOG").map(std::path::PathBuf::from).or_else(crate::files::settings_dir).expect("a settings folder");
    let lines = crate::jam::log::read(&dir);
    print("every pick", &judge(&lines, 0));
    print("since the choosing changed", &judge(&lines, CHANGED));
}

#[test]
fn each_auto_pick_is_judged_by_its_rerolls_and_what_the_user_did_with_it() {
    let said = |section: &str, chance, why| Event::Auto {
        seed: 1,
        tile: 0,
        label: String::new(),
        features: Vec::new(),
        clip: None,
        section: section.into(),
        chance,
        music: None,
        why,
    };
    let auto = |section: &str, chance| said(section, chance, None);
    // a line that says how: the best of the phrase, its look unmeasured
    let fallback = said("Build", 1.0, Some(crate::jam::log::Why { how: "best".into(), ..crate::jam::log::Why::default() }));
    let events = vec![
        fallback,
        Event::AutoReroll { seed: 1, failed: vec![(0, vec!["taste".into(), "too dark".into()]), (1, vec!["taste".into()])] },
        auto("Drop", 1.0),
        // ↓, then ↑ in its place: only the rating standing counts
        Event::Rate { seed: 1, vote: -1, clip: None },
        Event::Rate { seed: 1, vote: 1, clip: None },
        auto("Chill", 0.5),
        Event::Back { seed: 2, to: 1 },
        // a Back with no auto pick playing is not Autopilot's
        Event::Back { seed: 1, to: 0 },
        auto("Chill", 0.5),
        Event::Misfit { seed: 3, vibe: Some("Chill".into()) },
        Event::Pick { seed: 3, tile: 2, label: String::new(), features: Vec::new(), clip: None },
        Event::Skip { seed: 4, tile: 1 },
    ];
    let lines: Vec<Line> = events.into_iter().enumerate().map(|(at, event)| Line { at: at as u64, event }).collect();
    let (sections, skips) = judge(&lines, 0);
    let drop = Judged {
        picks: 1,
        rerolls: 1,
        candidates: 2,
        fails: BTreeMap::from([("taste".to_string(), 2), ("too dark".to_string(), 1)]),
        up: 1,
        answered: 1,
        ..Judged::default()
    };
    let chill = Judged { picks: 2, drawn: 2, misfit: 1, back: 1, replaced: 1, answered: 2, ..Judged::default() };
    assert_eq!((sections.get("Drop"), sections.get("Chill"), skips), (Some(&drop), Some(&chill), 1));
    let build = Judged { picks: 1, fallback: 1, unchecked: 1, ..Judged::default() };
    assert_eq!(sections.get("Build"), Some(&build));
    assert_eq!(chill.refused(), 1.5);
    assert_eq!(judge(&lines, 6).0.get("Drop"), None, "only the picks from then on");
}

#[test]
fn the_last_night_is_the_twelve_hours_up_to_the_newest_auto_pick() {
    let hour = 3_600_000;
    let auto = |at: u64| Line {
        at,
        event: Event::Auto {
            seed: 1,
            tile: 0,
            label: String::new(),
            features: Vec::new(),
            clip: None,
            section: "Drop".into(),
            chance: 1.0,
            music: None,
            why: None,
        },
    };
    assert_eq!(last_night(&[]), None, "Autopilot never played");
    let down = Line { at: 30 * hour + 1, event: Event::Rate { seed: 1, vote: -1, clip: None } };
    let lines = [auto(hour), auto(20 * hour), auto(30 * hour), down];
    let night = last_night(&lines).expect("a night");
    assert_eq!((night.first, night.last), (20 * hour, 30 * hour), "the night before is left out");
    let total = night.total();
    assert_eq!((total.picks, total.down, total.answered), (2, 1, 1));
}
