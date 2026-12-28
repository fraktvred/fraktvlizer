use super::*;
use crate::style;
use engine::{Effect, Source};
use params::set_source;

#[test]
fn a_glide_starts_at_full_speed_and_fades() {
    let wheel = |source| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 10.0),
        phase: egui::TouchPhase::Move,
        source,
        modifiers: Default::default(),
    };
    let dy = |glide: &mut Option<f64>, time: f64, source| {
        let mut input = egui::RawInput { time: Some(time), events: vec![wheel(source)], ..Default::default() };
        damp_glide(glide, &mut input);
        let egui::Event::MouseWheel { delta, .. } = input.events[0] else { unreachable!() };
        delta.y
    };
    let mut glide = None;
    assert_eq!(dy(&mut glide, 1.0, egui::MouseWheelSource::Trackpad), 10.0);
    assert_eq!(dy(&mut glide, 1.1, egui::MouseWheelSource::Momentum), 10.0);
    assert!(dy(&mut glide, 1.4, egui::MouseWheelSource::Momentum) < 1.0);
    // fingers back on: the next glide starts at full speed again
    assert_eq!(dy(&mut glide, 2.0, egui::MouseWheelSource::Trackpad), 10.0);
    assert_eq!(dy(&mut glide, 2.1, egui::MouseWheelSource::Momentum), 10.0);
}

fn app(workspace: Workspace, picked: Picked) -> App {
    let mut app = test_app(workspace);
    (app.out.picked, app.patch_at, app.out.screen) = (picked, (3, 7), 1);
    app
}

