//! Autopilot driven through the whole app on a made-up beat clock (`Autopilot::clock`), with the
//! music set by hand (`Sections::force`).
use super::*;
use crate::ui_tests::{edit_show, show, whole_app};
use egui_kittest::Harness;

/// The app in Jam on a layer that plays a generator clip, with Autopilot on at beat 0 in a Chill.
fn jam_app() -> (Harness<'static, App>, usize) {
    let mut harness = whole_app(crate::Workspace::Perform);
    let before = show(&harness);
    let layer = (0..before.layers.len()).find(|layer| crate::jam::base(&before, *layer).is_some()).expect("a generator layer");
    let state = harness.state_mut();
    (state.jam.on, state.selected) = (true, layer);
    state.autopilot.clock = Some(0.0);
    state.autopilot.on = [false, true];
    state.autopilot.sections.force(Section::Chill, false);
    edit_show(&mut harness, |show| show.launch = crate::clips::Launch::Off);
    (harness, layer)
}

fn at_beat(harness: &mut Harness<App>, beat: f64) {
    harness.state_mut().autopilot.clock = Some(beat);
    harness.run_steps(2);
}

fn planned_tile(harness: &Harness<App>) -> Option<TilePlan> {
    match &harness.state().autopilot.jam.plan {
        Some(Plan { what: Planned::Tile(tile), .. }) => Some((**tile).clone()),
        _ => None,
    }
}

/// The look the layer plays, as a tile shows it.
fn live(harness: &Harness<App>, layer: usize) -> Clip {
    let show = show(harness);
    Clip { name: None, transition: None, ..show.layers[layer].live().unwrap().clone() }
}

#[test]
fn the_plan_shows_at_bar_7_of_8_and_lands_on_the_phrase_line_outside_the_undo_history() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 23.5);
    assert!(planned_tile(&harness).is_none(), "nothing before bar 7");
    at_beat(&mut harness, 24.0);
    let plan = planned_tile(&harness).expect("planned at bar 7");
    let why = &plan.why;
    assert!(why.how == "drawn" && why.passing >= 1 && why.pool >= why.passing && why.near.is_none(), "{why:?}");
    assert_eq!(harness.state().jam.queued.as_ref().map(|(at, ..)| *at), Some(32.0), "queued for the phrase's last bar line");
    let (before, undo) = (live(&harness, layer), harness.state().edits.history.depth());
    at_beat(&mut harness, 31.9);
    assert_eq!(live(&harness, layer), before, "not before the line");
    at_beat(&mut harness, 32.0);
    assert_eq!(live(&harness, layer), plan.clip, "the planned look landed");
    let ap = &harness.state().autopilot.jam;
    assert_eq!((ap.phrase_from, ap.plan.is_none()), (32.0, true), "a new phrase from the line");
    assert_eq!(harness.state().edits.history.depth(), undo, "the auto pick is no undo step");
    // Back still returns the look before it
    let mut now = show(&harness);
    harness.state_mut().jam_back(&mut now);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(now);
    harness.run_steps(2);
    assert_eq!(live(&harness, layer), before);
}

/// ↓ moves on at once, but never within `SETTLE` bars of Autopilot's last look (2026-11-22: three
/// ↓ landed four looks in 22 s); Next now (N) is the user's and lands on the next bar line.
#[test]
fn down_and_wrong_vibe_on_an_auto_pick_land_another_tile_two_bars_after_the_last() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 24.0);
    at_beat(&mut harness, 32.0);
    let landed = live(&harness, layer);
    at_beat(&mut harness, 34.5);
    assert!(harness.state().autopilot.jam.plan.is_none(), "nothing planned mid-phrase");
    harness.key_press(eframe::egui::Key::ArrowDown);
    harness.run_steps(2);
    let plan = harness.state().autopilot.jam.plan.clone().expect("↓ plans at once");
    assert_eq!(plan.at, 40.0, "two bars after the look landed on 32, not the next bar line");
    at_beat(&mut harness, 40.0);
    assert_ne!(live(&harness, layer), landed);
    // well after the last look ↓ lands on the next bar line
    at_beat(&mut harness, 49.0);
    harness.key_press(eframe::egui::Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().map(|plan| plan.at), Some(52.0));
    at_beat(&mut harness, 52.0);
    // ⇧↓ on the new auto pick does the same; ↑ leaves Autopilot be
    at_beat(&mut harness, 53.0);
    harness.key_press(eframe::egui::Key::ArrowUp);
    harness.run_steps(2);
    assert!(harness.state().autopilot.jam.plan.is_none());
    harness.key_press_modifiers(eframe::egui::Modifiers::SHIFT, eframe::egui::Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().map(|plan| plan.at), Some(60.0));
    // Next now is not held back
    harness.key_press(eframe::egui::Key::N);
    harness.run_steps(2);
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().map(|plan| plan.at), Some(56.0));
}

#[test]
fn a_hand_pick_restarts_the_phrase_and_clears_the_plan() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 25.0);
    assert!(planned_tile(&harness).is_some());
    let tile = harness.state().jam_tiles(&show(&harness))[1].clone();
    let mut now = show(&harness);
    harness.state_mut().jam_take(1, tile.clip.clone(), tile.label, &mut now, true);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(now);
    harness.run_steps(2);
    assert_eq!(live(&harness, layer), tile.clip);
    let ap = &harness.state().autopilot.jam;
    assert_eq!((ap.phrase_from, ap.plan.is_none()), (24.0, true), "counting from the bar of the hand pick");
}

#[test]
fn a_drop_lands_with_a_one_beat_transition_and_time_or_heat_by_hand_takes_over_until_from_music() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().autopilot.sections.force(Section::Drop, false);
    // a user who picks Drop tiles in a Drop gets one
    harness.state_mut().taste.profile.section_vibes.insert("Drop".into(), [1000.0, 0.0, 0.0, 0.0]);
    at_beat(&mut harness, 24.0);
    let plan = planned_tile(&harness).unwrap();
    assert_eq!(plan.vibe, Vibe::Drop, "a Drop tile for a Drop");
    at_beat(&mut harness, 32.0);
    let transition = show(&harness).layers[layer].transition;
    assert_eq!((transition.length, transition.beats), (1.0, true));
    let jam = &harness.state().jam;
    assert_eq!((jam.heat, jam.colour, jam.light), (0.8, 0.6, 0.3), "Heat, Colour and Light from the music on the bar it landed");
    harness.state_mut().jam.heat = 0.3;
    harness.state_mut().jam.colour = -0.2;
    edit_show(&mut harness, |show| show.layers[layer].transition.length = 8.0);
    at_beat(&mut harness, 33.0);
    let prefs = &harness.state().prefs.autopilot;
    assert!(!prefs.heat_from_music && !prefs.colour_from_music && !prefs.time_from_music, "a hand on one takes it from the music");
    assert!(prefs.light_from_music, "the one not touched stays");
    assert!(harness.state().autopilot_taken_over());
    harness.state_mut().autopilot_from_music();
    let state = harness.state();
    assert!(!state.autopilot_taken_over(), "From music gives them all back");
    assert_eq!((state.jam.heat, state.jam.colour), (0.8, 0.6), "at once, at the section's values");
}

