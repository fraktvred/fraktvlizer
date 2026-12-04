use super::*;

fn line(at: u64, event: Event) -> Line {
    Line { at, event }
}

fn tile(features: &[&str]) -> Tile {
    Tile {
        kind: "Effects".into(),
        vibe: "Drop".into(),
        label: String::new(),
        features: features.iter().map(|feature| feature.to_string()).collect(),
        clip: None,
        look: None,
        picture: None,
        passed: None,
        chance: None,
    }
}

fn round(seed: u64, tiles: &[&[&str]]) -> Event {
    let tiles = tiles.iter().map(|features| tile(features)).collect();
    Event::Round {
        seed,
        heat: 0.35,
        colour: 0.3,
        light: 0.0,
        focus: None,
        locks: [false; 4],
        base: "Tunnel".into(),
        look: None,
        tiles,
        steered: None,
        music: None,
        scheme: Vec::new(),
    }
}

/// Hand picks are counted by the section the music read and the picked tile's vibe; Autopilot's,
/// silence and Forget count nothing away. A new profile leans 40% to the section's own vibe.
#[test]
fn hand_picks_are_counted_by_section_and_vibe() {
    let mut learner = Learner::new();
    assert_eq!(learner.profile.vibe_share(control::Section::Drop, Vibe::Drop), 0.4);
    let heard = |section: &str| {
        let mut event = round(1, &[&["a"], &["b"]]);
        let Event::Round { tiles, music, .. } = &mut event else { unreachable!() };
        tiles[1].vibe = "Build".into();
        *music = Some(log::Music { bpm: 130.0, heard: [1.0; 3], gain: None, section: Some(section.into()), read: None, pinned: None });
        event
    };
    let pick = |tile: usize| Event::Pick { seed: 1, tile, label: String::new(), features: Vec::new(), clip: None };
    learner.learn(&line(0, heard("Drop")));
    learner.learn(&line(1000, pick(1)));
    learner.learn(&line(2000, pick(0)));
    learner.learn(&line(3000, heard("No input")));
    learner.learn(&line(4000, pick(1)));
    learner.learn(&line(5000, Event::Forget));
    assert_eq!(learner.profile.section_vibes.get("Drop"), Some(&[1.0, 1.0, 0.0, 0.0]));
    assert_eq!(learner.profile.section_vibes.len(), 1, "no input counts nothing");
    // (1 + 4) of (2 + 4 + 2 + 2 + 2)
    assert!((learner.profile.vibe_share(control::Section::Drop, Vibe::Drop) - 5.0 / 12.0).abs() < 1e-6);
}

/// A round around a camera teaches nothing however it is played, nor does a file tile picked from a
/// generator's round (user, 2026-12-04: logged, not learnt); that round's generator tiles teach as before.
#[test]
fn camera_and_file_looks_are_logged_but_not_learnt() {
    let mut learner = Learner::new();
    let mut camera = round(1, &[&["fx+:Bloom"], &["fx+:Kaleido"]]);
    let Event::Round { look, .. } = &mut camera else { unreachable!() };
    *look = Some(Box::new(Clip::camera()));
    let mut offered = round(2, &[&["source:Bars"], &["source:a.mp4"]]);
    let Event::Round { tiles, .. } = &mut offered else { unreachable!() };
    tiles[1].clip = Some(Clip::video(std::path::Path::new("a.mp4")));
    let pick = |seed: u64, tile: usize| Event::Pick { seed, tile, label: String::new(), features: vec!["fx+:Bloom".into()], clip: None };
    let mut again = offered.clone();
    let Event::Round { seed, .. } = &mut again else { unreachable!() };
    *seed = 3;
    let events = [camera, pick(1, 0), Event::Keep { seed: 1 }, Event::Reroll { seed: 1 }, offered, pick(2, 1), Event::Keep { seed: 2 }];
    for (at, event) in events.into_iter().enumerate() {
        learner.learn(&line(at as u64 * 1000, event));
    }
    assert!(learner.profile.choices.is_empty() && learner.last.is_none(), "nothing learnt");
    learner.learn(&line(9000, again));
    learner.learn(&line(10_000, pick(3, 0)));
    let names = &learner.profile.names;
    let learnt: Vec<&str> = (learner.profile.choices.iter())
        .flat_map(|choice| choice.options.iter().flatten().map(|at| names[*at as usize].as_str()))
        .collect();
    assert!(learnt.contains(&"source:Bars") && !learnt.contains(&"source:a.mp4"), "{learnt:?}");
}

/// Wrong vibe on a Build tile picked in a Drop counts that pick off the Drop's Build share at once,
/// never below none; taking the call back counts it again.
#[test]
fn wrong_vibe_counts_the_pick_off_its_sections_share() {
    let mut learner = Learner::new();
    let mut event = round(1, &[&["vibe:Drop"], &["vibe:Build"]]);
    let Event::Round { tiles, music, .. } = &mut event else { unreachable!() };
    tiles[1].vibe = "Build".into();
    *music = Some(log::Music { bpm: 130.0, heard: [1.0; 3], gain: None, section: Some("Drop".into()), read: None, pinned: None });
    learner.learn(&line(0, event));
    learner.learn(&line(1000, Event::Pick { seed: 1, tile: 1, label: String::new(), features: Vec::new(), clip: None }));
    assert_eq!(learner.profile.section_vibes.get("Drop"), Some(&[0.0, 1.0, 0.0, 0.0]));
    learner.learn(&line(2000, Event::Misfit { seed: 1, vibe: Some("Drop".into()) }));
    assert_eq!(learner.profile.section_vibes.get("Drop"), Some(&[0.0, 0.0, 0.0, 0.0]));
    learner.learn(&line(3000, Event::Misfit { seed: 1, vibe: None }));
    assert_eq!(learner.profile.section_vibes.get("Drop"), Some(&[0.0, 1.0, 0.0, 0.0]), "taken back");
    // an auto pick of a Chill tile, never counted: the call takes nothing off, so taking it back gives nothing
    let auto = Event::Auto {
        seed: 1,
        tile: 0,
        label: String::new(),
        features: vec!["vibe:Chill".into()],
        clip: None,
        section: "Drop".into(),
        chance: 1.0,
        music: None,
        why: None,
    };
    learner.learn(&line(4000, auto));
    learner.learn(&line(5000, Event::Misfit { seed: 1, vibe: Some("Drop".into()) }));
    learner.learn(&line(6000, Event::Misfit { seed: 1, vibe: None }));
    assert_eq!(learner.profile.section_vibes.get("Drop"), Some(&[0.0, 1.0, 0.0, 0.0]), "no pick that never was");
}