/// Every workspace lays out wide and narrow: Perform with effects, a modulated parameter and a
/// patch's exposed parameter in the inspector, Patch with a shader node picked and with a patch
/// that does not compile, Output with a warped mesh slice or a mask picked. Drawing alone never
/// edits the show or the setup.
#[test]
fn the_view_draws_headless_without_editing_the_show() {
    let mut show = Show::demo();
    show.layers[1].effects.push(Effect::new("Strobe").unwrap());
    let clip = show.layers[1].clips[0].as_mut().unwrap();
    clip.effects.push(Effect::new("Hue").unwrap());
    set_source(&mut clip.effects[0].params[0], Some(Source::Lfo));
    show.layers[1].playing = Some(0);
    // a patch with a shader node (node 3) wired in and one parameter exposed, playing on the top layer
    let mut patch = Patch::starter();
    let shader = patch.add(engine::SHADER, [200.0, 200.0]);
    patch.connect(2, shader, 0);
    patch.connect(shader, 1, 0);
    patch.nodes[2].ports[0].exposed = true;
    show.layers[3].clips[7] = Some(Clip { patch: Some(patch), ..Clip::new("Patch") });
    show.layers[3].playing = Some(7);
    let mut setup = Setup::default();
    setup.screens.push(output::Screen { masks: vec![output::Mask::default()], ..output::Screen::new("Projector") });
    let slice = &mut setup.screens[1].slices[0];
    slice.mesh.resize(3, 2);
    (slice.corners[1], slice.blend[2]) = ([0.9, 0.1], 0.2);
    // shapes: an ellipse, a polygon with a curved point, a curved mask
    setup.screens[1].slices.push(output::Slice { shape: output::Shape::Ellipse, ..Default::default() });
    setup.screens[1].slices.push(output::Slice {
        shape: output::Shape::Polygon { points: vec![[0.0, 0.0], [1.0, 0.2], [0.6, 1.0], [0.1, 0.8]], curved: vec![2] },
        ..Default::default()
    });
    setup.screens[1].masks[0].curved = vec![1];
    // the top bar's live-state chips show
    (show.master.blackout, setup.test_pattern, setup.identify) = (true, true, true);
    // show structure: a group, a folded group, an effect clip, composition effects, two decks
    show.groups = vec![engine::Group::new("Visuals"), engine::Group { folded: true, ..engine::Group::new("Folded") }];
    (show.layers[0].group, show.layers[1].group, show.layers[2].group) = (Some(1), Some(0), Some(0));
    show.layers[2].clips[6] = Clip::effect("Invert");
    show.effects.push(Effect::new("Hue").unwrap());
    // a 3D source a clip plays (the 3D tab picks the first)
    show.objects = vec![engine::Object::text("Fraktvred"), engine::Object::shape("Torus"), engine::Object::svg("/missing/logo.svg")];
    show.layers[0].clips[5] = Some(Clip::of_object(&show.objects[0]));
    show.decks = vec![
        engine::Deck { name: "Warmup".into(), clips: Vec::new(), autopilot: Vec::new() },
        engine::Deck { name: "Peak".into(), clips: vec![vec![None; 8]; 4], autopilot: Vec::new() },
    ];
    // transitions: a layer's own, a side, a clip's own and one running (its progress bar shows)
    show.layers[3].transition = engine::Transition { kind: engine::TransitionKind::Fade, ..Default::default() };
    (show.layers[1].side, show.layers[3].side) = (Some(engine::Side::A), Some(engine::Side::B));
    show.layers[3].clips[7].as_mut().unwrap().transition =
        Some(engine::Transition { kind: engine::TransitionKind::Liquid, length: 0.5, beats: false });
    // a video clip with its transport, its length known, playing on the picked layer (1)
    show.layers[1].clips[6] = Some(Clip {
        transport: engine::Transport { bars: Some(4.0), cues: [Some(1.0), None, None, None], ..Default::default() },
        ..Clip::video(std::path::Path::new("/media/loop.mov"))
    });
    show.layers[1].playing = Some(6);
    // a text clip playing on layer 2
    show.layers[2].clips[5] = Some(Clip::text());
    show.layers[2].playing = Some(5);
    // a shape effect clip playing, and a slice showing one layer alone
    show.layers[1].clips[7] = Some(Clip::shape_effect(engine::ShapeKind::Chase));
    setup.screens[1].slices[0].source = output::SliceSource::Layer(1);
    // patch snapshots, the blend shown in Perform
    let snapped = show.layers[3].clips[7].as_mut().unwrap().patch.as_mut().unwrap();
    snapped.store(false);
    snapped.store(true);
    snapped.snapshots.as_mut().unwrap().blend.exposed = true;
    show.layers[3].fade = Some(engine::Fade::new(None, show.layers[3].transition, &engine::Signals { beat: 1e6, ..Default::default() }));
    let before = (show.clone(), setup.clone());
    let context = egui::Context::default();
    style::theme(&context);
    use view::Inspect;
    for (workspace, picked, selected, inspect) in [
        (Workspace::Perform, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::Perform, Picked::Slice(0), 3, Inspect::Layer),
        (Workspace::Patch, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::ThreeD, Picked::Slice(0), 1, Inspect::Layer),
        // the second 3D row lays its Jam out in place of the view and the drawer
        (Workspace::ThreeD, Picked::Slice(0), 2, Inspect::Layer),
        (Workspace::Output, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::Output, Picked::Mask(0), 1, Inspect::Layer),
        (Workspace::Lights, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::Capture, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::Control, Picked::Slice(0), 1, Inspect::Layer),
        (Workspace::Perform, Picked::Slice(0), 2, Inspect::Group(0)),
        (Workspace::Perform, Picked::Slice(0), 1, Inspect::Composition),
        (Workspace::Perform, Picked::Slice(0), 2, Inspect::Layer),
    ] {
        let mut app = app(workspace, picked);
        app.inspect = inspect;
        app.mappings = controls::Target::all(&show).into_iter().map(|target| Mapping::new(Some(Input::Key("A".into())), target)).collect();
        app.mappings.push(Mapping::new(None, controls::Target::Clip { layer: 9, column: 9 })); // not in the show
        app.learning = Some(0);
        app.durations.lock().unwrap().insert("/media/loop.mov".into(), Some(12.0));
        (app.selected, app.node) = (selected, Some(3));
        // the last Perform row lays Jam out in the deck's place
        app.jam.on = selected == 2 && inspect == Inspect::Layer && workspace == Workspace::Perform;
        app.three.jam.on = selected == 2 && workspace == Workspace::ThreeD;
        (app.agent.open, app.agent.log) = (true, vec![(true, "Make it red".into()), (false, "Done.".into())]);
        for width in [1440.0, 720.0, 1440.0, 720.0] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0))),
                ..Default::default()
            };
            let mut drawn = context.run_ui(input, |ui| app.draw(ui, &mut show, &mut setup));
            assert!(!drawn.shapes.is_empty());
            drawn.textures_delta.clear(); // the font atlas, which only a real renderer would upload
            // the patch view asks for its nodes' pictures each frame, which is not an edit
            if workspace == Workspace::Patch {
                assert!(!app.wanted.borrow().nodes.is_empty(), "nodes in view ask for pictures");
            }
            if app.jam.on {
                assert_eq!(app.wanted.borrow().clips.len(), 8, "Jam's tiles ask for their pictures");
            }
            if app.three.jam.on {
                let wanted = app.wanted.borrow();
                assert!(wanted.view.is_none(), "Jam shows no view");
                let numbers: Vec<usize> = wanted
                    .clips
                    .iter()
                    .map(|(number, _)| *number)
                    .filter(|number| (three::ALONE + 1..=three::ALONE + 9).contains(number))
                    .collect();
                assert_eq!(numbers.len(), 9, "3D Jam's eight tiles and the source ask for their pictures");
            } else if workspace == Workspace::ThreeD {
                let wanted = app.wanted.borrow();
                assert!(
                    wanted.view.is_some() && wanted.clips.iter().any(|(number, _)| *number > three::ALONE) && wanted.objects.len() > 1,
                    "the view and the drawer's tiles ask for their pictures"
                );
            }
            *app.wanted.borrow_mut() = Default::default();
        }
    }
    assert_eq!((show.clone(), setup.clone()), before);

    // a patch that does not compile is reported, and a patch workspace without any patch still draws
    let mut app = app(Workspace::Patch, Picked::Slice(0));
    show.layers[3].clips[7].as_mut().unwrap().patch.as_mut().unwrap().nodes[2].code =
        "fn node(uv: vec2f) -> vec3f { return nothing; }".into();
    let mut empty = Show::demo();
    for layer in &mut empty.layers {
        layer.clips.fill(None);
    }
    for show in [&mut show, &mut empty] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            ..Default::default()
        };
        context.run_ui(input, |ui| app.draw(ui, show, &mut setup)).textures_delta.clear();
    }
    assert!(app.checked.is_some_and(|(_, result)| result.is_err()));
}

