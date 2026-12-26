use super::*;
use engine::Clip;

#[test]
fn the_schema_fits_a_windows_command_line() {
    // Windows caps a command line at 32767 characters, counted after it escapes every quote;
    // the other arguments take a few hundred. The full schema (descriptions and all) is in the brief.
    let bare = bare(&schema());
    // printed with --nocapture, so a change that adds to the schema can say what it cost
    eprintln!("the bare schema: {} characters quoted", quoted_len(&bare));
    assert!(quoted_len(&bare) < 31_000, "{} characters quoted", quoted_len(&bare));
    assert!(bare.contains("\"MasterSpeed\""), "the bare schema keeps the types");
}

#[test]
fn the_brief_names_what_the_app_has() {
    let brief = brief();
    for name in [
        "Plasma",
        "Kaleido [Segments 0.3, Rotate 0]",
        "Transform [zoom 0.5",
        "\"MasterSpeed\"",
        "\"Osc\":\"/fraktvlizer/master\"",
        "\"kind\":\"Shader\"",
        "\"generator\":\"Tunnel\"",
        "\"kind\":\"Colourise\"",
    ] {
        assert!(brief.contains(name), "{name} is missing from the brief");
    }
}

#[test]
fn the_briefs_example_patch_compiles() {
    engine::check_patch(&finished_patch()).unwrap();
}

/// The rig is out of the Agent's schema, so a new setup from it must leave the lights as they were.
#[test]
fn an_answer_with_a_setup_keeps_the_lights() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    setup.rig.fixtures.push(output::Fixture { id: output::fresh_id(), name: "Par 1".into(), ..output::Fixture::default() });
    let rig = setup.rig.clone();
    let mut new = Setup::default();
    new.screens[0].slices[0].name = "Left".into();
    let reply = format!("{{\"setup\": {}}}", serde_json::to_string(&new).unwrap());
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    assert_eq!((setup.screens[0].slices[0].name.as_str(), &setup.rig), ("Left", &rig));
}

/// An LFO's own wave is not in the Agent's schema: an answer's show keeps it on every value still moved by the
/// same source and shape, and drops it where the Agent changed the source.
#[test]
fn an_answer_with_a_show_keeps_the_lfos_it_cannot_see() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    let mut kick = engine::lfo::built_in().iter().find(|preset| preset.name == "Kick pump").unwrap().modulation();
    kick.random = Some(Box::new(engine::Random::fresh(engine::Shape::Sine)));
    kick.with = vec![engine::With { how: engine::How::Multiply, modulation: engine::Modulation::default() }];
    let (layer, column) = show
        .layers
        .iter()
        .enumerate()
        .find_map(|(l, layer)| layer.clips.iter().position(|c| c.as_ref().is_some_and(|c| c.params.len() > 1)).map(|c| (l, c)))
        .unwrap();
    let clip = show.layers[layer].clips[column].as_mut().unwrap();
    clip.params[0].modulation = Some(kick.clone());
    clip.params[1].modulation = Some(kick.clone());
    // the answer as the schema lets the Agent write it: no own waves, and one value moved by the bass now
    let mut answer = show.clone();
    let clip = answer.layers[layer].clips[column].as_mut().unwrap();
    let seen = engine::Modulation { lfo: None, random: None, with: Vec::new(), ..kick.clone() };
    clip.params[0].modulation = Some(seen.clone());
    clip.params[1].modulation = Some(engine::Modulation { source: engine::Source::Bass, ..seen });
    let reply = format!("{{\"show\": {}}}", serde_json::to_string(&answer).unwrap());
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    let clip = show.layers[layer].clips[column].as_ref().unwrap();
    assert_eq!(clip.params[0].modulation.as_ref(), Some(&kick));
    let changed = clip.params[1].modulation.as_ref().unwrap();
    assert_eq!((&changed.lfo, &changed.random, &changed.with), (&None, &None, &kick.with), "the second modulator stays");
    // what the brief tells it of Random and further modulators, written by hand, lands
    let mut answer = serde_json::to_value(&show).unwrap();
    answer["layers"][layer]["clips"][column]["params"][0]["modulation"] = serde_json::json!({
        "source": "Random", "amount": 0.5, "shape": "Square", "beats": 1.0,
        "random": {"kind": "Loop", "steps": 5, "lock": 1, "seed": 7},
        "with": [{"how": "Multiply", "modulation": {"source": "Bass", "amount": 0.4, "shape": "Sine", "beats": 1.0}}],
    });
    let reply = serde_json::json!({ "show": answer }).to_string();
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    let written = show.layers[layer].clips[column].as_ref().unwrap().params[0].modulation.clone().unwrap();
    let random = written.random.unwrap();
    assert_eq!((random.kind, random.steps, random.seed), (engine::random::RandomKind::Loop, 5, 7));
    assert_eq!((written.with.len(), written.with[0].modulation.source), (1, engine::Source::Bass));
}