/// A hand pick while the user pinned a section counts for the pinned one, which Autopilot played
/// to, not the reader's.
#[test]
fn a_pick_under_a_pinned_section_counts_for_it() {
    let mut learner = Learner::new();
    let mut event = round(1, &[&["a"]]);
    let Event::Round { music, .. } = &mut event else { unreachable!() };
    let pinned = Some("Chill".into());
    *music = Some(log::Music { bpm: 130.0, heard: [1.0; 3], gain: None, section: Some("Drop".into()), read: None, pinned });
    learner.learn(&line(0, event));
    learner.learn(&line(1000, Event::Pick { seed: 1, tile: 0, label: String::new(), features: Vec::new(), clip: None }));
    assert_eq!(learner.profile.section_vibes.get("Chill"), Some(&[1.0, 0.0, 0.0, 0.0]));
    assert_eq!(learner.profile.section_vibes.get("Drop"), None);
}

fn weight(learner: &Learner, feature: &str) -> f32 {
    learner.profile.features.get(feature).map_or(0.0, |learnt| learnt.weight)
}

const EIGHT: [&[&str]; 8] = [
    &["heat:mid", "fx+:Thermal"],
    &["heat:mid", "fx+:Strobe"],
    &["heat:mid", "source:Plasma"],
    &["heat:mid", "source:Bars"],
    &["heat:mid", "mod:Kick"],
    &["heat:mid", "mod:Mid"],
    &["heat:mid", "kind:Shape"],
    &["heat:mid", "fx+:Bloom"],
];

/// Lines as the app writes them, with the looks: a pick is the round's tile by its look, with
/// the tile's kind, even where the written features are stale (`features` changed since).
#[test]
fn a_pick_is_known_as_its_tile_by_the_look_not_by_stale_features() {
    let look = Clip::new("Tunnel");
    let sources = ["Plasma", "Bars", "Rings", "Checker", "Waves", "Grid", "Lines", "Clouds"];
    let tiles = sources
        .iter()
        .enumerate()
        .map(|(at, source)| Tile {
            kind: if at == 2 { "Source" } else { "Effects" }.into(),
            vibe: "Drop".into(),
            label: String::new(),
            features: vec!["stale".into()],
            clip: Some(Clip::new(source)),
            look: None,
            picture: None,
            passed: None,
            chance: None,
        })
        .collect();
    let round = Event::Round {
        seed: 1,
        heat: 0.35,
        colour: 0.3,
        light: 0.0,
        focus: None,
        locks: [false; 4],
        base: "Tunnel".into(),
        look: Some(Box::new(look)),
        tiles,
        steered: None,
        music: None,
        scheme: Vec::new(),
    };
    // as `jam_land` writes it: the look without a Transition of its own
    let picked = Clip { transition: None, ..Clip::new("Rings") };
    let pick =
        |clip: Clip| Event::Pick { seed: 1, tile: 2, label: String::new(), features: vec!["stale".into()], clip: Some(Box::new(clip)) };
    let mut learner = Learner::new();
    learner.learn(&line(0, round.clone()));
    learner.learn(&line(10_000, pick(picked)));
    assert!(weight(&learner, "kind:Source") > 0.1 && weight(&learner, "source:Rings") > 0.1, "{:?}", learner.profile.features);
    assert!(!learner.profile.features.contains_key("stale"));
    // a look the round did not offer there (one dropped on): its own change, no kind
    let mut learner = Learner::new();
    learner.learn(&line(0, round));
    learner.learn(&line(10_000, pick(Clip::new("Maze"))));
    assert!(weight(&learner, "source:Maze") > 0.1 && weight(&learner, "kind:Source") <= 0.0);
}

/// Two evenings with a restart between: the profile the app ends with (kept in the file, the
/// rest forgotten on starting) is the one made again from the log, which the replay judges.
#[test]
fn the_live_profile_is_the_one_made_again_from_the_log_across_a_restart() {
    let pick = |seed: u64, tile: usize| Event::Pick { seed, tile, label: String::new(), features: tile_of(tile), clip: None };
    fn tile_of(at: usize) -> Vec<String> {
        EIGHT[at].iter().map(|feature| feature.to_string()).collect()
    }
    let first = [line(0, Event::Start), line(1000, round(1, &EIGHT)), line(40_000, pick(1, 0)), line(41_000, round(2, &EIGHT))];
    // the next evening seeds begin again; its first pick is no judge of last night's last
    let hours = 6 * 3_600_000;
    let second = [line(hours, Event::Start), line(hours + 1000, round(1, &EIGHT)), line(hours + 3000, pick(1, 3))];
    let mut live = Learner::new();
    first.iter().for_each(|line| live.learn(line));
    let mut live = Learner { profile: live.profile, ..Learner::default() };
    second.iter().for_each(|line| live.learn(line));
    let lines: Vec<Line> = first.into_iter().chain(second).collect();
    assert_eq!(live.profile, Learner::rebuilt(&[], &lines).profile);
}

