use super::*;

/// A port another program holds reads in plain words, from the error the system really gives, and
/// an error without words of ours says "Not listening".
#[test]
fn a_taken_osc_port_says_so() {
    let held = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let (wake, events): (control::Wake, _) = (std::sync::Arc::new(|| {}), std::sync::mpsc::channel().0);
    let Err(error) = control::listen_osc(port, true, events, wake) else { panic!("a second bind on {port} was let through") };
    assert_eq!(devices::osc_trouble(port, &error), ("Taken by another program", format!("{port} taken")), "{error}");
    assert_eq!(devices::osc_trouble(9000, "something odd"), ("Not listening", "not listening".to_string()));
}

/// Control's Phone row says off, on, or how many phones are connected.
#[test]
fn the_phone_row_counts_phones() {
    let tags = [(false, 3), (true, 0), (true, 1), (true, 2)].map(|(on, phones)| devices::phone_tag(on, phones));
    assert_eq!(tags, ["off", "on", "1 phone", "2 phones"]);
}

/// The BPM a controller is told comes back as the same BPM, and the ends hold.
#[test]
fn a_bpm_goes_out_and_back_the_same() {
    for bpm in [20.0, 87.0, 128.0, 174.5, 400.0] {
        assert!((bpm_of(bpm_value(bpm)) - bpm).abs() < 1e-3, "{bpm}");
    }
    assert_eq!(bpm_value(1000.0), 1.0);
    assert_eq!(bpm_of(-1.0), 20.0);
}

/// Pick up: a knob takes over once it reaches the value or passes it, never from afar; from
/// then on it moves it, since each move starts where the value is.
#[test]
fn a_knob_picks_up_a_value_where_it_stands() {
    assert!(!catches(None, 0.9, 0.3), "a first move far off");
    assert!(catches(None, 0.305, 0.3), "a first move on it");
    assert!(!catches(Some(0.9), 0.8, 0.3), "coming nearer");
    assert!(catches(Some(0.4), 0.2, 0.3), "passing it");
    assert!(catches(Some(0.3), 0.7, 0.3), "moving on from it");
}

/// In the app: with Pick up a fader far from the master opacity leaves it, then takes it once
/// past it; with Jump it takes it at once.
#[test]
fn a_fader_far_from_its_value_moves_it_only_after_passing_it() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let fader = Source::Cc { channel: 1, number: 21 };
    app.mappings = vec![Mapping::new(Some(fader.clone()), Target::MasterOpacity)];
    let mut show = Show::demo();
    show.master.opacity = 0.5;
    let moved = |app: &mut App, show: &mut Show, value: f32| {
        app.control(Event { source: fader.clone(), value, device: String::new() }, show);
        show.master.opacity
    };
    assert_eq!(moved(&mut app, &mut show, 0.1), 0.5);
    assert_eq!(moved(&mut app, &mut show, 0.3), 0.5);
    assert_eq!(moved(&mut app, &mut show, 0.6), 0.6, "passed 0.5");
    // a value outside the mapping's range is taken at the range's end, the nearest the fader gets
    app.mappings[0].range = [0.5, 1.0];
    show.master.opacity = 0.2;
    assert_eq!(moved(&mut app, &mut show, 0.4), 0.2);
    assert_eq!(moved(&mut app, &mut show, 0.0), 0.5);
    app.mappings[0].range = [0.0, 1.0];
    show.master.opacity = 0.6;
    assert_eq!(moved(&mut app, &mut show, 0.6), 0.6);
    assert_eq!(moved(&mut app, &mut show, 0.2), 0.2);
    app.prefs.pickup = false;
    show.master.opacity = 0.9;
    assert_eq!(moved(&mut app, &mut show, 0.1), 0.1);
}