/// Own Autopilots are not in the Agent's schema either: an answer keeps a layer's, a group's and a clip's.
#[test]
fn an_answer_with_a_show_keeps_the_own_autopilots_it_cannot_see() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    show.groups.push(engine::Group::new("Group"));
    let own = engine::OwnAutopilot { next: engine::AutoNext::Random, every: 25, seconds: false };
    let column = show.layers[0].clips.iter().position(Option::is_some).unwrap();
    show.layers[0].autopilot = Some(own);
    show.layers[0].clips[column].as_mut().unwrap().autopilot = Some(own);
    show.groups[0].autopilot = Some(own);
    let mut answer = serde_json::to_value(&show).unwrap();
    // the answer as the schema lets the Agent write it: no own Autopilots anywhere
    let reply = format!("{{\"show\": {}}}", {
        fn strip(value: &mut serde_json::Value) {
            match value {
                serde_json::Value::Object(map) => {
                    map.remove("autopilot");
                    map.values_mut().for_each(strip);
                }
                serde_json::Value::Array(list) => list.iter_mut().for_each(strip),
                _ => {}
            }
        }
        strip(&mut answer);
        answer
    });
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    assert_eq!(show.layers[0].autopilot, Some(own));
    assert_eq!(show.layers[0].clips[column].as_ref().unwrap().autopilot, Some(own));
    assert_eq!(show.groups[0].autopilot, Some(own));
}

/// A layer the Agent puts in below shifts every later layer's place: a wave stays with its own layer, and the
/// new layer's Sine LFO in the same place does not take it.
#[test]
fn an_lfo_wave_stays_with_its_layer_when_the_agent_adds_one() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    show.mend();
    let kick = engine::lfo::built_in().iter().find(|preset| preset.name == "Kick pump").unwrap().modulation();
    let (layer, column) = show
        .layers
        .iter()
        .enumerate()
        .find_map(|(l, layer)| layer.clips.iter().position(|c| c.as_ref().is_some_and(|c| !c.params.is_empty())).map(|c| (l, c)))
        .unwrap();
    show.layers[layer].clips[column].as_mut().unwrap().params[0].modulation = Some(kick.clone());
    let mut answer = show.clone();
    answer.layers[layer].clips[column].as_mut().unwrap().params[0].modulation.as_mut().unwrap().lfo = None;
    let mut added = answer.layers[layer].clone();
    (added.id, added.name) = (0, "Added".into());
    answer.layers.insert(0, added);
    let reply = format!("{{\"show\": {}}}", serde_json::to_string(&answer).unwrap());
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    let wave = |layer: usize| show.layers[layer].clips[column].as_ref().unwrap().params[0].modulation.as_ref().unwrap().lfo.clone();
    assert_eq!(wave(0), None, "the added layer's Sine took another layer's wave");
    assert_eq!(wave(layer + 1), kick.lfo, "the wave left its layer");
}

/// A display's name is kept by a new setup from the Agent while the screen stays on its display, and
/// dropped when the Agent moves it (an old name would pull it back).
#[test]
fn an_answer_with_a_setup_keeps_a_display_name_only_on_the_same_display() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    setup.screens[0].send_to(Some(1), &["Color LCD".into(), "LG".into()]);
    let mut answer = |display: Option<usize>, setup: &mut Setup| {
        let mut new = setup.clone();
        new.screens[0].display = display;
        let reply = format!("{{\"setup\": {}}}", serde_json::to_string(&new).unwrap());
        apply(printed(&reply).unwrap(), &mut show, setup, &mut mappings, &mut tempo);
    };
    answer(Some(1), &mut setup);
    assert_eq!(setup.screens[0].display_name.as_deref(), Some("LG"));
    answer(Some(0), &mut setup);
    assert_eq!(setup.screens[0].display_name, None);
}