/// Learn takes the next input as a mapping's source; after that the input drives the target.
#[test]
fn mappings_learn_a_source_and_drive_their_targets() {
    use controls::Target;
    let mut show = Show::demo();
    show.layers[1].effects.push(Effect::new("Kaleido").unwrap());
    show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap().nodes[1].kind = "Invert".into(); // a node with a parameter
    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
    patch.nodes[1].sync();
    patch.nodes[1].ports[0].exposed = true;
    let mut app = app(Workspace::Control, Picked::Slice(0));
    app.prefs.pickup = false; // knobs jump here; Pick up has its own test
    let event = |source: &Input, value| Event::new(source.clone(), value);
    let (knob, pad, key) = (Input::Cc { channel: 1, number: 20 }, Input::Note { channel: 1, number: 36 }, Input::Key("Space".into()));

    let targets = Target::all(&show);
    assert!(
        targets.contains(&Target::PatchParam { layer: 0, column: 4, index: 0 })
            && targets.contains(&Target::LayerEffect { layer: 1, effect: 0, param: 1 })
    );
    assert_eq!(Target::LayerEffect { layer: 1, effect: 0, param: 1 }.label(&show), "Textures › Kaleido › Rotate");
    assert_eq!(Target::PatchParam { layer: 0, column: 4, index: 0 }.label(&show), "Base › column 5 › Invert: Amount");

    app.mappings = vec![
        Mapping::new(None, Target::LayerEffect { layer: 1, effect: 0, param: 1 }),
        Mapping::new(Some(knob.clone()), Target::MasterSpeed),
        Mapping::new(Some(knob.clone()), Target::PatchParam { layer: 0, column: 4, index: 0 }),
        Mapping::new(Some(pad.clone()), Target::Column(1)),
        Mapping::new(Some(pad.clone()), Target::Tap),
        Mapping::new(Some(key.clone()), Target::Blackout),
        Mapping::new(Some(key.clone()), Target::Clip { layer: 9, column: 9 }), // not in the show: ignored
    ];
    app.learning = Some(0);
    app.control(event(&knob, 0.0), &mut show); // a release is not learned, and is applied as usual
    assert_eq!((app.learning, show.master.speed), (Some(0), 0.0));
    app.control(event(&knob, 0.25), &mut show); // taken by two other rows: Learn asks, nothing is applied
    assert_eq!((app.conflict.clone().map(|c| c.row), app.mappings[0].source.clone(), show.master.speed), (Some(0), None, 0.0));
    app.resolve(Some(false)); // Use both
    assert_eq!((app.learning, app.mappings[0].source.clone(), app.conflict.clone()), (None, Some(knob.clone()), None));
    app.control(event(&knob, 0.75), &mut show); // one input, three targets
    assert_eq!((show.layers[1].effects[0].params[1].value, show.master.speed), (0.75, 1.5));
    assert_eq!(show.layers[0].clips[4].as_ref().unwrap().patch.as_ref().unwrap().nodes[1].ports[0].param.value, 0.75);

    app.control(event(&pad, 1.0), &mut show);
    assert_eq!(show.layers.iter().map(|layer| layer.playing).collect::<Vec<_>>(), vec![Some(1), Some(1), Some(1), Some(1)]);
    app.control(event(&pad, 0.0), &mut show); // letting go does nothing
    assert_eq!(show.layers[0].playing, Some(1));
    app.control(event(&key, 1.0), &mut show);
    assert!(show.master.blackout);
    app.control(event(&key, 0.0), &mut show); // blackout lasts while the key is held
    assert!(!show.master.blackout);
    assert_eq!(app.last_input, Some(event(&key, 0.0)));

    let path = std::env::temp_dir().join(format!("fraktvlizer-mappings-round-trip-{}.json", std::process::id()));
    controls::save(&app.mappings, app.dmx_in, &path).unwrap();
    assert_eq!(
        controls::read(&path).unwrap().mappings,
        controls::with_builtins(app.mappings.clone()),
        "saved and read back, the built-ins added at their defaults"
    );
}