/// Learn from Jam off: what is logged meanwhile teaches nothing, made again from the log too.
/// Forget: the profile is as if the log began there, then seeded with the favourites by then.
#[test]
fn learning_off_teaches_nothing_and_forget_starts_again() {
    let pick = |seed: u64, tile: usize| Event::Pick {
        seed,
        tile,
        label: String::new(),
        features: EIGHT[tile].iter().map(|feature| feature.to_string()).collect(),
        clip: None,
    };
    let paused = [
        line(0, Event::Start),
        line(1000, round(1, &EIGHT)),
        line(2000, Event::Learning { on: false }),
        line(40_000, pick(1, 0)),
        line(41_000, Event::Learning { on: true }),
        line(42_000, round(2, &EIGHT)),
        line(90_000, pick(2, 3)),
    ];
    let never = [line(0, Event::Start), line(1000, round(1, &EIGHT)), line(42_000, round(2, &EIGHT)), line(90_000, pick(2, 3))];
    assert_eq!(Learner::rebuilt(&[], &paused).profile, Learner::rebuilt(&[], &never).profile);
    assert!(Learner::rebuilt(&[], &never).profile.total > 0.0);

    let forgot = [
        line(0, Event::Start),
        line(1000, round(1, &EIGHT)),
        line(40_000, pick(1, 0)),
        line(41_000, Event::Forget),
        line(42_000, round(2, &EIGHT)),
        line(90_000, pick(2, 3)),
    ];
    let after = [line(0, Event::Start), line(42_000, round(2, &EIGHT)), line(90_000, pick(2, 3))];
    assert_eq!(Learner::rebuilt(&[], &forgot).profile, Learner::rebuilt(&[], &after).profile);
    // the app forgets as the log is written: the same profile
    let mut live = Learner::new();
    for line in &forgot {
        live.learn(line);
        if matches!(line.event, Event::Forget) {
            live.forgot(&[], line.at);
        }
    }
    assert_eq!(live.profile, Learner::rebuilt(&[], &forgot).profile);
    // and starts again from the favourites marked by then
    let favourites = crate::favourites::tests::fixture();
    let mut seeded = Learner::new();
    seeded.learn(&line(u64::MAX / 2, Event::Forget));
    seeded.forgot(&favourites, u64::MAX / 2);
    assert!(seeded.profile.total > 0.0);
}

/// The shape learns from picks of measured tiles, the House taste line is learnt from as the
/// app does, and Forget takes the picks but keeps House taste as it was set.
#[test]
fn the_shape_learns_from_measured_picks_live_as_made_again() {
    let measured = |seed: u64| {
        let mut event = round(seed, &EIGHT);
        let Event::Round { tiles, .. } = &mut event else { unreachable!() };
        for (at, tile) in tiles.iter_mut().enumerate() {
            tile.clip = Some(Clip::new(&format!("Look {at}")));
            tile.look = Some(vec![0.1 * at as f32; 8]);
            tile.picture = Some(vec![0.1 * at as f32; 13]);
        }
        event
    };
    let pick = |seed: u64, tile: usize, clip: Clip| Event::Pick {
        seed,
        tile,
        label: String::new(),
        features: EIGHT[tile].iter().map(|feature| feature.to_string()).collect(),
        clip: Some(Box::new(clip)),
    };
    let lines = [
        line(0, Event::Start),
        line(1000, measured(1)),
        line(40_000, pick(1, 6, Clip::new("Look 6"))),
        line(41_000, measured(2)),
        // a look dropped on, not the tile offered: nothing for the shape
        line(80_000, pick(2, 2, Clip::new("Dropped"))),
        line(81_000, Event::House { on: false }),
        line(82_000, measured(3)),
        line(120_000, pick(3, 7, Clip::new("Look 7"))),
    ];
    let rebuilt = Learner::rebuilt(&[], &lines);
    let shape = &rebuilt.profile.shape;
    assert_eq!((shape.picks.len(), shape.house), (2, false));
    assert!(shape.own.iter().any(|weight| *weight != 0.0));
    let mut live = Learner::new();
    lines.iter().for_each(|line| live.learn(line));
    assert_eq!(live.profile, rebuilt.profile);
    live.learn(&line(130_000, Event::Forget));
    assert_eq!((live.profile.shape.picks.len(), live.profile.shape.house), (0, false));
}

