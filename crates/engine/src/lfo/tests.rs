//! The LFO's maths: each wave, its values, mend and files.

use super::*;
use crate::{Modulation, NEVER, Param, Source};

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

fn lfo(shape: Wave) -> Lfo {
    Lfo { shape, ..Lfo::default() }
}

/// The LFO that stands for an old shape plays it exactly, so a show can move to the editor without a change.
#[test]
fn each_old_shape_plays_the_same_as_its_lfo() {
    for shape in Shape::ALL {
        let lfo = Lfo::from_shape(shape);
        for i in 0..2000 {
            let x = i as f32 / 97.0 - 3.0;
            let old = shape.at(x.rem_euclid(1.0));
            let new = lfo.wave_at(x, 0.5);
            assert!((old - new).abs() < 1e-6, "{shape:?} at {x}: {old} against {new}");
        }
    }
}

#[test]
fn each_wave_at_known_places() {
    let at = |shape, x| lfo(shape).wave_at(x, 1.0);
    assert!(near(at(Wave::Sine, 0.0), 1.0) && near(at(Wave::Sine, 0.5), 0.0) && near(at(Wave::Sine, 0.25), 0.5));
    assert!(near(at(Wave::Triangle, 0.0), 1.0) && near(at(Wave::Triangle, 0.5), 0.0) && near(at(Wave::Triangle, 0.75), 0.5));
    assert!(near(at(Wave::Saw, 0.25), 0.25) && near(at(Wave::Ramp, 0.25), 0.75));
    assert_eq!((at(Wave::Pulse, 0.49), at(Wave::Pulse, 0.51)), (1.0, 0.0));
    // Hold keeps a value for a quarter cycle; Drift glides
    assert_eq!(at(Wave::Hold, 0.01), at(Wave::Hold, 0.24));
    assert!((0..40).map(|i| at(Wave::Hold, i as f32 * 0.25)).collect::<Vec<_>>().windows(2).filter(|w| w[0] != w[1]).count() > 35);
    assert!((at(Wave::Drift, 0.3) - at(Wave::Drift, 0.301)).abs() < 0.01);
    // the cycle repeats, whole cycles before the downbeat too
    for shape in [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Pulse] {
        assert!(near(at(shape, 0.3), at(shape, 2.3)) && near(at(shape, 0.3), at(shape, -1.7)));
    }
}

#[test]
fn skew_moves_the_peak_and_width_the_pulse() {
    let skewed = Lfo { shape: Wave::Triangle, skew: 1.0, ..Lfo::default() };
    // the middle (the bottom of the triangle) moves to 0.95
    assert!(near(skewed.wave_at(0.95, 1.0), 0.0) && skewed.wave_at(0.5, 1.0) > 0.4);
    let back = Lfo { skew: -1.0, ..skewed.clone() };
    assert!(near(back.wave_at(0.05, 1.0), 0.0));
    // Pulse ignores Skew and follows Width
    let pulse = Lfo { shape: Wave::Pulse, width: 0.25, skew: 1.0, ..Lfo::default() };
    assert_eq!((pulse.wave_at(0.2, 1.0), pulse.wave_at(0.3, 1.0)), (1.0, 0.0));
}

#[test]
fn smooth_comes_before_steps() {
    let stepped = Lfo { shape: Wave::Saw, steps: 4, ..Lfo::default() };
    let levels = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    for i in 0..100 {
        let v = stepped.wave_at(i as f32 / 100.0, 1.0);
        assert!(levels.iter().any(|level| near(*level, v)), "{v}");
    }
    // smoothed and stepped: still only clean levels
    let both = Lfo { smooth: 1.0, ..stepped.clone() };
    for i in 0..100 {
        let v = both.wave_at(i as f32 / 100.0, 1.0);
        assert!(levels.iter().any(|level| near(*level, v)), "{v}");
    }
    // Smooth rounds Pulse's edge off
    let soft = Lfo { shape: Wave::Pulse, smooth: 1.0, ..Lfo::default() };
    let edge = soft.wave_at(0.5, 1.0);
    assert!(edge > 0.2 && edge < 0.8, "{edge}");
    // Steps 1 is off
    assert!(near(Lfo { steps: 1, ..lfo(Wave::Saw) }.wave_at(0.3, 1.0), 0.3));
}