/// V0: a Send screen's way out is not in the Agent's answers; a new setup keeps it on the screen
/// of that name, never on the one that moved into its place.
#[test]
fn an_answer_with_a_setup_keeps_a_send_screen_by_name() {
    let (mut show, mut mappings, mut tempo) = (Show::demo(), Vec::new(), Tempo::default());
    let stream = output::Screen { send: Some(output::SendTo::new("NDI", (1280, 720))), ..output::Screen::new("Stream") };
    let mut setup = Setup { screens: vec![stream, output::Screen::new("Projector")], ..Setup::default() };
    let mut answer = |screens: Vec<output::Screen>, setup: &mut Setup, show: &mut Show| {
        let new = Setup { screens, ..Setup::default() };
        let reply = format!("{{\"setup\": {}}}", serde_json::to_string(&new).unwrap());
        apply(printed(&reply).unwrap(), show, setup, &mut mappings, &mut tempo);
    };
    // the answer as the Agent writes it: no `send` (out of its schema)
    answer(vec![output::Screen::new("Stream"), output::Screen::new("Projector")], &mut setup, &mut show);
    assert_eq!(setup.screens[0].send, Some(output::SendTo::new("NDI", (1280, 720))));
    answer(vec![output::Screen::new("Projector")], &mut setup, &mut show);
    assert_eq!(setup.screens[0].send, None, "the projector stays a window");
}

#[test]
fn a_reply_is_read_from_what_the_program_prints_and_applied_in_parts() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    setup.test_pattern = true;
    let line = apply(
        printed("{\"say\": \"Faster.\", \"bpm\": 999, \"playing\": [2, null, 7, 99], \"blackout\": true}").unwrap(),
        &mut show,
        &mut setup,
        &mut mappings,
        &mut tempo,
    );
    // a column without a clip (7 on layer 3, 99 on layer 4) cannot play; the BPM stays in range
    assert_eq!((line.as_str(), tempo.bpm, show.master.blackout), ("Faster.", 400.0, true));
    assert_eq!(show.layers.iter().map(|layer| layer.playing).collect::<Vec<_>>(), [Some(2), None, None, None]);
    assert_eq!((show.width, setup.clone()), (1920, Setup { test_pattern: true, ..Setup::default() }));

    // a new show keeps what was playing and the blackout, neither of which its JSON carries
    let mut new = Show::demo();
    (new.layers[0].playing, new.layers[0].name) = (None, "Floor".into());
    new.layers[1].clips[5] = Some(Clip::new("Bars"));
    let reply = format!(
        "{{\"show\": {}, \"mappings\": [{{\"source\": {{\"Key\": \"B\"}}, \"target\": \"Blackout\"}}], \"identify\": true}}",
        serde_json::to_string(&new).unwrap()
    );
    let line = apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    assert_eq!(
        (line.as_str(), show.layers[0].name.as_str(), show.layers[0].playing, show.master.blackout),
        ("Done.", "Floor", Some(2), true)
    );
    assert_eq!((mappings.iter().filter(|m| m.builtin.is_none()).count(), setup.identify, setup.test_pattern), (1, true, true));
    assert_eq!(mappings.len(), crate::controls::defaults().len() + 1, "the built-in rows are kept");

    // what would break the app is refused and said, the rest of the reply still applies
    let mut broken = show.clone();
    broken.width = 0;
    let reply = Reply {
        say: "Resized.".into(),
        show: Some(broken),
        setup: Some(Setup { screens: Vec::new(), ..Setup::default() }),
        blackout: Some(false),
        ..Reply::default()
    };
    let line = apply(reply, &mut show, &mut setup, &mut mappings, &mut tempo);
    assert!(line.starts_with("Resized.\nKept the show as it was") && line.contains("Kept the output setup as it was"), "{line}");
    assert_eq!((show.width, setup.screens.len(), show.master.blackout), (1920, 1, false));

    // a shader node that does not compile is reported, with its ports made to fit its code
    let mut patch = Patch::starter();
    let shader = patch.add(SHADER, [0.0; 2]);
    patch.connect(shader, 1, 0);
    patch.nodes[2].code = "uniform a: f32 = 0.5;\nuniform b: f32 = 0.5;\nfn node(uv: vec2f) -> vec3f { return nothing; }".into();
    patch.nodes[2].ports.clear();
    let mut with_patch = show.clone();
    with_patch.layers[2].clips[6] = Some(Clip { patch: Some(patch), ..Clip::new("Patch") });
    let line = apply(Reply { show: Some(with_patch), ..Reply::default() }, &mut show, &mut setup, &mut mappings, &mut tempo);
    assert!(line.starts_with("The patch on Tunnels, column 7, does not compile"), "{line}");
    assert_eq!(show.layers[2].clips[6].as_ref().unwrap().patch.as_ref().unwrap().nodes[2].ports.len(), 2);

    let refused = parse::<Reply>("{\"result\": \"I cannot do that\"}").err().unwrap();
    assert!(refused.ends_with("I cannot do that") && printed("{\"show\": {\"width\": \"wide\"}}").is_err(), "{refused}");
}