#[test]
fn a_breakdown_pick_is_made_dark_then_it_waits_and_the_kick_back_lands_a_bright_drop_on_the_next_bar() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().jam.light = 0.2;
    harness.state_mut().autopilot.sections.force(Section::Breakdown, false);
    at_beat(&mut harness, 24.0);
    assert_eq!((harness.state().jam.light, harness.state().jam.colour), (-0.5, -0.3), "the round is drawn dark and nearly grey");
    let plan = planned_tile(&harness).unwrap();
    assert_eq!(harness.state().jam_tiles(&show(&harness))[plan.tile].clip, plan.clip, "the tile shows what lands");
    at_beat(&mut harness, 32.0);
    assert_eq!(harness.state().jam.light, -0.5, "Light stays the music's while the Breakdown lasts");
    assert!(harness.state().autopilot.jam.waiting, "one Breakdown pick, then it waits");
    at_beat(&mut harness, 60.0);
    assert!(planned_tile(&harness).is_none(), "the count stops while it waits");
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 61.0);
    let plan = planned_tile(&harness).expect("the drop is planned at once");
    assert_eq!((plan.vibe, harness.state().autopilot.jam.plan.as_ref().unwrap().at), (Vibe::Drop, 64.0), "a Drop tile on the next bar");
    assert_eq!(harness.state().jam.light, 0.3, "the caught drop is drawn brighter");
    at_beat(&mut harness, 64.0);
    // but for the last digits: the show rounds a landed look's colours a hair (2026-11-18, the first Drop tile with
    // own colours here, once two new generators changed the draws)
    assert!(crate::favourites::same_look(&live(&harness, layer), &plan.clip), "the Drop tile landed");
    assert_eq!(harness.state().autopilot.jam.phrase_from, 64.0);
}

/// A near-black live look is climbed out of: the round is drawn at Light 0.5 even with Light in
/// the user's hand, and their Light comes back as the pick lands.
#[test]
fn out_of_a_black_look_the_round_is_drawn_brighter_and_the_users_light_comes_back() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().prefs.autopilot.light_from_music = false;
    harness.state_mut().jam.light = 0.1;
    let black = engine::Look { light: 0.005, ..engine::Look::default() };
    let lit = engine::Look { light: 0.4, print: [0.5; 6], ..engine::Look::default() };
    let playing = show(&harness).layers[layer].live().unwrap().clone();
    engine::lock(&harness.state().preview).looks.push((playing, black));
    let measure_tiles = |harness: &mut Harness<App>, look: engine::Look| {
        let clips: Vec<Clip> = harness.state().jam_tiles(&show(harness)).into_iter().map(|tile| tile.clip).collect();
        engine::lock(&harness.state().preview).looks.extend(clips.into_iter().map(|clip| (clip, look)));
    };
    // the first frame only draws the round brighter, which wants measuring; the Light set by hand
    // above would hold the Rerolls off
    at_beat(&mut harness, 0.5);
    harness.state_mut().autopilot.hand_at = None;
    // every tile black: it rerolls past the phrase's two Rerolls, at once, not two bars before the line
    for at in 0..4 {
        measure_tiles(&mut harness, black);
        at_beat(&mut harness, 1.0 + 0.5 * at as f64);
        assert!(planned_tile(&harness).is_none(), "nothing black is planned");
    }
    assert!(harness.state().autopilot.jam.rerolls > 2, "it keeps rolling");
    assert_eq!(harness.state().jam.light, 0.5, "the round out of black is drawn brighter");
    measure_tiles(&mut harness, lit);
    at_beat(&mut harness, 3.5);
    assert!(planned_tile(&harness).is_some(), "a lit round is planned");
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().unwrap().at, 4.0, "for the next bar line");
    at_beat(&mut harness, 4.0);
    assert_eq!(harness.state().jam.light, 0.1, "the user's Light back once it landed");
    assert!(!harness.state().prefs.autopilot.light_from_music, "and Light still theirs");
}

/// A drop the reader caught again (a fill it took for the drop's end) lands a Drop tile on the next
/// bar, without a Breakdown pick waiting for it; once, while the bar's catch lasts.
#[test]
fn a_drop_caught_out_of_chill_lands_on_the_next_bar_once() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 1.0);
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 9.0);
    let plan = planned_tile(&harness).expect("planned as it was caught");
    assert_eq!((plan.vibe, harness.state().autopilot.jam.plan.as_ref().unwrap().at), (Vibe::Drop, 12.0));
    at_beat(&mut harness, 12.0);
    // the show rounds colours a hair, so the look is compared without them
    let (now, kinds) = (live(&harness, layer), |clip: &Clip| clip.effects.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>());
    assert_eq!((&now.generator, now.params.clone(), kinds(&now)), (&plan.clip.generator, plan.clip.params.clone(), kinds(&plan.clip)));
    at_beat(&mut harness, 12.5);
    assert!(planned_tile(&harness).is_none(), "the catch still read is not caught twice");
}

/// Autopilot plays the vibes as the user picks them in the section, not the section's alone
/// (2026-11-22: in a Drop the user picked a Drop tile 35% of the time, Autopilot every time).
#[test]
fn a_user_who_picks_build_tiles_in_a_drop_gets_one_from_autopilot() {
    let (mut harness, _) = jam_app();
    harness.state_mut().autopilot.sections.force(Section::Drop, false);
    harness.state_mut().taste.profile.section_vibes.insert("Drop".into(), [0.0, 1000.0, 0.0, 0.0]);
    at_beat(&mut harness, 24.0);
    assert_eq!(planned_tile(&harness).expect("planned at bar 7").vibe, Vibe::Build);
}

/// The drop ending plans the next look soon, not at the phrase's end: two bar lines on, so a fill
/// the reader took for its end can be caught again first.
#[test]
fn the_end_of_a_drop_lands_a_new_look_two_bars_on() {
    let (mut harness, _) = jam_app();
    harness.state_mut().autopilot.sections.force(Section::Drop, false);
    at_beat(&mut harness, 1.0);
    assert!(planned_tile(&harness).is_none(), "mid-phrase in the drop, nothing yet");
    harness.state_mut().autopilot.sections.force(Section::Breakdown, false);
    at_beat(&mut harness, 9.0);
    planned_tile(&harness).expect("planned as the drop ends");
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().unwrap().at, 16.0);
}

/// Both running, the end of a drop: Classic's column waits for Jam's bar, two bar lines on, so the
/// two land together; Classic alone still fires on the next bar.
#[test]
fn the_end_of_a_drop_lands_the_column_and_the_look_together() {
    for both in [true, false] {
        let (mut harness, layer) = jam_app();
        let other = (0..show(&harness).layers.len()).find(|at| *at != layer).expect("another layer");
        let state = harness.state_mut();
        (state.jam.on, state.selected, state.autopilot.on) = (false, other, [true, both]);
        state.autopilot.sections.force(Section::Drop, false);
        at_beat(&mut harness, 1.0);
        harness.state_mut().autopilot.sections.force(Section::Breakdown, false);
        at_beat(&mut harness, 9.0);
        let column = harness.state().autopilot.classic.plan.as_ref().expect("Classic plans as the drop ends").at;
        if both {
            let tile = harness.state().autopilot.jam.plan.as_ref().expect("Jam plans as the drop ends").at;
            assert_eq!((column, tile), (16.0, 16.0));
        } else {
            assert_eq!(column, 12.0, "alone, the next bar");
        }
    }
}

/// The drop caught again before the look for its end landed was a fill: nothing lands, the drop
/// look plays on (2026-11-22: Drop, Breakdown and Drop looks within 4 s).
#[test]
fn a_drop_caught_again_before_its_end_landed_was_a_fill() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().autopilot.sections.force(Section::Drop, false);
    at_beat(&mut harness, 1.0);
    let before = live(&harness, layer);
    harness.state_mut().autopilot.sections.force(Section::Breakdown, false);
    at_beat(&mut harness, 9.0);
    assert!(planned_tile(&harness).is_some(), "planned as the drop ends");
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 10.0);
    assert!(planned_tile(&harness).is_none(), "the fill's plan is dropped and no caught drop planned");
    at_beat(&mut harness, 16.0);
    assert_eq!(live(&harness, layer), before, "the drop look plays on");
}

