//! The show model's tests: modulation, live state, ids, and show files old and new.

use super::*;

/// A sound below the gate moves nothing; above it the rest of the range spreads over 0..1.
#[test]
fn a_gate_lets_only_loud_sound_through() {
    let param = |gate| Param {
        value: 0.0,
        modulation: Some(Modulation { source: Source::Bass, amount: 1.0, shape: Shape::Sine, beats: 1.0, gate }),
    };
    let at = |gate, bass| param(gate).at(&Signals::with_bands(0.0, 0.0, [bass, 0.0, 0.0]));
    assert_eq!((at(0.0, 0.4), at(0.5, 0.4), at(0.5, 1.0)), (0.4, 0.0, 1.0));
    assert!((at(0.5, 0.75) - 0.5).abs() < 1e-6 && at(f32::NAN, 0.4) == 0.4);
}

/// An unnamed effect clip is called after the effects it has now; a name wins.
#[test]
fn an_effect_clip_is_titled_by_its_effects() {
    let mut clip = Clip::effect("Invert").unwrap();
    clip.effects.push(Effect::new("Hue").unwrap());
    assert_eq!(clip.title(), "Invert +1");
    clip.effects.remove(0);
    assert_eq!(clip.title(), "Hue");
    clip.name = Some("Wash".into());
    assert_eq!(clip.title(), "Wash");
}

/// The strobe is live like Blackout: no edit, never in the file, carried over by `with_live_from`;
/// its speed is saved, left out at its default. It blinks as the Strobe effect does.
#[test]
fn the_strobe_is_live_and_its_speed_is_saved() {
    let mut show = Show::new();
    let plain = serde_json::to_string(&show.master).unwrap();
    assert!(!plain.contains("strobe"), "{plain}");
    show.master.strobe = true;
    assert_eq!(show.saved_part(), Show::new().saved_part(), "switching it is no edit");
    assert!(Show::new().with_live_from(&show).master.strobe);
    show.master.strobe_rate = 1.0;
    let written = serde_json::to_string(&show.master).unwrap();
    assert!(written.contains("\"strobe_rate\":1.0") && !written.contains("\"strobe\":"), "{written}");
    assert!(!written.contains("strobe_colour") && !written.contains("strobe_over_black"), "left out at their defaults: {written}");
    use crate::show::StrobeShows::{Dark, Flash, Picture};
    // 2 a beat at the default, 120 BPM: each flash 50 ms, a fifth of its quarter second
    let master = Master { strobe: true, ..Master::default() };
    let shows = |master: &Master, beats: &[f32], bpm: f32| beats.iter().map(|beat| master.strobe_shows(*beat, bpm)).collect::<Vec<_>>();
    assert_eq!(shows(&master, &[0.0, 0.09, 0.11, 0.3, 0.5, 0.65], 120.0), [Flash, Flash, Picture, Picture, Flash, Picture]);
    let black = Master { strobe_over_black: true, ..master.clone() };
    assert_eq!(shows(&black, &[0.05, 0.3], 120.0), [Flash, Dark]);
    // 8 a beat at 1: at most half of each cycle, so it still blinks
    assert_eq!(shows(&Master { strobe_rate: 1.0, ..master.clone() }, &[0.01, 0.07, 0.13], 128.0), [Flash, Picture, Flash]);
    assert_eq!(Master::default().strobe_shows(0.0, 120.0), Picture, "off");
    let mut nan = Show { master: Master { strobe_rate: f32::NAN, ..Master::default() }, ..Show::new() };
    nan.master.strobe_colour.hue.value = f32::NAN;
    nan.mend();
    assert_eq!(nan.master.strobe_rate, 0.5);
    assert!(nan.master.strobe_colour.hue.value.is_finite());
}