/// DMX in: a desk channel acting as Steps lands on its steps and sends only on a new one; a Trigger is
/// on past half; the port rides in the mappings file and an older file has none; a port a bridge sends
/// to is refused.
#[test]
fn a_desk_channel_steps_triggers_and_its_port_is_saved_and_refused() {
    let mut app = crate::test_app(crate::Workspace::Control);
    let channel = Source::Dmx { channel: 7 };
    let mut stepped = Mapping::new(Some(channel.clone()), Target::MasterOpacity);
    stepped.steps = Some(3);
    app.mappings = vec![stepped.clone()];
    let mut show = Show::demo();
    app.prefs.pickup = false;
    let send = |app: &mut App, show: &mut Show, value: f32| {
        app.control(Event { source: channel.clone(), value, device: "DMX in".into() }, show);
        show.master.opacity
    };
    assert_eq!(send(&mut app, &mut show, 0.3), 0.5, "0.3 is on the middle of three steps");
    show.master.opacity = 0.2;
    assert_eq!(send(&mut app, &mut show, 0.35), 0.2, "the same step sends nothing");
    assert_eq!(send(&mut app, &mut show, 0.9), 1.0);
    stepped.steps = Some(1);
    assert_eq!((stepped.value(0.4), stepped.value(0.6)), (0.0, 1.0));
    use control::DeskPort;
    let json = serde_json::to_string(&file(&[stepped.clone()], Some(DeskPort::ArtNet(0x0012)))).unwrap();
    assert!(json.contains("\"dmx_in\":18"), "Art-Net stays the bare number older builds read: {json}");
    let loaded = parse(&json).unwrap();
    let own = loaded.mappings.iter().find(|m| m.builtin.is_none()).unwrap();
    assert_eq!((loaded.dmx_in, own.steps), (Some(DeskPort::ArtNet(0x0012)), Some(1)));
    assert_eq!(parse("{}").unwrap().dmx_in, None, "older files have no DMX in");
    // D1: an sACN universe round-trips
    let json = serde_json::to_string(&file(&[], Some(DeskPort::Sacn { sacn: 7 }))).unwrap();
    assert_eq!(parse(&json).unwrap().dmx_in, Some(DeskPort::Sacn { sacn: 7 }));
    {
        let mut setup = (**engine::lock(&app.setup)).clone();
        let sacn = output::Bridge {
            protocol: output::Protocol::Sacn,
            universes: vec![output::Universe { number: 1, port: 1 }],
            ..output::Bridge::default()
        };
        setup.rig.bridges = vec![output::Bridge::default(), sacn];
        *engine::lock(&app.setup) = std::sync::Arc::new(setup);
    }
    assert!(app.dmx_in_refused(DeskPort::ArtNet(0)).is_some_and(|why| why.contains("0:0:1 is free")), "port 0 is the bridge's");
    assert_eq!(app.dmx_in_refused(DeskPort::ArtNet(1)), None, "the sACN bridge's universe 1 is no Art-Net port");
    // the sACN twin: universe 1 goes out over sACN, so a desk can't come in on it
    assert!(app.dmx_in_refused(DeskPort::Sacn { sacn: 1 }).is_some_and(|why| why.contains("2 is free")));
    assert_eq!(app.dmx_in_refused(DeskPort::Sacn { sacn: 3 }), None);
}

#[test]
fn a_file_stores_only_changes_to_built_ins_and_old_files_still_load() {
    let mut rows = defaults();
    rows.push(Mapping::new(Some(Source::Cc { channel: 1, number: 21 }), Target::MasterOpacity));
    rows[1].source = None; // Tap off
    rows[0].source = Some(Source::Key("X".into())); // Blackout moved to X
    // a row without a key of its own, learnt: a pad picks Jam's tile 3
    let pick = rows.iter().position(|row| row.target == Target::Jam(JamControl::Pick(2))).expect("every Jam tile has a row");
    rows[pick].source = Some(Source::Note { channel: 10, number: 38 });
    let json = serde_json::to_string(&file(&rows, None)).unwrap();
    assert!(!json.contains("column-1") && json.contains("\"tap\":null") && json.contains("\"blackout\":{\"Key\":\"X\"}"), "{json}");
    assert!(!json.contains("Heat"), "a row without a key that learnt nothing is not written: {json}");
    let loaded = parse(&json).unwrap();
    // the user's own row sits between the rows with a key and those without
    assert_eq!((loaded.mappings.clone(), loaded.off.clone()), (in_order(rows), vec!["tap".to_string()]));
    let kept = loaded.keep_builtins();
    assert_eq!(kept[1].source, Some(Source::Key("T".into())));
    assert_eq!(
        kept.iter().find(|row| row.target == Target::Jam(JamControl::Pick(2))).unwrap().source,
        Some(Source::Note { channel: 10, number: 38 })
    );

    // the format before 2026-11: a bare list, every built-in at its default
    let old = parse("[{\"source\": {\"Key\": \"Space\"}, \"target\": \"Blackout\"}]").unwrap();
    assert_eq!(old.mappings.len(), defaults().len() + 1);
    assert_eq!((old.off.len(), old.mappings.iter().filter(|row| row.builtin.is_none()).count()), (0, 1));
    // a file that does not mention the built-ins keeps them
    assert_eq!(parse("{}").unwrap().mappings, defaults());
    assert_eq!(builtin_label("blackout"), "Blackout (B)");
}

