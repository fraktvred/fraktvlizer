//! The companion's tests: the server, pairing, what a phone says, what it is sent and the app's side.
use super::*;

fn get(port: u16, target: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    // a font is no text: only the head is read as one
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn phone_socket(port: u16, token: &str) -> WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>> {
    tungstenite::connect(format!("ws://127.0.0.1:{port}/ws?t={token}")).unwrap().0
}

/// Settings › Phone remote starts the server with a token of its own and shows the
/// pairing rows; off, the server goes. `FRAKTVLIZER_SHOT=<dir>` saves the page as
/// `phone-settings.png`.
#[test]
fn phone_remote_starts_and_stops_the_server() {
    use egui_kittest::kittest::Queryable;
    let mut harness = crate::ui_tests::whole_app(crate::Workspace::Perform);
    harness.state_mut().settings_open = true;
    harness.state_mut().settings_category = crate::settings::Category::Phone;
    harness.run_steps(4);
    assert!(harness.state().companion.server.is_none(), "off by default");
    harness.get_by_label("Off").click();
    harness.run_steps(4);
    let app = harness.state();
    assert!(app.prefs.phone && app.prefs.phone_token.len() == 32, "switched on, with a token");
    assert!(app.companion.server.is_some() || app.companion.problem.is_some());
    harness.get_by_label("New code").scroll_to_me();
    harness.run_steps(4);
    if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
        let path = std::path::Path::new(&dir).join("phone-settings.png");
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    harness.state_mut().prefs.phone = false;
    harness.run_steps(2);
    assert!(harness.state().companion.server.is_none());
}

/// Control's Phone row turns Phone remote on from its menu; the status bar has a Phone light only
/// while it is on, and the light opens its Settings page.
#[test]
fn the_phone_shows_in_control_and_the_status_bar() {
    use egui_kittest::kittest::Queryable;
    let mut harness = crate::ui_tests::whole_app(crate::Workspace::Control);
    harness.run_steps(2);
    assert!(harness.query_by_label("Phone remote").is_none(), "no light while it is off");
    harness.get_by_label("Phone input").click();
    harness.run_steps(2);
    harness.get_by_label("Turn on").click();
    harness.run_steps(4);
    assert!(harness.state().prefs.phone);
    harness.get_by_label("Phone remote").click();
    harness.run_steps(2);
    let app = harness.state();
    assert!(app.settings_open && app.settings_category == crate::settings::Category::Phone);
    harness.state_mut().prefs.phone = false;
    harness.run_steps(2);
}

/// For trying the page in a browser: a whole app, headless, serves it for a minute with the
/// token "try", at `http://127.0.0.1:<port>/?t=try` (the port is printed), and acts on what the
/// page sends. Jam is on with Launch on Bar, a pick waiting on tile 4, Effects locked, tile 3 voted
/// More and a Kaleido tunnel picked. `FRAKTVLIZER_PHONE=away` leaves the laptop on Lights,
/// `classic` in Classic.
#[test]
#[ignore]
fn serve_the_page_for_a_minute() {
    let mut harness = crate::ui_tests::whole_app(crate::Workspace::Perform);
    let app = harness.state_mut();
    app.prefs.phone_token = "try".into();
    app.prefs.phone = true;
    harness.run_steps(2);
    let mut show = (*engine::lock(&harness.state().show)).as_ref().clone();
    show.launch = engine::Launch::Bar;
    let app = harness.state_mut();
    app.jam.on = true;
    app.jam.locks[1] = true;
    app.jam_vote(2, 1, &show);
    app.jam_pick(3, &mut show, false);
    // the Clip tab shows the clip with the longest effect chain
    app.clip_picked = (0..show.layers.len())
        .flat_map(|layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column)))
        .filter(|at| crate::clips::clip(&show, *at).is_some())
        .max_by_key(|at| crate::clips::clip(&show, *at).map_or(0, |clip| clip.effects.len() * 10 + clip.colours.len()));
    // with a chain, an own colour and a modulated value, whatever the welcome show gives it
    if let Some(clip) = app.clip_picked.and_then(|(layer, column)| show.layers[layer].clips[column].as_mut()) {
        clip.effects.extend(["Bloom", "Mirror", "Colourise"].into_iter().filter_map(engine::Effect::new));
        clip.colours.push(engine::Colour::from([0.48, 0.24, 1.0]));
        if let Some(param) = clip.params.get_mut(1) {
            param.modulation = Some(engine::Modulation {
                source: engine::Source::Lfo,
                amount: 0.3,
                shape: engine::Shape::Sine,
                beats: 4.0,
                gate: 0.0,
                ..Default::default()
            });
        }
    }
    let place = std::env::var("FRAKTVLIZER_PHONE").unwrap_or_default();
    match place.as_str() {
        "away" => app.workspace = crate::Workspace::Lights,
        "classic" => app.jam.on = false,
        _ => {}
    }
    *engine::lock(&app.show) = Arc::new(show);
    harness.run_steps(2);
    let port = harness.state().companion.server.as_ref().expect("a server").port();
    println!("http://127.0.0.1:{port}/?t=try");
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn the_phone_places_are_each_kind_gentle_then_bold() {
    let tiles = crate::jam::TILES;
    let expected: Vec<(crate::jam::Kind, bool)> = crate::jam::Kind::ALL.iter().flat_map(|kind| [(*kind, false), (*kind, true)]).collect();
    let placed: Vec<(crate::jam::Kind, bool)> = state::PLACES.iter().map(|&tile| tiles[tile]).collect();
    assert_eq!(placed, expected);
    let mut every = state::PLACES;
    every.sort_unstable();
    assert_eq!(every, [0, 1, 2, 3, 4, 5, 6, 7], "each tile once");
}

