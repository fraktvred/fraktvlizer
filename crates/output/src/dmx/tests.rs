use super::*;
use crate::{Channel, Curve, Feature, Fixture, FixtureDef, Mode, Sample};

fn channel(feature: Feature, cell: u16) -> Channel {
    Channel { feature, cell, fine: false, home: 0, slots: Vec::new() }
}

fn rgb_par() -> FixtureDef {
    let channels = vec![channel(Feature::Red, 0), channel(Feature::Green, 0), channel(Feature::Blue, 0)];
    FixtureDef { key: "par".into(), modes: vec![Mode { name: "3 ch".into(), channels }], ..FixtureDef::default() }
}

/// A bar of `cells` RGB pixels.
fn bar(cells: u16) -> FixtureDef {
    let channels = (0..cells).flat_map(|c| [Feature::Red, Feature::Green, Feature::Blue].map(|f| channel(f, c))).collect();
    FixtureDef { key: "bar".into(), modes: vec![Mode { name: "px".into(), channels }], ..FixtureDef::default() }
}

fn rig(fixtures: Vec<Fixture>) -> Rig {
    Rig { bridges: vec![crate::Bridge::default()], fixtures, definitions: vec![rgb_par(), bar(4)], ..Rig::default() }
}

/// A frame of these cell colours, nothing else.
fn picture(colours: &[[u8; 3]]) -> Frame<'_> {
    Frame { colours, ..Frame::default() }
}

fn linear(definition: &str, mode: &str, address: u16, sample: Sample) -> Fixture {
    Fixture { definition: definition.into(), mode: mode.into(), address, sample, curve: Curve::Linear, smooth: 0.0, ..Fixture::default() }
}

/// The dev setup for `cargo run -p fraktvlizer show.json crates/output/tests/lights.output.json`: a par and
/// an 8-pixel bar broadcast on Art-Net universe 1 (watch it in an Art-Net monitor).
#[test]
fn the_dev_lights_setup_loads() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lights.output.json");
    let setup = Setup::load(&path).unwrap();
    assert_eq!((setup.rig.fixtures.len(), cells(&setup.rig).len(), setup.rig.clashes().len()), (2, 9, 0));
}

#[test]
fn a_line_has_one_cell_per_pixel_from_its_first_end() {
    let rig = rig(vec![linear("bar", "px", 1, Sample::Line { from: [0.0, 0.5], to: [1.0, 0.5] })]);
    let cells = cells(&rig);
    let centres: Vec<f32> = cells.iter().map(|c| c.rect[0] + c.rect[2] / 2.0).collect();
    assert_eq!(centres, [0.125, 0.375, 0.625, 0.875]);
}

#[test]
fn colours_land_on_their_channels_with_trim_curve_and_white() {
    let mut rig = rig(vec![linear("par", "3 ch", 10, Sample::Point([0.5, 0.5]))]);
    let sent = universes(&rig, picture(&[[255, 0, 128]]), &mut Values::default(), 0.0);
    assert_eq!(sent[0].0, 1);
    assert_eq!(&sent[0].1[9..12], &[255, 0, 128]);
    rig.fixtures[0].trim = 0.5;
    rig.fixtures[0].curve = Curve::Dimmer;
    let sent = universes(&rig, picture(&[[255, 255, 255]]), &mut Values::default(), 0.0);
    assert_eq!(&sent[0].1[9..12], &[128, 128, 128], "trim halves full white");
    // an RGBW light: the grey common to all three goes to white
    rig.definitions[0].modes[0].channels.push(channel(Feature::White, 0));
    (rig.fixtures[0].trim, rig.fixtures[0].curve) = (1.0, Curve::Linear);
    let sent = universes(&rig, picture(&[[255, 128, 128]]), &mut Values::default(), 0.0);
    assert_eq!(&sent[0].1[9..13], &[127, 0, 0, 128]);
    // a chase that has this light dark
    let dark = crate::Light { picture: 0.0, ..crate::UNTOUCHED };
    let sent = universes(&rig, Frame { shapes: &[dark], ..picture(&[[255, 128, 128]]) }, &mut Values::default(), 0.0);
    assert_eq!(&sent[0].1[9..13], &[0, 0, 0, 0]);
}