#[test]
fn skip_plans_another_tile() {
    let (mut harness, _) = jam_app();
    at_beat(&mut harness, 24.0);
    let first = planned_tile(&harness).unwrap();
    let mut now = show(&harness);
    harness.state_mut().autopilot_skip(true, &mut now);
    let second = planned_tile(&harness).expect("planned again");
    assert_ne!(first.tile, second.tile);
}

/// A Back off Autopilot's look is a no to it for the rest of the run, not for one phrase.
#[test]
fn a_look_backed_off_is_never_planned_again() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 24.0);
    at_beat(&mut harness, 32.0);
    let landed = live(&harness, layer);
    let mut now = show(&harness);
    harness.state_mut().jam_back(&mut now);
    *harness.state().show.lock().unwrap() = std::sync::Arc::new(now);
    harness.run_steps(2);
    assert!(harness.state().autopilot.refused.contains(&landed), "Back off the auto pick is a no");
    // the phrase counts from the Back's bar
    at_beat(&mut harness, 56.0);
    assert_ne!(planned_tile(&harness).expect("planned again").clip, landed);
}

/// A tile held by right-click is the user's to fire; with every tile held nothing is on offer,
/// and Autopilot rerolls rather than stay for the phrase.
#[test]
fn held_tiles_are_never_planned_and_none_on_offer_rerolls() {
    let (mut harness, _) = jam_app();
    let tiles = harness.state().jam_tiles(&show(&harness));
    harness.state_mut().jam.held = tiles.iter().cloned().enumerate().filter(|(at, _)| *at != 5).collect();
    at_beat(&mut harness, 24.0);
    assert_eq!(planned_tile(&harness).map(|plan| plan.tile), Some(5), "the one tile not held");

    let (mut harness, _) = jam_app();
    let tiles = harness.state().jam_tiles(&show(&harness));
    harness.state_mut().jam.held = tiles.into_iter().enumerate().collect();
    let seed = harness.state().jam.seed;
    at_beat(&mut harness, 24.0);
    assert!(planned_tile(&harness).is_none() && harness.state().jam.seed != seed, "rerolled instead of staying");
}

/// A source Autopilot landed lately is passed over while a tile of another is on offer.
#[test]
fn a_source_played_lately_waits_while_another_is_on_offer() {
    let (mut harness, layer) = jam_app();
    // the Chill's Heat, Colour and Light already, so planning draws no other tiles
    let jam = &mut harness.state_mut().jam;
    (jam.heat, jam.colour, jam.light) = (0.25, 0.3, 0.0);
    let now = show(&harness);
    let source = now.layers[layer].live().unwrap().generator.clone();
    let mut others: Vec<String> = harness.state().jam_tiles(&now).into_iter().map(|tile| tile.clip.generator).collect();
    others.retain(|other| *other != source);
    others.dedup();
    assert!(others.len() >= 2, "tiles of other sources: {others:?}");
    let kept = others[0].clone();
    harness.state_mut().autopilot.played = others[1..].iter().map(|other| (other.clone(), 0.0)).collect();
    at_beat(&mut harness, 24.0);
    let planned = planned_tile(&harness).expect("planned").clip.generator;
    assert!(planned == source || planned == kept, "{planned} was played lately");
}

/// A plan that moves the mood (here into the Chill's) draws other tiles than those shown: those are
/// measured ahead, so they are judged on their looks. Each measured as the live look, it rerolls
/// instead of planning a tile nothing checked, as it did before (2026-11-24).
#[test]
fn the_round_a_section_change_brings_is_measured_before_the_plan() {
    let (mut harness, layer) = jam_app();
    let now = show(&harness);
    let ahead = harness.state().autopilot_to_measure(&now);
    let shown: Vec<Clip> = harness.state().jam_tiles(&now).into_iter().map(|tile| tile.clip).collect();
    assert!(ahead.iter().filter(|clip| !shown.contains(clip)).count() >= 8, "the Chill's round, not the tiles shown");
    // first the eight the tiles will show at the Chill's mood, so a round measured in part is whole tiles
    let jam = &mut harness.state_mut().jam;
    let was = (jam.heat, jam.colour, jam.light);
    (jam.heat, jam.colour, jam.light) = (0.25, 0.3, 0.0);
    let then: Vec<Clip> = harness.state().jam_tiles(&now).into_iter().map(|tile| tile.clip).collect();
    let jam = &mut harness.state_mut().jam;
    (jam.heat, jam.colour, jam.light) = was;
    assert_eq!(ahead[..8], then[..]);
    let same = engine::Look { light: 0.4, print: [0.25; 6], ..engine::Look::default() };
    let looks = ahead.into_iter().chain([now.layers[layer].live().unwrap().clone()]).map(|clip| (clip, same));
    engine::lock(&harness.state().preview).looks.extend(looks);
    let seed = harness.state().jam.seed;
    at_beat(&mut harness, 24.0);
    assert!(planned_tile(&harness).is_none() && harness.state().jam.seed != seed, "rerolled: every tile was checked and too close");
}

/// Every tile measured as the live look (too close): one Reroll, off the Back trail; with the
/// pointer then over the tiles no second one, and the best of what was seen lands.
#[test]
fn when_every_candidate_fails_it_rerolls_once_off_the_trail_then_lands_the_best() {
    let (mut harness, layer) = jam_app();
    let same = engine::Look { light: 0.4, print: [0.25; 6], ..engine::Look::default() };
    let measure_all = |harness: &mut Harness<App>| {
        let app = harness.state();
        let mut clips: Vec<Clip> = app.jam_tiles(&show(harness)).into_iter().map(|tile| tile.clip).collect();
        clips.push(show(harness).layers[layer].live().unwrap().clone());
        let mut previews = engine::lock(&app.preview);
        previews.looks.extend(clips.into_iter().map(|clip| (clip, same)));
    };
    measure_all(&mut harness);
    let (seed, trail) = (harness.state().jam.seed, harness.state().jam.trail.len());
    at_beat(&mut harness, 24.0);
    assert!(planned_tile(&harness).is_none() && harness.state().jam.seed != seed, "rerolled instead of planning");
    assert_eq!(harness.state().jam.trail.len(), trail, "an Autopilot Reroll is not on Back's trail");
    assert_eq!(harness.state().autopilot.jam.rerolls, 1);
    measure_all(&mut harness);
    harness.state_mut().autopilot.pointer_on_tiles = true;
    at_beat(&mut harness, 25.0);
    assert_eq!(harness.state().autopilot.jam.rerolls, 1, "no Reroll under the user's hand");
    let plan = planned_tile(&harness).expect("the best that failed only on closeness");
    let why = &plan.why;
    assert!(why.how == "best" && why.passing == 0 && why.fails == ["too close"], "{why:?}");
    assert_eq!(why.near.map(|near| near[1]), Some(0.0), "the print distance it failed by");
    at_beat(&mut harness, 32.0);
    assert_eq!(live(&harness, layer), plan.clip);
}

