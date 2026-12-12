//! Modulation's tests: audio gates, Random, envelopes.

use super::*;

/// A sound below the gate moves nothing; above it the rest of the range spreads over 0..1.
#[test]
fn a_gate_lets_only_loud_sound_through() {
    let param = |gate| Param {
        value: 0.0,
        modulation: Some(Modulation { source: Source::Bass, amount: 1.0, shape: Shape::Sine, beats: 1.0, gate, lfo: None }),
    };
    let at = |gate, bass| param(gate).at(&Signals::with_bands(0.0, 0.0, [bass, 0.0, 0.0]));
    assert_eq!((at(0.0, 0.4), at(0.5, 0.4), at(0.5, 1.0)), (0.4, 0.0, 1.0));
    assert!((at(0.5, 0.75) - 0.5).abs() < 1e-6 && at(f32::NAN, 0.4) == 0.4);
}

#[test]
fn random_holds_a_value_per_step_and_glides_on_sine() {
    let random = |shape, beat| {
        let param = Param {
            value: 0.0,
            modulation: Some(Modulation { source: Source::Random, amount: 1.0, shape, beats: 4.0, gate: 0.0, lfo: None }),
        };
        param.at(&Signals { beat, ..Signals::default() })
    };
    // held for the whole step, a new value on the next
    assert_eq!(random(Shape::Square, 0.0), random(Shape::Square, 3.9));
    let steps: Vec<f32> = (0..32).map(|n| random(Shape::Square, n as f32 * 4.0)).collect();
    assert!(steps.iter().all(|v| (0.0..1.0).contains(v)));
    assert!(steps.windows(2).filter(|w| w[0] != w[1]).count() > 28, "{steps:?}");
    let mean = steps.iter().sum::<f32>() / 32.0;
    assert!((0.3..0.7).contains(&mean), "{mean}");
    // glide starts on this step's value and reaches the next one's
    assert_eq!(random(Shape::Sine, 4.0), random(Shape::Square, 4.0));
    assert!((random(Shape::Sine, 7.999) - random(Shape::Square, 8.0)).abs() < 1e-3);
    // a beat before the downbeat (a negative count) still works
    assert!((0.0..1.0).contains(&random(Shape::Square, -3.0)));
}

/// A1: an envelope's shape over time, kick-started and gated, and zero-length stages.
#[test]
fn an_envelope_rises_holds_and_lets_go() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    // attack 0.1 s, decay 0.2 s to 50 %, release 0.4 s
    let kick = Envelope { attack: 100, decay: 200, sustain: 50, release: 400, trigger: 0 };
    let at = |t: f32| kick.level_at(t, false, 0.0);
    assert!(near(at(0.0), 0.0) && near(at(0.05), 0.5) && near(at(0.1), 1.0));
    assert!(near(at(0.2), 0.75) && near(at(0.3), 0.5), "decays to the sustain");
    assert!(near(at(0.5), 0.25) && near(at(0.7), 0.0), "the kick holds nothing: released after the decay");
    assert_eq!((at(-1.0), at(f32::NAN), at(NEVER)), (0.0, 0.0, 0.0));

    let gate = Envelope { trigger: 1, ..kick };
    assert!(near(gate.level_at(5.0, true, NEVER), 0.5), "held: stays at the sustain");
    // let go 1 s after the press, 0.2 s ago: half way through the release from the sustain
    assert!(near(gate.level_at(1.2, false, 0.2), 0.25));
    // let go mid-attack (0.05 s in): releases from the level reached
    assert!(near(gate.level_at(0.25, false, 0.2), 0.5 * 0.5));
    assert_eq!(gate.level_at(NEVER, false, NEVER), 0.0, "never pressed");

    let instant = Envelope { attack: 0, decay: 0, sustain: 100, release: 0, trigger: 1 };
    assert_eq!(instant.level_at(0.0, true, NEVER), 1.0);
    assert_eq!(instant.level_at(0.5, false, 0.0), 0.0);
    assert!(!Envelope { trigger: 0, ..instant }.level_at(0.0, false, 0.0).is_nan());

    // through a parameter: nothing at all before a trigger, so pictures and tests don't fire it
    let param = Param {
        value: 0.2,
        modulation: Some(Modulation { source: Source::Envelope(kick), amount: 0.5, shape: Shape::Sine, beats: 1.0, gate: 0.0, lfo: None }),
    };
    assert_eq!(param.at(&Signals::default()), 0.2);
    assert!(near(param.at(&Signals { kick_ago: 0.1, ..Signals::default() }), 0.7));
    let held = Signals { gates: [(1.0, true, NEVER), NEVER_GATE, NEVER_GATE, NEVER_GATE], ..Signals::default() };
    let gated = Param { modulation: Some(Modulation { source: Source::Envelope(gate), ..param.modulation.clone().unwrap() }), ..param };
    assert!(near(gated.at(&held), 0.45));
}

/// A hand-edited envelope with a negative or enormous time loads, and `mend` brings it into range.
#[test]
fn an_envelope_from_a_hand_edited_file_loads_in_range() {
    let json = r#"{"value":0.5,"modulation":{"source":{"Envelope":{"attack":-1,"decay":1e12,"sustain":250,"release":3.7,"trigger":9}},"amount":1,"shape":"Sine","beats":1}}"#;
    let mut param: Param = serde_json::from_str(json).unwrap();
    param.mend();
    let Some(Modulation { source: Source::Envelope(envelope), .. }) = param.modulation else { panic!("an envelope") };
    assert_eq!(envelope, Envelope { attack: 0, decay: MOST_ENVELOPE_MS, sustain: 100, release: 4, trigger: 0 });
}