/// An answer adding a 3D source as the brief says (no id, its clip naming it by name with
/// object 0) is read, mended and applied: the source gets an id and the clip plays it.
#[test]
fn an_answer_adds_a_3d_source() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    let mut new = show.clone();
    let mut ball = engine::Object::shape("Sphere");
    (ball.id, ball.name) = (0, "Disco ball".into());
    ball.children = vec![engine::Child { id: 0, ..engine::Child::new("Spin").unwrap() }];
    new.objects.push(ball);
    new.layers[1].clips[5] = Some(Clip { object: Some(0), ..Clip::new("Disco ball") });
    // the answer as the JSON the agent writes, read the way the app reads it
    let reply: Reply = serde_json::from_value(serde_json::json!({ "show": new, "say": "Added a disco ball" })).unwrap();
    apply(reply, &mut show, &mut setup, &mut mappings, &mut tempo);
    let id = show.objects[0].id;
    assert!(id != 0 && show.objects[0].children[0].id != 0);
    assert_eq!(show.layers[1].clips[5].as_ref().unwrap().object, Some(id), "the clip found its source by name");
}

#[test]
fn the_picture_goes_in_as_base64() {
    assert_eq!([base64(b"Man"), base64(b"Ma"), base64(b"M"), base64(b"")], ["TWFu", "TWE=", "TQ==", ""]);
    let message = input("hello", &[("Column 1".into(), b"png".to_vec())]);
    assert!(message.ends_with('\n') && message.contains("\"data\":\"cG5n\"") && message.contains("\"text\":\"hello\""));
    assert!(message.find("Column 1") < message.find("cG5n"), "each picture after the line saying what it is");
}

#[test]
fn changes_say_what_an_answer_does_and_restore_puts_it_back() {
    let before = Snapshot { show: Show::demo(), setup: Setup::default(), mappings: Vec::new(), bpm: 120.0 };
    let mut show = before.show.clone();
    show.layers[0].clips[7] = Some(Clip { name: Some("Red tunnel".into()), ..Clip::new("Tunnel") });
    show.layers[0].effects.push(engine::Effect::new("Invert").unwrap());
    let reply = Reply { show: Some(show), playing: Some(vec![Some(7)]), bpm: Some(128.0), ..Reply::default() };
    let (after, _) = before.with(&[reply]);
    let name = &before.show.layers[0].name;
    assert_eq!(
        changes(&before, &after),
        [
            ("BPM".to_string(), "120 → 128".to_string()),
            (name.clone(), "effects Invert, 1 new clip, plays column 8 (Red tunnel)".to_string())
        ]
    );
    let proposed = proposed_clips(&before.show, &after.show);
    assert_eq!(proposed.iter().map(|(label, _)| label.as_str()).collect::<Vec<_>>(), [format!("{name} › 8")]);
    // Keep takes only what the answer changed: an opacity edited and a column fired meanwhile stay
    let mut now = before.clone();
    (now.show.layers[1].opacity.value, now.show.layers[2].playing) = (0.25, Some(1));
    let (kept, lost) = merge(&before, &after, &now);
    assert!(!lost && kept.bpm == 128.0 && kept.show.layers[0].clips[7] == after.show.layers[0].clips[7]);
    assert_eq!((kept.show.layers[0].playing, kept.show.layers[1].opacity.value, kept.show.layers[2].playing), (Some(7), 0.25, Some(1)));
    // Undo takes back only what Keep did, and keeps an edit made after it
    let mut later = kept.clone();
    later.show.layers[3].name = "Renamed".into();
    let (back, _) = merge(&kept, &now, &later);
    assert_eq!((back.bpm, back.show.layers[0].clips[7].is_none(), back.show.layers[3].name.as_str()), (120.0, true, "Renamed"));
    assert_eq!(back.show.layers[0].effects, before.show.layers[0].effects);
    // a layer added while waiting: slots cannot be matched, the answer wins and says so
    let mut grown = now.clone();
    grown.show.layers.push(engine::Layer::new("New", 8));
    assert!(merge(&before, &after, &grown).1);
}