/// The Chill's two tiles measured as the live look (too close), their further draws as another:
/// Autopilot plans one of those, which shows on its tile from then, and rerolls nothing.
#[test]
fn a_further_draw_of_the_sections_tiles_is_planned_and_shows_on_its_tile() {
    let (mut harness, layer) = jam_app();
    // the Chill's Heat, Colour and Light already, so planning draws no other tiles
    let jam = &mut harness.state_mut().jam;
    (jam.heat, jam.colour, jam.light) = (0.25, 0.3, 0.0);
    let same = engine::Look { light: 0.4, print: [0.25; 6], ..engine::Look::default() };
    let other = engine::Look { print: [0.9, 0.0, 0.9, 0.0, 0.9, 0.0], ..same };
    let (now, app) = (show(&harness), harness.state());
    let extras = app.autopilot_to_measure(&now);
    assert!(!extras.is_empty(), "further draws of the Chill's tiles");
    let shown = app.jam_tiles(&now).into_iter().map(|tile| tile.clip).chain([now.layers[layer].live().unwrap().clone()]);
    let looks: Vec<(Clip, engine::Look)> = shown.map(|clip| (clip, same)).chain(extras.iter().cloned().map(|clip| (clip, other))).collect();
    engine::lock(&app.preview).looks.extend(looks);
    let seed = app.jam.seed;
    at_beat(&mut harness, 24.0);
    let plan = planned_tile(&harness).expect("a further draw fits");
    assert!(extras.contains(&plan.clip), "not one of the tiles, which are too close");
    assert_eq!(harness.state().jam.seed, seed, "no Reroll");
    assert_eq!(harness.state().jam_tiles(&show(&harness))[plan.tile].clip, plan.clip, "it shows on its tile");
    at_beat(&mut harness, 32.0);
    assert_eq!(live(&harness, layer), plan.clip);
}

#[test]
fn n_and_h_do_nothing_while_autopilot_is_off_and_hold_freezes_the_count() {
    let (mut harness, _) = jam_app();
    harness.state_mut().autopilot.on = [false, false];
    harness.key_press(eframe::egui::Key::H);
    harness.run_steps(2);
    assert!(!harness.state().autopilot.jam.hold);
    harness.state_mut().autopilot.on = [false, true];
    harness.run_steps(1);
    harness.key_press(eframe::egui::Key::H);
    harness.run_steps(2);
    assert!(harness.state().autopilot.jam.hold);
    at_beat(&mut harness, 40.0);
    assert!(planned_tile(&harness).is_none(), "nothing lands while held");
    harness.key_press(eframe::egui::Key::H);
    harness.run_steps(2);
    assert_eq!(harness.state().autopilot.jam.phrase_from, 40.0, "letting go starts a new phrase");
    harness.key_press(eframe::egui::Key::N);
    harness.run_steps(2);
    assert_eq!(harness.state().autopilot.jam.plan.as_ref().map(|plan| plan.at), Some(44.0), "Next now lands on the next bar line");
}

/// The app in Classic with Autopilot on at beat 0 in a Chill, Launch on the beat.
fn classic_app() -> Harness<'static, App> {
    let mut harness = whole_app(crate::Workspace::Perform);
    let state = harness.state_mut();
    state.autopilot.clock = Some(0.0);
    state.autopilot.on = [true, false];
    state.autopilot.sections.force(Section::Chill, false);
    edit_show(&mut harness, |show| show.launch = crate::clips::Launch::Beat);
    harness
}

fn planned_column(harness: &Harness<App>) -> Option<usize> {
    harness.state().autopilot_column()
}

#[test]
fn classic_plans_at_bar_15_of_16_and_fires_on_the_line_whatever_launch_says_and_an_empty_cell_stays() {
    let mut harness = classic_app();
    at_beat(&mut harness, 55.9);
    assert_eq!(planned_column(&harness), None, "nothing before bar 15");
    at_beat(&mut harness, 56.0);
    let column = planned_column(&harness).expect("planned at bar 15");
    assert!(harness.state().queued.contains(&(64.0, crate::clips::Fire::Column(column))), "on the line, not on Launch's next beat");
    let before = show(&harness);
    at_beat(&mut harness, 63.0);
    assert_eq!(
        show(&harness).layers.iter().map(|layer| layer.playing).collect::<Vec<_>>(),
        before.layers.iter().map(|layer| layer.playing).collect::<Vec<_>>()
    );
    at_beat(&mut harness, 64.0);
    let after = show(&harness);
    for (layer, (was, now)) in before.layers.iter().zip(&after.layers).enumerate() {
        let filled = was.clips.get(column).is_some_and(Option::is_some);
        assert_eq!(now.playing, if filled { Some(column) } else { was.playing }, "layer {layer}: an empty cell keeps what it plays");
    }
    let ap = &harness.state().autopilot;
    assert_eq!(
        (ap.classic.phrase_from, ap.classic.plan.is_none(), ap.fired.last().map(|(column, ..)| *column)),
        (64.0, true, Some(column))
    );
}

/// While Jam autopilot plays unseen, a hand edit of its clip's values in the inspector, and a hand fire
/// reaching its layer, count from that bar; a value of another layer's clip does not.
#[test]
fn jams_autopilot_counts_from_a_hand_edit_or_fire_on_its_layer() {
    let (mut harness, layer) = jam_app();
    let before = show(&harness);
    let other = (0..before.layers.len())
        .find(|at| *at != layer && before.layers[*at].clips.iter().any(Option::is_some))
        .expect("another layer with a clip");
    edit_show(&mut harness, |show| show.layers[other].playing = show.layers[other].clips.iter().position(Option::is_some));
    harness.state_mut().jam.on = false;
    at_beat(&mut harness, 24.0);
    assert!(planned_tile(&harness).is_some(), "Jam plans");
    let edit = |harness: &mut Harness<App>, on: usize| {
        let mut now = show(harness);
        let state = harness.state_mut();
        state.selected = on;
        let before = state.jam_clip_edited_from(&now, on);
        let column = now.layers[on].playing.expect("plays");
        if let Some(param) = now.layers[on].clips[column].as_mut().and_then(|clip| clip.params.first_mut()) {
            param.value = (param.value + 0.25).fract();
        }
        state.jam_clip_edited(before, &mut now, on);
    };
    edit(&mut harness, other);
    assert!(planned_tile(&harness).is_some(), "another layer's clip edited: Jam's plan stands");
    edit(&mut harness, layer);
    let jam = &harness.state().autopilot.jam;
    assert_eq!((jam.plan.is_none(), jam.phrase_from), (true, 24.0), "its own clip edited: it counts from there");
    at_beat(&mut harness, 56.0);
    assert!(planned_tile(&harness).is_none(), "16 bars from the edit, not from bar 1");
    at_beat(&mut harness, 80.0);
    assert!(planned_tile(&harness).is_some(), "plans two bars before the phrase from the edit ends");
    let mut now = show(&harness);
    let column = now.layers[layer].clips.iter().position(Option::is_some).expect("a clip");
    harness.state_mut().fire(crate::clips::Fire::Clip((layer, column)), &mut now, true);
    let jam = &harness.state().autopilot.jam;
    assert_eq!((jam.plan.is_none(), jam.phrase_from), (true, 80.0), "a hand fire on its layer counts from there too");
}

