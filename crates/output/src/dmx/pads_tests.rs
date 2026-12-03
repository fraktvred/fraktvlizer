//! The pads' layer through `universes` and the last stage, by exact channel values at given beats
//! (moves and beams can't be tried on hardware yet: plan "After this plan").
use super::*;
use crate::desk::*;
use crate::{Channel, Curve, Feature, Fixture, FixtureDef, Mode, Sample};

fn channel(feature: Feature, fine: bool) -> Channel {
    Channel { feature, cell: 0, fine, home: 0, slots: Vec::new() }
}

/// A dimmer + RGB par.
fn par() -> FixtureDef {
    let channels = [Feature::Dimmer, Feature::Red, Feature::Green, Feature::Blue].map(|f| channel(f, false)).to_vec();
    FixtureDef { key: "par".into(), modes: vec![Mode { name: "4 ch".into(), channels }], ..FixtureDef::default() }
}

/// Pan, pan fine, tilt, tilt fine, dimmer, fog: a head with 540° of pan.
fn head() -> FixtureDef {
    let channels = vec![
        channel(Feature::Pan, false),
        channel(Feature::Pan, true),
        channel(Feature::Tilt, false),
        channel(Feature::Tilt, true),
        channel(Feature::Dimmer, false),
        channel(Feature::Zoom, false),
    ];
    FixtureDef {
        key: "head".into(),
        kind: crate::LightKind::Mover,
        modes: vec![Mode { name: "6 ch".into(), channels }],
        pan_degrees: Some(540.0),
        tilt_degrees: Some(270.0),
        ..FixtureDef::default()
    }
}

fn fogger() -> FixtureDef {
    FixtureDef {
        key: "fog".into(),
        kind: crate::LightKind::Fog,
        modes: vec![Mode { name: "1 ch".into(), channels: vec![channel(Feature::Fog, false)] }],
        ..FixtureDef::default()
    }
}

fn light(definition: &str, mode: &str, id: u32, address: u16) -> Fixture {
    Fixture {
        id,
        definition: definition.into(),
        mode: mode.into(),
        address,
        curve: Curve::Linear,
        smooth: 0.0,
        sample: Sample::Point([0.5, 0.5]),
        ..Fixture::default()
    }
}

/// Four pars (ids 1..4 at 1, 5, 9, 13) in group 10, three heads (ids 5..7 at 101, 107, 113) in group 20,
/// a fogger (id 8 at 200) in group 30.
fn rig() -> Rig {
    let mut fixtures: Vec<Fixture> = (0..4).map(|i| light("par", "4 ch", 1 + i, 1 + 4 * i as u16)).collect();
    fixtures.extend((0..3).map(|i| light("head", "6 ch", 5 + i, 101 + 6 * i as u16)));
    fixtures.push(light("fog", "1 ch", 8, 200));
    Rig {
        bridges: vec![crate::Bridge::default()],
        fixtures,
        definitions: vec![par(), head(), fogger()],
        groups: vec![
            // the kinds' own groups, as `Rig::mend` makes them
            LightGroup { id: 10, name: "Pars".into(), lights: vec![1, 2, 3, 4], kind: Some(crate::LightKind::Par) },
            LightGroup { id: 20, name: "Movers".into(), lights: vec![5, 6, 7], kind: Some(crate::LightKind::Mover) },
            LightGroup { id: 30, name: "Fog".into(), lights: vec![8], kind: Some(crate::LightKind::Fog) },
        ],
        ..Rig::default()
    }
}

fn pad(id: u32, row: PadRow, does: Does) -> Pad {
    Pad { id, row, slot: (id % 8) as u16, does, name: String::new() }
}