/// An answer with a number past an f32's range gets the largest f32, not infinity, which would
/// make the show unsaveable (serde writes it as null).
#[test]
fn an_answer_with_a_huge_number_keeps_the_show_saveable() {
    let mut show = serde_json::to_value(Show::new()).unwrap();
    show["master"]["speed"] = serde_json::json!(1e39);
    let reply = printed(&format!("{{\"show\": {show}, \"say\": \"\", \"suggestions\": []}}")).unwrap();
    assert_eq!(reply.show.unwrap().master.speed, f32::MAX);
}

/// An answer replaces all mappings, so one of a modulator's knob must come back as it went out.
#[test]
fn an_answer_with_mappings_keeps_a_modulators_knob() {
    let knob = Target::LayerOpacity(1).knob(1, crate::controls::Dial::Lock).unwrap();
    let mappings = vec![Mapping::new(Some(Input::Key("Q".into())), knob)];
    let sent = serde_json::to_string(&mappings).unwrap();
    let reply = printed(&format!("{{\"mappings\": {sent}, \"say\": \"\", \"suggestions\": []}}")).unwrap();
    assert_eq!(reply.mappings.unwrap(), mappings);
    assert!(schema().contains("\"Knob\""), "the schema lets it through");
}

/// What the program prints with `--output-format json`, around a reply.
fn printed(reply: &str) -> Result<Reply, String> {
    parse::<Reply>(&format!("{{\"type\": \"result\", \"result\": \"\", \"structured_output\": {reply}}}"))
}

#[test]
fn the_schema_holds_the_reply_to_what_the_app_reads() {
    let schema = schema();
    for name in ["\"say\"", "\"show\"", "\"MasterSpeed\"", "\"Osc\"", "\"corners\"", "\"modulation\""] {
        assert!(schema.contains(name), "{name} is missing from the schema");
    }
}