/// Flashes a second the strobe makes over 20 s at `bpm`, counted as the frames of a 240 fps output see them.
fn flashes_a_second(master: &Master, bpm: f32) -> f32 {
    let frames = 20 * 240;
    let beat = |frame: usize| frame as f32 / 240.0 * bpm / 60.0;
    let flashing = |frame| master.strobe_shows(beat(frame), bpm) == crate::show::StrobeShows::Flash;
    (0..frames).filter(|frame| flashing(*frame) && (*frame == 0 || !flashing(frame - 1))).count() as f32 / 20.0
}

/// Autopilot's burst keeps to the 3D Strobe's safety cap at any rate (user, 2026-12-07); the user's switch does not.
#[test]
fn autopilot_s_strobe_never_flashes_more_than_three_times_a_second() {
    let fastest = Master { strobe_auto: true, strobe_rate: 1.0, ..Master::default() };
    for bpm in [120.0, 128.0, 174.0, 200.0] {
        assert!(flashes_a_second(&fastest, bpm) <= crate::presets::MOST_FLASHES, "{bpm} BPM");
    }
    assert_eq!(flashes_a_second(&Master { strobe_rate: 0.25, ..fastest.clone() }, 120.0), 2.0, "1 a beat at 120 fits: as asked");
    assert_eq!(flashes_a_second(&Master { strobe_rate: 0.25, ..fastest.clone() }, 174.0), 1.45, "2.9 a second at 174 is too near 3");
    let by_hand = Master { strobe: true, ..fastest };
    assert!(flashes_a_second(&by_hand, 128.0) > 16.0, "8 a beat at 128 by hand");
}

/// What is live finds its layer by name first, then by place (a renamed layer), and a layer
/// whose place is taken by a name match stays stopped (an undone delete).
#[test]
fn live_state_follows_layers_by_name_then_by_place() {
    let show = |names: &[&str]| Show {
        layers: names.iter().map(|name| Layer { clips: vec![Some(Clip::new("Solid")); 2], ..Layer::new(name, 2) }).collect(),
        ..Show::new()
    };
    let mut live = show(&["A", "B", "C"]);
    (live.layers[0].playing, live.layers[1].playing, live.layers[2].solo) = (Some(0), Some(1), true);
    live.layers[0].clock = Some(crate::Clock::new(&Signals::default()));
    live.master.blackout = true;

    let moved = show(&["C", "A", "B"]).with_live_from(&live);
    assert_eq!(moved.layers.iter().map(|l| (l.playing, l.solo)).collect::<Vec<_>>(), [(None, true), (Some(0), false), (Some(1), false)]);
    assert!(moved.layers[1].clock.is_some() && moved.master.blackout);
    assert_eq!(show(&["C", "A", "B"]).match_layers(&live), [Some(2), Some(0), Some(1)]);

    let renamed = show(&["A", "Bee", "C"]).with_live_from(&live);
    assert_eq!(renamed.layers[1].playing, Some(1), "a renamed layer keeps its place");

    let undeleted = show(&["A", "X", "B", "C"]).with_live_from(&live);
    assert_eq!(undeleted.layers.iter().map(|l| l.playing).collect::<Vec<_>>(), [Some(0), None, Some(1), None]);

    let saved = live.saved_part();
    assert!(saved.layers.iter().all(|l| l.playing.is_none() && !l.solo && l.clock.is_none()) && !saved.master.blackout);
}

/// Layers and groups are followed by id before name: two layers of one name stay apart, a
/// renamed one is still itself, and `mend` gives a file's missing or repeated ids new ones.
#[test]
fn layers_and_groups_are_followed_by_id() {
    let mut live = Show { layers: vec![Layer::new("Loop", 2), Layer::new("Loop", 2)], ..Show::new() };
    live.groups = vec![Group::new("G1"), Group::new("G2")];
    let mut undone = live.clone();
    undone.layers.remove(0); // the first "Loop" deleted
    undone.layers[0].name = "Renamed".into();
    undone.groups.remove(0);
    assert_eq!(live.match_layers(&undone), [None, Some(0)]);
    assert_eq!(undone.match_layers(&live), [Some(1)]);
    assert_eq!(live.match_groups(&undone), [None, Some(0)]);
    let mut lost = live.clone();
    lost.groups[1].id = Show::fresh_id(); // an Agent answer that dropped it, mended
    assert_eq!(live.match_groups(&lost), [Some(0), Some(1)], "found by name");

    let mut file = live.clone();
    (file.layers[0].id, file.layers[1].id) = (0, live.layers[0].id);
    file.groups[1].id = live.layers[0].id; // layers and groups share the numbers
    file.mend();
    let ids: std::collections::HashSet<u32> = file.layers.iter().map(|l| l.id).chain(file.groups.iter().map(|g| g.id)).collect();
    assert!(ids.len() == 4 && !ids.contains(&0));
    assert!(!ids.contains(&Show::fresh_id()), "never handed out again");
}