/// The universe sent at `beat` with these pads on, a black picture under them, through the last stage.
fn sent(rig: &Rig, live: &PadsLive, beat: f32, stage: impl FnOnce(&mut LightsLive) -> (f32, bool)) -> [u8; 512] {
    let layer = pad_layer(rig, live, beat, engine::Signals::default().kick_ago);
    let colours = vec![[0u8; 3]; cells(rig).len()];
    let signals = engine::Signals { beat, ..engine::Signals::default() };
    let mut universes = universes(rig, Frame { colours: &colours, signals, pads: &layer, ..Frame::default() }, &mut Values::default(), 0.0);
    let mut lights = LightsLive::default();
    let (master, blackout) = stage(&mut lights);
    last_stage(rig, &mut universes, Stage { live: lights, master, blackout, now: 0.0, cap: 3.0, flashes: &mut Vec::new() });
    scale_lights(rig, &mut universes, &pad_scales(rig, live, beat));
    universes[0].1
}

fn plain(rig: &Rig, live: &PadsLive, beat: f32) -> [u8; 512] {
    sent(rig, live, beat, |_| (1.0, false))
}

/// The dimmers of the four pars.
fn dimmers(universe: &[u8; 512]) -> [u8; 4] {
    [0, 4, 8, 12].map(|at| universe[at])
}

fn sweep(rig: &mut Rig) -> u32 {
    rig.chases.push(Chase { id: 40, group: 10, length_beats: 4.0, steps_a_bar: 4, shape: ChaseShape::Sweep, ..Chase::default() });
    rig.pads.push(pad(41, PadRow::Chases, Does::Chase(40)));
    41
}

#[test]
fn a_chase_steps_on_the_beat_along_its_group() {
    let mut rig = rig();
    let id = sweep(&mut rig);
    let mut live = PadsLive::default();
    assert_eq!(live.press(&rig, id, 0.0), Pressed::On);
    // 4 steps a bar on 4 pars: one par a beat, each full while lit
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [255, 0, 0, 0]);
    assert_eq!(dimmers(&plain(&rig, &live, 2.5)), [0, 0, 255, 0]);
    assert_eq!(dimmers(&plain(&rig, &live, 4.5)), [255, 0, 0, 0], "round again after a bar");
    assert_eq!(&plain(&rig, &live, 0.5)[1..4], &[255, 255, 255], "lit white, its own colour");
    // Back runs the other way; Fade crossfades halfway between steps
    rig.chases[0].direction = Direction::Back;
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [0, 0, 0, 255]);
    (rig.chases[0].direction, rig.chases[0].fade) = (Direction::Forward, true);
    assert_eq!(dimmers(&plain(&rig, &live, 1.5)), [0, 128, 128, 0]);
}

#[test]
fn a_chase_painted_for_another_count_stretches_to_fit() {
    let mut rig = rig();
    sweep(&mut rig);
    // painted for 2 cells and 2 steps: the first half of the group on the first half of the bar
    (rig.chases[0].shape, rig.chases[0].own) = (ChaseShape::Own, vec![vec![1.0, 0.0], vec![0.0, 1.0]]);
    let mut live = PadsLive::default();
    live.press(&rig, 41, 0.0);
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [255, 255, 0, 0]);
    assert_eq!(dimmers(&plain(&rig, &live, 2.5)), [0, 0, 255, 255]);
}

fn colour_preset(rig: &mut Rig, id: u32, rgb: [f32; 3], fade: f32) {
    let arrive = if fade > 0.0 { Arrive::Fade(fade) } else { Arrive::Snap };
    let look = Look::Colour { colour: engine::Colour::from(rgb), more: vec![], extras: None, wheel: vec![] };
    rig.presets.push(Preset { id, name: format!("{id}"), groups: vec![10], arrive, look });
    rig.pads.push(pad(id + 1, PadRow::Colour, Does::Preset(id)));
}