/// The real thing, against the Claude Code program and the person's login: `cargo test -p fraktvlizer -- --ignored --nocapture`.
#[test]
#[ignore = "calls Claude through the `claude` program"]
fn claude_operates_the_demo_show() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    show.mend();
    // a deck not shown goes out without its clips: every answer must leave it as it was
    let late: Vec<Vec<Option<Clip>>> = show.layers.iter().map(|layer| layer.clips.clone()).collect();
    show.decks = vec![
        engine::Deck { name: "Early".into(), clips: Vec::new(), autopilot: Vec::new() },
        engine::Deck { name: "Late".into(), clips: late.clone(), autopilot: Vec::new() },
    ];
    let mut log = Vec::new();
    for asked in [
        "set the tempo to 140, play column 2 on every layer and put a kaleido on the top layer that turns once every 8 beats",
        "add a new clip in the first free slot of the bottom layer: a \
            tunnel of neon triangles flying towards me that pulses with \
            the bass, and play it",
        "map the space bar to blackout and split the output into two screens, left half and right half of the picture",
    ] {
        let state = Snapshot { show: show.clone(), setup: setup.clone(), mappings: mappings.clone(), bpm: tempo.bpm };
        let report: Report = Arc::new(|message| {
            if let Message::Status(status) = message {
                eprintln!("  … {status}");
            }
        });
        let reply = ask(&request(&state, &log, asked), &[], "sonnet", report, &Stop::default()).unwrap();
        assert!(!reply.suggestions.is_empty(), "suggestions come with every answer");
        let line = apply(reply, &mut show, &mut setup, &mut mappings, &mut tempo);
        eprintln!("> {asked}\n{line}\n");
        assert!(!line.contains("does not compile") && !line.contains("Kept the"), "{line}");
        log.extend([(true, asked.to_string()), (false, line)]);
    }
    assert_eq!(tempo.bpm, 140.0);
    let top = show.layers.last().unwrap();
    assert!(top.effects.iter().any(|effect| effect.kind == "Kaleido" && effect.params.iter().any(|param| param.modulation.is_some())));
    let base = &show.layers[0];
    // a built-in tunnel generator or a shader node: both are right since the tunnel generators (2026-11-13)
    base.playing.and_then(|column| base.clips[column].as_ref()).expect("the new clip plays");
    let own: Vec<&Mapping> = mappings.iter().filter(|m| m.builtin.is_none()).collect();
    assert_eq!((own.len(), setup.screens.len()), (1, 2));
    assert_eq!(own[0], &Mapping::new(Some(Input::Key("Space".into())), Target::Blackout));
    assert_eq!((show.deck, &show.decks[1].clips), (0, &late), "the deck not shown is as it was");
    eprintln!("{}", serde_json::to_string(&setup).unwrap());
}

/// Columns with a new or changed clip are the ones the look check renders, and each renders to a
/// picture that is not black.
#[test]
fn the_look_check_renders_the_changed_columns() {
    let before = Show::demo();
    let mut after = before.clone();
    after.layers[0].clips[7] = Some(Clip::new("Rings"));
    after.layers[2].clips[6] = Some(Clip::new("Bars"));
    assert_eq!(changed_columns(&before, &after), [6, 7]);
    let gpu = output::open_gpu(None);
    let looks = render_looks(&gpu.device, &gpu.queue, &after, 120.0, &[7]);
    let [(label, png)] = looks.as_slice() else { panic!("one picture") };
    assert!(label.starts_with("Column 8: Rings on "), "{label}");
    let picture = image::load_from_memory(png).unwrap().to_rgba8();
    assert_eq!(picture.width(), LOOK_WIDTH);
    assert!(picture.pixels().any(|pixel| pixel[0] > 64), "the rings are drawn");
}

/// The look check against Claude: a look is asked for, rendered and checked; the pictures go to
/// `FRAKTVLIZER_SHOT` (a folder) when set. `cargo test --release -p fraktvlizer look_check -- --ignored --nocapture`.
#[test]
#[ignore = "calls Claude through the `claude` program"]
fn claude_checks_its_looks() {
    let asked = "build a look for a dark techno drop in the first empty column";
    let before = Snapshot { show: Show::demo(), setup: Setup::default(), mappings: Vec::new(), bpm: 132.0 };
    let report: Report = Arc::new(|message| {
        if let Message::Status(status) = message {
            eprintln!("  … {status}");
        }
    });
    let reply = ask(&request(&before, &[], asked), &[], "sonnet", report.clone(), &Stop::default()).unwrap();
    eprintln!("> {asked}\n{}\n  suggestions: {:?}", reply.say, reply.suggestions);
    let (made, said) = before.with(std::slice::from_ref(&reply));
    let columns = changed_columns(&before.show, &made.show);
    assert!(!columns.is_empty(), "a look was made");
    let gpu = output::open_gpu(None);
    let save = |looks: &[(String, Vec<u8>)], round: &str| {
        let Ok(folder) = std::env::var("FRAKTVLIZER_SHOT") else { return };
        for (index, (label, png)) in looks.iter().enumerate() {
            eprintln!("  {round} {index}: {label}");
            std::fs::write(format!("{folder}/{round}-{index}.png"), png).unwrap();
        }
    };
    let looks = render_looks(&gpu.device, &gpu.queue, &made.show, made.bpm, &columns);
    save(&looks, "first");
    let log = [(true, asked.to_string()), (false, said.clone())];
    let check = format!("LOOK CHECK of your answer \"{said}\". {LOOK_CHECK}");
    let checked = ask(&request(&made, &log, &check), &looks, "sonnet", report, &Stop::default()).unwrap();
    eprintln!("> look check\n{}\n  changed: {}\n  suggestions: {:?}", checked.say, !checked.changes_nothing(), checked.suggestions);
    let (fixed, _) = made.with(&[checked]);
    save(&render_looks(&gpu.device, &gpu.queue, &fixed.show, fixed.bpm, &columns), "checked");
}