/// A show file keeps the tempo it was saved at (a nonsense one is left out), its Launch,
/// whether it keeps the tempo playing, and the transition its new layers get; older files read as before.
#[test]
fn a_show_file_keeps_its_tempo_launch_and_new_layers_transition() {
    let fade = Transition { kind: crate::TransitionKind::Fade, length: 8.0, beats: true };
    let show = Show { launch: Launch::Bar, keep_tempo: true, new_transition: Some(fade), ..Show::new() };
    let json = serde_json::to_string(&ShowFile { bpm: Some(128.0), ..ShowFile::from(&show) }).unwrap();
    let file: ShowFile = serde_json::from_str(&json).unwrap();
    assert_eq!(file.bpm, Some(128.0));
    let loaded = file.into_show();
    assert_eq!((loaded.launch, loaded.keep_tempo, loaded.new_transition), (Launch::Bar, true, Some(fade)));
    assert_eq!(loaded.new_layer("C", 2).transition, fade);
    assert_eq!(Show::new().new_layer("C", 2).transition, Transition::default());
    let plain: ShowFile = serde_json::from_str(&serde_json::to_string(&ShowFile::from(&Show::new())).unwrap()).unwrap();
    assert_eq!((plain.bpm, plain.show.launch, plain.show.keep_tempo), (None, Launch::Off, false));
    let odd = json.replace("128.0", "9999.0");
    assert_eq!(serde_json::from_str::<ShowFile>(&odd).unwrap().bpm, None);
}