/// A colour preset with more colours spreads them along its lights in order: red then blue on four pars.
#[test]
fn a_palette_spreads_along_the_group() {
    let mut rig = rig();
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    let Look::Colour { more, .. } = &mut rig.presets[0].look else { panic!() };
    more.push(engine::Colour::from([0.0, 0.0, 1.0]));
    let mut live = PadsLive::default();
    live.press(&rig, 51, 0.0);
    let universe = plain(&rig, &live, 0.5);
    let colours: Vec<[u8; 3]> = [1, 5, 9, 13].iter().map(|at| [universe[*at], universe[at + 1], universe[at + 2]]).collect();
    assert_eq!(colours, [[255, 0, 0], [255, 0, 0], [0, 0, 255], [0, 0, 255]]);
}

/// Kick hit lights its whole group as a kick lands and fades after it, from the kick's age alone.
#[test]
fn a_kick_hit_flashes_on_the_kick() {
    let mut rig = rig();
    sweep(&mut rig);
    rig.chases[0].shape = ChaseShape::Kick;
    let mut live = PadsLive::default();
    live.press(&rig, 41, 0.0);
    let level = |kick_ago: f32| pad_layer(&rig, &live, 0.5, kick_ago)[3].cells[0].levels[0].0;
    assert_eq!(level(0.0), 1.0, "on the kick, the last par too");
    assert!(level(0.15) < 0.4 && level(1.0) < 0.01);
}

/// A look tried from Build's sheet plays as if it were in the rig, which stays without it.
#[test]
fn a_tried_chase_plays_without_being_in_the_rig() {
    let rig = rig();
    let chase = Chase { id: 900, group: 10, length_beats: 4.0, steps_a_bar: 4, shape: ChaseShape::Sweep, ..Chase::default() };
    let trial = crate::Trial::Chase(chase);
    let building = PadOn { pad: None, does: trial.does(), lights: Vec::new(), start: 0.0, order: u32::MAX, until: None };
    let live = PadsLive { trial: Some(trial), building: Some(building), ..PadsLive::default() };
    assert_eq!(dimmers(&plain(&rig, &live, 2.5)), [0, 0, 255, 0]);
    assert!(rig.chases.is_empty());
}

#[test]
fn brightness_highest_wins_and_colour_the_pad_pressed_last() {
    let mut rig = rig();
    sweep(&mut rig);
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    colour_preset(&mut rig, 60, [0.0, 0.0, 1.0], 0.0);
    let mut live = PadsLive::default();
    live.press(&rig, 41, 0.0);
    live.press(&rig, 51, 0.0);
    // the chase has par 2 dark at beat 0.5, the colour pad has it at full: the higher wins
    let universe = plain(&rig, &live, 0.5);
    assert_eq!(dimmers(&universe), [255; 4]);
    assert_eq!(&universe[4..8], &[255, 255, 0, 0], "red: the colour pad was pressed after the chase");
    // blue pressed later wins the colour, and takes the red pad's place in the row
    live.press(&rig, 61, 0.0);
    assert_eq!(&plain(&rig, &live, 0.5)[4..8], &[255, 0, 0, 255]);
    assert_eq!(live.on.iter().filter_map(|o| o.pad).collect::<Vec<_>>(), [41, 61]);
    // a second press stops it: the chase alone again
    assert_eq!(live.press(&rig, 61, 0.0), Pressed::Off);
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [255, 0, 0, 0]);
}

#[test]
fn a_fade_goes_from_what_was_below_and_the_pad_it_replaced_stays_under_it() {
    let mut rig = rig();
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    colour_preset(&mut rig, 60, [0.0, 0.0, 1.0], 2.0);
    let mut live = PadsLive::default();
    live.press(&rig, 51, 0.0);
    live.press(&rig, 61, 4.0);
    // a beat into a 2-beat fade from red: halfway to blue
    assert_eq!(&plain(&rig, &live, 5.0)[1..4], &[128, 0, 128]);
    assert_eq!(&plain(&rig, &live, 7.0)[1..4], &[0, 0, 255]);
    live.tend(7.0);
    assert_eq!(live.on.len(), 1, "red goes once blue is in");
}