/// A number past an f32's range would read as infinity and save as null, a file that never loads
/// again: it is held to the largest f32 instead.
#[test]
fn a_mappings_file_with_a_huge_number_saves_to_one_that_loads() {
    let json = "[{\"source\": {\"Key\": \"Space\"}, \"target\": \"Blackout\", \"range\": [0, 1e39]}]";
    let loaded = parse(json).unwrap();
    let row = loaded.mappings.iter().find(|row| row.builtin.is_none()).unwrap();
    assert_eq!(row.range, [0.0, f32::MAX]);
    let saved = serde_json::to_string(&file(&loaded.mappings, loaded.dmx_in)).unwrap();
    assert_eq!(parse(&saved).unwrap().mappings, loaded.mappings);
}

/// Parked mappings come back lowest row first, so each lands in the row it had, with the target
/// its owner has now; one whose owner is still gone stays parked.
#[test]
fn parked_mappings_come_back_to_their_rows() {
    let parked = |row, layer| Parked { row, mapping: Mapping::new(None, Target::Column(layer as usize)), owner: Owner::Layer(layer) };
    let mut mappings = vec![Mapping::new(None, Target::BlackoutToggle)];
    let mut waiting = vec![parked(2, 2), parked(5, 9), parked(0, 0)];
    let came = bring_back(&mut mappings, &mut waiting, |parked| match parked.owner {
        Owner::Layer(9) => None,
        Owner::Layer(layer) => Some(Target::Column(layer as usize + 10)),
        _ => None,
    });
    let targets: Vec<Target> = mappings.iter().map(|mapping| mapping.target).collect();
    assert!(came);
    assert_eq!(targets, [Target::Column(10), Target::BlackoutToggle, Target::Column(12)]);
    assert_eq!(waiting, [parked(5, 9)]);
    assert!(!bring_back(&mut mappings, &mut waiting, |_| None), "nothing came back, no row moved");
}

/// Echo (M1): the controller value a target's value goes back as undoes `value`: the range, the
/// steps and Invert; outside the range to the nearer end, an empty range to 0, never NaN.
#[test]
fn a_target_value_goes_back_as_the_input_that_sets_it() {
    let mut mapping = Mapping::new(None, Target::MasterOpacity);
    for input in [0.0, 0.25, 0.7, 1.0] {
        assert!((mapping.input_for(mapping.value(input)) - input).abs() < 1e-6);
    }
    mapping.range = [0.2, 0.6];
    assert!((mapping.input_for(0.4) - 0.5).abs() < 1e-6);
    assert_eq!((mapping.input_for(0.0), mapping.input_for(0.9)), (0.0, 1.0));
    mapping.invert = true;
    assert!((mapping.input_for(0.5) - 0.25).abs() < 1e-6);
    assert!((mapping.input_for(mapping.value(0.8)) - 0.8).abs() < 1e-6);
    mapping.range = [0.8, 0.2]; // a range turned round
    assert!((mapping.input_for(mapping.value(0.3)) - 0.3).abs() < 1e-6);
    mapping.range = [0.5, 0.5];
    assert_eq!(mapping.input_for(0.5), 1.0, "empty range: 0, inverted");
    let stepped = Mapping { steps: Some(3), ..Mapping::new(None, Target::MasterOpacity) };
    assert_eq!(stepped.input_for(0.4), 0.5, "onto the nearest step");
}