#[test]
fn phase_feel_rate_and_polarity() {
    let signals = |beat: f32, seconds: f32| Signals { beat, seconds, ..Signals::default() };
    let saw = lfo(Wave::Saw);
    assert!(near(saw.moved(&signals(1.0, 0.0), 4.0, 1.0), 0.25));
    assert!(near(Lfo { phase: 0.5, ..saw.clone() }.moved(&signals(1.0, 0.0), 4.0, 1.0), 0.75));
    // dotted: 4 beats become 6; triplet: 2/3 of them
    assert!(near(Lfo { feel: Feel::Dotted, ..saw.clone() }.moved(&signals(3.0, 0.0), 4.0, 1.0), 0.5));
    assert!(near(Lfo { feel: Feel::Triplet, ..saw.clone() }.moved(&signals(2.0, 0.0), 4.0, 1.0), 0.75));
    // hertz runs on the clock, not the beat
    let hz = Lfo { rate: Rate::Hz(0.5), ..saw.clone() };
    assert!(near(hz.moved(&signals(123.0, 1.0), 4.0, 1.0), 0.5));
    // bipolar: either side of the value
    let bipolar = Lfo { bipolar: true, ..saw.clone() };
    assert!(near(bipolar.moved(&signals(0.0, 0.0), 4.0, 0.5), -0.5) && near(bipolar.moved(&signals(2.0, 0.0), 4.0, 0.5), 0.0));
    // through a parameter, clamped as always
    let param = Param {
        value: 0.5,
        modulation: Some(Modulation {
            source: Source::Lfo,
            amount: 1.0,
            shape: Shape::Sine,
            beats: 4.0,
            lfo: Some(Box::new(bipolar)),
            ..Default::default()
        }),
    };
    assert_eq!(param.at(&signals(0.0, 0.0)), 0.0);
    assert!(near(param.at(&signals(3.0, 0.0)), 1.0));
}

/// Without `lfo` an LFO plays its old shape; with one, its wave.
#[test]
fn an_lfo_takes_over_from_the_shape() {
    let mut modulation = Modulation { source: Source::Lfo, amount: 1.0, shape: Shape::Square, beats: 1.0, gate: 0.0, ..Default::default() };
    let param = |modulation: &Modulation| Param { value: 0.0, modulation: Some(modulation.clone()) };
    let at = |beat| Signals { beat, ..Signals::default() };
    assert_eq!(param(&modulation).at(&at(0.75)), 0.0);
    modulation.lfo = Some(Box::new(lfo(Wave::Saw)));
    assert_eq!(param(&modulation).at(&at(0.75)), 0.75);
    // another source never reads it
    modulation.source = Source::Bass;
    assert_eq!(param(&modulation).at(&Signals { kick_ago: NEVER, ..at(0.75) }), 0.0);
}

#[test]
fn kick_and_gate_starts_run_from_their_ages() {
    // a 4-beat saw at 120 BPM: half a cycle a second
    let kick = Lfo { shape: Wave::Saw, start: Start::Kick, ..Lfo::default() };
    let at = |lfo: &Lfo, signals: Signals| lfo.cycles(&signals, 4.0);
    let base = Signals { beat: 6.0, seconds: 3.0, bpm: 120.0, ..Signals::default() };
    // no kick heard yet: as Free, on the beat count
    assert!(near(at(&kick, base), 1.5));
    // a kick a second ago: half a cycle in, whatever the beat count says
    assert!(near(at(&kick, Signals { kick_ago: 1.0, ..base }), 0.5));
    assert!(near(at(&kick, Signals { kick_ago: 0.0, ..base }), 0.0));

    let gate = Lfo { start: Start::Gate(2), ..kick.clone() };
    // never pressed: at the start
    assert_eq!(at(&gate, base), 0.0);
    let mut held = base;
    held.gates[1] = (2.0, true, NEVER);
    assert!(near(at(&gate, held), 1.0));
    // let go after 1.5 s, half a second ago: stands where it was let go
    let mut released = base;
    released.gates[1] = (2.0, false, 0.5);
    assert!(near(at(&gate, released), 0.75));
    // another gate's press moves nothing
    let mut other = base;
    other.gates[0] = (2.0, true, NEVER);
    assert_eq!(at(&gate, other), 0.0);

    // in hertz the ages count on the clock
    let hz = Lfo { rate: Rate::Hz(2.0), ..kick.clone() };
    assert!(near(at(&hz, Signals { kick_ago: 0.25, ..base }), 0.5));
    // Launch runs as Free until the clip's age is in the signals
    let launch = Lfo { start: Start::Launch, ..kick.clone() };
    assert!(near(at(&launch, base), 1.5));
    // a file's gate past the last one, or a NaN age, never gives NaN
    let far = Lfo { start: Start::Gate(99), ..kick.clone() };
    assert_eq!(at(&far, base), 0.0);
    assert!(at(&kick, Signals { kick_ago: f32::NAN, bpm: f32::NAN, ..base }).is_finite());
}