/// Autopilot's picks are not the user's taste: a run of them with no answer leaves the
/// weights where they were; a quick Back or a Skip counts against.
#[test]
fn auto_picks_alone_teach_nothing_and_a_quick_back_or_skip_counts_against() {
    let pick =
        Event::Pick { seed: 1, tile: 2, label: String::new(), features: EIGHT[2].iter().map(|f| f.to_string()).collect(), clip: None };
    let auto = |seed: u64, tile: usize| Event::Auto {
        seed,
        tile,
        label: String::new(),
        features: EIGHT[tile].iter().map(|feature| feature.to_string()).collect(),
        clip: None,
        section: "Drop".into(),
        chance: 0.5,
        music: None,
        why: None,
    };
    let start = [line(0, Event::Start), line(1000, round(1, &EIGHT)), line(40_000, pick)];
    let before = Learner::rebuilt(&[], &start).profile;
    let mut autos = start.to_vec();
    for (at, seed) in (2..8).enumerate() {
        let when = 100_000 + at as u64 * 60_000;
        autos.push(line(when, round(seed, &EIGHT)));
        autos.push(line(when + 30_000, auto(seed, seed as usize % 8)));
    }
    autos.push(line(1_000_000, Event::Autopilot { on: false }));
    autos.push(line(1_000_100, Event::AutoReroll { seed: 7, failed: vec![(0, vec!["taste".into()])] }));
    assert_eq!(Learner::rebuilt(&[], &autos).profile.features, before.features, "auto picks playing on teach nothing");
    let mut back = autos.clone();
    back.push(line(2_000_000, round(9, &EIGHT)));
    back.push(line(2_001_000, auto(9, 4)));
    back.push(line(2_002_000, Event::Back { seed: 10, to: 9 }));
    assert_ne!(Learner::rebuilt(&[], &back).profile.features, before.features, "a quick Back is a no");
    let mut skip = autos;
    skip.push(line(2_000_000, round(9, &EIGHT)));
    skip.push(line(2_001_000, Event::Skip { seed: 9, tile: 5 }));
    assert_ne!(Learner::rebuilt(&[], &skip).profile.features, before.features, "a Skip is a no to its tile");
}

#[test]
fn a_fresh_profile_scores_nothing() {
    let features: Vec<String> = ["fx+:Thermal", "source:Plasma", "heat:mid"].map(String::from).to_vec();
    assert_eq!(Profile::new().score(&features), 0.0);
}

#[test]
fn a_quick_pick_counts_against_only_what_it_redid_and_more_at_a_show_pace() {
    let strings = |features: &[&str]| -> Vec<String> { features.iter().map(|feature| feature.to_string()).collect() };
    let earlier = strings(&["kind:Effects", "fx+:Thermal", "fx.pair:Exposure>Thermal", "source:Plasma", "hue:violet"]);
    // a new source under the kept chain: only the source was redone
    assert_eq!(overwritten(&earlier, &strings(&["source:Bars"])), strings(&["source:Plasma"]));
    // the effect taken out again, and the colours changed
    let next = strings(&["fx-:Thermal", "colour.changed", "hue:mint"]);
    assert_eq!(overwritten(&earlier, &next), strings(&["fx+:Thermal", "fx.pair:Exposure>Thermal", "hue:violet"]));

    // picked every 2 s (rating) against every 30 s (a show), then a quick pick that redoes the source
    let quick_skip = |gap: u64| {
        let mut learner = Learner::new();
        let pick = |source: &str| Event::Pick { seed: 0, tile: 0, label: String::new(), features: strings(&[source]), clip: None };
        for at in 0..6 {
            learner.learn(&line(at * gap, pick(&format!("source:S{at}"))));
        }
        learner.learn(&line(5 * gap + 2000, pick("source:Last")));
        weight(&learner, "source:S5")
    };
    let (rating, show) = (quick_skip(2000), quick_skip(30_000));
    assert!(rating > 0.0, "rating fast leaves a passing source liked: {rating}");
    assert!(show < rating - 0.05, "a quick skip at a show pace counts against it: {show}");
}

#[test]
fn a_pick_lifts_what_it_chose_and_lowers_what_it_passed_over() {
    let mut learner = Learner::new();
    learner.learn(&line(1000, round(1, &EIGHT)));
    assert_eq!(learner.profile.total, 0.0, "a round is nothing learnt");
    let pick = Event::Pick { seed: 1, tile: 0, label: String::new(), features: tile(EIGHT[0]).features, clip: None };
    learner.learn(&line(2000, pick));
    assert!(weight(&learner, "fx+:Thermal") > 0.1 && weight(&learner, "fx+:Strobe") < 0.0);
    assert!(weight(&learner, "heat:mid").abs() < 1e-5, "what every tile has moves nowhere");
    assert_eq!(learner.profile.total, 1.0);
    // picked on from within seconds: rating fast, nothing taken off
    let liked = weight(&learner, "fx+:Thermal");
    learner.learn(&line(3000, Event::Pick { seed: 2, tile: 0, label: String::new(), features: vec!["source:Bars".into()], clip: None }));
    assert!((weight(&learner, "fx+:Thermal") - liked).abs() < 1e-3);
    // taken back within seconds: the pick is taken for a miss
    let liked = weight(&learner, "source:Bars");
    learner.learn(&line(4000, Event::Back { seed: 3, to: 2 }));
    assert!(weight(&learner, "source:Bars") < liked - 0.1);
}

