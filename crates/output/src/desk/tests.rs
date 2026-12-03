//! The desk's model: ids, mending, kind groups, a new venue, the setup file.
use super::*;
use crate::Fixture;

fn rig() -> Rig {
    let fixtures = (0..3).map(|i| Fixture { name: format!("Par {i}"), ..Fixture::default() }).collect();
    Rig { fixtures, ..Rig::default() }
}

#[test]
fn mend_gives_lights_and_items_unique_ids_and_is_idempotent() {
    let mut rig = rig();
    rig.fixtures[2].id = 0;
    rig.groups = vec![
        LightGroup { id: 5, name: "A".into(), lights: vec![], kind: None },
        LightGroup { id: 5, name: "B".into(), lights: vec![], kind: None },
    ];
    rig.mend();
    let ids: Vec<u32> = rig.fixtures.iter().map(|f| f.id).collect();
    assert!(ids.iter().all(|id| *id != 0));
    assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), 3);
    assert_eq!(rig.groups[0].id, 5);
    assert_ne!(rig.groups[1].id, 5);
    let once = rig.clone();
    rig.mend();
    assert_eq!(rig, once);
    // a duplicate light (⌘D clones its id) gets a fresh one, the original keeps its own
    rig.fixtures.push(rig.fixtures[0].clone());
    rig.mend();
    assert_eq!(rig.fixtures[0].id, once.fixtures[0].id);
    assert_ne!(rig.fixtures[3].id, rig.fixtures[0].id);
}

#[test]
fn mend_drops_what_is_gone_and_keeps_the_order_of_the_rest() {
    let mut rig = rig();
    rig.mend();
    let [a, b, c] = [0, 1, 2].map(|i| rig.fixtures[i].id);
    rig.groups = vec![LightGroup { id: 1, name: "All".into(), lights: vec![c, a, 9999, b, a], kind: None }];
    rig.presets = vec![Preset {
        id: 2,
        name: "DJ".into(),
        groups: vec![1, 77],
        arrive: Arrive::Fade(f32::NAN),
        look: Look::Position { aims: vec![Aim { light: 9999, pan: 0.5, tilt: 0.5 }], way_round: WayRound::Shortest },
    }];
    rig.moves = vec![Move {
        id: 3,
        points: vec![MovePoint { preset: 2, hold_beats: 1.0, glide_beats: f32::INFINITY, way_round: WayRound::Shortest }],
        ..Move::default()
    }];
    rig.pads = vec![
        Pad { id: 4, row: PadRow::Moves, slot: 0, does: Does::Move(3), name: String::new() },
        Pad { id: 5, row: PadRow::Moves, slot: 0, does: Does::Chase(42), name: String::new() },
        Pad { id: 6, row: PadRow::Moves, slot: 0, does: Does::Stop, name: String::new() },
    ];
    rig.mend();
    assert_eq!(rig.groups[0].lights, vec![c, a, b]);
    assert_eq!(rig.presets[0].groups, vec![1]);
    assert_eq!(rig.presets[0].arrive, Arrive::Fade(1.0));
    assert_eq!(rig.moves[0].points[0].glide_beats, MOST_BEATS);
    assert_eq!(rig.pads.iter().map(|p| (p.id, p.slot)).collect::<Vec<_>>(), [(4, 0), (6, 1)]);
    assert_eq!(rig.group_lights(1), vec![2, 0, 1]);
}

/// All lights follows the rig: a light added later joins its end, a removed one leaves it.
#[test]
fn all_lights_takes_in_every_light() {
    let mut rig = rig();
    rig.mend();
    let [a, b, c] = [0, 1, 2].map(|i| rig.fixtures[i].id);
    rig.groups = vec![LightGroup { id: 1, name: ALL_LIGHTS.into(), lights: vec![b, a], kind: None }];
    rig.mend();
    assert_eq!(rig.groups[0].lights, vec![b, a, c]);
    rig.fixtures.remove(0);
    rig.mend();
    assert_eq!(rig.groups[0].lights, vec![b, c]);
}

