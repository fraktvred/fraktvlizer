//! Each kind of Random: its range, and what its settings promise.

use super::*;

fn random(kind: RandomKind) -> Random {
    let mut random = Random { kind, seed: 7, ..Random::default() };
    random.mend();
    random
}

/// The loop's values on time round `round`.
fn round(random: &Random, round: i64) -> Vec<f32> {
    (0..random.steps as i64).map(|slot| random.at((round * random.steps as i64 + slot) as f32)).collect()
}

#[test]
fn every_kind_stays_in_range_moves_and_uses_most_of_it() {
    let systems = System::ALL.iter().flat_map(|system| Axis::ALL.map(|axis| (RandomKind::Attractor, *system, axis)));
    let others = RandomKind::ALL.iter().map(|kind| (*kind, System::Lorenz, Axis::X));
    for (kind, system, axis) in others.chain(systems) {
        let random = Random { system, axis, lock: 0.0, ..random(kind) };
        let values: Vec<f32> = (-400..8000).map(|i| random.at(i as f32 * 0.05)).collect();
        assert!(values.iter().all(|v| (0.0..=1.0).contains(v)));
        let (low, high) = values.iter().fold((1.0f32, 0.0f32), |(low, high), v| (low.min(*v), high.max(*v)));
        assert!(low < 0.2 && high > 0.8, "{kind:?} {system:?} {axis:?}: {low}..{high}");
    }
}

/// The smooth kinds never jump, the attractors' tables not even where they repeat.
#[test]
fn perlin_and_the_attractors_are_smooth() {
    for system in System::ALL {
        // from half way in, over the seam and on
        let at = |i: i32| attractor::at(system, Axis::X, attractor::ORBITS as f32 + i as f32 / 128.0);
        let most = (-100 * 128..100 * 128).map(|i| (at(i + 1) - at(i)).abs()).fold(0.0, f32::max);
        assert!(most < 0.09, "{system:?} jumps by {most}");
    }
    let perlin = random(RandomKind::Perlin);
    let most = (0..20_000).map(|i| (perlin.at((i + 1) as f32 / 200.0) - perlin.at(i as f32 / 200.0)).abs()).fold(0.0, f32::max);
    assert!(most < 0.06, "{most}");
}

/// About one swing a step, which is what Every says.
#[test]
fn an_attractor_swings_about_once_a_step() {
    for system in System::ALL {
        // peaks, not crossings of the middle: Lorenz circles one side for a while before it changes over
        let values: Vec<f32> = (0..200 * 32).map(|i| attractor::at(system, Axis::Y, i as f32 / 32.0)).collect();
        let swings = values.windows(3).filter(|w| w[0] < w[1] && w[1] >= w[2]).count() as f32 / 200.0;
        assert!((0.5..1.5).contains(&swings), "{system:?}: {swings} swings a step");
    }
}

#[test]
fn octaves_add_detail_to_perlin() {
    let travel = |octaves| {
        let random = Random { octaves, roughness: 0.8, ..random(RandomKind::Perlin) };
        (0..4000).map(|i| (random.at((i + 1) as f32 / 40.0) - random.at(i as f32 / 40.0)).abs()).sum::<f32>()
    };
    assert!(travel(5) > 1.5 * travel(1), "{} vs {}", travel(5), travel(1));
}

#[test]
fn glide_slides_in_the_last_part_of_a_step() {
    let random = Random { glide: 0.25, ..random(RandomKind::Steps) };
    assert_eq!(random.at(3.0), random.at(3.75));
    let (from, to) = (random.at(3.0), random.at(4.0));
    assert!((random.at(3.875) - (from + to) / 2.0).abs() < 1e-5);
}

#[test]
fn a_loop_repeats_when_locked_mutates_between_and_is_new_unlocked() {
    let at = |lock| Random { lock, ..random(RandomKind::Loop) };
    let changed = |random: &Random| -> usize {
        (0..200).map(|r| round(random, r).iter().zip(round(random, r + 1)).filter(|(a, b)| *a != b).count()).sum()
    };
    assert_eq!(changed(&at(1.0)), 0);
    assert!(changed(&at(0.0)) > 1590, "all of 1600 steps are new");
    let some = changed(&at(0.9));
    assert!((100..230).contains(&some), "a tenth of 1600: {some}");
}

/// Locking a loop that has mutated keeps the one heard, through a save and at another rate.
#[test]
fn locking_a_loop_keeps_the_pattern_heard() {
    let was = Random { lock: 0.5, ..random(RandomKind::Loop) };
    let heard = round(&was, 50);
    assert_ne!(heard, round(&was, 0));
    let mut locked = Random { lock: 1.0, ..was.clone() };
    locked.caught(&was, 50.0 * 8.0 + 3.5, 25.0 * 8.0 + 1.75);
    assert_eq!(round(&locked, 25), heard);
    let loaded: Random = serde_json::from_str(&serde_json::to_string(&locked).unwrap()).unwrap();
    assert!(round(&loaded, 900).iter().zip(&heard).all(|(a, b)| (a - b).abs() < 1e-6));
    // loosened again it goes on from there: nothing changes before the next time round
    let mut loose = Random { lock: 0.0, ..locked.clone() };
    loose.caught(&locked, 60.0 * 8.0, 60.0 * 8.0);
    assert_eq!(round(&loose, 60), heard);
    assert_ne!(round(&loose, 61), heard);
}

#[test]
fn bernoulli_is_full_as_often_as_its_chance() {
    let random = Random { chance: 0.25, ..random(RandomKind::Bernoulli) };
    let full = (0..4000).filter(|step| random.at(*step as f32) == 1.0).count();
    assert!((850..1150).contains(&full), "{full}");
    assert!((0..4000).all(|step| matches!(random.at(step as f32), 0.0 | 1.0)));
    let [never, always] = [0.0, 1.0].map(|chance| Random { chance, ..random.clone() });
    assert!((0..500).all(|step| never.at(step as f32) == 0.0 && always.at(step as f32) == 1.0));
}

/// A hand-edited one loads and comes into range, and a second mend changes nothing.
#[test]
fn a_hand_edited_random_loads_in_range() {
    let mut random: Random =
        serde_json::from_str(r#"{"kind":"Loop","octaves":-3,"steps":1e9,"lock":7,"pattern":[2,-1],"seed":-4}"#).unwrap();
    random.mend();
    assert_eq!((random.octaves, random.steps, random.lock, random.pattern.len()), (1, MOST_LOOP, 1.0, MOST_LOOP as usize));
    assert_eq!(random.pattern[..2], [1.0, 0.0]);
    let once = random.clone();
    random.mend();
    assert_eq!(random, once);
}