#[test]
fn rating_the_last_pick_teaches_autopilots_picks_too_and_takes_back() {
    let mut learner = Learner::new();
    let rate = |vote: i8| Event::Rate { seed: 1, vote, clip: None };
    learner.learn(&line(0, rate(1)));
    assert_eq!(learner.rating(None), None, "nothing picked and nothing plays: nothing to rate");
    learner.learn(&line(0, round(1, &EIGHT)));
    // a round the learner has not seen, so the pick is its written features, with a vibe
    let features = ["heat:mid", "fx+:Strobe", "vibe:Drop"].map(String::from).to_vec();
    let section = String::new();
    let auto = Event::Auto { seed: 9, tile: 1, label: String::new(), features, clip: None, section, chance: 0.5, music: None, why: None };
    learner.learn(&line(1000, auto));
    assert_eq!(learner.rating(None), Some(0));
    learner.learn(&line(2000, rate(-1)));
    assert!(weight(&learner, "fx+:Strobe") < -0.25, "a bad Autopilot pick teaches");
    learner.learn(&line(3000, rate(1)));
    assert!(weight(&learner, "fx+:Strobe") > 0.25, "the other way replaces it");
    learner.learn(&line(4000, rate(0)));
    assert!(weight(&learner, "fx+:Strobe").abs() < 1e-3, "taken back: as if never given");
    // wrong vibe: a no for that vibe alone, its features as a whole untouched
    let vibe = "Drop";
    let (own, other) = (vec![format!("vibe:{vibe}"), "fx+:Strobe".into()], vec!["vibe:Other".into(), "fx+:Strobe".into()]);
    assert_eq!(learner.misfit(), Some((false, Some(vibe))));
    learner.learn(&line(5000, Event::Misfit { seed: 1, vibe: Some(vibe.into()) }));
    assert!(learner.profile.score(&own) < -0.25, "less in its vibe");
    assert!(learner.profile.score(&other).abs() < 1e-3 && weight(&learner, "fx+:Strobe").abs() < 1e-3, "nothing elsewhere");
    learner.learn(&line(6000, Event::Misfit { seed: 1, vibe: None }));
    assert!(learner.profile.score(&own).abs() < 1e-3, "taken back");
}

/// ↑ / ↓ on a look that is no pick (nothing picked yet, a favourite opened) rates all it carries,
/// and the same rating taken back leaves nothing (user, 2026-12-04).
#[test]
fn rating_a_look_that_is_no_pick_rates_what_it_carries() {
    let mut learner = Learner::new();
    let look = Clip { effects: vec![Effect::new("Thermal").unwrap()], ..Clip::new("Plasma") };
    assert_eq!(learner.rating(Some(&look)), Some(0), "nothing picked, but a look plays");
    let rate = |vote: i8| Event::Rate { seed: 1, vote, clip: Some(Box::new(look.clone())) };
    learner.learn(&line(0, rate(-1)));
    assert_eq!(learner.rating(Some(&look)), Some(-1));
    assert!(weight(&learner, "fx+:Thermal") < -0.05 && weight(&learner, "source:Plasma") < -0.05);
    assert_eq!(learner.profile.tallies.get("source:Plasma"), Some(&[1.0, 0.0]));
    learner.learn(&line(1000, rate(0)));
    assert!(weight(&learner, "fx+:Thermal").abs() < 1e-3, "taken back: as if never given");
    assert_eq!(learner.profile.tallies.get("source:Plasma"), Some(&[0.0, 0.0]));
    assert_eq!(learner.rating(Some(&Clip::new("Bars"))), Some(0), "another look has no rating standing");
}

/// A source voted down again and again and never liked is refused, so no tile brings it; a vote
/// taken back, a pick of it or Unlearn lets it come again.
#[test]
fn a_source_voted_down_again_and_again_and_never_liked_is_refused() {
    let mut learner = Learner::new();
    let synapse: &[&str] = &["source:Synapse", "kind:Source", "vibe:Drop"];
    let owned = || synapse.iter().map(|feature| feature.to_string()).collect::<Vec<_>>();
    let vote = |seed: u64, vote: i8| Event::Vote { seed, tile: 0, vote, label: String::new(), features: owned(), clip: None };
    for seed in 1..=6 {
        learner.learn(&line(seed * 1000, round(seed, &[synapse, &["fx+:Bloom"]])));
        learner.learn(&line(seed * 1000 + 1, vote(seed, -1)));
    }
    assert!(learner.profile.homes().refuses("source:", "Synapse"));
    assert_eq!(learner.profile.refused().len(), 1, "only sources, effects and values moving: {:?}", learner.profile.refused());
    learner.learn(&line(7000, vote(6, 0)));
    assert!(learner.profile.refused().is_empty(), "five votes down are not enough");
    learner.learn(&line(8000, vote(6, -1)));
    assert!(!learner.profile.refused().is_empty());
    learner.learn(&line(9000, Event::Pick { seed: 6, tile: 0, label: String::new(), features: owned(), clip: None }));
    assert!(learner.profile.refused().is_empty(), "liked once, it needs eight votes down");
    learner.learn(&line(10_000, Event::Unlearn { feature: "source:Synapse".into() }));
    assert_eq!(learner.profile.tallies.get("source:Synapse"), None);
}