/// A Learned mapping reaches its file by itself, without Save, so a restart keeps it; never
/// while the file it would land in is not the one the rows came from.
#[test]
fn mappings_are_written_when_they_change() {
    let mut app = app(Workspace::Control, Picked::Slice(0));
    let path = std::env::temp_dir().join(format!("fraktvlizer-mappings-kept-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    app.mappings_path = path.clone();
    app.keep_mappings();
    app.writer.flush();
    assert!(!path.exists(), "an app with no file of its own writes nothing");

    app.mappings_written = Some((app.mappings.clone(), app.dmx_in));
    app.keep_mappings();
    app.writer.flush();
    assert!(!path.exists(), "nothing changed, nothing written");

    app.mappings.push(Mapping::new(Some(control::Source::Cc { channel: 1, number: 7 }), controls::Target::MasterOpacity));
    app.keep_mappings();
    app.writer.flush();
    let learned = app.mappings.last().cloned();
    assert!(controls::read(&path).unwrap().mappings.iter().any(|row| Some(row) == learned.as_ref()));
    assert_eq!(app.prefs.last_mappings.as_ref(), Some(&path), "the next start opens this file");
    let _ = std::fs::remove_file(&path);
}

/// Every Jam control is a target: the switch, the three sliders (Light's middle is 0), the locks
/// (one part stays free) and the buttons, each acting once per press.
#[test]
fn jam_controls_follow_inputs() {
    use controls::{JamControl, Target};
    let mut show = Show::demo();
    let mut app = app(Workspace::Perform, Picked::Slice(0));
    let targets = Target::all(&show);
    assert!(JamControl::all().into_iter().all(|control| targets.contains(&Target::Jam(control))));
    assert_eq!(Target::Jam(JamControl::Lock(1)).label(&show), "Jam › lock effects");
    let knob = |number| Input::Cc { channel: 1, number };
    let pad = |number| Input::Note { channel: 1, number };
    app.mappings = vec![
        Mapping::new(Some(pad(36)), Target::Jam(JamControl::Toggle)),
        Mapping::new(Some(knob(20)), Target::Jam(JamControl::Heat)),
        Mapping::new(Some(knob(21)), Target::Jam(JamControl::Colour)),
        Mapping::new(Some(knob(22)), Target::Jam(JamControl::Light)),
        Mapping::new(Some(pad(37)), Target::Jam(JamControl::Reroll)),
    ];
    app.mappings.extend((0..4).map(|kind| Mapping::new(Some(pad(40 + kind as u8)), Target::Jam(JamControl::Lock(kind)))));
    let press = |app: &mut App, show: &mut Show, input: Input| {
        app.control(Event::new(input.clone(), 1.0), show);
        app.control(Event::new(input, 0.0), show);
    };
    press(&mut app, &mut show, pad(36));
    assert!(app.jam.on);
    app.control(Event::new(pad(36), 1.0), &mut show);
    app.control(Event::new(pad(36), 0.9), &mut show); // still held: one press, one toggle
    assert!(!app.jam.on);
    for (number, value) in [(20, 0.8), (21, 0.25), (22, 0.5)] {
        app.control(Event::new(knob(number), value), &mut show);
    }
    assert_eq!((app.jam.heat, app.jam.colour, app.jam.light), (0.8, -0.5, 0.0));
    app.control(Event::new(knob(22), 0.0), &mut show);
    assert_eq!(app.jam.light, -1.0);
    let seed = app.jam.seed;
    press(&mut app, &mut show, pad(37));
    assert_eq!(app.jam.seed, seed, "Reroll waits for Jam to be on");
    app.jam.on = true;
    press(&mut app, &mut show, pad(37));
    assert_eq!(app.jam.seed, seed + 1);
    for kind in 0..4 {
        press(&mut app, &mut show, pad(40 + kind));
    }
    assert_eq!(app.jam.locks, [true, true, true, false], "the last part stays free");
    press(&mut app, &mut show, pad(40));
    assert_eq!(app.jam.locks, [false, true, true, false]);
}

#[test]
fn bypass_solo_deck_and_gain_follow_inputs() {
    use controls::Target;
    let mut show = Show::demo();
    crate::structure::add_deck(&mut show);
    crate::structure::switch_deck(&mut show, 0);
    let mut app = app(Workspace::Perform, Picked::Slice(0));
    let pad = Input::Note { channel: 1, number: 36 };
    let knob = Input::Cc { channel: 1, number: 20 };
    let targets = Target::all(&show);
    assert!([Target::Bypass(1), Target::Solo(1), Target::Deck(1), Target::AudioGain].iter().all(|t| targets.contains(t)));
    app.mappings = vec![
        Mapping::new(Some(pad.clone()), Target::Bypass(1)),
        Mapping::new(Some(pad.clone()), Target::Solo(2)),
        Mapping::new(Some(pad.clone()), Target::Deck(1)),
        Mapping::new(Some(knob.clone()), Target::AudioGain),
    ];
    app.control(Event::new(pad.clone(), 1.0), &mut show);
    assert_eq!((show.layers[1].bypass, show.layers[2].solo, show.deck), (true, true, 1));
    app.control(Event::new(pad.clone(), 0.0), &mut show); // a release toggles nothing
    assert_eq!((show.layers[1].bypass, show.layers[2].solo), (true, true));
    // a fader moving above half is one press, not one per value
    app.mappings.push(Mapping::new(Some(knob.clone()), Target::Bypass(0)));
    for value in [0.4, 0.6, 0.7, 0.8] {
        app.control(Event::new(knob.clone(), value), &mut show);
    }
    assert!(show.layers[0].bypass);
    app.mappings.pop();
    app.control(Event::new(knob.clone(), 0.5), &mut show);
    assert_eq!(app.levels.gain(), controls::MAX_GAIN / 2.0);
    // Release runs over its whole range
    assert!(targets.contains(&Target::AudioRelease));
    app.mappings = vec![Mapping::new(Some(knob.clone()), Target::AudioRelease)];
    for (value, release) in [(0.0, *control::RELEASE_RANGE.start()), (1.0, *control::RELEASE_RANGE.end())] {
        app.control(Event::new(knob.clone(), value), &mut show);
        assert_eq!(app.levels.release(), release);
    }
    assert_eq!(Target::Deck(1).label(&show), format!("Deck › {} › show", crate::structure::deck_names(&show)[1]));
    // the switches beside the buttons: Auto tempo, Auto gain, a group's Solo and Bypass
    let (_, group) = crate::structure::group_layers(&mut show, &[0, 1]).unwrap();
    let other = Input::Note { channel: 1, number: 37 };
    app.mappings = [Target::AutoTempo, Target::AutoGain, Target::GroupSolo(group), Target::GroupBypass(group)]
        .into_iter()
        .map(|target| Mapping::new(Some(other.clone()), target))
        .collect();
    let (tempo, gain) = (engine::lock(&app.tempo).auto, app.levels.auto_gain());
    app.control(Event::new(other.clone(), 1.0), &mut show);
    app.control(Event::new(other, 0.0), &mut show);
    assert_eq!((engine::lock(&app.tempo).auto, app.levels.auto_gain()), (!tempo, !gain));
    assert!(show.groups[group].solo && show.groups[group].bypass);
}

#[test]
fn videos_dropped_off_a_slot_join_the_media() {
    if !engine::program::available(engine::program::Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let mut show = Show::demo();
    let before = show.layers.clone();
    let mut app = app(Workspace::Perform, Picked::Slice(0));
    app.place_videos(&["/videos/loop.mov".into(), "/videos/intro.mp4".into()], &mut show, None);
    app.place_videos(&["/videos/loop.mov".into()], &mut show, None); // twice is once
    assert_eq!(show.media, ["/videos/loop.mov", "/videos/intro.mp4"]);
    assert_eq!(show.layers, before, "no slot is filled");
    assert_eq!((app.browser_tab, app.status().is_ok()), (2, true));
    assert!(media::media(&show, &app.path).iter().any(|media| media.path == "/videos/intro.mp4" && media.users.is_empty()));
}

/// Keys reach the patch editor through a whole frame: Delete removes the picked node, Cmd+Z
/// brings it back, Cmd+Shift+Z removes it again, Cmd+D copies a node; none of them is a control input.
#[test]
fn the_patch_editor_keys_work_through_the_view() {
    use egui::{Key, Modifiers};
    let context = egui::Context::default();
    style::theme(&context);
    let mut app = app(Workspace::Patch, Picked::Slice(0));
    app.mappings = vec![Mapping::new(Some(Input::Key("Delete".into())), controls::Target::Blackout)];
    let frame = |app: &mut App, key: Option<(Key, Modifiers)>| key_down(&context, app, key);
    let patch = |app: &App| app.show.lock().unwrap().layers[0].clips[4].as_ref().unwrap().patch.clone().unwrap();
    frame(&mut app, None);
    let start = patch(&app);
    let plasma = start.nodes.iter().find(|node| node.kind != engine::OUTPUT).unwrap().id;
    app.node = Some(plasma);

    frame(&mut app, Some((Key::Delete, Modifiers::NONE)));
    assert!(patch(&app).node(plasma).is_none());
    assert!(!app.show.lock().unwrap().master.blackout); // the editor's key, not a control input here
    frame(&mut app, Some((Key::Z, Modifiers::COMMAND)));
    assert_eq!(patch(&app), start);
    frame(&mut app, Some((Key::Z, Modifiers::COMMAND | Modifiers::SHIFT)));
    assert!(patch(&app).node(plasma).is_none());
    frame(&mut app, Some((Key::Z, Modifiers::COMMAND)));
    app.node = Some(plasma);
    frame(&mut app, Some((Key::D, Modifiers::COMMAND)));
    let kind = start.node(plasma).unwrap().kind.clone();
    assert_eq!(patch(&app).nodes.iter().filter(|node| node.kind == kind).count(), 2);
}

/// In Output the arrows nudge the picked point by an output pixel instead of firing a mapping,
/// and Cmd+Z takes the nudge back.
#[test]
fn the_output_keys_nudge_and_undo_through_the_view() {
    use egui::{Key, Modifiers};
    let context = egui::Context::default();
    style::theme(&context);
    let mut app = app(Workspace::Output, Picked::Slice(0));
    app.mappings = vec![Mapping::new(Some(Input::Key("Right".into())), controls::Target::Blackout)];
    let frame = |app: &mut App, key: Option<(Key, Modifiers)>| key_down(&context, app, key);
    let corner = |app: &App| app.setup.lock().unwrap().screens[0].slices[0].corners[0];
    frame(&mut app, None);
    app.out.point = Some((0, Picked::Slice(0), mapping::Point::Corner(0)));

    frame(&mut app, Some((Key::ArrowRight, Modifiers::NONE)));
    assert_eq!(corner(&app), [1.0 / 1920.0, 0.0]); // one pixel of the default 1920-wide screen
    assert!(!app.show.lock().unwrap().master.blackout);
    frame(&mut app, Some((Key::Z, Modifiers::COMMAND)));
    assert_eq!(corner(&app), [0.0, 0.0]);
    frame(&mut app, Some((Key::Z, Modifiers::COMMAND | Modifiers::SHIFT)));
    assert_eq!(corner(&app), [1.0 / 1920.0, 0.0]);
}

/// Over the output canvas a two-finger drag on a trackpad pans it and a pinch zooms it.
#[test]
fn two_fingers_pan_and_a_pinch_zooms_the_output_canvas() {
    let context = egui::Context::default();
    style::theme(&context);
    let mut app = app(Workspace::Output, Picked::Slice(0));
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let mut events = events;
        events.insert(0, egui::Event::PointerMoved(egui::pos2(600.0, 640.0))); // inside the output canvas
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            events,
            ..Default::default()
        };
        context.run_ui(input, |ui| app.frame_ui(ui)).textures_delta.clear();
    };
    frame(&mut app, vec![]);
    let drag = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(30.0, -20.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Trackpad,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![drag]);
    for _ in 0..30 {
        frame(&mut app, vec![]);
    } // the scroll is smoothed over a few frames
    assert!(app.out.view.pan.x > 0.0 && app.out.view.pan.y < 0.0, "panned with the fingers: {:?}", app.out.view.pan);
    assert_eq!(app.out.view.zoom, 1.0);
    frame(&mut app, vec![egui::Event::Zoom(1.5)]);
    assert!((app.out.view.zoom - 1.5).abs() < 1e-4, "pinched: {}", app.out.view.zoom);
}

/// One frame of the whole app with this key going down (and staying down), or with none.
fn key_down(context: &egui::Context, app: &mut App, key: Option<(egui::Key, egui::Modifiers)>) {
    let modifiers = key.map_or(egui::Modifiers::NONE, |(_, modifiers)| modifiers);
    // egui 0.37 takes the held modifiers from this event, not from RawInput
    let mut events = vec![egui::Event::ModifiersChanged(modifiers)];
    events.extend(key.map(|(key, modifiers)| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }));
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    context.run_ui(input, |ui| app.frame_ui(ui)).textures_delta.clear();
}