/// A1: a pad mapped to a gate holds it while down (edges only, so a repeat doesn't restart it) and
/// an envelope on that gate follows; nothing of it is in the show.
#[test]
fn a_pad_holds_an_envelope_gate_while_down() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let pad = Source::Note { channel: 10, number: 36 };
    app.mappings = vec![Mapping::new(Some(pad.clone()), Target::Gate(1))];
    let mut show = Show::demo();
    let before = show.clone();
    let press = |app: &mut App, show: &mut Show, value: f32| app.control(Event::new(pad.clone(), value), show);
    assert!(!crate::controls::gate_ages(&app.gates)[1].1);
    press(&mut app, &mut show, 1.0);
    let (on, held, _) = crate::controls::gate_ages(&app.gates)[1];
    assert!(held && on < 1.0);
    std::thread::sleep(std::time::Duration::from_millis(30));
    press(&mut app, &mut show, 1.0);
    assert!(crate::controls::gate_ages(&app.gates)[1].0 >= 0.03, "a repeat doesn't start it again");
    let envelope = engine::Envelope { attack: 0, decay: 0, sustain: 100, release: 1000, trigger: 2 };
    let level = |app: &App| envelope.at(&app.signals());
    assert_eq!(level(&app), 1.0, "held at the sustain");
    press(&mut app, &mut show, 0.0);
    assert!((0.9..1.0).contains(&level(&app)), "let go: into the release");
    assert!(crate::controls::gate_ages(&app.gates)[0].0 >= engine::NEVER, "another gate untouched");
    assert_eq!(show, before, "live state, not the show");
    // a gate held when its mapping goes is let go, or nothing could release it
    press(&mut app, &mut show, 1.0);
    app.release_lost_gates();
    assert!(crate::controls::gate_ages(&app.gates)[1].1, "still mapped: still held");
    app.mappings.clear();
    app.release_lost_gates();
    assert!(!crate::controls::gate_ages(&app.gates)[1].1);
}

/// Echo (M1): switches go back as 0 or 1, sliders as their level, buttons as nothing.
#[test]
fn a_controller_is_told_switches_and_sliders_but_not_buttons() {
    let mut show = Show::demo();
    show.master.blackout = true;
    show.master.opacity = 0.3;
    assert_eq!(Target::BlackoutToggle.shown(&mut show), Some(1.0));
    assert_eq!(Target::Bypass(0).shown(&mut show), Some(0.0));
    assert_eq!(Target::MasterOpacity.shown(&mut show), Some(0.3));
    assert_eq!(Target::Tap.shown(&mut show), None);
    assert_eq!(Target::Bypass(999).shown(&mut show), None, "a layer the show lacks");
}

/// A mapped ×2 press goes to 2× from anywhere and back to 1× from 2×; the light follows the value alone.
#[test]
fn speed_double_and_half_switch_by_the_value() {
    let mut show = Show::demo();
    let mut tempo = Tempo::default();
    show.master.speed = 1.75;
    Target::SpeedDouble.apply(1.0, &mut show, &mut tempo, 0.0);
    assert_eq!(show.master.speed, 2.0);
    assert_eq!(Target::SpeedDouble.shown(&mut show), Some(1.0));
    assert_eq!(Target::SpeedHalf.shown(&mut show), Some(0.0));
    Target::SpeedDouble.apply(1.0, &mut show, &mut tempo, 0.0);
    assert_eq!(show.master.speed, 1.0);
    show.master.speed = 0.5;
    assert_eq!(Target::SpeedHalf.shown(&mut show), Some(1.0), "a slider at ½× lights ×½");
}

/// A colour's channels map wherever the colour is: the background, a clip's own colours, a text's colour.
#[test]
fn a_mapped_colour_channel_moves_that_colour() {
    let mut show = Show::demo();
    let tempo = &mut control::Tempo::default();
    let background = Target::Colour { layer: None, column: None, effect: None, colour: None, channel: 0 };
    background.apply(0.5, &mut show, tempo, 0.0);
    assert_eq!(show.background.hue.value, 0.5);
    assert_eq!(background.label(&show), "Composition › background › hue");
    let clip = show.layers[0].clips[0].as_mut().unwrap();
    clip.colours = vec![[1.0, 0.0, 0.0].into(); 2];
    let own = Target::Colour { layer: Some(0), column: Some(0), effect: None, colour: Some(1), channel: 2 };
    own.apply(0.25, &mut show, tempo, 0.0);
    assert_eq!(show.layers[0].clips[0].as_ref().unwrap().colours[1].brightness.value, 0.25);
    assert!(own.label(&show).ends_with("› column 1 › own colour 2 › brightness"), "{}", own.label(&show));
    let text = Target::Colour { layer: Some(0), column: Some(0), effect: None, colour: None, channel: 1 };
    assert_eq!(text.shown(&mut show), None, "no text on that clip");
    assert_eq!((own.layer(), own.column(), background.layer()), (Some(0), Some(0), None));
}