/// Each kind gets its own group as its first light comes, holding exactly that kind's lights (new
/// ones left to right at its end), kept through a rename, gone with its kind unless something plays on it.
#[test]
fn each_kind_has_its_own_group() {
    let par = crate::library().into_iter().find(|d| d.key == "generic/rgb").unwrap();
    let head = crate::library().into_iter().find(|d| d.key == "generic/moving-head").unwrap();
    let light = |definition: &crate::FixtureDef, x: f32| Fixture {
        id: fresh_id(),
        definition: definition.key.clone(),
        mode: definition.modes[0].name.clone(),
        sample: crate::Sample::Point([x, 0.5]),
        ..Fixture::default()
    };
    let mut rig = Rig { definitions: vec![par.clone(), head.clone()], ..Rig::default() };
    rig.fixtures = vec![light(&par, 0.8), light(&par, 0.2)];
    rig.mend();
    let [right, left] = [0, 1].map(|i| rig.fixtures[i].id);
    assert_eq!(rig.groups.len(), 1);
    assert_eq!((rig.groups[0].name.as_str(), rig.groups[0].kind), ("All pars", Some(crate::LightKind::Par)));
    assert_eq!(rig.groups[0].lights, vec![left, right], "left to right");
    rig.groups[0].name = "Pars".into();
    rig.groups[0].lights.reverse();
    rig.fixtures.push(light(&head, 0.5));
    rig.mend();
    assert_eq!(rig.groups[0].lights, vec![right, left], "its order is kept");
    assert_eq!(rig.groups[0].name, "Pars", "a rename stays");
    assert_eq!(rig.groups[1].kind, Some(crate::LightKind::Mover));
    let once = rig.clone();
    rig.mend();
    assert_eq!(rig, once, "idempotent");
    // the movers gone: their group goes, unless a chase plays on it
    let movers = rig.groups[1].id;
    rig.fixtures.pop();
    let mut kept = rig.clone();
    kept.chases.push(Chase { id: fresh_id(), group: movers, ..Chase::default() });
    rig.mend();
    kept.mend();
    assert!(rig.group(movers).is_none());
    assert!(kept.group(movers).is_some_and(|g| g.lights.is_empty()));
    // a venue grouped by hand before kinds had groups keeps its groups, until asked
    let mut venue = Rig { fixtures: rig.fixtures.clone(), definitions: rig.definitions.clone(), ..Rig::default() };
    venue.groups = vec![LightGroup { id: fresh_id(), name: "Front".into(), lights: vec![left], kind: None }];
    venue.mend();
    assert_eq!(venue.groups.len(), 1);
    venue.make_kind_groups();
    venue.mend();
    assert_eq!(venue.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Front", "All pars"]);
}

/// A new venue takes the last one's desk: groups by name, positions to focus again, fresh ids.
#[test]
fn a_new_venue_brings_the_desk_by_group_name() {
    let mut old = rig();
    old.mend();
    let ids: Vec<u32> = old.fixtures.iter().map(|f| f.id).collect();
    old.groups = vec![
        LightGroup { id: 1, name: "Pars".into(), lights: ids.clone(), kind: None },
        LightGroup { id: 2, name: "Movers".into(), lights: vec![ids[0]], kind: None },
    ];
    old.presets = vec![Preset {
        id: 3,
        name: "DJ".into(),
        groups: vec![2],
        arrive: Arrive::Snap,
        look: Look::Position { aims: vec![Aim { light: ids[0], pan: 0.5, tilt: 0.5 }], way_round: WayRound::Shortest },
    }];
    old.chases = vec![Chase { id: 4, group: 1, ..Chase::default() }];
    let point = MovePoint { preset: 3, hold_beats: 1.0, glide_beats: 1.0, way_round: WayRound::Shortest };
    old.moves = vec![Move { id: 5, group: 2, points: vec![point], ..Move::default() }];
    old.pads = vec![Pad { id: 6, row: PadRow::Moves, slot: 0, does: Does::Move(5), name: String::new() }];
    let mut venue = rig();
    venue.mend();
    venue.groups = vec![LightGroup { id: 50, name: "Pars".into(), lights: venue.fixtures.iter().map(|f| f.id).collect(), kind: None }];
    assert!(!venue.has_desk() && old.has_desk());
    let brought = venue.bring_desk(&old);
    assert_eq!((brought.matched, brought.groups, brought.unmatched), (1, 2, vec!["Movers".to_string()]));
    assert_eq!(venue.chases[0].group, 50, "matched by name");
    assert_eq!(venue.moves[0].group, 0, "Movers has no match here");
    let Look::Position { aims, .. } = &venue.presets[0].look else { panic!() };
    assert!(aims.is_empty(), "positions are focused again");
    assert_eq!(venue.moves[0].points[0].preset, venue.presets[0].id);
    assert_eq!(venue.pads[0].does, Does::Move(venue.moves[0].id));
    assert!([3, 4, 5, 6].iter().all(|id| venue.presets[0].id != *id && venue.chases[0].id != *id));
}

/// Files written before Zoom and the rest were features name them as `Other`; mend reads them as the
/// features, in definitions and drivers alike, so beam presets find them.
#[test]
fn older_names_become_the_new_features() {
    let mut rig = rig();
    let zoom = crate::Channel { feature: Feature::Other("Zoom".into()), cell: 0, fine: false, home: 0, slots: vec![] };
    rig.definitions.push(crate::FixtureDef {
        key: "old".into(),
        modes: vec![crate::Mode { name: "1 ch".into(), channels: vec![zoom] }],
        ..crate::FixtureDef::default()
    });
    rig.fixtures[0].drivers.push(crate::FeatureDriver {
        feature: Feature::Other("prism".into()),
        driver: crate::Driver::Fixed(0.5),
        mirrored: false,
    });
    rig.mend();
    assert_eq!(rig.definitions[0].modes[0].channels[0].feature, Feature::Zoom);
    assert_eq!(rig.fixtures[0].drivers[0].feature, Feature::Prism);
}

#[test]
fn a_desk_round_trips_through_the_setup_file() {
    let mut rig = rig();
    rig.mend();
    rig.groups = vec![LightGroup { id: 1, name: "All".into(), lights: rig.fixtures.iter().map(|f| f.id).collect(), kind: None }];
    rig.chases = vec![Chase { id: 2, group: 1, own: vec![vec![1.0, 0.0]], ..Chase::default() }];
    rig.presets = vec![Preset {
        id: 3,
        name: "Red".into(),
        groups: vec![1],
        arrive: Arrive::Snap,
        look: Look::Colour {
            colour: engine::Colour::from([1.0, 0.0, 0.0]),
            more: vec![engine::Colour::from([0.0, 0.0, 1.0])],
            extras: None,
            wheel: vec![],
        },
    }];
    rig.pads = vec![Pad {
        id: 4,
        row: PadRow::Hold,
        slot: 2,
        does: Does::Hold(Hold { action: HoldAction::Fog, group: None }),
        name: "Fog".into(),
    }];
    let setup = crate::Setup { rig: rig.clone(), ..crate::Setup::default() };
    let back: crate::Setup = serde_json::from_str(&serde_json::to_string(&setup).unwrap()).unwrap();
    assert_eq!(back.rig, rig);
}