#[test]
fn a_press_waits_for_its_bar_and_a_beat_jumped_back_does_not_strand_it() {
    assert_eq!(
        (StartOn::Bar.start(5.3), StartOn::Bar.start(8.01), StartOn::Beat.start(5.3), StartOn::Now.start(5.3)),
        (8.0, 8.0, 6.0, 5.3)
    );
    let mut rig = rig();
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    let mut live = PadsLive::default();
    live.press(&rig, 51, StartOn::Bar.start(5.3));
    assert_eq!(dimmers(&plain(&rig, &live, 6.0)), [0; 4], "waiting");
    assert_eq!(dimmers(&plain(&rig, &live, 8.0)), [255; 4]);
    // Downbeat put the beat back to 0: a start 100 beats ahead plays now
    live.on[0].start = 100.0;
    assert_eq!(dimmers(&plain(&rig, &live, 0.0)), [255; 4]);
}

#[test]
fn a_colour_pad_with_nothing_in_the_reach_does_nothing() {
    let mut rig = rig();
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    let mut live = PadsLive { reach: Reach::Groups(vec![]), ..PadsLive::default() };
    assert_eq!(live.press(&rig, 51, 0.0), Pressed::Nowhere);
    // a reach of another group of its own plays only there
    rig.groups.push(LightGroup { id: 11, name: "Two".into(), lights: vec![2, 3], kind: None });
    rig.presets[0].groups.push(11);
    live.reach = Reach::Groups(vec![11]);
    live.press(&rig, 51, 0.0);
    assert_eq!(dimmers(&plain(&rig, &live, 0.0)), [0, 255, 255, 0]);
}

/// Two position presets for the movers: Left at pan 0.25, Right at 0.75 (tilt 0.5); the third head has
/// no aim in Right ("not focused").
fn positions(rig: &mut Rig) {
    let aims = |pan: f32, lights: &[u32]| lights.iter().map(|&light| Aim { light, pan, tilt: 0.5 }).collect::<Vec<_>>();
    let preset = |id, name: &str, aims| Preset {
        id,
        name: name.into(),
        groups: vec![20],
        arrive: Arrive::Snap,
        look: Look::Position { aims, way_round: WayRound::Shortest },
    };
    rig.presets.push(preset(70, "Left", aims(0.25, &[5, 6, 7])));
    rig.presets.push(preset(71, "Right", aims(0.75, &[5, 6])));
    let point = |preset| MovePoint { preset, hold_beats: 1.0, glide_beats: 1.0, way_round: WayRound::Shortest };
    rig.moves.push(Move { id: 80, group: 20, points: vec![point(70), point(71)], ..Move::default() });
    rig.pads.push(pad(81, PadRow::Moves, Does::Move(80)));
}

/// Head `n`'s pan as its coarse and fine bytes.
fn pan(universe: &[u8; 512], n: usize) -> [u8; 2] {
    let at = 100 + 6 * n;
    [universe[at], universe[at + 1]]
}

#[test]
fn a_move_holds_and_glides_on_the_beat_each_head_later_by_the_spread() {
    let mut rig = rig();
    positions(&mut rig);
    let mut live = PadsLive::default();
    live.press(&rig, 81, 0.0);
    // hold Left a beat, glide a beat to Right, hold it, glide back: 4 beats round
    assert_eq!(pan(&plain(&rig, &live, 0.5), 0), [0x40, 0x00], "0.25 of the range");
    assert_eq!(pan(&plain(&rig, &live, 1.5), 0), [0x80, 0x00], "halfway through the glide");
    assert_eq!(pan(&plain(&rig, &live, 2.5), 0), [0xbf, 0xff], "0.75");
    // the third head has no aim for Right: it holds Left there
    assert_eq!(pan(&plain(&rig, &live, 2.5), 2), [0x40, 0x00]);
    // a spread of 90° puts each head a quarter of the loop (a beat) behind the one before
    rig.moves[0].spread_degrees = 90.0;
    assert_eq!(pan(&plain(&rig, &live, 2.5), 1), [0x80, 0x00]);
    // Curve eases: a quarter into the glide is less than a quarter of the way
    (rig.moves[0].spread_degrees, rig.moves[0].between) = (0.0, Between::Curve);
    // smoothstep(0.25) = 0.15625 of the way from 0.25 to 0.75, where Glide is 0.375 (0x6000)
    assert_eq!(pan(&plain(&rig, &live, 1.25), 0), ((0.328_125f32 * 65535.0).round() as u16).to_be_bytes());
}