/// The strobe's key or pad through the mappings, as a press really arrives: a tap switches it on, the
/// next off again, and held past `STROBE_HELD` it strobes only while held.
#[test]
fn a_mapped_strobe_pad_taps_on_and_off_and_strobes_while_held() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let pad = Source::Note { channel: 10, number: 37 };
    app.mappings = vec![Mapping::new(Some(pad.clone()), Target::StrobeToggle)];
    let mut show = Show::demo();
    let mut press = |app: &mut App, value: f32| {
        app.control(Event::new(pad.clone(), value), &mut show);
        show.master.strobe
    };
    assert!(press(&mut app, 1.0), "a tap switches it on");
    assert!(press(&mut app, 0.0), "and it stays on when let go");
    assert!(!press(&mut app, 1.0), "the next tap switches it off");
    assert!(!press(&mut app, 0.0));
    assert!(press(&mut app, 1.0));
    std::thread::sleep(std::time::Duration::from_millis(350));
    assert!(!press(&mut app, 0.0), "held: off as it is let go");
}

/// W flashes while held and stops when let go; a release lost to a text field or another window is
/// caught once no key is down, and a pad's hold is left alone.
#[test]
fn the_flash_key_flashes_while_held_and_a_lost_release_lets_go() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let w = Source::Key("W".into());
    let pad = Source::Note { channel: 10, number: 38 };
    assert!(app.mappings.iter().any(|m| m.source.as_ref() == Some(&w) && m.target == Target::Flash), "W is built in");
    app.mappings.push(Mapping::new(Some(pad.clone()), Target::Flash));
    let mut show = Show::demo();
    let before = show.saved_part();
    app.control(Event::new(w.clone(), 1.0), &mut show);
    assert!(show.master.flash);
    assert_eq!(show.saved_part(), before, "live state, not the show");
    app.control(Event::new(w.clone(), 0.0), &mut show);
    assert!(!show.master.flash, "let go");
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    app.control(Event::new(w.clone(), 1.0), &mut show);
    app.release_lost_flash(&ctx, &mut show);
    assert!(!show.master.flash, "no key is down: its release was lost");
    app.control(Event::new(w, 1.0), &mut show);
    assert!(show.master.flash, "a new press flashes again");
    app.control(Event::new(Source::Key("W".into()), 0.0), &mut show);
    app.control(Event::new(pad, 1.0), &mut show);
    app.release_lost_flash(&ctx, &mut show);
    assert!(show.master.flash, "a pad's hold is no key's");
}

/// Every switch the mapping table shows as on or off flips once per press, or a fader moving above half
/// would flip it at every step; the strobe's alone takes its own edges. And what a controller is told a
/// show switch holds is what the table shows.
#[test]
fn every_switch_flips_once_a_press_and_echoes_what_the_table_shows() {
    let app = crate::test_app(crate::Workspace::Perform);
    let mut show = Show::demo();
    show.groups.push(engine::Group::new("Group"));
    show.layers[1].solo = true;
    let mut targets = Target::all(&show);
    targets.extend([0, 30].map(Target::FrameRate));
    targets.extend([0, 1].map(Target::Solo));
    targets.extend([Target::Bypass(0), Target::GroupSolo(0), Target::GroupBypass(0), Target::ObjectSwitch { object: 0, child: 0 }]);
    let mut switches = 0;
    for target in targets {
        let Some(on) = app.toggle_state(target, &show) else { continue };
        switches += 1;
        assert!(target.presses_once() || target == Target::StrobeToggle, "{target:?}");
        if let Some(told) = target.switch(&show) {
            assert_eq!((told, target.shown(&mut show)), (on, Some(f32::from(u8::from(on)))), "{target:?}");
        }
    }
    assert!(switches > 20, "{switches} switches");
}