/// Both running, lengths in step: a hand fire on another layer moves Classic off Jam's line, and each
/// landing brings it back, so they land on one beat again (user, 2026-12-18); 16 against 25 bars
/// stay each on its own.
#[test]
fn both_autopilots_come_back_to_one_phrase_line() {
    for (classic, jams, joins) in [(16, 16, true), (8, 32, true), (16, 25, false)] {
        let (mut harness, layer) = jam_app();
        let other = (0..show(&harness).layers.len())
            .find(|at| *at != layer && show(&harness).layers[*at].clips.iter().any(Option::is_some))
            .expect("another layer with a clip");
        let state = harness.state_mut();
        (state.jam.on, state.selected, state.autopilot.on) = (false, other, [true, true]);
        (state.prefs.autopilot.every_classic, state.prefs.autopilot.every_jam) = (classic, jams);
        at_beat(&mut harness, 0.0);
        // bar 5: a clip fired by hand on another layer than Jam's counts Classic from there
        at_beat(&mut harness, 16.0);
        let mut now = show(&harness);
        let column = now.layers[other].clips.iter().position(Option::is_some).expect("a clip");
        harness.state_mut().fire(crate::clips::Fire::Clip((other, column)), &mut now, true);
        assert_eq!(harness.state().autopilot.classic.phrase_from, 16.0, "{classic}/{jams}: counted from the hand fire");
        // three landings each later, wherever they fell
        for beat in (17..=(3 * 4 * classic.max(jams)) as usize).step_by(4) {
            at_beat(&mut harness, beat as f64);
        }
        let ap = &harness.state().autopilot;
        let apart = (ap.jam.phrase_from - ap.classic.phrase_from).rem_euclid(4.0 * classic.min(jams) as f64);
        assert_eq!(apart == 0.0, joins, "{classic}/{jams}: Jam from {}, Classic from {}", ap.jam.phrase_from, ap.classic.phrase_from);
        if classic == jams {
            assert_eq!(ap.jam.phrase_from, ap.classic.phrase_from, "equal lengths land on one beat");
        }
    }
}

/// The inspector drawn on Jam autopilot's layer, nothing touched: it plans and lands as before, so
/// drawing alone never reads as a hand edit.
#[test]
fn jams_autopilot_lands_with_its_layer_in_the_inspector() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().jam.on = false;
    assert_eq!(harness.state().selected, layer);
    at_beat(&mut harness, 24.0);
    let plan = planned_tile(&harness).expect("Jam plans");
    at_beat(&mut harness, 32.0);
    assert_eq!(live(&harness, layer), plan.clip, "the plan landed");
}

/// Jam autopilot's layer deleted while it plays unseen: it turns itself off, never jumps to another.
#[test]
fn jams_autopilot_stops_when_its_layer_goes() {
    let (mut harness, layer) = jam_app();
    harness.state_mut().jam.on = false;
    at_beat(&mut harness, 8.0);
    edit_show(&mut harness, |show| {
        show.layers.remove(layer);
    });
    at_beat(&mut harness, 9.0);
    assert_eq!(harness.state().autopilot.on, [false, false]);
}

/// A column whose clips all lie on layers Classic leaves alone would "land" and change nothing: never chosen.
#[test]
fn classic_never_plans_a_column_that_would_change_no_layer() {
    let mut harness = classic_app();
    let every = || Some(engine::OwnAutopilot { every: 128, ..Default::default() });
    edit_show(&mut harness, |show| show.layers.iter_mut().for_each(|layer| layer.autopilot = every()));
    at_beat(&mut harness, 56.0);
    assert_eq!(planned_column(&harness), None, "every layer plays by its own");
    assert_eq!(harness.state().autopilot.classic.note.as_deref(), Some("Stays: no column to fire"));
    // the base layer back in Classic's hands: only a column with a clip there is a fire
    edit_show(&mut harness, |show| show.layers[0].autopilot = None);
    // a phrase that stayed plans again in the next
    at_beat(&mut harness, 64.0);
    at_beat(&mut harness, 120.0);
    let column = planned_column(&harness).expect("a column the base layer has a clip in");
    assert!(show(&harness).layers[0].clips[column].is_some(), "{column}");
    assert_eq!(harness.state().own_paused(&show(&harness), 0), None);
}

/// The layer Jam holds, and a group holding it, say so: in the Own chip's list and the inspectors.
#[test]
fn own_autopilots_held_by_jam_say_so() {
    let (mut harness, layer) = jam_app();
    edit_show(&mut harness, |show| {
        let mut group = engine::Group::new("Group");
        group.autopilot = Some(engine::OwnAutopilot::default());
        show.groups.push(group);
        show.layers[layer].group = Some(0);
        show.layers[layer].autopilot = Some(engine::OwnAutopilot::default());
    });
    let now = show(&harness);
    let state = harness.state();
    let held: Vec<bool> = state.own_autopilots(&now).iter().map(|own| own.3).collect();
    assert_eq!(held, [true, true], "the layer, then its group");
    assert!(state.own_paused(&now, layer).is_some());
    assert!(state.own_group_paused(&now, 0).is_some_and(|said| said.contains(&now.layers[layer].name)));
    // Jam shown no more and its Autopilot off: nothing holds them
    let state = harness.state_mut();
    (state.jam.on, state.autopilot.on) = (false, [false, false]);
    let state = harness.state();
    assert_eq!(state.own_autopilots(&now).iter().map(|own| own.3).collect::<Vec<_>>(), [false, false]);
    assert_eq!(state.own_group_paused(&now, 0), None);
}

/// Any whole number of bars, or seconds at the tempo playing (user, 2026-12-18: 6, 24 or 25 bars, or by time).
#[test]
fn a_phrase_of_25_bars_or_of_seconds_lands_where_it_ends() {
    let mut harness = classic_app();
    harness.state_mut().prefs.autopilot.every_classic = 25;
    at_beat(&mut harness, 91.9);
    assert_eq!(planned_column(&harness), None, "nothing before bar 24");
    at_beat(&mut harness, 92.0);
    let column = planned_column(&harness).expect("planned two bars before the end");
    assert!(harness.state().queued.contains(&(100.0, crate::clips::Fire::Column(column))), "on the 25th bar's end");
    at_beat(&mut harness, 100.0);
    assert_eq!(harness.state().autopilot.classic.phrase_from, 100.0);

    let mut harness = classic_app();
    let bpm = engine::lock(&harness.state().tempo).bpm as f64;
    let prefs = &mut harness.state_mut().prefs.autopilot;
    (prefs.every_classic, prefs.seconds_classic) = (30, true);
    let end = 30.0 * bpm / 60.0;
    at_beat(&mut harness, end - 2.0 * bar());
    let column = planned_column(&harness).expect("planned two bars before 30 s");
    assert!(harness.state().queued.contains(&(end, crate::clips::Fire::Column(column))), "30 s at {bpm} bpm");
    assert_eq!(harness.state().autopilot_every_words(false), "30 s");
}

/// Autopilot's fires are no hand launches in Jam's log (`jam/night.rs`).
#[test]
fn classics_fires_are_not_logged_as_the_hands() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-classic-night-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = classic_app();
    harness.state_mut().settings = Some(dir.clone());
    at_beat(&mut harness, 56.0);
    planned_column(&harness).expect("planned at bar 15");
    at_beat(&mut harness, 64.0);
    let from = harness.ctx.input(|input| input.time);
    while harness.ctx.input(|input| input.time) - from < 2.0 {
        harness.step();
    }
    let lines = crate::jam::log::read(&dir);
    assert!(!lines.iter().any(|line| matches!(line.event, crate::jam::log::Event::Launch { .. })), "{lines:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Jam autopilot plays on its layer while Classic is shown, whatever layer is picked there (user, 2026-12-18).
#[test]
fn jams_autopilot_plays_on_its_layer_while_classic_is_shown() {
    let (mut harness, layer) = jam_app();
    at_beat(&mut harness, 24.0);
    let plan = planned_tile(&harness).expect("Jam plans");
    let other = (0..show(&harness).layers.len()).find(|at| *at != layer).expect("another layer");
    let state = harness.state_mut();
    (state.jam.on, state.selected) = (false, other);
    let before = show(&harness).layers[other].clone();
    at_beat(&mut harness, 32.0);
    assert_eq!(live(&harness, layer), plan.clip, "the plan landed on Jam's layer");
    let after = &show(&harness).layers[other];
    assert_eq!((after.playing, after.transition), (before.playing, before.transition), "the layer picked in Classic is untouched");
    at_beat(&mut harness, 56.0);
    assert!(planned_tile(&harness).is_some(), "and it plans the next");
}

/// Jam with its Autopilot off goes by the selected layer, as before; with it playing unseen, Jam opens on its layer.
#[test]
fn jam_opens_on_the_selected_layer_unless_its_autopilot_plays_elsewhere() {
    let (mut harness, layer) = jam_app();
    let other = (0..show(&harness).layers.len()).find(|at| *at != layer).expect("another layer");
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.autopilot.on) = (false, other, [false, false]);
    harness.run_steps(2);
    assert_eq!(harness.state().jam_layer(&show(&harness)), other, "Autopilot off: the selected layer");
    harness.state_mut().autopilot.on = [false, true];
    harness.run_steps(2);
    assert_eq!(harness.state().jam_layer(&show(&harness)), layer, "playing unseen: its own layer");
    let mut now = show(&harness);
    harness.state_mut().jam_control(crate::controls::JamControl::Toggle, 1.0, &mut now);
    let state = harness.state();
    assert!(state.jam.on);
    assert_eq!(state.selected, layer, "Jam opens where its Autopilot plays");
}