/// Everything from the phone is untrusted: values come clamped and finite, only the targets the
/// page uses pass, a value of the clip needs a stamp, tiles stop at 8.
#[test]
fn what_a_phone_says_is_checked() {
    use crate::controls::{JamControl, Target};
    let read = |text: &str| serde_json::from_str::<Said>(text).ok().and_then(said::check);
    let heat = Target::Jam(JamControl::Heat);
    assert_eq!(
        read(r#"{"value":{"target":{"Jam":"Heat"},"value":3.0}}"#),
        Some(Act::Value { target: heat, value: 1.0, stamp: None, held: false })
    );
    assert_eq!(read(r#"{"value":{"target":{"Jam":"Heat"},"value":1e39}}"#), None, "infinite");
    assert_eq!(
        read(r#"{"value":{"target":"MasterOpacity","value":-2}}"#).map(|act| matches!(act, Act::Value { value: 0.0, .. })),
        Some(true)
    );
    assert_eq!(read(r#"{"value":{"target":{"ClipParam":{"layer":0,"column":0,"param":1}},"value":0.5}}"#), None, "no stamp");
    assert!(read(r#"{"value":{"target":{"ClipParam":{"layer":0,"column":0,"param":1}},"value":0.5,"stamp":7}}"#).is_some());
    assert_eq!(read(r#"{"value":{"target":{"Deck":0},"value":1}}"#), None, "not the page's");
    assert_eq!(read(r#"{"press":{"target":{"Jam":{"Pick":8}}}}"#), None, "no ninth tile");
    assert_eq!(read(r#"{"press":{"target":"StopAll"}}"#), None);
    assert_eq!(read(r#"{"press":{"target":{"Jam":"Unpick"}}}"#), Some(Act::Press(Target::Jam(JamControl::Unpick))));
    assert_eq!(read(r#"{"set":{"target":"AutoTempo","on":false}}"#), Some(Act::Set(Target::AutoTempo, false)));
    assert_eq!(read(r#"{"set":{"target":{"Jam":{"Lock":4}},"on":true}}"#), None);
    assert_eq!(read(r#""go_jam""#), Some(Act::GoJam));
    assert_eq!(read("not json"), None);
}

/// The offset of the fastest round trip wins, and a tap comes back on the app's clock.
#[test]
fn a_tap_lands_on_the_apps_clock() {
    let at = Instant::now();
    let mut clock = Clock::default();
    assert_eq!(clock.tap(5000.0, 10.0), None, "no offset yet");
    // the phone's clock is 100 s ahead; the first trip took 200 ms, said 100 ms each way
    clock.sample(9.8, 109_950.0, 10.0, at);
    assert!((clock.offset().unwrap() - 100.05).abs() < 1e-9, "{:?}", clock.offset());
    // a 20 ms trip: better, and right
    clock.sample(10.98, 111_000.0, 11.0, at);
    assert!((clock.offset().unwrap() - 100.01).abs() < 1e-9);
    // a slow trip after it changes nothing
    clock.sample(11.5, 111_800.0, 12.0, at);
    assert!((clock.offset().unwrap() - 100.01).abs() < 1e-9);
    assert!((clock.tap(111_910.0, 12.0).unwrap() - 11.9).abs() < 1e-9);
    assert_eq!(clock.tap(200_000.0, 12.0), Some(12.0), "never later than now");
    assert_eq!(clock.tap(0.0, 12.0), Some(11.0), "nor a second before");
    clock.sample(f64::NAN, 1.0, 12.0, at);
    assert!(clock.offset().unwrap().is_finite());
}

/// The stamp changes when the picked clip, its place or its chain does, and only then.
#[test]
fn the_stamp_follows_what_the_values_name() {
    let mut show = engine::Show::demo();
    let at = (0..show.layers.len())
        .flat_map(|layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column)))
        .find(|at| crate::clips::clip(&show, *at).is_some())
        .expect("a clip");
    let first = state::stamp(&show, Some(at));
    assert_eq!(first, state::stamp(&show, Some(at)));
    assert!(first < 1 << 53, "a JS number holds it");
    assert_ne!(first, state::stamp(&show, None));
    if let Some(param) = show.layers[at.0].clips[at.1].as_mut().unwrap().params.first_mut() {
        param.value = 0.123;
    }
    assert_eq!(first, state::stamp(&show, Some(at)), "a value moving keeps it");
    show.layers[at.0].clips[at.1].as_mut().unwrap().effects.push(engine::Effect::new("Kaleido").expect("an effect"));
    assert_ne!(first, state::stamp(&show, Some(at)), "a new effect changes it");
}

/// The app's side: a second press on the waiting tile calls it off, on the laptop as from the
/// phone; a value of another clip than the one the page was drawn from never lands; a set never
/// flips back when it is sent twice; a tap lands at its own time.
#[test]
fn the_app_applies_what_a_phone_asks() {
    use crate::controls::{JamControl, Target};
    let mut harness = crate::ui_tests::whole_app(crate::Workspace::Perform);
    harness.run_steps(2);
    let mut show = (*engine::lock(&harness.state().show)).as_ref().clone();
    show.launch = engine::Launch::Bar;
    let app = harness.state_mut();
    app.jam.on = true;
    app.jam_pick(3, &mut show, false);
    assert_eq!(app.jam.queued.as_ref().map(|(_, tile, ..)| *tile), Some(3), "waits for the bar");
    app.jam_pick(3, &mut show, false);
    assert!(app.jam.queued.is_none(), "the same tile again calls it off");
    // a column key or pad held, or a fader moving above half, is one press: it never calls its own pick off
    let key = control::Event { device: String::new(), source: control::Source::Key("4".into()), value: 1.0 };
    app.control(key.clone(), &mut show);
    app.control(key, &mut show);
    assert_eq!(app.jam.queued.as_ref().map(|(_, tile, ..)| *tile), Some(3), "a held key still waits");
    app.control(control::Event { device: String::new(), source: control::Source::Key("4".into()), value: 0.0 }, &mut show);
    app.companion_one(Act::Press(Target::Jam(JamControl::Pick(5))), &mut show, 0.0);
    app.companion_one(Act::Press(Target::Jam(JamControl::Unpick)), &mut show, 0.0);
    assert!(app.jam.queued.is_none(), "and so does the phone's call-off");

    let lock = Target::Jam(JamControl::Lock(0));
    app.companion_one(Act::Set(lock, true), &mut show, 0.0);
    app.companion_one(Act::Set(lock, true), &mut show, 0.0);
    assert!(app.jam.locks[0], "set twice stays set");

    let at = (0..show.layers.len())
        .flat_map(|layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column)))
        .find(|at| crate::clips::clip(&show, *at).is_some_and(|clip| !clip.params.is_empty()))
        .expect("a clip with values");
    app.clip_picked = Some(at);
    let target = Target::ClipParam { layer: at.0, column: at.1, param: 0 };
    let stamp = state::stamp(&show, Some(at));
    let value = |show: &engine::Show| crate::clips::clip(show, at).unwrap().params[0].value;
    app.companion_one(Act::Value { target, value: 0.25, stamp: Some(stamp + 1), held: false }, &mut show, 0.0);
    assert_ne!(value(&show), 0.25, "a stale stamp is dropped");
    app.companion_one(Act::Value { target, value: 0.25, stamp: Some(stamp), held: true }, &mut show, 0.0);
    assert_eq!(value(&show), 0.25);
    assert!(app.companion.holding(), "held: the drag is one undo step");

    engine::lock(&app.tempo).auto = false;
    app.companion_one(Act::Tap(Some(10.0)), &mut show, 10.2);
    app.companion_one(Act::Tap(Some(10.5)), &mut show, 10.6);
    assert!((engine::lock(&app.tempo).bpm - 120.0).abs() < 1e-6, "the gap of the stamps, not of the arrivals");
}

/// A drag on the phone, held over several frames, is one undo step, as a drag on the laptop.
#[test]
fn a_phone_drag_is_one_undo_step() {
    let mut harness = crate::ui_tests::whole_app(crate::Workspace::Perform);
    let show = crate::ui_tests::show(&harness);
    let at = (0..show.layers.len())
        .flat_map(|layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column)))
        .find(|at| crate::clips::clip(&show, *at).is_some_and(|clip| !clip.params.is_empty()))
        .expect("a clip with values");
    let app = harness.state_mut();
    (app.prefs.phone_token, app.prefs.phone, app.clip_picked) = ("drag".into(), true, Some(at));
    harness.run_steps(3);
    let port = harness.state().companion.server.as_ref().expect("a server").port();
    let mut phone = phone_socket(port, "drag");
    // the state is worked out only while a phone is connected: a frame after it came
    std::thread::sleep(Duration::from_millis(100));
    harness.run_steps(2);
    let stamp = loop {
        if let Ok(Message::Text(text)) = phone.read()
            && let Ok(said) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(stamp) = said["set"]["clip"]["stamp"].as_u64()
        {
            break stamp;
        }
    };
    let value =
        |harness: &egui_kittest::Harness<crate::App>| crate::clips::clip(&crate::ui_tests::show(harness), at).unwrap().params[0].value;
    let was = value(&harness);
    for (moved, held) in [(0.2, true), (0.3, true), (0.4, true), (0.45, false)] {
        let target = serde_json::json!({ "ClipParam": { "layer": at.0, "column": at.1, "param": 0 } });
        let said = serde_json::json!({ "value": { "target": target, "value": moved, "held": held, "stamp": stamp } });
        phone.send(Message::text(said.to_string())).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        harness.run_steps(2);
    }
    assert!((value(&harness) - 0.45).abs() < 1e-6, "the drag landed");
    harness.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z);
    harness.run_steps(2);
    assert_eq!(value(&harness), was, "one ⌘Z takes the whole drag back");
}

/// A tile's message is its number, then a JPEG; nothing is read back while no phone watches.
#[test]
fn tiles_go_as_their_number_and_a_jpeg() {
    let grey = vec![128u8; 256 * 144 * 4];
    let message = tiles::message(5, (256, 144), &grey).expect("encoded");
    assert_eq!(message[0], 5);
    assert_eq!(&message[1..3], &[0xff, 0xd8], "a JPEG's start");
    assert!(message.len() < 20_000, "{} bytes", message.len());
    assert!(tiles::message(300, (256, 144), &grey).is_none(), "the number fits a byte");
    let server = Server::start("t".into(), Arc::new(|| {}), Instant::now()).unwrap();
    assert!(server.read_back().is_none());
}

/// Only the sections that changed go to a phone; a new phone gets them all.
#[test]
fn a_phone_is_sent_what_changed() {
    let sections =
        Mutex::new(vec![Section { name: "jam", json: "1".into(), version: 1 }, Section { name: "clip", json: "null".into(), version: 1 }]);
    let mut sent = Vec::new();
    assert_eq!(news(&sections, &mut sent).as_deref(), Some(r#"{"set":{"jam":1,"clip":null}}"#));
    assert_eq!(news(&sections, &mut sent), None);
    engine::lock(&sections)[1] = Section { name: "clip", json: "2".into(), version: 2 };
    assert_eq!(news(&sections, &mut sent).as_deref(), Some(r#"{"set":{"clip":2}}"#));
}

#[test]
fn requests_are_read_for_their_path_token_and_key() {
    let head = "GET /ws?x=1&t=abc HTTP/1.1\r\nHost: h\r\nsec-websocket-key: k==\r\n\r\n";
    assert_eq!(parse(head), Some(Request { path: "/ws".into(), token: Some("abc".into()), socket_key: Some("k==".into()) }));
    assert_eq!(parse("GET / HTTP/1.1\r\n\r\n").unwrap().token, None);
    assert_eq!(parse("POST / HTTP/1.1\r\n\r\n"), None);
    assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
    let token = new_token();
    assert_eq!(token.len(), 32);
    assert_ne!(token, new_token());
}

/// A paired phone gets the page and a hello on its socket; a wrong token is closed with
/// `CLOSE_BAD_TOKEN`, and so is a paired phone once a new code is made.
#[test]
fn only_a_phone_with_the_token_is_let_in() {
    let woken = Arc::new(AtomicUsize::new(0));
    let wake: control::Wake = {
        let woken = woken.clone();
        Arc::new(move || {
            woken.fetch_add(1, Ordering::SeqCst);
        })
    };
    let server = Server::start("secret".into(), wake, Instant::now()).unwrap();
    let port = server.port();
    assert!(get(port, "/?t=secret").starts_with("HTTP/1.1 200"));
    assert!(get(port, "/font/inter").starts_with("HTTP/1.1 200"));
    assert!(get(port, "/elsewhere").starts_with("HTTP/1.1 404"));

    let mut stranger = phone_socket(port, "guess");
    match stranger.read() {
        Ok(Message::Close(Some(frame))) => assert_eq!(u16::from(frame.code), CLOSE_BAD_TOKEN),
        other => panic!("a wrong token must be closed, got {other:?}"),
    }

    let mut paired = phone_socket(port, "secret");
    let Ok(Message::Text(hello)) = paired.read() else { panic!("no hello") };
    assert!(hello.contains("Fraktvlizer"), "{hello}");
    let name = serde_json::from_str::<serde_json::Value>(&hello).unwrap()["name"].as_str().map(str::to_string);
    assert!(name.is_none_or(|name| !name.is_empty() && !name.ends_with(".local")), "the computer's name, plain");
    assert_eq!(server.phones(), 1);
    assert!(woken.load(Ordering::SeqCst) >= 1, "a phone coming wakes the UI");

    server.set_token("another");
    let closed = loop {
        match paired.read() {
            Ok(Message::Close(frame)) => break frame,
            Ok(_) => {}
            Err(e) => panic!("{e}"),
        }
    };
    assert_eq!(closed.map(|frame| u16::from(frame.code)), Some(CLOSE_BAD_TOKEN));
    let gone = Instant::now();
    while server.phones() > 0 && gone.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(server.phones(), 0, "a closed phone is no longer counted");
}

// Below: what a phone's message does to the app and what comes back (testing-gaps plan, step 4).

use crate::controls::{JamControl, LightsControl, Target};

/// A test app with a server that counts one phone, so `companion_publish` works the state out;
/// `state` reads what it published. No socket: what only the phone's thread does has its own test.
fn app_with_a_phone() -> crate::App {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let server = Server::start(new_token(), Arc::new(|| {}), app.start).unwrap();
    engine::lock(&server.shared.phones).push(SocketAddr::from(([127, 0, 0, 1], 1)));
    app.companion.server = Some(server);
    app
}

/// The sections published so far: each one's JSON and version, by name.
fn state(app: &crate::App) -> std::collections::HashMap<&'static str, (serde_json::Value, u64)> {
    let server = app.companion.server.as_ref().expect("a server");
    let sections = engine::lock(&server.shared.sections);
    sections.iter().map(|section| (section.name, (serde_json::from_str(&section.json).unwrap(), section.version))).collect()
}

/// The demo show, mended, with Launch on Bar and a picked clip (no text) that has values, an effect
/// with values and an own colour; returns its place.
fn show_with_a_picked_clip(app: &mut crate::App) -> (engine::Show, (usize, usize)) {
    let mut show = engine::Show::demo();
    show.launch = engine::Launch::Bar;
    let at = (0..show.layers.len())
        .flat_map(|layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column)))
        .find(|at| crate::clips::clip(&show, *at).is_some_and(|clip| !clip.params.is_empty() && clip.text.is_none()))
        .expect("a clip with values");
    let clip = show.layers[at.0].clips[at.1].as_mut().unwrap();
    clip.effects.push(engine::Effect::new("Kaleido").expect("an effect"));
    clip.colours.push(engine::Colour::from([0.5, 0.25, 1.0]));
    show.mend();
    app.clip_picked = Some(at);
    engine::lock(&app.tempo).auto = false;
    (show, at)
}

/// A phone's text as its thread reads it (`phone`): parsed, checked, then applied by the app.
/// Says where it stopped, so a refusal is known to be the one meant, not a typo in the test.
#[derive(Debug, PartialEq)]
enum Reached {
    NotParsed,
    NotChecked,
    App,
}

fn from_the_phone(app: &mut crate::App, show: &mut engine::Show, text: &str) -> Reached {
    let Ok(heard) = serde_json::from_str::<Said>(text) else { return Reached::NotParsed };
    let Some(act) = said::check(heard) else { return Reached::NotChecked };
    app.companion_one(act, show, 1.0);
    Reached::App
}

/// Which kind of `Act` this is: no wildcard, so a new kind breaks the build here and gets its round trip.
fn kind(act: &Act) -> &'static str {
    match act {
        Act::Value { .. } => "value",
        Act::Press(_) => "press",
        Act::Set(..) => "set",
        Act::Effect { .. } => "effect",
        Act::GoJam => "go_jam",
        Act::Autopilot { .. } => "autopilot",
        Act::Tap(_) => "tap",
    }
}

/// `companion_publish`: a value changed in the app shows in the next state, in its own section
/// alone; what didn't change keeps its version, so a phone isn't sent it again. With no phone
/// nothing is worked out, and a picked slot the show doesn't have is a null clip, not a panic.
#[test]
fn the_state_sent_follows_the_app() {
    let mut app = app_with_a_phone();
    let (mut show, at) = show_with_a_picked_clip(&mut app);
    app.jam.on = true;
    app.companion_publish(&show);
    let first = state(&app);
    for name in ["laptop", "jam", "clip", "masters", "tempo", "problems"] {
        assert!(first.contains_key(name), "{name} is sent");
    }
    app.companion_publish(&show);
    assert_eq!(state(&app), first, "nothing changed: nothing goes out again");

    type Sent = std::collections::HashMap<&'static str, (serde_json::Value, u64)>;
    fn bumped(before: &Sent, after: &Sent) -> Vec<&'static str> {
        let mut names: Vec<&'static str> =
            after.iter().filter(|(name, (_, version))| before[*name].1 != *version).map(|(name, _)| *name).collect();
        names.sort_unstable();
        names
    }
    show.master.opacity = 0.25;
    app.companion_publish(&show);
    let after = state(&app);
    assert_eq!(bumped(&first, &after), ["masters"]);
    assert_eq!(after["masters"].0["master"], 0.25);

    let before = after;
    show.layers[at.0].clips[at.1].as_mut().unwrap().params[0].value = 0.75;
    app.jam.heat = 0.5;
    app.companion_publish(&show);
    let after = state(&app);
    assert_eq!(bumped(&before, &after), ["clip", "jam"]);
    assert_eq!(after["clip"].0["values"][0]["value"], 0.75);
    assert_eq!(after["jam"].0["heat"], 0.5);

    let before = after;
    app.clip_picked = Some((99, 99));
    app.companion_publish(&show);
    assert_eq!(state(&app)["clip"].0, serde_json::Value::Null);
    assert_eq!(bumped(&before, &state(&app)), ["clip"]);

    let mut alone = crate::test_app(crate::Workspace::Perform);
    alone.companion.server = Some(Server::start(new_token(), Arc::new(|| {}), alone.start).unwrap());
    alone.companion_publish(&show);
    assert!(state(&alone).is_empty(), "no phone, no state worked out");
}

/// The phone is told the output's red problems, never a warning or a screen's frame rate, which changes each second.
#[test]
fn the_phone_hears_red_problems_but_no_frame_rates() {
    let mut app = crate::test_app(crate::Workspace::Perform);
    let mut setup = (*app.edits.published.1).clone();
    setup.screens =
        vec![output::Screen { off: false, ..output::Screen::new("A") }, output::Screen { off: false, ..output::Screen::new("B") }];
    app.edits.published.1 = Arc::new(setup);
    app.fps = vec![5.0, 60.0];
    app.gpu_problems = vec![("The GPU was lost".into(), true), ("A warning".into(), false)];
    assert!(app.output_problems(&app.edits.published.1, 60).iter().any(|problem| problem.text.contains("at 5 of 60 fps")));
    assert_eq!(app.phone_problems(), serde_json::json!(["The GPU was lost"]));
}

/// Every kind of `Act` and every target `said::check` lets through, as the page writes them
/// (`page.html` `say`): the phone's JSON changes the app or the show, and the next state says so.
#[test]
fn every_act_comes_back_in_the_state_sent() {
    let mut app = app_with_a_phone();
    let (mut show, (layer, column)) = show_with_a_picked_clip(&mut app);
    let effect = crate::clips::clip(&show, (layer, column)).unwrap().effects.len() - 1;
    let own = crate::clips::clip(&show, (layer, column)).unwrap().colours.len() - 1;
    app.workspace = crate::Workspace::Lights;
    let mut kinds = std::collections::BTreeSet::new();
    let mut say = |app: &mut crate::App, show: &mut engine::Show, message: serde_json::Value| {
        let act = serde_json::from_str::<Said>(&message.to_string()).ok().and_then(said::check);
        let act = act.unwrap_or_else(|| panic!("refused: {message}"));
        kinds.insert(kind(&act));
        app.companion_one(act, show, 1.0);
        app.companion_publish(show);
        state(app).into_iter().map(|(name, (json, _))| (name, json)).collect::<std::collections::HashMap<_, _>>()
    };
    let target = |target: Target| serde_json::to_value(target).unwrap();

    let got = say(&mut app, &mut show, serde_json::json!("go_jam"));
    assert_eq!((got["laptop"]["tab"].as_str(), got["laptop"]["jam"].as_bool()), (Some("Perform"), Some(true)));

    for (to, value, path, shown) in [
        (Target::MasterOpacity, 0.3, ["masters", "master"], 0.3),
        (Target::Lights(LightsControl::Master), 0.6, ["masters", "lights"], 0.6),
        (Target::Jam(JamControl::Heat), 0.9, ["jam", "heat"], 0.9),
        (Target::Jam(JamControl::Colour), 0.75, ["jam", "colour"], 0.5),
        (Target::Jam(JamControl::Light), 0.25, ["jam", "light"], -0.5),
    ] {
        let got = say(&mut app, &mut show, serde_json::json!({ "value": { "target": target(to), "value": value, "held": false } }));
        let sent = got[path[0]][path[1]].as_f64().unwrap();
        assert!((sent - shown).abs() < 1e-6, "{to:?}: {sent}");
    }
    let mut bpms = Vec::new();
    for value in [0.0, 1.0] {
        let got = say(&mut app, &mut show, serde_json::json!({ "value": { "target": "Bpm", "value": value, "held": false } }));
        bpms.push(got["tempo"]["bpm"].as_f64().unwrap());
        assert_eq!(bpms.last().copied(), Some(engine::lock(&app.tempo).bpm));
    }
    assert!(bpms[0] < bpms[1], "{bpms:?}");

    // the picked clip's values, with the stamp the page was drawn from
    let stamp = state::stamp(&show, Some((layer, column)));
    for (to, value) in [
        (Target::ClipParam { layer, column, param: 0 }, 0.33),
        (Target::ClipEffect { layer, column, effect, param: 0 }, 0.66),
        (Target::Colour { layer: Some(layer), column: Some(column), effect: None, colour: Some(own), channel: 1 }, 0.4),
    ] {
        let said = serde_json::json!({ "value": { "target": target(to), "value": value, "held": true, "stamp": stamp } });
        let got = say(&mut app, &mut show, said);
        let sent = match to {
            Target::ClipParam { .. } => &got["clip"]["values"][0]["value"],
            Target::ClipEffect { .. } => &got["clip"]["effects"][effect]["values"][0]["value"],
            _ => &got["clip"]["colours"][own]["channels"][1]["value"],
        };
        assert!((sent.as_f64().unwrap() - value).abs() < 1e-6, "{to:?}: {sent}");
    }
    let got = say(&mut app, &mut show, serde_json::json!({ "effect": { "stamp": stamp, "effect": effect, "on": false } }));
    assert_eq!(got["clip"]["effects"][effect]["on"], false);

    // presses: a pick waits for the bar and is called off; votes, a star, a vibe focus, Reroll
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": { "Pick": 4 } } } }));
    assert_eq!(got["jam"]["queued"]["tile"], 4);
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": "Unpick" } } }));
    assert_eq!(got["jam"]["queued"], serde_json::Value::Null);
    let tile = |got: &std::collections::HashMap<&str, serde_json::Value>, n: usize| {
        got["jam"]["tiles"].as_array().unwrap().iter().find(|tile| tile["tile"] == n).cloned().unwrap()
    };
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": { "More": 2 } } } }));
    assert_eq!(tile(&got, 2)["vote"], 1);
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": { "Star": 1 } } } }));
    assert_eq!(tile(&got, 1)["star"], true);
    let before = tile(&got, 5);
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": { "Less": 5 } } } }));
    // the vote stays with the look voted down; the place shows the new one, unvoted
    assert_ne!(tile(&got, 5)["label"], before["label"], "a Less redraws the tile");
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": { "Focus": 1 } } } }));
    assert_eq!(got["jam"]["focus"], 1);
    let before = got["jam"]["tiles"].clone();
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Jam": "Reroll" } } }));
    assert_ne!(got["jam"]["tiles"], before, "Reroll deals new tiles");
    // Autopilot is off: its Skip passes the check and changes nothing the page shows
    let before = got;
    let got = say(&mut app, &mut show, serde_json::json!({ "press": { "target": { "Autopilot": "Skip" } } }));
    assert_eq!(got, before);

    // sets, each sent twice: a set never flips back
    for (to, path) in [(Target::AutoTempo, ["tempo", "auto"]), (Target::BlackoutToggle, ["masters", "blackout"])] {
        for on in [true, true, false, false] {
            let got = say(&mut app, &mut show, serde_json::json!({ "set": { "target": target(to), "on": on } }));
            assert_eq!(got[path[0]][path[1]], on, "{to:?} set {on}");
        }
    }
    // each Autopilot set on its own, whichever mode shows (Jam does here)
    for jam in [false, true] {
        for on in [true, true, false, false] {
            let got = say(&mut app, &mut show, serde_json::json!({ "autopilot": { "jam": jam, "on": on } }));
            assert_eq!(got["masters"]["autopilot"][jam as usize], on, "jam {jam} set {on}");
            assert_eq!(got["masters"]["autopilot"][!jam as usize], false, "the other stays");
        }
    }
    for on in [true, true, false, false] {
        let got = say(&mut app, &mut show, serde_json::json!({ "set": { "target": { "Jam": { "Lock": 2 } }, "on": on } }));
        assert_eq!(got["jam"]["locks"][2], on, "lock set {on}");
    }

    // taps go by the phone's clock (`phone` hands them over without `check`): 500 ms apart is 120 BPM
    let mut clock = Clock::default();
    clock.sample(10.0, 110_000.0, 10.0, Instant::now());
    engine::lock(&app.tempo).auto = false;
    for (phone_ms, now) in [(110_500.0, 10.6), (111_000.0, 11.1)] {
        let tap = Act::Tap(clock.tap(phone_ms, now));
        kinds.insert(kind(&tap));
        app.companion_one(tap, &mut show, now);
    }
    app.companion_publish(&show);
    assert!((state(&app)["tempo"].0["bpm"].as_f64().unwrap() - 120.0).abs() < 1e-6);

    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["autopilot", "effect", "go_jam", "press", "set", "tap", "value"],
        "every kind of Act"
    );
    let mut mended = show.clone();
    mended.mend();
    assert_eq!(mended, show, "what landed is what mend would leave");
}

/// What the phone sends comes over the network: nothing it says may panic, put a NaN or an
/// out-of-range number into the show, or reach a slot, effect or colour the page wasn't drawn
/// from. Each bad message is a good one with one thing changed, and says where it is stopped.
#[test]
fn what_a_phone_sends_never_breaks_the_show() {
    let mut app = app_with_a_phone();
    let (mut show, (layer, column)) = show_with_a_picked_clip(&mut app);
    app.jam.on = true;
    let stamp = state::stamp(&show, Some((layer, column)));
    let jam_of = |app: &crate::App| (app.jam.heat, app.jam.colour, app.jam.light, app.jam.locks, app.jam.focus, app.jam.queued.is_some());
    let value = |target: serde_json::Value, value: serde_json::Value| {
        serde_json::json!({ "value": { "target": target, "value": value, "stamp": stamp } }).to_string()
    };
    let param = |param: serde_json::Value| serde_json::json!({ "ClipParam": { "layer": layer, "column": column, "param": param } });
    let huge = serde_json::json!(usize::MAX);
    let long = "A".repeat(15_000);

    // the good ones these are made from all land
    assert_eq!(from_the_phone(&mut app, &mut show, &value(param(0.into()), 0.5.into())), Reached::App);
    assert_eq!(from_the_phone(&mut app, &mut show, &value(serde_json::json!({ "Jam": "Heat" }), 0.5.into())), Reached::App);
    let before = (show.clone(), jam_of(&app));

    let bad: Vec<(String, Reached)> = vec![
        // not JSON the page writes: wrong types, negative or fractional indices, unknown targets
        (value(param(0.into()), "0.9".into()), Reached::NotParsed),
        (value(param(0.into()), serde_json::Value::Null), Reached::NotParsed),
        (value(param(0.into()), serde_json::json!([0.9])), Reached::NotParsed),
        (value(param(serde_json::json!(-1)), 0.9.into()), Reached::NotParsed),
        (value(param(serde_json::json!(1.5)), 0.9.into()), Reached::NotParsed),
        (value(param(serde_json::json!(1e30)), 0.9.into()), Reached::NotParsed),
        (value(serde_json::json!({ "Nothing": 0 }), 0.9.into()), Reached::NotParsed),
        (value(serde_json::json!(long), 0.9.into()), Reached::NotParsed),
        (r#"{"value":{"target":"MasterOpacity","value":NaN}}"#.into(), Reached::NotParsed),
        (r#"{"value":{"target":"MasterOpacity","value":0.9,"stamp":1e20}}"#.into(), Reached::NotParsed),
        (r#"{"set":{"target":"AutoTempo","on":"yes"}}"#.into(), Reached::NotParsed),
        (format!(r#"{{"effect":{{"stamp":{stamp},"effect":-1,"on":false}}}}"#), Reached::NotParsed),
        (format!(r#"{{"press":{{"target":{{"Jam":{{"Pick":"{long}"}}}}}}}}"#), Reached::NotParsed),
        (format!("{}{}", "[".repeat(200), "]".repeat(200)), Reached::NotParsed),
        // past what the check lets through: infinite values, targets the page has no business with
        (value(param(0.into()), serde_json::json!(1e39)), Reached::NotChecked),
        (value(param(0.into()), serde_json::json!(-1e39)), Reached::NotChecked),
        (value("MasterSpeed".into(), 0.9.into()), Reached::NotChecked),
        (value(serde_json::json!({ "LayerOpacity": 0 }), 0.9.into()), Reached::NotChecked),
        (value(serde_json::json!({ "Jam": "Hue" }), 0.9.into()), Reached::NotChecked),
        (
            value(
                serde_json::to_value(Target::Colour { layer: None, column: None, effect: None, colour: None, channel: 0 }).unwrap(),
                0.9.into(),
            ),
            Reached::NotChecked,
        ),
        (
            value(
                serde_json::to_value(Target::Colour { layer: Some(layer), column: None, effect: Some(0), colour: Some(0), channel: 0 })
                    .unwrap(),
                0.9.into(),
            ),
            Reached::NotChecked,
        ),
        (
            value(
                serde_json::to_value(Target::Colour {
                    layer: Some(layer),
                    column: Some(column),
                    effect: None,
                    colour: Some(0),
                    channel: 3,
                })
                .unwrap(),
                0.9.into(),
            ),
            Reached::NotChecked,
        ),
        (r#"{"value":{"target":{"ClipParam":{"layer":0,"column":0,"param":0}},"value":0.9}}"#.into(), Reached::NotChecked),
        (r#"{"press":{"target":{"Jam":{"Pick":8}}}}"#.into(), Reached::NotChecked),
        (format!(r#"{{"press":{{"target":{{"Jam":{{"Less":{huge}}}}}}}}}"#), Reached::NotChecked),
        (r#"{"press":{"target":{"Jam":{"Focus":99}}}}"#.into(), Reached::NotChecked),
        (r#"{"press":{"target":"StopAll"}}"#.into(), Reached::NotChecked),
        (r#"{"press":{"target":{"Deck":0}}}"#.into(), Reached::NotChecked),
        (r#"{"set":{"target":{"Bypass":0},"on":true}}"#.into(), Reached::NotChecked),
        (r#"{"set":{"target":{"Jam":{"Lock":4}},"on":true}}"#.into(), Reached::NotChecked),
        (r#"{"watch":{"tiles":true}}"#.into(), Reached::NotChecked),
        // checked, but naming nothing the page was drawn from: the app leaves the show alone
        (value(param(huge.clone()), 0.9.into()), Reached::App),
        (value(param(99.into()), 0.9.into()), Reached::App),
        (
            value(serde_json::json!({ "ClipEffect": { "layer": layer, "column": column, "effect": huge, "param": 0 } }), 0.9.into()),
            Reached::App,
        ),
        (
            value(serde_json::json!({ "ClipEffect": { "layer": layer, "column": column, "effect": 0, "param": 99 } }), 0.9.into()),
            Reached::App,
        ),
        (
            value(
                serde_json::to_value(Target::Colour {
                    layer: Some(layer),
                    column: Some(column),
                    effect: None,
                    colour: Some(99),
                    channel: 0,
                })
                .unwrap(),
                0.9.into(),
            ),
            Reached::App,
        ),
        (
            value(
                serde_json::to_value(Target::Colour {
                    layer: Some(layer),
                    column: Some(column),
                    effect: Some(99),
                    colour: Some(0),
                    channel: 0,
                })
                .unwrap(),
                0.9.into(),
            ),
            Reached::App,
        ),
        (value(serde_json::json!({ "ClipParam": { "layer": layer + 1, "column": column, "param": 0 } }), 0.9.into()), Reached::App),
        (value(serde_json::json!({ "ClipParam": { "layer": layer, "column": huge, "param": 0 } }), 0.9.into()), Reached::App),
        (serde_json::json!({ "value": { "target": param(0.into()), "value": 0.9, "stamp": stamp ^ 1 } }).to_string(), Reached::App),
        (format!(r#"{{"effect":{{"stamp":{stamp},"effect":{huge},"on":false}}}}"#), Reached::App),
        (format!(r#"{{"effect":{{"stamp":{},"effect":0,"on":false}}}}"#, stamp ^ 1), Reached::App),
    ];
    for (text, stopped) in bad {
        let reached = from_the_phone(&mut app, &mut show, &text);
        let shown: String = text.chars().take(160).collect();
        assert_eq!(reached, stopped, "{shown}");
        assert!(show == before.0 && jam_of(&app) == before.1, "changed by {shown}");
    }

    // Jam's values only while Jam shows in Perform
    app.workspace = crate::Workspace::Lights;
    for jam in ["Heat", "Colour", "Light"] {
        assert_eq!(from_the_phone(&mut app, &mut show, &value(serde_json::json!({ "Jam": jam }), 0.9.into())), Reached::App);
    }
    assert_eq!(from_the_phone(&mut app, &mut show, r#"{"press":{"target":{"Jam":"Reroll"}}}"#), Reached::App);
    assert_eq!(from_the_phone(&mut app, &mut show, r#"{"set":{"target":{"Jam":{"Lock":0}},"on":true}}"#), Reached::App);
    assert_eq!(jam_of(&app), before.1, "Jam isn't showing");
    app.workspace = crate::Workspace::Perform;

    // out of range: clamped to the 0..1 every target takes
    for (said, clamped) in [(-2.0, 0.0), (5.0, 1.0), (f64::from(f32::MAX), 1.0), (-0.0, 0.0)] {
        assert_eq!(from_the_phone(&mut app, &mut show, &value(param(0.into()), said.into())), Reached::App);
        assert_eq!(from_the_phone(&mut app, &mut show, &value("MasterOpacity".into(), said.into())), Reached::App);
        assert_eq!(from_the_phone(&mut app, &mut show, &value("Bpm".into(), said.into())), Reached::App);
        let landed = crate::clips::clip(&show, (layer, column)).unwrap().params[0].value;
        assert_eq!((landed, show.master.opacity), (clamped as f32, clamped as f32), "{said}");
        assert!(engine::lock(&app.tempo).bpm.is_finite());
        let mut mended = show.clone();
        mended.mend();
        assert_eq!(mended, show, "{said} leaves the show as mend would");
    }

    // a wild clock: a pong from the future or the far past is no sample, a tap stays within a second of now
    let mut clock = Clock::default();
    let at = Instant::now();
    for (laptop, phone) in [(1e308, 1.0), (-1e308, 1.0), (1.0, 1e308), (1.0, -1e308), (f64::INFINITY, 0.0)] {
        clock.sample(laptop, phone, 2.0, at);
    }
    assert!(clock.offset().is_none_or(f64::is_finite));
    clock.sample(1.9, 1e300, 2.0, at);
    for phone in [1e308, -1e308, 0.0, f64::MAX] {
        assert!(clock.tap(phone, 2.0).is_none_or(|tap| (1.0..=2.0).contains(&tap)), "{phone}");
    }

    let mut mended = show.clone();
    mended.mend();
    assert_eq!(mended, show);
    // a NaN would go out as null: every value the page is sent is a number
    app.companion_publish(&show);
    let clip = state(&app)["clip"].0.clone();
    assert!(clip["values"].as_array().unwrap().iter().all(|value| value["value"].is_number()), "{clip}");
}

/// What only the phone's thread sees: a binary message and garbage are ignored and the phone
/// stays; a message over `MOST_SAID` closes that phone, and the next one still gets in.
#[test]
fn a_phone_saying_too_much_is_closed_and_the_next_gets_in() {
    let server = Server::start("loud".into(), Arc::new(|| {}), Instant::now()).unwrap();
    let port = server.port();
    let mut phone = phone_socket(port, "loud");
    let Ok(Message::Text(_)) = phone.read() else { panic!("no hello") };
    phone.send(Message::binary(vec![0u8; 100])).unwrap();
    phone.send(Message::text("{{{ not json")).unwrap();
    phone.send(Message::text(r#"{"value":{"target":"MasterOpacity","value":"loud"}}"#)).unwrap();
    phone.send(Message::text(r#""go_jam""#)).unwrap();
    let waited = Instant::now();
    let mut acts = Vec::new();
    while acts.is_empty() && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
        acts = server.acts();
    }
    assert_eq!(acts, [Act::GoJam], "garbage before it was skipped, not acted on");
    assert_eq!(server.phones(), 1);

    let too_long = serde_json::json!({ "value": { "target": "MasterOpacity", "value": 0.5, "pad": "x".repeat(MOST_SAID) } });
    // the server may close before the whole message is written
    let _ = phone.send(Message::text(too_long.to_string()));
    let waited = Instant::now();
    while server.phones() > 0 && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.phones(), 0, "too long: that phone is closed");
    assert!(server.acts().is_empty(), "and nothing it said is acted on");

    let mut next = phone_socket(port, "loud");
    let Ok(Message::Text(hello)) = next.read() else { panic!("no hello for the next phone") };
    assert!(hello.contains("Fraktvlizer"));
}

/// Only the newest set of tile pictures waiting is encoded: older ones were never worth sending.
#[test]
fn only_the_newest_tiles_are_encoded() {
    let server = Server::start(new_token(), Arc::new(|| {}), Instant::now()).unwrap();
    let (cells_in, cells) = std::sync::mpsc::channel();
    assert!(tiles::encode(&cells, &server.shared).is_none(), "nothing waiting, nothing done");
    let grey = vec![128u8; 16 * 9 * 4];
    let set = |numbers: &[usize]| output::Cells { size: (16, 9), pictures: numbers.iter().map(|n| (*n, grey.clone())).collect() };
    cells_in.send(set(&[0, 1, 2])).unwrap();
    cells_in.send(set(&[4, 5])).unwrap();
    assert!(tiles::encode(&cells, &server.shared).is_some());
    let tiles = engine::lock(&server.shared.tiles);
    assert_eq!(tiles.version, 1);
    assert_eq!(tiles.messages.iter().map(|message| message[0]).collect::<Vec<_>>(), [4, 5]);
}

/// An FFGL plugin's values reach the phone as the laptop's card reads them, each under the target of
/// its own place; one no slider shows (text, a file) is left out. Made up, no plugin found or loaded.
#[test]
fn a_plugins_values_are_listed_for_the_phone() {
    use engine::ffgl::{ParamInfo, ParamKind, PluginInfo, PluginKind};
    let param = |name: &str, kind: ParamKind, default: f32| ParamInfo { name: name.into(), kind, default };
    let info = PluginInfo {
        name: "Kaleido Pro".into(),
        id: "KPro".into(),
        kind: PluginKind::Effect,
        params: vec![
            param("Segments", ParamKind::Whole { min: 2.0, max: 12.0 }, 0.4),
            param("Label", ParamKind::Unsupported(100), 0.0),
            param("Mirror edges", ParamKind::Toggle, 1.0),
        ],
    };
    let params = [engine::Param::new(0.5), engine::Param::new(0.0), engine::Param::new(1.0)];
    let target = |param| crate::controls::Target::ClipEffect { layer: 1, column: 2, effect: 0, param };
    let values = state::plugin_values(&info, &params, target);
    let said: Vec<(&str, &str, f64)> = values
        .iter()
        .map(|value| (value["name"].as_str().unwrap(), value["text"].as_str().unwrap(), value["default"].as_f64().unwrap()))
        .collect();
    assert_eq!(said, [("Segments", "7", 0.4000000059604645), ("Mirror edges", "On", 1.0)]);
    assert_eq!(values[1]["target"], serde_json::to_value(target(2)).unwrap(), "the toggle keeps its place past the text");
}