#[test]
fn the_built_in_presets_are_whole_and_play_themselves() {
    let presets = built_in();
    assert_eq!(presets.len(), 18);
    let mut names = std::collections::HashSet::new();
    for preset in presets {
        assert!(names.insert(&preset.name), "{} twice", preset.name);
        assert!(FOLDERS.contains(&preset.folder.as_str()), "{} in {}", preset.name, preset.folder);
        let mut mended = preset.clone();
        mended.mend();
        assert_eq!(&mended, preset, "{} is out of range", preset.name);
        let mut modulation =
            Modulation { source: Source::Bass, amount: 0.1, shape: Shape::Saw, beats: 1.0, gate: 0.3, ..Default::default() };
        preset.apply(&mut modulation);
        assert!(preset.plays(&modulation), "{}", preset.name);
        assert_eq!(modulation.gate, 0.3, "the gate stays");
        assert_eq!(modulation.lfo.as_ref().and_then(|lfo| lfo.preset.as_deref()), Some(preset.name.as_str()));
        // an edit makes it another
        modulation.amount += 0.1;
        assert!(!preset.plays(&modulation));
    }
    // saving a value as a preset keeps what it plays
    let kick = &presets[5];
    let saved = Preset::from("Mine", YOURS, &kick.modulation());
    assert!(saved.plays(&kick.modulation()));
    assert_eq!(saved.lfo.preset, None);
}

#[test]
fn drawn_segments() {
    let p = |x, y, after, bend, slope| Point { x, y, slope, after, bend };
    let draw = |points: Vec<Point>| Lfo { shape: Wave::Draw, points, ..Lfo::default() };
    let line = draw(vec![p(0.0, 0.0, Segment::Line, 0.0, 0.0), p(0.5, 1.0, Segment::Hold, 0.0, 0.0), p(1.0, 0.2, Segment::Line, 0.0, 0.0)]);
    assert!(near(line.wave_at(0.25, 1.0), 0.5) && near(line.wave_at(0.75, 1.0), 1.0));
    let bent = draw(vec![p(0.0, 0.0, Segment::Bend, 0.5, 0.0), p(1.0, 1.0, Segment::Line, 0.0, 0.0)]);
    assert!(near(bent.wave_at(0.5, 1.0), 0.5f32.powf(3.0)));
    let eased = draw(vec![p(0.0, 0.0, Segment::Bend, -0.5, 0.0), p(1.0, 1.0, Segment::Line, 0.0, 0.0)]);
    assert!(near(eased.wave_at(0.5, 1.0), 1.0 - 0.5f32.powf(3.0)));
    let smooth = draw(vec![p(0.0, 0.0, Segment::Smooth, 0.0, 0.0), p(1.0, 1.0, Segment::Line, 0.0, 0.0)]);
    assert!(near(smooth.wave_at(0.5, 1.0), 0.5) && smooth.wave_at(0.1, 1.0) < 0.1);
    // a steep slope overshoots and is held inside the box
    let steep = draw(vec![p(0.0, 0.9, Segment::Smooth, 0.0, 6.0), p(1.0, 0.9, Segment::Line, 0.0, 6.0)]);
    assert!((0..=20).all(|i| (0.0..=1.0).contains(&steep.wave_at(i as f32 / 20.0, 1.0))));
}

/// Switching to Draw lays the wave down as points that draw it again.
#[test]
fn points_from_a_wave_keep_its_look() {
    let cases = [
        (lfo(Wave::Sine), 0.02),
        (Lfo { skew: 0.4, ..lfo(Wave::Sine) }, 0.05),
        (Lfo { skew: -0.6, ..lfo(Wave::Triangle) }, 1e-4),
        (lfo(Wave::Saw), 1e-4),
        (Lfo { skew: 0.3, ..lfo(Wave::Ramp) }, 1e-4),
        (Lfo { width: 0.3, ..lfo(Wave::Pulse) }, 1e-4),
        (lfo(Wave::Hold), 1e-4),
    ];
    for (wave, tolerance) in cases {
        let drawn = Lfo { shape: Wave::Draw, points: wave.points_from(0.5), ..Lfo::default() };
        assert!(drawn.points.len() <= MOST_POINTS);
        for i in 0..200 {
            let x = (i as f32 + 0.5) / 200.0;
            let (want, got) = (wave.wave_at(x, 0.5), drawn.wave_at(x, 0.5));
            assert!((want - got).abs() < tolerance, "{:?} at {x}: {want} against {got}", wave.shape);
        }
    }
    let mut drift = lfo(Wave::Drift).points_from(0.5);
    assert_eq!(drift.len(), DRIFT_POINTS);
    let before = drift.clone();
    mend_points(&mut drift, true);
    assert_eq!(drift, before);
}