/// One frame of the whole app with these key presses.
fn press_keys(context: &egui::Context, app: &mut App, keys: &[(egui::Key, egui::Modifiers)]) {
    let mut events = Vec::new();
    for (key, modifiers) in keys {
        events.push(egui::Event::ModifiersChanged(*modifiers));
        events.push(egui::Event::Key { key: *key, physical_key: None, pressed: true, repeat: false, modifiers: *modifiers });
        events.push(egui::Event::Key { key: *key, physical_key: None, pressed: false, repeat: false, modifiers: *modifiers });
    }
    events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    context.run_ui(input, |ui| app.frame_ui(ui)).textures_delta.clear();
}

/// Esc typed on a fullscreen output window makes it a window again; typed on the control window it does not.
#[test]
fn escape_on_a_fullscreen_output_makes_it_a_window() {
    use egui::{Key, Modifiers};
    use std::sync::atomic::Ordering;
    let context = egui::Context::default();
    let mut app = app(Workspace::Perform, Picked::Slice(0));
    let full = |app: &App| app.setup.lock().unwrap().screens[0].display;
    let mut setup = (**app.setup.lock().unwrap()).clone();
    setup.screens[0].display = Some(0);
    *app.setup.lock().unwrap() = Arc::new(setup);
    press_keys(&context, &mut app, &[(Key::Escape, Modifiers::NONE)]);
    assert_eq!(full(&app), Some(0), "Esc on the control window leaves the output alone");
    keys::TYPED_ON_SCREEN.store(1, Ordering::Relaxed);
    press_keys(&context, &mut app, &[(Key::Escape, Modifiers::NONE)]);
    keys::TYPED_ON_SCREEN.store(0, Ordering::Relaxed);
    assert_eq!(full(&app), None);
}