#[test]
fn votes_keep_drops_rerolls_and_favourites_move_the_right_weights() {
    let mut learner = Learner::new();
    learner.learn(&line(0, round(1, &EIGHT)));
    let vote = |tile: usize, vote: i8| Event::Vote { seed: 1, tile, vote, label: String::new(), features: tile_features(tile), clip: None };
    fn tile_features(at: usize) -> Vec<String> {
        EIGHT[at].iter().map(|feature| feature.to_string()).collect()
    }
    learner.learn(&line(1, vote(1, -1)));
    learner.learn(&line(2, vote(0, 1)));
    assert!(weight(&learner, "fx+:Strobe") < -0.25 && weight(&learner, "fx+:Thermal") > 0.25);
    // taken back: as if never given
    learner.learn(&line(3, vote(1, 0)));
    assert!(weight(&learner, "fx+:Strobe").abs() < 1e-3);
    // a Reroll is a small no to what set each tile apart
    learner.learn(&line(4, Event::Reroll { seed: 1 }));
    assert!(weight(&learner, "source:Bars") < 0.0 && weight(&learner, "source:Bars") > -0.05 && weight(&learner, "heat:mid") == 0.0);
    // Rerolls fade once expected: at the user's pace of two or three per pick, what sets tiles
    // apart (as kind does) stays off the floor, as a flat no per Reroll pinned it there
    let mut rerolled = learner.clone();
    for at in 0..300u64 {
        for reroll in 0..3 {
            rerolled.learn(&line(100_000 + at * 40_000 + reroll * 10_000, Event::Reroll { seed: 1 }));
        }
        let pick = Event::Pick { seed: 1, tile: (at % 8) as usize, label: String::new(), features: tile_features(0), clip: None };
        rerolled.learn(&line(130_000 + at * 40_000, pick));
    }
    assert!(weight(&rerolled, "source:Bars") > -MOST * 0.75, "{}", weight(&rerolled, "source:Bars"));
    // Keep credits the pick that is live, a drop what was dragged on
    let pick = Event::Pick { seed: 1, tile: 2, label: String::new(), features: tile_features(2), clip: None };
    learner.learn(&line(10_000, pick));
    let picked = weight(&learner, "source:Plasma");
    learner.learn(&line(20_000, Event::Keep { seed: 2 }));
    assert!(weight(&learner, "source:Plasma") > picked + 0.1, "{picked} {}", weight(&learner, "source:Plasma"));
    let dropped = vec!["fx+:Halftone".to_string(), "heat:mid".to_string()];
    learner.learn(&line(21_000, Event::Drop { seed: 2, tile: 3, label: String::new(), features: dropped, clip: None }));
    assert!(weight(&learner, "fx+:Halftone") > 0.25);
    // a favourite counts most, with a share for what the look carries; unfavouriting takes exactly that back
    let before = learner.profile.features.clone();
    let favourite = |on: bool| Event::Favourite {
        seed: 2,
        on,
        from: "Jam".into(),
        change: Some(vec!["source:Plasma".into()]),
        look: vec!["fx+:Exposure".into()],
        clip: None,
        before: None,
    };
    learner.learn(&line(22_000, favourite(true)));
    let (plasma, exposure) = (weight(&learner, "source:Plasma"), weight(&learner, "fx+:Exposure"));
    assert!(plasma > before["source:Plasma"].weight + 0.25, "{plasma}");
    assert!(exposure > 0.05 && exposure < plasma - before["source:Plasma"].weight, "{exposure}");
    learner.learn(&line(23_000, favourite(false)));
    assert!(
        (weight(&learner, "source:Plasma") - before["source:Plasma"].weight).abs() < 1e-2 && weight(&learner, "fx+:Exposure").abs() < 1e-3
    );
}

#[test]
fn one_choice_moves_a_weight_a_little_many_further_and_old_ones_fade() {
    let mut profile = Profile::new();
    let thermal = vec!["fx+:Thermal".to_string()];
    profile.judged(&thermal, VOTE, 0);
    profile.fit();
    let once = profile.score(&thermal);
    assert!(once > 0.1 && once < 0.5, "one vote is little evidence: {once}");
    for _ in 0..40 {
        profile.judged(&thermal, VOTE, 0);
    }
    profile.fit();
    assert!(profile.score(&thermal) > once * 4.0 && profile.score(&thermal) <= MOST, "{}", profile.score(&thermal));
    // what the choices disagree on comes out where they put it, not where the last one did
    let mut torn = Profile::new();
    (0..30).for_each(|_| torn.judged(&thermal, VOTE, 0));
    (0..10).for_each(|_| torn.judged(&thermal, -VOTE, 0));
    torn.fit();
    let liked = torn.score(&thermal);
    assert!(liked > 0.5 && liked < 1.2, "three in four liked it: {liked}");
    // forgetting: choices a half life old count half, and the fit follows the newer ones
    torn.total = HALF_LIFE;
    (0..20).for_each(|_| torn.judged(&thermal, -VOTE, 0));
    torn.fit();
    assert!(torn.score(&thermal) < 0.0, "{}", torn.score(&thermal));
    // a key's choices taken back are as if never made
    let mut keyed = Profile::new();
    keyed.judged(&thermal, VOTE, 7);
    keyed.forget(7);
    keyed.fit();
    assert_eq!((keyed.score(&thermal), keyed.choices.len()), (0.0, 0));
}

#[test]
fn a_lineage_of_seventy_favourites_counts_about_as_much_as_one() {
    let look =
        |source: &str| Clip { effects: vec![Effect::new("Exposure").unwrap(), Effect::new("Thermal").unwrap()], ..Clip::new(source) };
    let favourite = |clip: Clip, before: Option<Clip>, when: u64| crate::favourites::Favourite {
        pick: before.map(|before| crate::favourites::Pick {
            before,
            after: None,
            change: String::new(),
            heat: 0.35,
            colour: 0.3,
            light: 0.0,
        }),
        clip,
        when,
        from: "Jam".into(),
        show: String::new(),
        name: None,
    };
    let one = vec![favourite(look("Tunnel"), Some(Clip::new("Tunnel")), 1)];
    // seventy looks under one chain, each picked from the one before
    let sources: Vec<&str> = GENERATORS.iter().map(|def| def.name).filter(|name| !PLAIN.contains(name)).cycle().take(70).collect();
    let mut many = one.clone();
    for (at, source) in sources.iter().enumerate().skip(1) {
        let mut clip = look(source);
        clip.params.iter_mut().for_each(|param| param.value = at as f32 / 70.0);
        let before = many.last().map(|favourite| favourite.clip.clone());
        many.push(favourite(clip, before, at as u64 + 1));
    }
    assert_eq!(crate::favourites::lineages(&many).len(), 1);
    let (single, lineage) = (Learner::rebuilt(&one, &[]), Learner::rebuilt(&many, &[]));
    assert_eq!((single.profile.total, lineage.profile.total), (1.0, 1.0));
    let thermal = |learner: &Learner| weight(learner, "fx+:Thermal");
    assert!(thermal(&single) > 0.1 && thermal(&lineage) <= thermal(&single) * 1.05, "{} {}", thermal(&single), thermal(&lineage));
    // no single source of the seventy weighs anything; that it was always a new one does
    assert!(lineage.profile.features.iter().filter(|(feature, _)| feature.starts_with("source:")).all(|(_, learnt)| learnt.weight < 0.05));
    // the user's favourites: about as many events as lineages, and the chain they kept is liked
    let users = crate::favourites::tests::fixture();
    let learnt = Learner::rebuilt(&users, &[]);
    assert!(learnt.profile.total < 20.0, "{}", learnt.profile.total);
    // Thermal runs through two long lineages, so it counts twice, not a hundred times
    let (thermal, exposure, leaves) =
        (weight(&learnt, "fx+:Thermal"), weight(&learnt, "fx+:Exposure"), weight(&learnt, "source.leaves_folder"));
    assert!(thermal > 0.02 && thermal < exposure, "{thermal} {exposure}");
    assert!(leaves > 0.5 && weight(&learnt, "heat:mid") == 0.0, "{leaves}");
}