#[test]
fn smooth_eases_towards_a_new_colour_and_a_missing_definition_sends_nothing() {
    let mut rig = rig(vec![linear("par", "3 ch", 1, Sample::Point([0.5, 0.5])), linear("gone", "x", 4, Sample::Point([0.0, 0.0]))]);
    rig.fixtures[0].smooth = 1.0;
    let mut values = Values::default();
    universes(&rig, picture(&[[0, 0, 0]]), &mut values, 0.0);
    let sent = universes(&rig, picture(&[[255, 0, 0]]), &mut values, 0.5);
    assert!((150..=170).contains(&sent[0].1[0]), "a time constant later about two thirds: {}", sent[0].1[0]);
    assert_eq!(sent[0].1[3..6], [0, 0, 0]);
}

/// A moving head: dimmer, red, green, blue, strobe (no speeds known), pan, tilt.
fn mover() -> FixtureDef {
    let channels = [Feature::Dimmer, Feature::Red, Feature::Green, Feature::Blue, Feature::Strobe, Feature::Pan, Feature::Tilt]
        .map(|f| channel(f, 0))
        .to_vec();
    FixtureDef {
        key: "mover".into(),
        kind: crate::LightKind::Mover,
        modes: vec![Mode { name: "7 ch".into(), channels }],
        ..FixtureDef::default()
    }
}

fn staged(rig: &Rig, live: LightsLive, master: f32, blackout: bool, colour: [u8; 3]) -> [u8; 512] {
    let mut universes = universes(rig, picture(&[colour, colour]), &mut Values::default(), 0.0);
    let stage = Stage { live, master, blackout, now: 0.0, cap: 3.0, flashes: &mut Vec::new() };
    last_stage(rig, &mut universes, stage);
    universes[0].1
}