/// Both Autopilots play at once: Classic's column fires on every layer but the one Jam autopilot plays.
#[test]
fn classics_column_leaves_jam_autopilots_layer_to_it() {
    let (mut harness, layer) = jam_app();
    let other = (0..show(&harness).layers.len()).find(|at| *at != layer).expect("another layer");
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.autopilot.on) = (false, other, [true, true]);
    // Classic starts at bar 15 and joins Jam's line, both landing at 64
    at_beat(&mut harness, 57.0);
    let column = planned_column(&harness).expect("Classic plans");
    let jams = planned_tile(&harness).expect("Jam plans").clip;
    let before = show(&harness);
    at_beat(&mut harness, 64.0);
    let after = show(&harness);
    assert_eq!(live(&harness, layer), jams, "Jam's pick, not the column");
    for (at, (was, now)) in before.layers.iter().zip(&after.layers).enumerate().filter(|(at, _)| *at != layer) {
        let filled = was.clips.get(column).is_some_and(Option::is_some);
        assert_eq!(now.playing, if filled { Some(column) } else { was.playing }, "layer {at}");
    }
}

/// The first layer with two or more clips, and its filled columns.
fn layer_with_clips(harness: &Harness<App>) -> (usize, Vec<usize>) {
    let show = show(harness);
    (0..show.layers.len())
        .map(|layer| (layer, (0..show.layers[layer].clips.len()).filter(|c| show.layers[layer].clips[*c].is_some()).collect::<Vec<_>>()))
        .find(|(_, filled)| filled.len() >= 2)
        .expect("a layer with two clips")
}

/// A layer's own Autopilot plays its next clip after its length, Classic's Autopilot off; its playing
/// clip's own goes before it (user, 2026-12-18, Resolume's way).
#[test]
fn a_layers_own_autopilot_steps_its_clips_and_a_clips_own_goes_first() {
    let mut harness = classic_app();
    harness.state_mut().autopilot.on = [false, false];
    let (layer, filled) = layer_with_clips(&harness);
    edit_show(&mut harness, |show| {
        show.layers[layer].playing = Some(filled[0]);
        show.layers[layer].autopilot = Some(engine::OwnAutopilot { next: engine::AutoNext::Next, every: 2, seconds: false });
    });
    // counted from beat 0, where the edit's frames first saw the clip playing
    at_beat(&mut harness, 7.9);
    assert_eq!(show(&harness).layers[layer].playing, Some(filled[0]), "not before its 2 bars");
    at_beat(&mut harness, 8.0);
    assert_eq!(show(&harness).layers[layer].playing, Some(filled[1]), "the next clip after 2 bars");
    // the clip now playing says 6 bars of its own
    edit_show(&mut harness, |show| {
        show.layers[layer].clips[filled[1]].as_mut().unwrap().autopilot =
            Some(engine::OwnAutopilot { next: engine::AutoNext::Previous, every: 6, seconds: false });
    });
    at_beat(&mut harness, 17.0);
    assert_eq!(show(&harness).layers[layer].playing, Some(filled[1]), "its own 6 bars, not the layer's 2");
    at_beat(&mut harness, 32.0);
    assert_eq!(show(&harness).layers[layer].playing, Some(filled[0]), "Previous after 6 bars");
}

/// Classic's column leaves a layer with its own Autopilot alone; a group's steps its layers together.
#[test]
fn classics_column_leaves_an_own_autopilot_alone_and_a_group_steps_its_layers_together() {
    let mut harness = classic_app();
    let (layer, filled) = layer_with_clips(&harness);
    edit_show(&mut harness, |show| {
        show.layers[layer].playing = Some(filled[0]);
        show.layers[layer].autopilot = Some(engine::OwnAutopilot { next: engine::AutoNext::Next, every: 128, seconds: false });
    });
    at_beat(&mut harness, 56.0);
    let column = planned_column(&harness).expect("Classic plans");
    at_beat(&mut harness, 64.0);
    let after = show(&harness);
    assert_eq!(after.layers[layer].playing, Some(filled[0]), "its own way");
    assert!(after.layers.iter().enumerate().any(|(at, l)| at != layer && l.playing == Some(column)), "the rest fired column {column}");

    let mut harness = classic_app();
    harness.state_mut().autopilot.on = [false, false];
    edit_show(&mut harness, |show| {
        show.groups.push(engine::Group::new("Group"));
        show.groups[0].autopilot = Some(engine::OwnAutopilot { next: engine::AutoNext::Next, every: 1, seconds: false });
        for layer in &mut show.layers {
            layer.group = Some(0);
            layer.playing = layer.clips.iter().position(Option::is_some);
        }
    });
    at_beat(&mut harness, 1.0);
    let before = show(&harness);
    let from = before.layers.iter().find_map(|layer| layer.playing).unwrap();
    at_beat(&mut harness, 5.0);
    let after = show(&harness);
    let to = after.layers.iter().find_map(|layer| layer.playing.filter(|c| *c != from)).expect("the group stepped");
    for (was, now) in before.layers.iter().zip(&after.layers) {
        let has = was.clips.get(to).is_some_and(|clip| clip.as_ref().is_some_and(|clip| clip.object.is_none()));
        assert_eq!(now.playing, if has { Some(to) } else { was.playing }, "{}: together, an empty slot keeps its clip", was.name);
    }
}

/// A group whose first layer has no clip in the next column still steps on past it: that layer plays on
/// in the column before, which must not start the count again.
#[test]
fn a_groups_own_autopilot_steps_on_past_a_column_its_first_layer_has_no_clip_in() {
    let mut harness = classic_app();
    harness.state_mut().autopilot.on = [false, false];
    edit_show(&mut harness, |show| {
        let clip = show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()).find(|clip| clip.object.is_none()).unwrap().clone();
        show.groups.push(engine::Group::new("Group"));
        show.groups[0].autopilot = Some(engine::OwnAutopilot { next: engine::AutoNext::Next, every: 1, seconds: false });
        show.layers.truncate(2);
        show.layers[0].clips = vec![Some(clip.clone()), None, Some(clip.clone())];
        show.layers[1].clips = vec![Some(clip.clone()), Some(clip.clone()), Some(clip)];
        for layer in &mut show.layers {
            (layer.group, layer.playing, layer.autopilot) = (Some(0), Some(0), None);
        }
    });
    at_beat(&mut harness, 4.0);
    let playing = |harness: &Harness<App>| show(harness).layers.iter().map(|layer| layer.playing).collect::<Vec<_>>();
    assert_eq!(playing(&harness), [Some(0), Some(1)], "the first layer has nothing in column 2");
    at_beat(&mut harness, 8.0);
    assert_eq!(playing(&harness), [Some(2), Some(2)], "on to column 3 a bar later");
}