#[test]
fn a_replay_ranks_each_pick_with_the_profile_as_it_was_before_it() {
    // the user always takes the Thermal tile: unknown at the first pick, ranked first from the second
    let mut lines = Vec::new();
    for seed in 1..=10 {
        lines.push(line(seed * 60_000, round(seed, &EIGHT)));
        let pick = Event::Pick { seed, tile: 0, label: String::new(), features: tile(EIGHT[0]).features, clip: None };
        lines.push(line(seed * 60_000 + 10_000, pick));
    }
    let played = replay(&[], &lines, 0);
    assert_eq!((played.picks, played.each[0].1, played.each[1].1), (10, 4.5, 1.0));
    assert!((played.first - (0.125 + 9.0)).abs() < 1e-4 && (played.top3 - (0.375 + 9.0)).abs() < 1e-4);
    assert!(played.clearly_better());
    // judged only from the sixth pick: the first five are learnt from, so the sixth is ranked first already
    let later = replay(&[], &lines, 6 * 60_000);
    assert_eq!((later.picks, later.unjudged, later.each[0].1), (5, 5, 1.0));
    // picks at random are not: ten picks of a tile that is never the same
    let mut lines = Vec::new();
    for seed in 1..=10u64 {
        lines.push(line(seed * 60_000, round(seed, &EIGHT)));
        let at = (seed * 5 % 8) as usize;
        let pick = Event::Pick { seed, tile: at, label: String::new(), features: tile(EIGHT[at]).features, clip: None };
        lines.push(line(seed * 60_000 + 10_000, pick));
    }
    assert!(!replay(&[], &lines, 0).clearly_better());
    // nothing to rank is no pass
    assert!(!Replay::default().clearly_better());
}

/// Step 4 of the plan: replay the real log (the settings folder's, or `FRAKTVLIZER_LOG`'s) against the
/// real favourites and print how the profile would have ranked the picks.
/// `cargo test -p fraktvlizer replay_the_log -- --ignored --nocapture`
#[test]
#[ignore]
fn replay_the_log() {
    let dir =
        std::env::var_os("FRAKTVLIZER_LOG").map(std::path::PathBuf::from).or_else(crate::files::settings_dir).expect("a settings folder");
    let favourites: Vec<crate::favourites::Favourite> = crate::files::read_setting(Some(&dir), crate::favourites::FILE);
    let lines = log::read(&dir);
    // every pick, each judged by what came before it: the many picks tell variants apart, but
    // the numbers above were chosen on them; the picks since `TUNED` are the honest test
    let (every, since) = (replay(&favourites, &lines, 0), replay(&favourites, &lines, TUNED));
    let (first, top3, rank, likelihood) = Replay::RULES;
    println!("{} lines, {} favourites, {} picks of a round's tile", lines.len(), favourites.len(), every.picks);
    println!("                    every pick   since tuned   rules alone");
    println!("picks               {:10}   {:11}", every.picks, since.picks);
    let row = |name: &str, of: &dyn Fn(&Replay) -> f32, rules: f32| {
        println!("{name:18}  {:10.3}   {:11.3}   {rules:11.3}", of(&every), of(&since));
    };
    row("ranked first", &|played| played.first / played.picks.max(1) as f32, first);
    row("in the top 3", &Replay::top3_rate, top3);
    row("mean rank", &Replay::mean_rank, rank);
    row("mean likelihood", &Replay::mean_likelihood, likelihood);
    println!("clearly better since tuned: {}", since.clearly_better());
    let learnt = Learner::rebuilt(&favourites, &lines);
    let mut top: Vec<(&String, &Learnt)> = learnt.profile.features.iter().collect();
    top.sort_by(|a, b| b.1.weight.total_cmp(&a.1.weight));
    println!(
        "the profile now: {} events, {} choices remembered, sureness {:.2}",
        learnt.profile.total,
        learnt.profile.choices.len(),
        learnt.profile.sureness()
    );
    println!("refused: {:?}", learnt.profile.refused());
    for (feature, learnt) in top.iter().take(20).chain(top.iter().rev().take(10).rev()) {
        println!("  {feature:40} weight {:+.2} evidence {:7.2}", learnt.weight, learnt.evidence);
    }
}