#[test]
fn mend_is_idempotent_and_leaves_no_nan() {
    let p = |x, y| Point { x, y, slope: f32::NAN, after: Segment::Smooth, bend: 9.0 };
    let mut wild = Lfo {
        shape: Wave::Draw,
        skew: f32::NAN,
        width: 2.0,
        smooth: f32::INFINITY,
        steps: 99,
        phase: -3.0,
        feel: Feel::Dotted,
        rate: Rate::Hz(f32::NAN),
        bipolar: true,
        start: Start::Gate(9),
        points: (0..80).map(|i| p((79 - i) as f32 / 100.0 + 0.1, f32::NAN)).collect(),
        preset: Some("Kick pump".into()),
    };
    wild.mend();
    assert_eq!((wild.skew, wild.width, wild.smooth, wild.steps, wild.phase), (0.0, WIDTH.1, 0.0, MOST_STEPS, 0.0));
    assert_eq!((wild.rate, wild.start), (Rate::Hz(0.5), Start::Free));
    assert_eq!(wild.points.len(), MOST_POINTS);
    assert!(wild.points.windows(2).all(|w| w[0].x <= w[1].x));
    assert_eq!((wild.points[0].x, wild.points[MOST_POINTS - 1].x), (0.0, 1.0));
    assert!(wild.points.iter().all(|p| p.y == 0.0 && p.slope == 0.0 && p.bend == 1.0));
    let once = wild.clone();
    wild.mend();
    assert_eq!(wild, once);
    // a Draw without points gets a line; one point gets an end
    let mut bare = lfo(Wave::Draw);
    bare.mend();
    assert_eq!(bare.points.len(), 2);
    let mut one = Lfo { points: vec![p(0.4, 0.7)], ..lfo(Wave::Saw) };
    one.mend();
    assert_eq!((one.points.len(), one.points[1].x, one.points[1].y), (2, 1.0, 0.7));
    // and other shapes with no points keep none
    let mut sine = lfo(Wave::Sine);
    sine.mend();
    assert!(sine.points.is_empty());
}

/// What one value moved by the dearest LFO (Smooth, Steps, Draw at Drift's 16 points) costs a frame, against the
/// plain old shape: `cargo test -p engine --lib time_an_lfo -- --ignored --nocapture`.
#[test]
#[ignore]
fn time_an_lfo() {
    let dearest = Lfo { shape: Wave::Draw, smooth: 1.0, steps: 8, points: lfo(Wave::Drift).points_from(0.5), ..Lfo::default() };
    let old = Modulation { source: Source::Lfo, amount: 0.5, shape: Shape::Sine, beats: 4.0, gate: 0.0, ..Default::default() };
    let new = Modulation { lfo: Some(Box::new(dearest)), ..old.clone() };
    for (name, modulation) in [("old shape", old), ("smoothed Draw", new)] {
        let param = Param { value: 0.5, modulation: Some(modulation) };
        let start = std::time::Instant::now();
        let mut sum = 0.0;
        for i in 0..1_000_000 {
            sum += param.at(&Signals { beat: i as f32 * 0.001, ..Signals::default() });
        }
        eprintln!("{name}: {:.0} ns a value ({sum})", start.elapsed().as_nanos() as f64 / 1e6);
    }
}

#[test]
fn an_lfo_round_trips_and_loads_from_little() {
    let lfo = Lfo {
        shape: Wave::Draw,
        skew: 0.2,
        steps: 4,
        feel: Feel::Triplet,
        rate: Rate::Hz(0.25),
        start: Start::Gate(2),
        points: lfo(Wave::Sine).points_from(0.5),
        preset: Some("Breathe".into()),
        ..Lfo::default()
    };
    let json = serde_json::to_string(&lfo).unwrap();
    assert_eq!(serde_json::from_str::<Lfo>(&json).unwrap(), lfo);
    // anything left out is the default; a hand-edited -1 step loads
    let little: Lfo = serde_json::from_str(r#"{"shape":"Pulse","steps":-1}"#).unwrap();
    assert_eq!(little, Lfo { shape: Wave::Pulse, ..Lfo::default() });
    // a modulation from before the editor loads without one, and saves without one
    let old: Modulation = serde_json::from_str(r#"{"source":"Lfo","amount":0.5,"shape":"Decay","beats":2}"#).unwrap();
    assert_eq!(old.lfo, None);
    assert!(!serde_json::to_string(&old).unwrap().contains("lfo"));
}