#[test]
fn the_live_controls_act_on_light_and_leave_the_beams_where_they_point() {
    let mut rig = rig(vec![linear("par", "3 ch", 1, Sample::Point([0.5, 0.5])), linear("mover", "7 ch", 4, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(mover());
    rig.fixtures[1].drivers = vec![
        crate::FeatureDriver { feature: Feature::Pan, driver: crate::Driver::Fixed(0.25), mirrored: false },
        crate::FeatureDriver { feature: Feature::Tilt, driver: crate::Driver::Fixed(0.75), mirrored: false },
    ];
    let lit = staged(&rig, LightsLive::default(), 1.0, false, [200, 100, 0]);
    assert_eq!((&lit[0..3], &lit[3..7], &lit[8..10]), (&[200, 100, 0][..], &[200, 255, 128, 0][..], &[64, 191][..]));
    for (live, blackout) in [(LightsLive { dark: true, ..LightsLive::default() }, false), (LightsLive::default(), true)] {
        let out = staged(&rig, live, 1.0, blackout, [200, 100, 0]);
        assert_eq!((&out[0..3], out[3]), (&[0, 0, 0][..], 0), "Dark and Blackout take every light out");
        assert_eq!(&out[8..10], &[64, 191], "and leave pan and tilt where they were");
    }
    let half = staged(&rig, LightsLive::default(), 0.5, false, [200, 100, 0]);
    assert_eq!((&half[0..3], half[3], half[4]), (&[100, 50, 0][..], 100, 255), "the master dims the dimmer, else the colours");
    let white = staged(&rig, LightsLive { full_white: true, ..LightsLive::default() }, 1.0, false, [0, 0, 0]);
    assert_eq!((&white[0..3], &white[3..7]), (&[255, 255, 255][..], &[255, 255, 255, 255][..]));
    let movers = staged(&rig, LightsLive { movers_off: true, ..LightsLive::default() }, 1.0, false, [200, 100, 0]);
    assert_eq!((movers[0], movers[3], &movers[8..10]), (200, 0, &[64, 191][..]), "Movers off: the head dark, the par lit");
    let house = staged(&rig, LightsLive { house: true, ..LightsLive::default() }, 1.0, false, [0, 0, 255]);
    assert_eq!(&house[0..3], &[255, 184, 107], "warm white whatever the picture");
}

/// A mover alone at address 1 (pan 6, tilt 7) with these drivers.
fn one_mover(drivers: Vec<crate::FeatureDriver>) -> Rig {
    let mut rig = rig(vec![linear("mover", "7 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(mover());
    rig.fixtures[0].drivers = drivers;
    rig
}

fn drives(feature: Feature, driver: crate::Driver) -> crate::FeatureDriver {
    crate::FeatureDriver { feature, driver, mirrored: false }
}

/// A Saw LFO over 4 beats from 0 to 1.
fn saw() -> crate::Driver {
    let modulation = engine::Modulation {
        source: engine::Source::Lfo,
        amount: 1.0,
        shape: engine::Shape::Saw,
        beats: 4.0,
        gate: 0.0,
        ..Default::default()
    };
    crate::Driver::Modulator(engine::Param { value: 0.0, modulation: Some(modulation) })
}

fn at_beat(rig: &Rig, beat: f32, held: &[Held]) -> [u8; 512] {
    let signals = engine::Signals { beat, ..engine::Signals::default() };
    universes(rig, Frame { colours: &[[255, 255, 255]], signals, held, ..Frame::default() }, &mut Values::default(), 0.0)[0].1
}

/// A modulator follows the frame's beat; mirrored it runs the other way; a held input wins over both.
#[test]
fn a_modulator_follows_the_beat_mirrored_runs_the_other_way_and_a_held_input_wins() {
    let mut rig = one_mover(vec![drives(Feature::Pan, saw()), crate::FeatureDriver { mirrored: true, ..drives(Feature::Tilt, saw()) }]);
    let quarter = at_beat(&rig, 1.0, &[]);
    assert_eq!((quarter[5], quarter[6]), (64, 191), "a quarter of the way along, and three quarters mirrored");
    let held = [Held { light: 0, feature: Feature::Pan, value: 1.0 }];
    assert_eq!(at_beat(&rig, 1.0, &held)[5], 255);
    assert_eq!(at_beat(&rig, 1.0, &[Held { light: 1, ..held[0].clone() }])[5], 64, "another light's input leaves it");
    rig.fixtures[0].swap = true;
    let swapped = at_beat(&rig, 1.0, &[]);
    assert_eq!((swapped[5], swapped[6]), (191, 64), "swapped, pan takes tilt's driver");
}

/// Whatever drives pan (Fixed at either end, a modulator, its home, a held input, Test limits), its
/// value stays inside the limits, inverted or not.
#[test]
fn pan_never_leaves_its_limits_whatever_drives_it() {
    let (low, high) = ((0.2f32 * 255.0).floor() as u8, (0.6f32 * 255.0).ceil() as u8);
    for invert in [false, true] {
        for driver in [Some(crate::Driver::Fixed(0.0)), Some(crate::Driver::Fixed(1.0)), Some(saw()), None] {
            let mut rig = one_mover(driver.map(|d| vec![drives(Feature::Pan, d)]).unwrap_or_default());
            rig.fixtures[0].pan_limits = [0.2, 0.6];
            rig.fixtures[0].invert[0] = invert;
            for beat in [0.0, 1.0, 3.99] {
                for held in [vec![], vec![Held { light: 0, feature: Feature::Pan, value: 1.0 }]] {
                    let pan = at_beat(&rig, beat, &held)[5];
                    assert!((low..=high).contains(&pan), "{pan} outside {low}..{high}");
                }
            }
            for second in 0..16 {
                let mut universes = universes(&rig, picture(&[[0, 0, 0]]), &mut Values::default(), 0.0);
                let live = LightsLive { test_limits: Some(0), ..LightsLive::default() };
                let now = second as f64 * 0.5;
                last_stage(&rig, &mut universes, Stage { live, master: 1.0, blackout: false, now, cap: 3.0, flashes: &mut Vec::new() });
                let pan = universes[0].1[5];
                assert!((low..=high).contains(&pan), "Test limits at {now} s: {pan}");
            }
        }
    }
}

/// A colour wheel driven by the picture takes the nearest slot, keeps it a beat before it turns, and
/// holds it with the light dark below Dark below.
#[test]
fn a_colour_wheel_takes_the_nearest_slot_and_holds_it() {
    let slot =
        |from: u8, name: &str, colour: [u8; 3]| crate::Slot { from, to: from + 9, name: name.into(), colour: Some(colour), hz: None };
    let wheel = Channel {
        slots: vec![slot(0, "White", [255; 3]), slot(10, "Red", [255, 0, 0]), slot(20, "Blue", [0, 0, 255])],
        ..channel(Feature::ColourWheel, 0)
    };
    let mut rig = rig(vec![linear("spot", "2 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(FixtureDef {
        key: "spot".into(),
        modes: vec![Mode { name: "2 ch".into(), channels: vec![channel(Feature::Dimmer, 0), wheel] }],
        ..FixtureDef::default()
    });
    let mut values = Values::default();
    let mut send = |beat: f32, colour: [u8; 3]| {
        let signals = engine::Signals { beat, ..engine::Signals::default() };
        universes(&rig, Frame { colours: &[colour], signals, ..Frame::default() }, &mut values, 0.0)[0].1
    };
    assert_eq!(send(0.0, [200, 10, 0])[1], 14, "a dim red finds Red (10..19)");
    assert_eq!(send(0.5, [0, 0, 255])[1], 14, "held under a beat");
    assert_eq!(send(1.5, [0, 0, 255])[1], 24, "then it turns to Blue");
    let dark = send(5.0, [10, 0, 0]);
    assert_eq!((dark[0], dark[1]), (0, 24), "too dark: the light out, the wheel where it was");
    assert_eq!(send(5.1, [200, 200, 200])[1], 4, "pale picks White at once after the hold");
}

/// Test's Chase lights one light at a time whatever the picture; Flash picked flashes only that one.
#[test]
fn test_chase_and_flash_light_one_light_over_the_picture() {
    let rig = rig(vec![linear("par", "3 ch", 1, Sample::Point([0.2, 0.5])), linear("par", "3 ch", 4, Sample::Point([0.8, 0.5]))]);
    let send = |test, now| {
        let mut universes = universes(&rig, picture(&[[0, 0, 255], [0, 0, 255]]), &mut Values::default(), 0.0);
        let live = LightsLive { test: Some(test), ..LightsLive::default() };
        last_stage(&rig, &mut universes, Stage { live, master: 1.0, blackout: false, now, cap: 3.0, flashes: &mut Vec::new() });
        universes[0].1
    };
    let first = send(LightTest::Chase, 0.1);
    assert_eq!((&first[0..3], &first[3..6]), (&[255, 255, 255][..], &[0, 0, 0][..]));
    assert_eq!(&send(LightTest::Chase, 0.6)[0..6], &[0, 0, 0, 255, 255, 255], "half a second on, the next");
    assert_eq!(&send(LightTest::Flash(1), 0.2)[0..6], &[0, 0, 0, 255, 255, 255]);
    assert_eq!(&send(LightTest::Flash(1), 0.7)[0..6], &[0; 6], "the second half of each second dark");
}

/// A send without a picture keeps every channel that makes no light where the last send had it.
#[test]
fn without_a_picture_pan_and_tilt_stay_where_they_were() {
    let rig = one_mover(vec![drives(Feature::Pan, saw())]);
    let signals = engine::Signals { beat: 2.0, ..engine::Signals::default() };
    let before = universes(&rig, Frame { colours: &[[255, 0, 0]], signals, ..Frame::default() }, &mut Values::default(), 0.0);
    let mut dark = universes(&rig, Frame::default(), &mut Values::default(), 0.0);
    assert_ne!(dark[0].1[5], before[0].1[5], "without signals the modulator would rest elsewhere");
    keep_still(&rig, &before, &mut dark);
    assert_eq!((dark[0].1[5], dark[0].1[0], dark[0].1[1]), (before[0].1[5], 0, 0), "pan kept, the light dark");
}

/// The sender running against the newest setup: with nothing sampled it sends dark at the bridge's rate,
/// Full white lights it at once, and closing sends a last dark frame and stops. (The only test that
/// runs the thread: closing is one per process.)
#[test]
fn the_sender_sends_live_controls_at_once_and_dark_when_closing() {
    let setup: SharedSetup =
        Arc::new(Mutex::new(Arc::new(Setup { rig: rig(vec![linear("par", "3 ch", 1, Sample::Point([0.5, 0.5]))]), ..Setup::default() })));
    let live: SharedLightsLive = Default::default();
    let show: engine::SharedShow = Default::default();
    let (sent, got) = std::sync::mpsc::channel();
    let sink: Sink = Box::new(move |_, ports| {
        let _ = sent.send(ports.to_vec());
    });
    let lights: SharedLights = Default::default();
    let kept: SharedSent = Default::default();
    start(
        &lights,
        Newest { setup, show, live: live.clone(), sent: kept.clone(), held: Default::default(), pads: Default::default() },
        sink,
    );
    let first = got.recv_timeout(Duration::from_secs(2)).expect("the bridge sends");
    assert_eq!((first[0].0, &first[0].1[..3]), (0, &[0, 0, 0][..]), "port 0, dark with nothing playing");
    engine::lock(&live).full_white = true;
    let lit = std::iter::from_fn(|| got.recv_timeout(Duration::from_secs(2)).ok()).find(|p| p[0].1[0] == 255);
    assert!(lit.is_some(), "Full white reaches the lights without waiting for a frame");
    assert_eq!(engine::lock(&kept).universe(1)[0], 255, "what went out is kept for the Lights tab");
    let started = Instant::now();
    crate::lights_closing();
    assert!(started.elapsed() < LAST_WORDS, "the dark frame went out before the wait ran out");
    let last = got.try_iter().last().expect("a last frame");
    assert_eq!(&last[0].1[..3], &[0, 0, 0]);
}

/// A 10 Hz square on a par's colour, sent at 40 Hz for two seconds: the 3 Hz cap lets at most three rises a second through.
#[test]
fn the_strobe_cap_holds_a_fast_flicker_to_three_flashes_a_second() {
    let rig = rig(vec![linear("par", "3 ch", 1, Sample::Point([0.5, 0.5]))]);
    let mut flashes = Vec::new();
    let (mut rises, mut was_up) = (0, false);
    for tick in 0..80 {
        let now = tick as f64 / 40.0;
        let on = (now * 10.0).fract() < 0.5;
        let mut universes = universes(&rig, picture(&[if on { [255, 255, 255] } else { [0, 0, 0] }]), &mut Values::default(), 0.0);
        let stage = Stage { live: LightsLive::default(), master: 1.0, blackout: false, now, cap: 3.0, flashes: &mut flashes };
        last_stage(&rig, &mut universes, stage);
        let up = universes[0].1[0] > 191;
        rises += usize::from(up && !was_up);
        was_up = up;
    }
    assert!((5..=6).contains(&rises), "{rises} flashes in two seconds");
}

/// Needs a GPU. A composition red on the left half, a gradient along the bottom row: the par on the
/// left reads red, the bar's four pixels rise left to right.
#[test]
fn the_sampler_reads_a_red_par_and_a_bar_in_order() {
    let engine::Gpu { device, queue, .. } = engine::Gpu::open();
    let (width, height) = (64u32, 16u32);
    let composition = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test composition"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                if y >= 12 {
                    [(x * 4) as u8, (x * 4) as u8, (x * 4) as u8, 255]
                } else if x < 32 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                }
            })
        })
        .collect();
    queue.write_texture(
        composition.as_image_copy(),
        &pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
        composition.size(),
    );
    let view = composition.create_view(&Default::default());
    let setup = Arc::new(Setup {
        rig: rig(vec![
            linear("par", "3 ch", 1, Sample::Point([0.25, 0.3])),
            linear("bar", "px", 4, Sample::Line { from: [0.0, 0.875], to: [1.0, 0.875] }),
        ]),
        ..Setup::default()
    });
    let lights: SharedLights = Default::default();
    let (send, receive) = sync_channel(4);
    *engine::lock(&lights) = Some(send);
    let mut sampler = Sampler::new(&device, &queue);
    let mut encoder = device.create_command_encoder(&Default::default());
    sampler.encode(&mut encoder, &view, (&setup, Vec::new(), engine::Signals::default()), Instant::now());
    engine::submit(&queue, [encoder.finish()]);
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
    sampler.take_finished(&lights);
    let sampled = receive.try_recv().expect("the cells came back");
    assert_eq!(sampled.colours.len(), 5);
    assert_eq!(sampled.colours[0], [255, 0, 0]);
    let bar: Vec<u8> = sampled.colours[1..].iter().map(|c| c[0]).collect();
    assert!(bar.windows(2).all(|w| w[0] < w[1]) && bar[0] < 64 && bar[3] > 190, "{bar:?}");
}

/// A dimmer driven by a Fixed value leaves the picture's brightness in the colours: a near-black blue
/// stays near black instead of going out as full blue.
#[test]
fn a_dimmer_not_driven_by_the_picture_leaves_the_brightness_in_the_colours() {
    let channels = vec![channel(Feature::Dimmer, 0), channel(Feature::Red, 0), channel(Feature::Green, 0), channel(Feature::Blue, 0)];
    let definition = FixtureDef { key: "dim".into(), modes: vec![Mode { name: "4 ch".into(), channels }], ..FixtureDef::default() };
    let mut rig = rig(vec![linear("dim", "4 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(definition);
    let dimmed = universes(&rig, picture(&[[0, 0, 13]]), &mut Values::default(), 0.0);
    assert_eq!(&dimmed[0].1[..4], &[13, 0, 0, 255], "the picture's dimmer: brightness there, hue in the colours");
    rig.fixtures[0].drivers = vec![drives(Feature::Dimmer, crate::Driver::Fixed(1.0))];
    let fixed = universes(&rig, picture(&[[0, 0, 13]]), &mut Values::default(), 0.0);
    assert_eq!(&fixed[0].1[..4], &[255, 0, 0, 13]);
}

/// A strobe range that runs fast to slow (20 Hz at its start) is capped to the value at the cap, not
/// sent home.
#[test]
fn a_strobe_range_from_fast_to_slow_is_capped_not_stopped() {
    let slot = crate::Slot { from: 10, to: 200, name: "Strobe".into(), colour: None, hz: Some([20.0, 1.0]) };
    let strobe = Channel { slots: vec![slot], home: 0, ..channel(Feature::Strobe, 0) };
    let definition =
        FixtureDef { key: "strobe".into(), modes: vec![Mode { name: "1 ch".into(), channels: vec![strobe] }], ..FixtureDef::default() };
    let mut rig = rig(vec![linear("strobe", "1 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(definition);
    rig.fixtures[0].drivers = vec![drives(Feature::Strobe, crate::Driver::Fixed(10.0 / 255.0))];
    let mut universes = universes(&rig, Frame::default(), &mut Values::default(), 0.0);
    let stage = Stage { live: LightsLive::default(), master: 1.0, blackout: false, now: 0.0, cap: 3.0, flashes: &mut Vec::new() };
    last_stage(&rig, &mut universes, stage);
    let value = universes[0].1[0];
    let hz = 20.0 - 19.0 * (value - 10) as f32 / 190.0;
    assert!(value > 10 && hz <= 3.0 && hz > 2.8, "value {value} flashes {hz} a second");
}

/// A strobe channel with no slots (an own fixture's) is held at its home, never sent as driven.
#[test]
fn a_strobe_channel_without_slots_is_held_at_home() {
    let strobe = Channel { home: 7, ..channel(Feature::Strobe, 0) };
    let definition =
        FixtureDef { key: "own".into(), modes: vec![Mode { name: "1 ch".into(), channels: vec![strobe] }], ..FixtureDef::default() };
    let mut rig = rig(vec![linear("own", "1 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(definition);
    rig.fixtures[0].drivers = vec![drives(Feature::Strobe, crate::Driver::Fixed(1.0))];
    let mut universes = universes(&rig, Frame::default(), &mut Values::default(), 0.0);
    assert_eq!(universes[0].1[0], 255, "driven to full before the last stage");
    let stage = Stage { live: LightsLive::default(), master: 1.0, blackout: false, now: 0.0, cap: 3.0, flashes: &mut Vec::new() };
    last_stage(&rig, &mut universes, stage);
    assert_eq!(universes[0].1[0], 7);
}

/// A mode longer than a universe is cut to 512 channels by `mend`, so the sender never indexes past it.
#[test]
fn mend_cuts_a_mode_longer_than_a_universe() {
    let mut rig = rig(vec![linear("bar", "px", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions[1].modes[0].channels = vec![channel(Feature::Dimmer, 0); 600];
    rig.mend();
    assert_eq!(rig.definitions[1].modes[0].channels.len(), 512);
    let mut universes = universes(&rig, picture(&[[255, 255, 255]]), &mut Values::default(), 0.0);
    let stage = Stage {
        live: LightsLive { dark: true, ..LightsLive::default() },
        master: 0.5,
        blackout: false,
        now: 0.0,
        cap: 3.0,
        flashes: &mut Vec::new(),
    };
    last_stage(&rig, &mut universes, stage);
}

/// A definition's `colour_hold` (here a Lightboks given 0.3 s, as it had before Boks Remote paced
/// colours itself): a red that drifts and pulses leaves its colour channels exactly still while the
/// dimmer follows, and a real change to blue lands once the colour has been held its 0.3 s, not before.
#[test]
fn a_held_colour_stays_exactly_still_while_the_dimmer_follows() {
    let mut lightboks = crate::library().into_iter().find(|d| d.key == "boks-remote/lightboks").unwrap();
    lightboks.colour_hold = Some(0.3);
    let mut rig = rig(vec![linear("boks-remote/lightboks", "Simple · 5 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(lightboks);
    let mut values = Values::default();
    let (mut colours, mut dimmers) = (Vec::new(), Vec::new());
    for tick in 0..40 {
        let level = 120 + (tick * 7 % 120) as u8;
        let drift = (tick % 5) as u8;
        let sent = universes(&rig, picture(&[[level, drift, drift / 2]]), &mut values, 1.0 / 40.0);
        colours.push([sent[0].1[2], sent[0].1[3], sent[0].1[4]]);
        dimmers.push(sent[0].1[0]);
    }
    assert!(colours.iter().all(|c| *c == [255, 0, 0]), "the colour held exactly: {colours:?}");
    assert!(dimmers.windows(2).any(|w| w[0] != w[1]), "the dimmer followed the picture");
    let blue = |values: &mut Values| universes(&rig, picture(&[[0, 0, 200]]), values, 1.0 / 40.0)[0].1;
    let mut values = Values::default();
    universes(&rig, picture(&[[200, 0, 0]]), &mut values, 1.0 / 40.0);
    let early: Vec<[u8; 512]> = (0..8).map(|_| blue(&mut values)).collect();
    assert_eq!(&early[7][2..5], &[255, 0, 0], "0.2 s after red was taken, it still holds");
    assert_eq!(early[7][0], 200, "while the dimmer is already the blue's");
    let later: Vec<[u8; 512]> = (0..8).map(|_| blue(&mut values)).collect();
    assert_eq!(&later[7][2..5], &[0, 0, 255], "past 0.3 s blue lands");
}

/// The Lightboks' Full mode: each palette colour from its own quarter, measured against the brightest,
/// which the one dimmer follows, so a dark first quarter doesn't put the light out; its short colour hold
/// keeps a drifting picture's colours exactly still.
#[test]
fn the_lightboks_four_colours_come_from_its_quarters_and_the_dimmer_from_the_brightest() {
    let lightboks = crate::library().into_iter().find(|d| d.key == "boks-remote/lightboks").unwrap();
    let mut rig = rig(vec![linear("boks-remote/lightboks", "Full · 15 ch", 1, Sample::Point([0.5, 0.5]))]);
    rig.definitions.push(lightboks);
    let sent = universes(&rig, picture(&[[0, 0, 0], [200, 0, 0], [0, 100, 0], [0, 0, 50]]), &mut Values::default(), 0.0);
    let u = &sent[0].1;
    assert_eq!(u[0], 200, "the brightest quarter");
    assert_eq!(&u[5..8], &[255, 0, 0], "the brightest quarter's colour in full");
    assert_eq!((&u[8..11], &u[11..14]), (&[0, 128, 0][..], &[0, 0, 64][..]), "dimmer quarters keep their share");
    assert_eq!(&u[2..5], &[0, 0, 0], "the dark quarter stays dark");
    // a near-black quarter stays near black, not a full colour
    let sent = universes(&rig, picture(&[[3, 1, 2], [200, 200, 200], [0, 0, 0], [0, 0, 0]]), &mut Values::default(), 0.0);
    assert!(sent[0].1[2..5].iter().all(|&v| v <= 4), "{:?}", &sent[0].1[2..5]);
    // a picture drifting by less than the hue step leaves the colours exactly still (no flash writes on
    // the light) while the dimmer follows; a real change lands within the 0.05 s hold
    let mut values = Values::default();
    let mut frames = Vec::new();
    for tick in 0..40u8 {
        let (level, drift) = (150 + tick * 2, tick % 4);
        let sent =
            universes(&rig, picture(&[[level, drift, 0], [0, level / 2, drift], [0, 0, level / 4], [0, 0, 0]]), &mut values, 1.0 / 40.0);
        frames.push(sent[0].1);
    }
    assert!(frames.windows(2).all(|w| w[0][2..14] == w[1][2..14]), "colours held");
    assert_ne!(frames[0][0], frames[39][0], "the dimmer followed");
    let sent: Vec<[u8; 512]> =
        (0..3).map(|_| universes(&rig, picture(&[[0, 0, 200], [0, 0, 0], [0, 0, 0], [0, 0, 0]]), &mut values, 1.0 / 40.0)[0].1).collect();
    assert_eq!(&sent[2][2..5], &[0, 0, 255], "blue lands within 0.075 s");
}