/// Unlearn takes one lesson out and leaves the others; the profile made again from the log
/// unlearns it too, and picks after it may teach it again.
#[test]
fn unlearn_takes_one_lesson_out() {
    let mut lines = Vec::new();
    for seed in 0..30 {
        lines.push(line(seed * 20_000, round(seed, &EIGHT)));
        lines.push(line(
            seed * 20_000 + 10_000,
            Event::Pick { seed, tile: (seed % 2) as usize, label: String::new(), features: Vec::new(), clip: None },
        ));
    }
    let learnt = Learner::rebuilt(&[], &lines);
    assert!(weight(&learnt, "fx+:Thermal") > 0.2 && weight(&learnt, "fx+:Strobe") > 0.2);
    lines.push(line(700_000, Event::Unlearn { feature: "fx+:Thermal".into() }));
    let unlearnt = Learner::rebuilt(&[], &lines);
    assert_eq!(weight(&unlearnt, "fx+:Thermal"), 0.0);
    assert!(weight(&unlearnt, "fx+:Strobe") > 0.2);
    lines.push(line(720_000, round(40, &EIGHT)));
    lines.push(line(730_000, Event::Pick { seed: 40, tile: 0, label: String::new(), features: Vec::new(), clip: None }));
    assert!(weight(&Learner::rebuilt(&[], &lines), "fx+:Thermal") > 0.0);
}

/// Plasma is Chill by hand: one retag of a Plasma tile to Drop leaves it (it may have been the
/// Strobe on it), a second moves it, and taking one back puts it home again.
#[test]
fn two_retags_that_agree_move_a_source_to_another_vibe() {
    let retag = |seed, to: &str| {
        let names = vec!["Plasma".to_string(), "Strobe".to_string()];
        line(seed, Event::Retag { seed, tile: 2, from: "Chill".into(), to: to.into(), names })
    };
    let mut learner = Learner::new();
    let homes = |learner: &Learner| learner.profile.homes();
    learner.learn(&retag(1, "Drop"));
    assert_eq!((homes(&learner).of("Plasma"), homes(&learner).of("Strobe")), (Some(Vibe::Chill), Some(Vibe::Drop)));
    learner.learn(&retag(2, "Drop"));
    assert_eq!(homes(&learner).of("Plasma"), Some(Vibe::Drop));
    // the same tile again: the user changed their mind, so its first retag no longer counts
    learner.learn(&retag(2, "Breakdown"));
    assert_eq!(homes(&learner).of("Plasma"), Some(Vibe::Chill));
    assert_eq!(learner.profile.total, 0.0, "a retag is no taste");
}

/// A tile voted down is replaced and the round written again: a vote on the new tile is its own,
/// and leaves the vote down on the tile it replaced standing.
#[test]
fn a_vote_on_a_redrawn_tile_takes_nothing_back() {
    let with_clip = |generator: &str| {
        let mut event = round(1, &EIGHT);
        let Event::Round { tiles, .. } = &mut event else { unreachable!() };
        tiles.iter_mut().for_each(|tile| tile.clip = Some(Clip::new("Tunnel")));
        tiles[3].clip = Some(Clip::new(generator));
        event
    };
    let vote = |vote, generator: &str| Event::Vote {
        seed: 1,
        tile: 3,
        vote,
        label: String::new(),
        features: Vec::new(),
        clip: Some(Box::new(Clip::new(generator))),
    };
    let mut learner = Learner::new();
    learner.learn(&line(1, with_clip("Plasma")));
    learner.learn(&line(2, vote(-1, "Plasma")));
    learner.learn(&line(3, with_clip("Rings")));
    learner.learn(&line(4, vote(1, "Rings")));
    let combos = &learner.profile.combos;
    assert!(combos.score(&Clip::new("Plasma")) < 0.0 && combos.score(&Clip::new("Rings")) > 0.0);
    // Undo brings the tile voted down back and takes its vote back
    learner.learn(&line(5, with_clip("Plasma")));
    learner.learn(&line(6, vote(0, "Plasma")));
    assert!(learner.profile.combos.score(&Clip::new("Plasma")).abs() < 1e-6);
}

#[test]
fn the_profile_is_kept_and_made_again_from_the_log_when_its_file_is_gone() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-taste-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pick = Event::Pick { seed: 1, tile: 0, label: String::new(), features: tile(EIGHT[0]).features, clip: None };
    for (at, event) in [round(1, &EIGHT), pick].into_iter().enumerate() {
        log::append(&dir, &line(at as u64 * 1000, event)).unwrap();
    }
    assert!(Learner::kept(&dir).is_none());
    let made = Learner::remade(&dir, &[], u64::MAX);
    assert!(weight(&made, "fx+:Thermal") > 0.0);
    let mut kept = made.profile.clone();
    kept.off = true;
    Learner { profile: kept.clone(), ..Learner::default() }.save(&dir).unwrap();
    assert_eq!(Learner::kept(&dir).unwrap().profile, kept, "read back as written, the log left alone");
    // an older format is made again
    std::fs::write(dir.join(FILE), r#"{"format":0,"total":99.0,"features":{}}"#).unwrap();
    assert!(Learner::kept(&dir).is_none());
    // what the app logs while the thread reads is learnt once: left out of the read, taken after
    let late = line(5000, Event::Pick { seed: 1, tile: 3, label: String::new(), features: tile(EIGHT[3]).features, clip: None });
    log::append(&dir, &late).unwrap();
    let mut landed = Learner::remade(&dir, &[], 5000);
    assert_eq!(landed.profile, made.profile);
    landed.take(&[], &late);
    assert_eq!(landed.profile, Learner::remade(&dir, &[], u64::MAX).profile);
    assert_ne!(landed.profile, made.profile);
}