/// Each mode's button is its own switch (user, 2026-12-18): Jam's turned on from Classic plays on the
/// layer picked there and leaves Classic's off.
#[test]
fn jams_autopilot_switched_on_from_classic_plays_on_the_picked_layer() {
    let (mut harness, layer) = jam_app();
    let state = harness.state_mut();
    (state.jam.on, state.jam.layer, state.autopilot.on) = (false, None, [false, false]);
    let mut now = show(&harness);
    harness.state_mut().autopilot_switch(true, &mut now);
    let state = harness.state();
    assert_eq!(state.autopilot.on, [false, true]);
    assert!(!state.autopilot_on(), "Classic is shown, and its own is still off");
    assert_eq!(state.jam_layer(&now), layer);
    at_beat(&mut harness, 64.0);
    assert_eq!(planned_column(&harness), None, "nothing fires in Classic");
    assert!(harness.state().autopilot.jam.phrase_from > 0.0, "Jam's counts on");
}

#[test]
fn a_hand_fired_column_restarts_the_phrase() {
    let mut harness = classic_app();
    at_beat(&mut harness, 57.0);
    assert!(planned_column(&harness).is_some());
    let mut now = show(&harness);
    harness.state_mut().fire(crate::clips::Fire::Column(2), &mut now, true);
    let ap = &harness.state().autopilot.classic;
    assert_eq!((ap.phrase_from, ap.plan.is_none()), (56.0, true), "counting from the bar it was fired in");
    assert!(!harness.state().queued.iter().any(|(at, _)| *at == 64.0), "the planned fire is gone");
}

#[test]
fn a_breakdown_column_waits_and_the_kick_back_fires_the_highest_energy_column_on_the_next_bar() {
    let mut harness = classic_app();
    edit_show(&mut harness, |show| {
        for (column, energy) in [(0, 2), (1, 1), (2, 4), (3, 3)] {
            show.column_auto_mut(column).energy = Some(energy);
        }
    });
    harness.state_mut().autopilot.sections.force(Section::Breakdown, false);
    at_beat(&mut harness, 56.0);
    assert_eq!(planned_column(&harness), Some(1), "the lowest energy");
    at_beat(&mut harness, 64.0);
    assert!(harness.state().autopilot.classic.waiting);
    at_beat(&mut harness, 130.0);
    assert_eq!(planned_column(&harness), None, "the count stops while it waits");
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 133.0);
    assert_eq!((planned_column(&harness), harness.state().autopilot.classic.plan.as_ref().map(|plan| plan.at)), (Some(2), Some(136.0)));
    at_beat(&mut harness, 136.0);
    assert_eq!(show(&harness).layers[0].playing, Some(2));
    assert_eq!(harness.state().autopilot.classic.phrase_from, 136.0);
}

#[test]
fn skip_in_autopilot_is_never_fired_and_skip_passes_the_plan_over() {
    let mut harness = classic_app();
    edit_show(&mut harness, |show| (0..3).for_each(|column| show.column_auto_mut(column).skip = true));
    at_beat(&mut harness, 56.0);
    let first = planned_column(&harness).expect("a column");
    assert!(first >= 3, "{first}");
    let mut now = show(&harness);
    harness.state_mut().autopilot_skip(false, &mut now);
    let second = planned_column(&harness).expect("another");
    assert!(second != first && second >= 3);
}

/// Classic and Jam with Autopilot planning, as PNGs (`FRAKTVLIZER_SHOT=<dir>`): the bar, the
/// column heads, the planned column or tile and Preview, which `cargo shot` can't reach.
#[test]
#[ignore]
fn render_autopilot() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = classic_app();
    // a phrase of 25 bars, and the layer inspected on an Autopilot of its own: its rows and the top bar's chip
    harness.state_mut().prefs.autopilot.every_classic = 25;
    let selected = harness.state().selected;
    edit_show(&mut harness, |show| {
        show.column_auto_mut(1).energy = Some(4);
        show.layers[selected].autopilot = Some(engine::OwnAutopilot { next: engine::AutoNext::Random, every: 6, seconds: false });
    });
    at_beat(&mut harness, 93.0);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(format!("{dir}/autopilot-classic.png")).unwrap();
    let (mut harness, _) = jam_app();
    harness.state_mut().autopilot.sections.force(Section::Build, false);
    // the chip outlined: the user said it is a Chill
    harness.state_mut().autopilot.pinned = Some(Section::Chill);
    at_beat(&mut harness, 25.0);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(format!("{dir}/autopilot-jam.png")).unwrap();
    // both running, Classic shown on another layer: a chip for each in the top bar, "stays" for Jam's layer
    let (mut harness, layer) = jam_app();
    let other = (0..show(&harness).layers.len()).find(|at| *at != layer).expect("another layer");
    let state = harness.state_mut();
    (state.jam.on, state.selected, state.autopilot.on) = (false, other, [true, true]);
    at_beat(&mut harness, 0.0);
    at_beat(&mut harness, 57.0);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(format!("{dir}/autopilot-both.png")).unwrap();
    // and in a narrow window with an own Autopilot too: three chips in the top bar
    edit_show(&mut harness, |show| show.layers[other].autopilot = Some(engine::OwnAutopilot::default()));
    harness.set_size(eframe::egui::Vec2::new(720.0, 1300.0));
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(format!("{dir}/autopilot-both-720.png")).unwrap();
}

/// A caught drop strobes for a bar from the bar its look lands on, on Autopilot's own flag, never the user's switch;
/// the STROBE chip's click ends it early.
#[test]
fn a_caught_drop_strobes_for_a_bar_as_its_look_lands() {
    let (mut harness, _) = jam_app();
    let strobing = |harness: &Harness<App>| (show(harness).master.strobe_auto, show(harness).master.strobe);
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 61.0);
    assert_eq!(strobing(&harness), (false, false), "not before the look lands");
    at_beat(&mut harness, 64.0);
    assert_eq!(strobing(&harness), (true, false), "on with the drop's look, as Autopilot's");
    at_beat(&mut harness, 68.0);
    assert_eq!(strobing(&harness), (false, false), "over after a bar");
    // again, ended by hand
    // the look for the drop's end lands first, else the next drop caught is a fill, which never strobes
    harness.state_mut().autopilot.sections.force(Section::Chill, false);
    at_beat(&mut harness, 90.0);
    at_beat(&mut harness, 110.0);
    assert!(!harness.state().autopilot.jam.drop_ended);
    harness.state_mut().autopilot.sections.force(Section::Drop, true);
    at_beat(&mut harness, 113.0);
    at_beat(&mut harness, 116.0);
    assert_eq!(strobing(&harness), (true, false));
    edit_show(&mut harness, |show| show.master.strobe_auto = false);
    at_beat(&mut harness, 117.0);
    assert_eq!((strobing(&harness), harness.state().autopilot.strobe_burst.is_none()), ((false, false), true), "not back on");
}

/// The strobe's key: a tap switches it, a hold strobes only while held.
#[test]
fn the_strobe_key_taps_on_and_off_and_holds() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut now = show(&harness);
    let app = harness.state_mut();
    app.strobe_pressed(true, &mut now, 10.0);
    app.strobe_pressed(true, &mut now, 10.05);
    app.strobe_pressed(false, &mut now, 10.1);
    assert!(now.master.strobe, "a tap leaves it on, and a key's repeat does not switch it back");
    app.strobe_pressed(true, &mut now, 11.0);
    app.strobe_pressed(false, &mut now, 12.0);
    assert!(!now.master.strobe, "a tap while on switches it off, however long");
    app.strobe_pressed(true, &mut now, 13.0);
    app.strobe_pressed(false, &mut now, 13.5);
    assert!(!now.master.strobe, "held on, it ends as the key is let go");
}