/// The decks not shown go out without their clips and come back with them, on their own layers when the answer
/// adds one below.
#[test]
fn the_decks_not_shown_are_kept_out_of_the_request_and_kept() {
    let (mut show, mut setup, mut mappings, mut tempo) = (Show::demo(), Setup::default(), Vec::new(), Tempo::default());
    show.mend();
    let mut late: Vec<Vec<Option<Clip>>> = show.layers.iter().map(|layer| layer.clips.clone()).collect();
    for clip in late.iter_mut().flatten().flatten() {
        clip.name = Some("Late clip".into());
    }
    show.decks = vec![
        engine::Deck { name: "Early".into(), clips: Vec::new(), autopilot: Vec::new() },
        engine::Deck { name: "Late".into(), clips: late.clone(), autopilot: Vec::new() },
    ];
    let sent = request(&Snapshot { show: show.clone(), setup: setup.clone(), mappings: Vec::new(), bpm: 120.0 }, &[], "add a layer");
    assert!(!sent.contains("Late clip"), "a deck not shown went out with its clips");
    let state: serde_json::Value = serde_json::from_str(sent.lines().nth(1).unwrap()).unwrap();
    let mut answer: Show = serde_json::from_value(state["show"].clone()).unwrap();
    let mut added = engine::Layer::new("Added", answer.layers[0].clips.len());
    added.id = 0;
    answer.layers.insert(0, added);
    let reply = format!("{{\"show\": {}}}", serde_json::to_string(&answer).unwrap());
    apply(printed(&reply).unwrap(), &mut show, &mut setup, &mut mappings, &mut tempo);
    assert_eq!(show.decks[1].clips[1..], late[..], "the deck's clips came back on their own layers");
    assert!(show.decks[1].clips[0].iter().all(Option::is_none), "the added layer has nothing in the other deck");
}

/// What one request sends, part by part: `cargo test -p fraktvlizer what_a_request_sends -- --ignored --nocapture`.
#[test]
#[ignore = "prints sizes"]
fn what_a_request_sends() {
    let schema = schema();
    let state = Snapshot { show: Show::demo(), setup: Setup::default(), mappings: Vec::new(), bpm: 132.0 };
    let request = request(&state, &[], "make it darker");
    let (brief, bare) = (brief(), bare(&schema));
    eprintln!(
        "brief {}, full schema {}, bare schema {} ({} quoted), demo request {}",
        brief.len(),
        schema.len(),
        bare.len(),
        quoted_len(&bare),
        request.len()
    );
    // the tables' lines: their parameters and defaults, and their look texts
    let table = |name: &str, rows: Vec<(&[(&str, f32)], &str)>| {
        let params: usize =
            rows.iter().flat_map(|(params, _)| params.iter()).map(|(name, default)| format!("{name} {default}, ").len()).sum();
        let looks: usize = rows.iter().map(|(_, look)| look.len()).sum();
        eprintln!("  {name}: {} rows, parameters {params}, looks {looks}", rows.len());
    };
    table("generators", GENERATORS.iter().map(|def| (def.params, def.look)).collect());
    table("effects", EFFECTS.iter().map(|def| (def.params, def.look)).collect());
    table("3D presets", engine::presets().map(|def| (def.params, def.look)).collect());
    let value: serde_json::Value = serde_json::from_str(&schema).unwrap();
    let mut definitions: Vec<(String, usize)> =
        value["definitions"].as_object().unwrap().iter().map(|(name, def)| (name.clone(), def.to_string().len())).collect();
    definitions.sort_by_key(|(_, len)| std::cmp::Reverse(*len));
    eprintln!("  biggest schema definitions {:?}", &definitions[..8]);
}