#[test]
fn invert_and_the_limits_still_hold_a_move() {
    let mut rig = rig();
    positions(&mut rig);
    (rig.fixtures[4].invert, rig.fixtures[4].pan_limits) = ([true, false], [0.2, 0.8]);
    let mut live = PadsLive::default();
    live.press(&rig, 81, 0.0);
    // Left (0.25) inverted is 0.75, within 0.2..0.8 is 0.65
    assert_eq!(pan(&plain(&rig, &live, 0.5), 0), (((0.65f32 * 65535.0).round()) as u16).to_be_bytes());
}

#[test]
fn size_shrinks_a_move_about_each_head_s_centre_and_speed_goes_on_from_where_it_is() {
    let mut rig = rig();
    positions(&mut rig);
    let mut live = PadsLive { size: 0.5, ..PadsLive::default() };
    live.press(&rig, 81, 0.0);
    // the head's centre is 0.5; Right at half size is 0.625
    assert_eq!(pan(&plain(&rig, &live, 2.5), 0), ((0.625f32 * 65535.0).round() as u16).to_be_bytes());
    live.size = 1.0;
    // 1.25 beats in (a quarter into the glide) the Speed master doubles: the head stays where it is
    let before = plain(&rig, &live, 1.25);
    live.set_speed(2.0, 1.25);
    assert_eq!(pan(&plain(&rig, &live, 1.25), 0), pan(&before, 0));
    // and a further half beat goes a whole beat on: 2.25 beats into the loop, Right held
    assert_eq!(pan(&plain(&rig, &live, 1.75), 0), [0xbf, 0xff]);
}

#[test]
fn blackout_and_the_master_still_win_and_movers_never_swing() {
    let mut rig = rig();
    positions(&mut rig);
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    let mut live = PadsLive::default();
    live.press(&rig, 51, 0.0);
    live.press(&rig, 81, 0.0);
    let dark = sent(&rig, &live, 0.5, |_| (1.0, true));
    assert_eq!(dimmers(&dark), [0; 4]);
    assert_eq!(pan(&dark, 0), [0x40, 0x00], "Blackout leaves the heads where the move has them");
    assert_eq!(dimmers(&sent(&rig, &live, 0.5, |_| (0.5, false))), [128; 4]);
    // a group level pulls one group down; a hold Out pad takes it out
    live.levels = vec![(10, 0.5)];
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [128; 4]);
    rig.pads.push(pad(90, PadRow::Hold, Does::Hold(Hold { action: HoldAction::Out, group: Some(10) })));
    live.press(&rig, 90, 0.5);
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [0; 4]);
    live.release(90);
    assert_eq!(dimmers(&plain(&rig, &live, 0.5)), [128; 4]);
}

#[test]
fn a_beam_preset_sets_only_what_it_stores_on_lights_that_have_it() {
    let mut rig = rig();
    let look = Look::Beam { values: vec![(Feature::Zoom, 0.2), (Feature::Gobo, 0.9)] };
    rig.presets.push(Preset { id: 50, name: "Tight".into(), groups: vec![10, 20], arrive: Arrive::Snap, look });
    rig.pads.push(pad(51, PadRow::Beam, Does::Preset(50)));
    let mut live = PadsLive::default();
    live.press(&rig, 51, 0.0);
    let universe = plain(&rig, &live, 0.0);
    assert_eq!(universe[105], 51, "zoom 0.2 on the head");
    assert_eq!(&universe[0..4], &[0; 4], "the pars have no zoom: untouched");
}