/// The music a scripted run plays when `FRAKTVLIZER_AUTOPILOT_SCRIPT` names no file: a set's usual turns, a
/// drop caught out of a build, a short fill, and a drop caught out of a breakdown.
const SCRIPT: &str = "0 Chill\n64 Build\n96 Drop caught\n160 Breakdown\n192 Build\n200 Drop caught\n208 Drop\n256 Chill\n";

/// One line of a script: from which beat a section plays, and whether its first bar catches a drop.
fn script_line(line: &str) -> Option<(f64, Section, bool)> {
    let line = line.split('#').next()?.trim();
    let mut words = line.split_whitespace();
    let beat = words.next()?.parse().ok()?;
    let name = words.next()?;
    let section = [Section::None, Section::Drop, Section::Build, Section::Chill, Section::Breakdown]
        .into_iter()
        .find(|section| section.name().eq_ignore_ascii_case(name) || format!("{section:?}").eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no section named {name}"));
    Some((beat, section, words.next() == Some("caught")))
}

/// What a layer plays, in a few words: its source and its effects.
fn described(clip: Option<&Clip>) -> String {
    let Some(clip) = clip else { return "nothing".into() };
    let source = match &clip.name {
        Some(name) if *name != clip.generator => format!("{} ({name})", clip.generator),
        _ => clip.generator.clone(),
    };
    let effects: Vec<&str> = clip.effects.iter().map(|effect| effect.kind.as_str()).collect();
    if effects.is_empty() { source } else { format!("{source} + {}", effects.join(" + ")) }
}

/// For agents and people tuning Autopilot: the whole app played on a made-up beat clock to scripted music,
/// printing every plan it makes (when, for which beat, why) and every look or column that lands, Heat, Colour
/// and Light as the music moves them, and the strobe. `FRAKTVLIZER_AUTOPILOT_SCRIPT=<file>` is the music, a
/// line `<beat> <section> [caught]` each (Chill, Build, Drop, Breakdown, None; `#` starts a comment), else
/// `SCRIPT`; `FRAKTVLIZER_AUTOPILOT_MODE=classic` plays Classic's columns instead of Jam;
/// `FRAKTVLIZER_AUTOPILOT_BEATS` how long (64 beats past the script's last line by default).
/// `cargo test -p fraktvlizer autopilot_on_a_script -- --ignored --nocapture`
/// It runs on the tests' own profile and log (no user's taste), and tiles are judged unmeasured unless the
/// looks thread caught up, so it shows the rules' timing and choices, not what a night's log would pick.
#[test]
#[ignore]
fn autopilot_on_a_script() {
    let script = std::env::var("FRAKTVLIZER_AUTOPILOT_SCRIPT")
        .map_or(SCRIPT.to_string(), |path| std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}")));
    let mut music: Vec<(f64, Section, bool)> = script.lines().filter_map(script_line).collect();
    music.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(!music.is_empty(), "the script has no lines");
    let classic = std::env::var("FRAKTVLIZER_AUTOPILOT_MODE").is_ok_and(|mode| mode.eq_ignore_ascii_case("classic"));
    let beats: f64 =
        std::env::var("FRAKTVLIZER_AUTOPILOT_BEATS").ok().and_then(|beats| beats.parse().ok()).unwrap_or(music.last().unwrap().0 + 64.0);
    let (mut harness, layer) = if classic {
        (classic_app(), None)
    } else {
        let (harness, layer) = jam_app();
        (harness, Some(layer))
    };
    println!("{} on a script of {} lines, {beats} beats", if classic { "Classic" } else { "Jam" }, music.len());
    let playing = |harness: &Harness<App>| -> String {
        let show = show(harness);
        match layer {
            Some(layer) => described(show.layers[layer].live()),
            None => show
                .layers
                .iter()
                .map(|layer| layer.playing.map_or("-".to_string(), |column| (column + 1).to_string()))
                .collect::<Vec<_>>()
                .join(" "),
        }
    };
    let mut said = (None::<Plan>, playing(&harness), None::<(f32, f32, f32)>, false);
    let mut next = 0;
    let mut beat = 0.0;
    while beat <= beats {
        let mut caught_now = false;
        while next < music.len() && music[next].0 <= beat {
            let (_, section, caught) = music[next];
            harness.state_mut().autopilot.sections.force(section, caught);
            println!("{beat:>6.1}  music: {}{}", section.name(), if caught { ", drop caught" } else { "" });
            caught_now |= caught;
            next += 1;
        }
        at_beat(&mut harness, beat);
        // a catch is of one bar: the reader's next bar line no longer says it
        if !caught_now && beat.rem_euclid(4.0) == 0.0 && harness.state().autopilot.sections.caught() {
            let section = harness.state().autopilot.sections.section();
            harness.state_mut().autopilot.sections.force(section, false);
        }
        let state = harness.state();
        let plan = state.autopilot.run(!classic).plan.clone();
        if plan != said.0 {
            match &plan {
                Some(Plan { at, what: Planned::Tile(tile), caught, .. }) => {
                    let why = &tile.why;
                    println!(
                        "{beat:>6.1}  plan for {at}: {} ({:?} tile {}, {}{}) {} of {} passed, chance {:.2}, taste {:.2}, \
                         steer {:.2} shape {:.2} lean {:.2}{}",
                        described(Some(&tile.clip)),
                        tile.vibe,
                        tile.tile,
                        why.how,
                        if *caught { ", caught drop" } else { "" },
                        why.passing,
                        why.pool,
                        tile.chance,
                        why.taste,
                        why.steer,
                        why.shape,
                        why.lean,
                        if why.fails.is_empty() { String::new() } else { format!(", failed {}", why.fails.join(", ")) },
                    );
                }
                Some(Plan { at, section, what: Planned::Column(column), caught }) => println!(
                    "{beat:>6.1}  plan for {at}: column {} of deck {} in a {}{} (wanted energy {}, it has {})",
                    column.column + 1,
                    column.deck + 1,
                    section.name(),
                    if *caught { ", caught drop" } else { "" },
                    column.wanted,
                    column.energy
                ),
                None => println!("{beat:>6.1}  no plan"),
            }
            said.0 = plan;
        }
        let now = playing(&harness);
        if now != said.1 {
            println!("{beat:>6.1}  landed: {now}");
            said.1 = now;
        }
        let state = harness.state();
        let mood = (state.jam.heat, state.jam.colour, state.jam.light);
        if !classic && said.2 != Some(mood) {
            println!("{beat:>6.1}  heat {:.2} colour {:.2} light {:.2}", mood.0, mood.1, mood.2);
            said.2 = Some(mood);
        }
        let strobe = show(&harness).master.strobe_auto;
        if strobe != said.3 {
            println!("{beat:>6.1}  strobe {}", if strobe { "on" } else { "off" });
            said.3 = strobe;
        }
        beat += 0.5;
    }
}

/// The bar's section chip pins a section: it stands in for the reader until the reader catches a drop.
#[test]
fn a_pinned_section_stands_until_a_drop_is_caught() {
    let mut ap = Autopilot::default();
    ap.sections.force(Section::Drop, false);
    ap.pinned = Some(Section::Breakdown);
    assert_eq!(ap.heard_now(), Section::Breakdown);
    ap.sections.force(Section::Drop, true);
    assert_eq!((ap.heard_now(), ap.pinned), (Section::Drop, None));
}