/// The lights desk's pads that are on ride the show file beside `playing`, live like it: no edit, kept
/// through undo (`with_live_from`).
#[test]
fn a_show_file_keeps_the_pads_that_are_on() {
    let on = vec![crate::LightsOn { pad: 7, lights: vec![3, 4] }, crate::LightsOn { pad: 9, lights: vec![] }];
    let show = Show { lights_on: on.clone(), ..Show::new() };
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    // `ShowFile` writes through a JSON value, whose keys come out sorted
    assert!(json.contains(r#""lights_on":[{"lights":[3,4],"pad":7},{"pad":9}]"#), "{json}");
    assert_eq!(serde_json::from_str::<ShowFile>(&json).unwrap().into_show().lights_on, on);
    assert_eq!(show.saved_part(), Show::new().saved_part(), "pressing a pad is no edit");
    assert_eq!(Show::new().with_live_from(&show).lights_on, on);
    assert!(!serde_json::to_string(&ShowFile::from(&Show::new())).unwrap().contains("lights_on"));
    // a file from before the lights were kept holds bare pad ids
    let older = json.replace(r#"[{"lights":[3,4],"pad":7},{"pad":9}]"#, "[7,9]");
    let pads: Vec<u32> = serde_json::from_str::<ShowFile>(&older).unwrap().into_show().lights_on.iter().map(|o| o.pad).collect();
    assert_eq!(pads, [7, 9]);
}

/// A show file keeps what each layer plays; a column whose slot is empty comes back stopped.
#[test]
fn a_show_file_keeps_what_plays() {
    let mut show = Show { layers: vec![Layer { clips: vec![Some(Clip::new("Solid")), None], ..Layer::new("A", 2) }], ..Show::new() };
    show.layers.push(Layer::new("B", 2));
    show.layers[0].playing = Some(0);
    show.number_columns(); // as a loaded show has them
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    assert_eq!(serde_json::from_str::<ShowFile>(&json).unwrap().into_show(), show);
    show.layers[0].playing = Some(1);
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    assert_eq!(serde_json::from_str::<ShowFile>(&json).unwrap().into_show().layers[0].playing, None);
}

/// A file from before Hole's range moved plays as it did: its tunnels' Hole goes to 0.25..1,
/// in a clip, its effects and a hidden deck; a file written now loads as it was saved.
#[test]
fn old_files_keep_their_tunnels_hole() {
    let at = |name: &str| {
        let generator = crate::GENERATORS.iter().find(|def| def.name == name).map(|def| def.params);
        let params = generator.or_else(|| crate::EFFECTS.iter().find(|def| def.name == name).map(|def| def.params)).unwrap();
        params.iter().position(|(param, _)| *param == "Hole").unwrap()
    };
    let mut clip = Clip::new("Tunnel frames");
    clip.params[at("Tunnel frames")].value = 0.0;
    let mut wrap = Effect::new("Tunnel wrap").unwrap();
    wrap.params[at("Tunnel wrap")].value = 0.5;
    clip.effects.push(wrap);
    let mut show = Show { layers: vec![Layer { clips: vec![Some(clip)], ..Layer::new("A", 1) }], ..Show::new() };
    show.number_columns();
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    assert_eq!(serde_json::from_str::<ShowFile>(&json).unwrap().into_show(), show);
    let now = format!("\"format\":{FORMAT}");
    let old = json.replace(&format!(",{now}"), "").replace(&format!("{now},"), "");
    assert_ne!(old, json);
    let loaded = serde_json::from_str::<ShowFile>(&old).unwrap().into_show();
    let clip = loaded.layers[0].clips[0].as_ref().unwrap();
    assert_eq!(clip.params[at("Tunnel frames")].value, 0.25);
    assert_eq!(clip.effects[0].params[at("Tunnel wrap")].value, 0.625);
    for name in ["Tunnel", "Tunnel frames", "Tunnel bend", "Tunnel dots", "Tunnel lines", "Tunnel wrap"] {
        let mut value = serde_json::json!({ "generator": name, "params": vec![serde_json::json!({ "value": 0.0 }); 13] });
        hole_moved(&mut value);
        assert_eq!(value["params"][at(name)]["value"], 0.25, "{name}'s Hole is where `hole_moved` looks");
    }
}

#[test]
fn old_files_keep_their_cuts_and_new_layers_take_a_difference() {
    let difference = |length| Transition { kind: crate::TransitionKind::Difference, length, beats: true };
    assert_eq!(Layer::new("A", 1).transition, difference(8.0));
    let mut show = Show { layers: vec![Layer::new("A", 1)], ..Show::new() };
    show.number_columns();
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    assert_eq!(serde_json::from_str::<ShowFile>(&json).unwrap().into_show(), show);
    // a file from before format 2 left out the Cut it had as the default, one from format 2 its Difference over two bars,
    // one from format 3 its Difference over 4 beats
    let at = |format: u32| at_format(&json, format);
    assert_ne!(at(2), json);
    let loaded = |old: String| serde_json::from_str::<ShowFile>(&old).unwrap().into_show().layers[0].transition;
    assert_eq!(loaded(at(0)), Transition { kind: crate::TransitionKind::Cut, length: 4.0, beats: true });
    assert_eq!(loaded(at(2)), difference(8.0));
    assert_eq!(loaded(at(3)), difference(4.0));
}

/// `json`, a show file of this build, as if written at `format`.
fn at_format(json: &str, format: u32) -> String {
    let now = format!("\"format\":{FORMAT}");
    assert!(json.contains(&now), "the file says its format");
    json.replace(&now, &format!("\"format\":{format}"))
}

/// A file from before format 5 orbits as far as it did: Radius × 5/3, up to the new full Radius.
#[test]
fn old_files_keep_how_far_their_orbits_go() {
    let mut object = crate::Object::shape("Cube");
    for radius in [0.3, 0.9] {
        let mut orbit = crate::Child::new("Orbit").unwrap();
        orbit.params[1].value = radius;
        object.children.push(orbit);
    }
    let mut show = Show { objects: vec![object], ..Show::new() };
    show.number_columns();
    let json = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    let radii = |json: &str| {
        let show = serde_json::from_str::<ShowFile>(json).unwrap().into_show();
        show.objects[0].children.iter().map(|child| child.params[1].value).collect::<Vec<_>>()
    };
    assert_eq!(radii(&json), [0.3, 0.9], "a file of this format keeps its values");
    let old = radii(&at_format(&json, 4));
    assert!((old[0] - 0.5).abs() < 1e-6 && old[1] == 1.0, "{old:?}");
}

/// A save lands whole: it replaces what was there and leaves no `.part` file beside it.
#[test]
fn a_save_replaces_the_file_whole() {
    let path = std::env::temp_dir().join(format!("fraktvlizer-write-whole-{}.json", std::process::id()));
    write_whole(&path, "old").unwrap();
    write_whole(&path, "new").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    assert!(!path.with_extension("json.part").exists());
    std::fs::remove_file(&path).unwrap();
}

/// A save that cannot land (here the name is taken by a folder) says so, leaves what was there
/// as it was and takes its `.part` file away again.
#[test]
fn a_failed_save_leaves_what_was_there() {
    let folder = std::env::temp_dir().join(format!("fraktvlizer-write-whole-folder-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("inside"), "kept").unwrap();
    assert!(write_whole(&folder, "show").is_err());
    assert_eq!(std::fs::read_to_string(folder.join("inside")).unwrap(), "kept");
    let mut part = folder.clone().into_os_string();
    part.push(".part");
    assert!(!std::path::Path::new(&part).exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A hand-edited or Agent-written file loads within what the app can run: a composition side of
/// 0 or past `MAX_SIDE` (either killed the render thread), a deck that does not exist, an
/// Autopilot energy outside 1..4.
#[test]
fn a_file_out_of_range_loads_within_what_the_app_runs() {
    let column = ColumnAuto { skip: false, energy: Some(2) };
    let hidden = Deck { name: "Late".into(), clips: Vec::new(), autopilot: vec![column] };
    let mut show = Show { layers: vec![Layer::new("A", 1)], decks: vec![hidden.clone(), hidden], ..Show::new() };
    show.autopilot = vec![column; 2];
    show.number_columns();
    let mut json = serde_json::to_value(ShowFile::from(&show)).unwrap();
    (json["width"], json["height"], json["deck"]) = (0.into(), 100_000.into(), 7.into());
    (json["autopilot"][0]["energy"], json["autopilot"][1]["energy"]) = (0.into(), 9.into());
    json["decks"][1]["autopilot"][0]["energy"] = 200.into();
    let show = serde_json::from_value::<ShowFile>(json).unwrap().into_show();
    assert_eq!((show.width, show.height, show.deck), (1, MAX_SIDE, 1));
    assert_eq!(show.autopilot.iter().map(|column| column.energy).collect::<Vec<_>>(), [Some(1), Some(4)]);
    assert_eq!(show.decks[1].autopilot[0].energy, Some(4));
    let mut nan = Show { master: Master { lights: f32::NAN, ..Master::default() }, ..Show::new() };
    nan.mend();
    assert_eq!(nan.master.lights, 1.0);
}

/// A loaded show saves to a file that loads again, whatever numbers it came with: a value too big
/// for an `f32` would read as infinity, which serde writes as `null` (`fit_in_f32`).
#[test]
fn a_loaded_show_saves_to_a_file_that_loads_again() {
    let mut show = Show { layers: vec![Layer { clips: vec![Some(Clip::new("Solid"))], ..Layer::new("A", 1) }], ..Show::new() };
    show.number_columns();
    let mut json = serde_json::to_value(ShowFile::from(&show)).unwrap();
    json["layers"][0]["clips"][0]["params"][0]["value"] = serde_json::json!(1e39);
    json["master"]["speed"] = serde_json::json!(-1e300);
    let loaded = serde_json::from_value::<ShowFile>(json).unwrap().into_show();
    // read as the largest f32, then mended into range
    assert_eq!((loaded.layers[0].clips[0].as_ref().unwrap().params[0].value, loaded.master.speed), (1.0, 0.0));
    let saved = serde_json::to_string(&ShowFile::from(&loaded)).unwrap();
    assert_eq!(serde_json::from_str::<ShowFile>(&saved).unwrap().into_show(), loaded);
}

#[test]
fn random_holds_a_value_per_step_and_glides_on_sine() {
    let random = |shape, beat| {
        let param =
            Param { value: 0.0, modulation: Some(Modulation { source: Source::Random, amount: 1.0, shape, beats: 4.0, gate: 0.0 }) };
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
        modulation: Some(Modulation { source: Source::Envelope(kick), amount: 0.5, shape: Shape::Sine, beats: 1.0, gate: 0.0 }),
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

/// A show an edit left NaN values and a lost group in mends to one that saves and loads again,
/// and mending it again changes nothing.
#[test]
fn a_mended_show_with_nan_values_round_trips() {
    let mut show = Show::demo();
    show.layers[1].clips[2] = Some(Clip { colours: vec![crate::Colour::from([0.2, 0.4, 0.9])], ..Clip::shader() });
    let mut sound = show.clone();
    sound.mend();
    assert_eq!(sound, show, "a sound show is left as it is");
    let welcome = Show::welcome();
    let mut mended = welcome.clone();
    mended.mend();
    assert_eq!(mended, welcome, "the first edit after a start carries nothing of mend's into its undo step");
    show.layers[1].clips[2].as_mut().unwrap().colours[0].hue.value = 1.25;
    show.layers[2].transition.length = f32::NAN;
    show.layers[2].clips[0].as_mut().unwrap().transport.speed = f32::NAN;
    show.layers[2].clips[0].as_mut().unwrap().transport.cues[1] = Some(f32::INFINITY);
    show.crossfader.position = f32::NAN;
    show.layers[0].group = Some(3);
    show.layers[1].clips.truncate(3);
    show.layers[1].opacity.value = f32::NAN;
    let clip = show.layers[0].clips[0].as_mut().unwrap();
    clip.params[0].value = f32::NAN;
    clip.colours = vec![crate::Colour::from([1.0, 0.0, 0.0])];
    clip.colours[0].hue.value = f32::INFINITY;
    clip.effects.push(Effect::new("Hue").unwrap());
    clip.effects[0].params[0].value = f32::NAN;
    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
    patch.nodes.iter_mut().flat_map(|node| node.ports.iter_mut()).for_each(|port| port.param.value = f32::NAN);
    show.master.speed = f32::NAN;
    show.mend();
    assert_eq!(show.layers[0].group, None);
    assert_eq!(show.layers[1].clips.len(), 8);
    assert_eq!(show.layers[1].clips[2].as_ref().unwrap().colours[0].hue.value, 0.25, "a hue goes round");
    let written = serde_json::to_string(&ShowFile::from(&show)).unwrap();
    // a NaN left anywhere is written as `null`, which refuses to load
    let loaded = serde_json::from_str::<ShowFile>(&written).unwrap().into_show();
    assert_eq!(loaded.saved_part(), show.saved_part());
    let mut again = show.clone();
    again.mend();
    assert_eq!(again, show);
}

/// A show's JSON read with every fraction as NaN, which JSON itself cannot say: only the numbers
/// written with a point are fractions, so counts, ids and sizes stay as they are.
struct Poisoned(serde_json::Value);

impl<'de> serde::de::IntoDeserializer<'de, serde_json::Error> for Poisoned {
    type Deserializer = Self;
    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> serde::Deserializer<'de> for Poisoned {
    type Error = serde_json::Error;

    fn deserialize_any<V: serde::de::Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        use serde::de::value::{MapDeserializer, SeqDeserializer};
        use serde_json::Value;
        match self.0 {
            Value::Null => visitor.visit_unit(),
            Value::Bool(flag) => visitor.visit_bool(flag),
            Value::Number(number) => match (number.as_u64(), number.as_i64()) {
                (Some(whole), _) => visitor.visit_u64(whole),
                (None, Some(whole)) => visitor.visit_i64(whole),
                (None, None) => visitor.visit_f64(f64::NAN),
            },
            Value::String(text) => visitor.visit_string(text),
            Value::Array(items) => visitor.visit_seq(SeqDeserializer::new(items.into_iter().map(Poisoned))),
            Value::Object(fields) => {
                visitor.visit_map(MapDeserializer::new(fields.into_iter().map(|(name, value)| (name, Poisoned(value)))))
            }
        }
    }

    fn deserialize_option<V: serde::de::Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        if self.0.is_null() { visitor.visit_none() } else { visitor.visit_some(self) }
    }

    fn deserialize_newtype_struct<V: serde::de::Visitor<'de>>(self, _: &'static str, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: serde::de::Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        use serde::de::IntoDeserializer;
        use serde::de::value::{MapAccessDeserializer, MapDeserializer};
        match self.0 {
            serde_json::Value::String(variant) => visitor.visit_enum(variant.into_deserializer()),
            serde_json::Value::Object(fields) => {
                let fields = MapDeserializer::new(fields.into_iter().map(|(name, value)| (name, Poisoned(value))));
                MapAccessDeserializer::new(fields).deserialize_enum(name, variants, visitor)
            }
            other => Poisoned(other).deserialize_any(visitor),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit unit_struct
        seq tuple tuple_struct map struct identifier ignored_any
    }
}

/// The places where `before` holds a fraction and `after`, the same show mended and written again,
/// holds `null`: a NaN that `mend` left.
fn left_as_nan(before: &serde_json::Value, after: &serde_json::Value, at: &str, found: &mut Vec<String>) {
    use serde_json::Value;
    match (before, after) {
        (Value::Number(number), Value::Null) if number.is_f64() => found.push(at.to_string()),
        (Value::Array(before), Value::Array(after)) => {
            (before.iter().zip(after).enumerate())
                .for_each(|(index, (before, after))| left_as_nan(before, after, &format!("{at}[{index}]"), found));
        }
        (Value::Object(before), Value::Object(after)) => {
            for (name, before) in before {
                if let Some(after) = after.get(name) {
                    left_as_nan(before, after, &format!("{at}.{name}"), found);
                }
            }
        }
        _ => {}
    }
}

// `Show::mend` is a list by hand, and the test above pokes chosen fields: a number field added to the show
// without its line there let a NaN through to the file, where it is written as `null` and won't load.
// Reaches only what the fixture writes: a value left out of the file at its default is not tried.
#[test]
fn mend_leaves_no_fraction_of_a_show_as_nan() {
    let mut show = Show::demo();
    show.layers[1].clips[2] = Some(Clip { colours: vec![crate::Colour::from([0.2, 0.4, 0.9])], ..Clip::shader() });
    (show.master.lights, show.master.strobe_rate, show.master.strobe_colour) = (0.5, 0.9, crate::Colour::from([0.2, 0.4, 0.9]));
    (show.master.opacity, show.master.speed, show.crossfader.position) = (0.5, 0.5, 0.25);
    show.effects.push(Effect::new("Hue").unwrap());
    show.layers[2].effects.push(Effect::new("Hue").unwrap());
    show.layers[2].transition.length = 2.5;
    let clip = show.layers[2].clips[0].as_mut().unwrap();
    (clip.transport.speed, clip.transport.cues[1]) = (0.5, Some(0.25));
    clip.effects.push(Effect::new("Hue").unwrap());
    clip.params[0].modulation = Some(Modulation { source: Source::Bass, amount: 0.5, shape: Shape::Sine, beats: 1.5, gate: 0.25 });
    let before = serde_json::to_value(&show).unwrap();
    let mut poisoned = Show::deserialize(Poisoned(before.clone())).unwrap();
    let mut found = Vec::new();
    left_as_nan(&before, &serde_json::to_value(&poisoned).unwrap(), "show", &mut found);
    assert!(found.len() > 60, "the fixture's fractions were read as NaN, {} of them", found.len());
    poisoned.mend();
    let after = serde_json::to_value(&poisoned).unwrap();
    found.clear();
    left_as_nan(&before, &after, "show", &mut found);
    assert!(found.is_empty(), "give each of these a line in `Show::mend` (or the `mend` of what holds it): {found:#?}");
    let mut again = poisoned.clone();
    again.mend();
    assert_eq!(again, poisoned);
}

/// What a live field is, for the message of `live_state_is_said_the_same_in_every_place`.
const LIVE_IN_FOUR_PLACES: &str = "what is live is said in four places that must agree: the field's \
    `#[serde(skip)]`, `Show::saved_part` (cleared), `Show::with_live_from` (carried over) and \
    `set_every_live_field` in this test; update all of them";

/// Every live field of `show` away from rest. The patterns name every field of `Master`, `Group`
/// and `Layer`, so a new one does not compile until it is sorted here as saved (`_`) or live.
fn set_every_live_field(show: &mut Show) {
    let Master {
        opacity: _,
        speed: _,
        lights: _,
        strobe_rate: _,
        strobe_colour: _,
        strobe_over_black: _,
        blackout,
        strobe,
        strobe_auto,
        freeze,
    } = &mut show.master;
    (*blackout, *strobe, *strobe_auto, *freeze) = (true, true, true, true);
    for group in &mut show.groups {
        let Group { id: _, name: _, blend: _, opacity: _, effects: _, bypass: _, folded: _, solo } = group;
        *solo = true;
    }
    for layer in &mut show.layers {
        let Layer {
            id: _,
            name: _,
            blend: _,
            opacity: _,
            effects: _,
            clips,
            bypass: _,
            group: _,
            transition: _,
            side: _,
            playing,
            solo,
            held,
            fade,
            clock,
        } = layer;
        let column = clips.iter().position(Option::is_some).expect("each layer of the fixture has a clip");
        let clip = clips[column].clone().unwrap();
        *playing = Some(column);
        *solo = true;
        *held = Some(Held { deck: 1, column, clip: clip.clone() });
        *fade = Some(crate::Fade::new(Some(clip), crate::Transition::default(), &Signals::default()));
        *clock = Some(crate::Clock { beat: 3.0, seconds: 1.5, at: Some(0.25) });
    }
}

/// Live state (playing, solo, held, fades, Blackout, the strobe) is no edit and never in the file.
/// It is said in three places in `show.rs`, the `#[serde(skip)]` fields, `saved_part` and
/// `with_live_from`, which nothing else ties together: this does.
#[test]
fn live_state_is_said_the_same_in_every_place() {
    let mut rest = Show::demo();
    rest.groups.push(Group::new("Group"));
    rest.layers.retain(|layer| layer.clips.iter().any(Option::is_some));
    let rest = rest.saved_part();
    assert!(!rest.layers.is_empty());
    let mut live = rest.clone();
    set_every_live_field(&mut live);
    assert_ne!(live, rest, "{LIVE_IN_FOUR_PLACES}: setting the live fields changed nothing");
    // a serialized field cleared as live would be lost from saves; a live one serialized would be in the file
    let json = |show: &Show| serde_json::to_value(show).unwrap();
    assert_eq!(json(&live.saved_part()), json(&live), "{LIVE_IN_FOUR_PLACES}: saved_part clears a field the file keeps");
    assert_eq!(json(&live), json(&rest), "{LIVE_IN_FOUR_PLACES}: a live field is written to the file");
    assert_eq!(live.saved_part(), rest, "{LIVE_IN_FOUR_PLACES}: saved_part keeps a live field, so it counts as an edit");
    assert_eq!(live.saved_part().with_live_from(&live), live, "{LIVE_IN_FOUR_PLACES}: with_live_from does not carry a live field");
}