#[test]
fn fog_is_cut_after_its_time_and_never_kept_or_left_on_in_the_dark() {
    let mut rig = rig();
    rig.pads.push(pad(90, PadRow::Hold, Does::Hold(Hold { action: HoldAction::Fog, group: Some(30) })));
    let mut live = PadsLive::default();
    live.press(&rig, 90, 0.0);
    assert_eq!(plain(&rig, &live, 0.0)[199], 255);
    assert_eq!(
        sent(&rig, &live, 0.0, |l| {
            l.dark = true;
            (1.0, false)
        })[199],
        0,
        "Dark takes fog off"
    );
    assert_eq!(sent(&rig, &live, 0.0, |_| (1.0, true))[199], 0, "and Blackout");
    // held on past the bridge's most: cut, and held cut until it lets go
    let mut clock = FogClock::default();
    let mut universes = vec![(1u16, plain(&rig, &live, 0.0))];
    assert!(cut_fog(&rig, &mut universes, &mut clock, 9.0, 10.0).is_empty());
    let mut universes = vec![(1u16, plain(&rig, &live, 0.0))];
    assert_eq!(cut_fog(&rig, &mut universes, &mut clock, 2.0, 10.0), [8]);
    assert_eq!(universes[0].1[199], 0);
    live.release(90);
    let mut universes = vec![(1u16, plain(&rig, &live, 0.0))];
    assert!(cut_fog(&rig, &mut universes, &mut clock, 1.0, 10.0).is_empty());
    // a send without a picture never keeps what the last one sent there
    live.press(&rig, 90, 0.0);
    let last = vec![(1u16, plain(&rig, &live, 0.0))];
    let mut dark = vec![(1u16, [0u8; 512])];
    keep_still(&rig, &last, &mut dark);
    assert_eq!(dark[0].1[199], 0);
}

/// Pads come back after a restart as they were pressed: a colour pad sent to one group by the reach comes
/// back on that group alone, not every group its preset sets; a pad the setup no longer has is dropped.
#[test]
fn pads_on_come_back_as_pressed_after_a_restart() {
    let mut rig = rig();
    positions(&mut rig);
    colour_preset(&mut rig, 50, [1.0, 0.0, 0.0], 0.0);
    rig.groups.push(LightGroup { id: 11, name: "Two".into(), lights: vec![2, 3], kind: None });
    rig.presets[2].groups.push(11);
    let mut live = PadsLive { reach: Reach::Groups(vec![11]), ..PadsLive::default() };
    live.press(&rig, 51, 0.0);
    live.press(&rig, 81, 0.0);
    let saved = live.saved();
    assert_eq!(saved[0], engine::LightsOn { pad: 51, lights: vec![2, 3] });
    rig.pads.retain(|p| p.id != 81);
    let mut again = PadsLive::default();
    let gone = engine::LightsOn { pad: 9999, lights: Vec::new() };
    again.restore(&rig, &[saved, vec![gone]].concat(), 12.0);
    assert_eq!(again.ids(), [51], "a pad the setup no longer has is dropped");
    assert_eq!((again.on[0].start, again.on[0].lights.clone()), (12.0, vec![2, 3]), "on the group the reach sent it to");
    assert_eq!(dimmers(&plain(&rig, &again, 12.0)), [0, 255, 255, 0]);
    // a file from before the lights were kept: all of the preset's groups
    let mut older = PadsLive::default();
    older.restore(&rig, &[engine::LightsOn { pad: 51, lights: Vec::new() }], 0.0);
    assert_eq!(older.on[0].lights, [1, 2, 3, 4]);
}