/// The built-in live keys work in every workspace; a context key goes to its owner first;
/// ⌘ keys are edit commands and never reach the mappings; `?` opens the keyboard overview.
#[test]
fn the_key_table_fires_built_ins_respects_owners_and_keeps_edit_commands_fixed() {
    use egui::{Key, Modifiers};
    let context = egui::Context::default();
    style::theme(&context);
    let mut app = app(Workspace::Perform, Picked::Slice(0));
    app.mappings.push(Mapping::new(Some(Input::Key("F".into())), controls::Target::Tap));
    app.mappings.push(Mapping::new(Some(Input::Key("S".into())), controls::Target::MasterOpacity));
    let blackout = |app: &App| app.show.lock().unwrap().master.blackout;
    press_keys(&context, &mut app, &[]);
    press_keys(&context, &mut app, &[(Key::B, Modifiers::NONE)]);
    assert!(blackout(&app), "B is the built-in blackout");
    press_keys(&context, &mut app, &[(Key::B, Modifiers::NONE)]);
    assert!(!blackout(&app), "and toggles it back");
    press_keys(&context, &mut app, &[(Key::Num2, Modifiers::NONE)]);
    assert_eq!(app.show.lock().unwrap().layers[1].playing, Some(1), "2 fires column 2");
    press_keys(&context, &mut app, &[(Key::Escape, Modifiers::SHIFT)]);
    assert!(app.show.lock().unwrap().layers.iter().all(|layer| layer.playing.is_none()), "⇧Esc stops all");

    // S is a context key Output owns (snap); in Perform the mapping on it fires
    press_keys(&context, &mut app, &[(Key::S, Modifiers::NONE)]);
    assert_eq!(app.last_input.take().map(|event| event.source), Some(Input::Key("S".into())));
    app.workspace = Workspace::Output;
    press_keys(&context, &mut app, &[(Key::F, Modifiers::NONE)]);
    assert_eq!(app.last_input, None, "F fits the view in Output, so no input reached the mappings");
    app.workspace = Workspace::Perform;

    // ⌘S saves, ⌘M toggles Map mode, and neither is a control input
    app.mappings.push(Mapping::new(Some(Input::Key("M".into())), controls::Target::Blackout));
    press_keys(&context, &mut app, &[(Key::M, Modifiers::COMMAND)]);
    assert!(app.map_mode && !blackout(&app));
    press_keys(&context, &mut app, &[(Key::Questionmark, Modifiers::SHIFT)]);
    assert!(app.keyboard, "? opens the keyboard overview");
    press_keys(&context, &mut app, &[(Key::B, Modifiers::NONE)]);
    assert!(!blackout(&app), "keys go to the overview while it is open");
    press_keys(&context, &mut app, &[(Key::Escape, Modifiers::NONE)]);
    assert!(!app.keyboard);
    // "/" on a German keyboard is Shift+7, which egui reports as Slash with Shift: not "?"
    press_keys(&context, &mut app, &[(Key::Slash, Modifiers::SHIFT)]);
    assert!(!app.keyboard, "a German / does not open the overview");
    press_keys(&context, &mut app, &[]);
    assert!(context.text_edit_focused(), "it goes to the browser's search, as / does");
    context.memory_mut(|memory| memory.focused().map(|id| memory.surrender_focus(id)));
    app.last_input = None;
    // Shift+Alt+1 on a PC comes as "!" by the layout: the mappings get the digit, as on a Mac
    let held = Modifiers::SHIFT | Modifiers::ALT;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events: vec![
            egui::Event::ModifiersChanged(held),
            egui::Event::Key { key: Key::Exclamationmark, physical_key: Some(Key::Num1), pressed: true, repeat: false, modifiers: held },
        ],
        ..Default::default()
    };
    context.run_ui(input, |ui| app.frame_ui(ui)).textures_delta.clear();
    press_keys(&context, &mut app, &[]);
    assert_eq!(app.last_input.take().map(|event| event.source), Some(Input::Key("Shift+Alt+1".into())));

    // Learn on a taken key asks; Learn never sees ⌘ keys
    app.workspace = Workspace::Control;
    app.mappings.push(Mapping::new(None, controls::Target::MasterSpeed));
    app.learning = Some(app.mappings.len() - 1);
    press_keys(&context, &mut app, &[(Key::Z, Modifiers::COMMAND)]);
    assert_eq!((app.learning, app.conflict.clone()), (Some(app.mappings.len() - 1), None));
    press_keys(&context, &mut app, &[(Key::B, Modifiers::NONE)]);
    assert_eq!(app.conflict.clone().map(|c| c.source), Some(Input::Key("B".into())));
    app.resolve(Some(true)); // Replace: the built-in blackout key is now off
    assert_eq!(app.mappings[0].source, None);
    assert_eq!(app.mappings.last().unwrap().source, Some(Input::Key("B".into())));
}

#[test]
fn a_mask_point_is_added_on_the_longest_side() {
    let mut mask = output::Mask { points: vec![[0.0, 0.0], [1.0, 0.0], [0.5, 0.5]], ..Default::default() };
    mapping::add_point(&mut mask);
    assert_eq!(mask.points[..3], [[0.0, 0.0], [0.5, 0.0], [1.0, 0.0]]);
}
