//! Layers, blends, groups, bypass and solo, effect clips, previews and the picture atlas, show files.

use super::*;

/// A requested preview comes back under its ticket with the picture as it was when requested,
/// even after the next render has changed the composition.
/// `copy_to` draws the composition, scaled, into a preview texture as it is now: a later render
/// does not change a copy already made.
#[test]
fn previews_are_copied_into_their_texture() {
    let mut e = engine();
    let (device, queue) = gpu();
    let texture = engine::preview_texture(&device, (64, 36));
    e.render(&show(vec![layer("Solid", Blend::Normal, 1.0)]), 0.0, &Signals::default());
    e.copy_to(&texture.create_view(&Default::default()));
    e.render(&show(vec![]), 0.0, &Signals::default());
    near(texture_centre(&device, &queue, &texture), 255);
    e.copy_to(&texture.create_view(&Default::default()));
    near(texture_centre(&device, &queue, &texture), 0);
}

/// A batch of pictures is drawn into the cells of one atlas: each clip alone with its own effects,
/// whatever the others' chains are (one long enough to outgrow the uniform buffer's 64 passes),
/// none reading into its neighbour, and cells not in the batch stay as they were.
#[test]
fn pictures_are_drawn_into_their_cells_of_one_atlas() {
    let mut e = engine();
    let (device, queue) = gpu();
    // 2 × 2 cells of 32 × 18
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let with = |effects: &[&str]| Clip { effects: effects.iter().map(|kind| Effect::new(kind).unwrap()).collect(), ..Clip::new("Solid") };
    let (white, black, long) = (with(&[]), with(&["Invert", "Tile"]), with(&["Invert"; 80])); // an even count: white again
    let effect_clip = Clip { fx: true, ..with(&["Invert"]) };
    let drawn = e.render_pictures(
        &[(&white, (0, 0), 0), (&black, (0, 1), 1), (&effect_clip, (0, 2), 2), (&long, (0, 3), 3)],
        0.0,
        &Signals::default(),
        &view,
        2,
        (32, 18),
    );
    assert_eq!(drawn, [true, true, false, true]);
    let at = |x, y| texture_at(&device, &queue, &atlas, x, y);
    for (got, want) in [at(16, 9), at(48, 9), at(16, 27), at(48, 27)].into_iter().zip([255, 0, 0, 255]) {
        near(got, want);
    }
    // the edge between a white and a black picture is sharp
    near(at(31, 9), 255);
    near(at(32, 9), 0);
    e.render_pictures(&[(&black, (0, 0), 0)], 0.0, &Signals::default(), &view, 2, (32, 18));
    for (got, want) in [at(16, 9), at(48, 9), at(48, 27)].into_iter().zip([0, 0, 255]) {
        near(got, want);
    }
}

/// A layer at opacity 0, or on the crossfader's far side, leaves the picture below as it was in every blend.
#[test]
fn an_invisible_layer_changes_nothing() {
    let mut e = engine();
    let grey = || layer("Solid", Blend::Normal, 0.5);
    for blend in Blend::LAYER_BLENDS {
        near(centre(&mut e, vec![grey(), layer("Solid", blend, 0.0)]), 128);
        let mut faded = show(vec![grey(), Layer { side: Some(engine::Side::B), ..layer("Solid", blend, 1.0) }]);
        faded.crossfader.position = 0.0;
        near(centre_of(&mut e, &faded, &Signals::default()), 128);
    }
}

/// A clip going out in a transition keeps its Trails: they fade on instead of starting from nothing.
#[test]
fn a_clip_going_out_keeps_its_trails() {
    let mut e = engine();
    let trailed = |level: f32| {
        let mut clip = Clip { params: vec![Param::new(level), Param::new(level), Param::new(level)], ..Clip::new("Solid") };
        let mut trails = Effect::new("Trails").unwrap();
        trails.params = vec![Param::new(1.0), Param::new(1.0)];
        clip.effects.push(trails);
        clip
    };
    let mut white = show(vec![layer("Solid", Blend::Normal, 1.0)]);
    white.layers[0].clips = vec![Some(trailed(1.0)), Some(Clip::new("Solid"))];
    for frame in 0..30 {
        e.render(&white, frame as f32 / 60.0, &Signals::default());
    }
    // the clip going out turns black as it starts to go: what shows is its trail of white
    let mut fading = white.clone();
    fading.layers[0].playing = Some(1);
    let fade = Transition { kind: TransitionKind::Fade, ..Transition::default() };
    fading.layers[0].fade = Some(Fade::new(Some(trailed(0.0)), fade, &Signals::default()));
    let going_out = centre_of(&mut e, &fading, &Signals::default());
    assert!(going_out > 128, "its trail started over: {going_out}");
}

#[test]
fn blend_modes_combine_layers() {
    let mut e = engine();
    let grey = || layer("Solid", Blend::Normal, 0.5); // white at half opacity over black: 0.5
    near(centre(&mut e, vec![]), 0);
    near(centre(&mut e, vec![grey()]), 128);
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Add, 0.25)]), 191); // 0.5 + 0.25
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Screen, 0.5)]), 191); // 0.5 + 0.5 * (1 - 0.5)
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Lighten, 0.25)]), 128); // max(0.5, 0.25)
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Multiply, 1.0)]), 128); // 0.5 * white
    // Darken fades towards white, as Multiply: min(0.5, mix(1, 0, 0.75)), and at opacity 0 the picture below
    let black_at = |opacity| Layer {
        clips: vec![Some(Clip { params: vec![Param::new(0.0), Param::new(0.0), Param::new(0.0)], ..Clip::new("Solid") })],
        ..layer("Solid", Blend::Darken, opacity)
    };
    near(centre(&mut e, vec![grey(), black_at(0.75)]), 64);
    near(centre(&mut e, vec![grey(), black_at(0.0)]), 128);
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Subtract, 0.25)]), 64); // 0.5 - 0.25
    // Overlay and Difference read what is below: overlay of white on 0.5 is white, mixed in halfway
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Overlay, 0.5)]), 191);
    near(centre(&mut e, vec![layer("Solid", Blend::Normal, 0.25), layer("Solid", Blend::Overlay, 1.0)]), 128); // 2 · 0.25 · 1 below a half
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Difference, 1.0)]), 128); // |1 - 0.5|
    // they draw into a spare texture that then becomes the composition: first onto the background, and twice in a row
    near(centre(&mut e, vec![layer("Solid", Blend::Difference, 1.0)]), 255); // |1 - 0|
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Add, 0.25), layer("Solid", Blend::Subtract, 0.5)]), 64);
    // Luma key: white covers, black is see-through; Mask: what is below shows where the layer is bright
    let black = |blend| Layer {
        clips: vec![Some(Clip { params: vec![Param::new(0.0), Param::new(0.0), Param::new(0.0)], ..Clip::new("Solid") })],
        ..layer("Solid", blend, 1.0)
    };
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::LumaKey, 1.0)]), 255);
    near(centre(&mut e, vec![grey(), black(Blend::LumaKey)]), 128);
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Mask, 1.0)]), 128);
    near(centre(&mut e, vec![grey(), black(Blend::Mask)]), 0);
    // Displace shows only what is below: a flat layer pushes nothing
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Displace, 1.0)]), 128);
    // a transition's look is that transition stopped at the opacity, the picture below going out
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Zoom, 0.5)]), 191); // half way from 0.5 to white
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Dissolve, 1.0)]), 255);
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Melt, 0.5)]), 255); // both whole, the lighter
    near(centre(&mut e, vec![grey(), black(Blend::Melt)]), 0);
    // a twin the layer picker leaves out draws as the layer's blend
    near(centre(&mut e, vec![grey(), layer("Solid", Blend::Merge, 0.25)]), 128); // Lighten
    // inside a group too: the group's own picture is what is below
    let mut grouped = show(vec![Layer { group: Some(0), ..grey() }, Layer { group: Some(0), ..layer("Solid", Blend::Difference, 1.0) }]);
    grouped.groups.push(engine::Group::new("G"));
    near(centre_of(&mut e, &grouped, &Signals::default()), 128);
    // a stopped layer and an unknown generator draw nothing
    let mut stopped = grey();
    stopped.playing = None;
    near(centre(&mut e, vec![stopped, layer("No such generator", Blend::Normal, 1.0)]), 0);
}

/// Displace pushes the picture below along the layer's edges, as far as the opacity says, and a
/// see-through part of a layer with a transition's look shows what is below.
#[test]
fn displace_moves_the_picture_below_and_transition_looks_keep_it() {
    let mut e = engine();
    let mut frame = |layers| {
        e.render(&show(layers), 0.0, &Signals::default());
        e.read_preview()
    };
    let below = frame(vec![layer("Bars", Blend::Normal, 1.0)]);
    assert_eq!(frame(vec![layer("Bars", Blend::Normal, 1.0), layer("Rings", Blend::Displace, 0.0)]), below);
    let pushed = frame(vec![layer("Bars", Blend::Normal, 1.0), layer("Rings", Blend::Displace, 1.0)]);
    let moved = below.chunks(4).zip(pushed.chunks(4)).filter(|(a, b)| a[0].abs_diff(b[0]) > 8).count();
    assert!(moved > below.len() / 4 / 20, "only {moved} pixels moved");
    // a black layer keyed out entirely leaves Bars as it was under a Zoom
    let mut key = Effect::new("Brightness key").unwrap();
    key.params[0] = Param::new(0.5);
    let black = Clip { params: vec![Param::new(0.0); 3], effects: vec![key], ..Clip::new("Solid") };
    let keyed = Layer { clips: vec![Some(black)], ..layer("Solid", Blend::Zoom, 0.5) };
    let zoomed = frame(vec![layer("Bars", Blend::Normal, 1.0), keyed]);
    let off = below.chunks(4).zip(zoomed.chunks(4)).filter(|(a, b)| a[0].abs_diff(b[0]) > 8).count();
    assert_eq!(off, 0, "pixels changed under a see-through layer");
}

#[test]
fn modulators_and_master_change_the_picture() {
    let mut e = engine();
    let modulated = |source, amount| Param {
        value: 0.25,
        modulation: Some(Modulation { source, amount, shape: Shape::Decay, beats: 2.0, gate: 0.0, ..Default::default() }),
    };
    let signals = Signals { beat: 3.0, bands: [0.5, 0.0, 1.0], ..Signals::default() };
    assert_eq!(modulated(Source::Bass, 1.0).at(&signals), 0.75);
    assert_eq!(modulated(Source::Mid, 1.0).at(&signals), 0.25);
    assert_eq!(modulated(Source::High, -1.0).at(&signals), 0.0); // clamped
    assert_eq!(modulated(Source::Lfo, 0.5).at(&signals), 0.5); // beat 3 of a 2-beat decay is half way: 0.25 + 0.5 * 0.5
    assert_eq!((Shape::Sine.at(0.0), Shape::Saw.at(0.25), Shape::Square.at(0.75)), (1.0, 0.25, 0.0));
    // Kick and Hats read only their part of the spectrum
    let mut heard = Signals::default();
    for (i, bin) in heard.spectrum.iter_mut().enumerate() {
        *bin = match spectrum_hz(i) {
            hz if hz < 70.0 => 0.5,
            hz if hz > 8000.0 => 0.25,
            _ => 0.0,
        };
    }
    assert_eq!(modulated(Source::Kick, 1.0).at(&heard), 0.75);
    assert_eq!(modulated(Source::Hats, 1.0).at(&heard), 0.5);
    assert_eq!(modulated(Source::Kick, 1.0).at(&Signals::default()), 0.25, "silence");

    let mut s = show(vec![layer("Solid", Blend::Normal, 1.0)]);
    s.layers[0].opacity = modulated(Source::Bass, 1.0);
    near(centre_of(&mut e, &s, &signals), 191); // 0.75 opacity
    s.master.opacity = 0.5;
    near(centre_of(&mut e, &s, &signals), 96);
    s.master.blackout = true;
    near(centre_of(&mut e, &s, &signals), 0);
    // the strobe: its colour over everything on a flash (Blackout still wins), the picture or black between
    let (flash, between) = (Signals { beat: 0.0, bpm: 120.0, ..signals }, Signals { beat: 0.3, bpm: 120.0, ..signals });
    (s.master.strobe, s.master.strobe_colour) = (true, engine::Colour::from([0.4, 0.0, 0.0]));
    near(centre_of(&mut e, &s, &flash), 0);
    s.master.blackout = false;
    near(centre_of(&mut e, &s, &flash), 102);
    let picture = centre_of(&mut e, &Show { master: engine::Master { strobe: false, ..s.master.clone() }, ..s.clone() }, &between);
    assert!(picture > 20, "a picture to tell from black: {picture}");
    near(centre_of(&mut e, &s, &between), picture);
    s.master.strobe_over_black = true;
    near(centre_of(&mut e, &s, &between), 0);
}

#[test]
fn show_file_round_trips_with_what_plays_and_without_other_live_state() {
    let mut show = Show::demo();
    show.layers[1].effects.push(Effect::new("Kaleido").unwrap());
    show.layers[1].opacity.modulation =
        Some(Modulation { source: Source::Lfo, amount: -0.5, shape: Shape::Saw, beats: 4.0, gate: 0.0, ..Default::default() });
    show.layers[2].clips[5] = Some(Clip::patch());
    let patch = show.layers[2].clips[5].as_mut().unwrap().patch.as_mut().unwrap();
    patch.nodes[1].bypass = true;
    (patch.nodes[1].ports[0].label, patch.nodes[1].ports[0].on_node) = (Some("Warmth".into()), true);
    show.master.blackout = true; // not saved
    (show.layers[1].effects[0].enabled, show.layers[2].bypass, show.layers[3].solo) = (false, true, true); // solo is not saved
    show.layers[0].clips[1].as_mut().unwrap().name = Some("Warm up".into());
    (show.name, show.fps, show.background) = ("Main room".into(), 30, [0.1, 0.0, 0.2].into());
    show.effects.push(Effect::new("Hue").unwrap());
    show.groups.push(Group { folded: true, solo: true, ..Group::new("Back") }); // solo is not saved
    (show.layers[0].group, show.layers[1].group) = (Some(0), Some(0));
    show.layers[3].clips[6] = Clip::effect("Strobe");
    show.decks = vec![
        Deck { name: "Warm-up".into(), autopilot: Vec::new(), clips: Vec::new() },
        Deck { name: "Peak".into(), autopilot: Vec::new(), clips: vec![vec![Some(Clip::new("Bars"))]] },
    ];
    show.layers[2].held = Some(Held { deck: 0, column: 0, clip: Clip::new("Grid") }); // not saved
    (show.layers[3].blend, show.groups[0].blend) = (Blend::LumaKey, Blend::Difference);
    (show.layers[1].transition, show.layers[1].side) =
        (Transition { kind: TransitionKind::Liquid, length: 0.5, beats: false }, Some(Side::B));
    show.layers[0].clips[1].as_mut().unwrap().transition = Some(Transition { kind: TransitionKind::Dissolve, ..Transition::default() });
    show.crossfader = Crossfader { position: 0.2, curve: Crossfade::Cut };
    show.layers[3].clips[7] = Some(Clip::shape_effect(engine::ShapeKind::Chase));
    let chase = show.layers[3].clips[7].as_mut().unwrap().shape.as_mut().unwrap();
    (chase.group, chase.order, chase.step, chase.tail) = (Some("Pillars".into()), engine::Order::Bounce, 0.5, engine::Param::new(0.25));
    show.layers[3].clips[6] = Some(Clip {
        transport: engine::Transport {
            direction: engine::Direction::PingPong,
            speed: 0.5,
            at_end: engine::AtEnd::Hold,
            bars: Some(8.0),
            start: 3.2,
            end: Some(38.0),
            cues: [Some(9.3), None, Some(30.6), None],
        },
        ..Clip::video(std::path::Path::new("/media/intro.mov"))
    });
    show.layers[3].clock = Some(engine::Clock::new(&Signals::default())); // not saved
    show.layers[2].clips[4] = Some(Clip {
        text: Some(engine::Text {
            lines: "WURST\nBASS".into(),
            font: engine::Font::Inter,
            align: engine::Align::Left,
            motion: engine::Motion::ScrollUp,
            font_file: Some("/media/Mine.ttf".into()),
            advance: engine::Advance::WordBar,
            flash: engine::Flash::Beat,
            ..engine::Text::default()
        }),
        ..Clip::text()
    });
    show.layers[0].fade = Some(Fade::new(None, Transition::default(), &Signals::default())); // not saved
    let snapped = show.layers[2].clips[5].as_mut().unwrap().patch.as_mut().unwrap();
    snapped.store(false);
    snapped.snapshots.as_mut().unwrap().blend.exposed = true;
    show.fire_column(1);
    assert_eq!(show.layers.iter().map(|l| l.playing).collect::<Vec<_>>(), vec![Some(1); 4]);
    show.fire_column(3); // only Base has a clip in column 3
    assert_eq!(show.layers[0].playing, Some(3));
    assert_eq!(show.layers[1].playing, Some(1));
    let path = std::env::temp_dir().join("fraktvlizer-round-trip.json");
    show.save(&path).unwrap();
    let loaded = Show::load(&path).unwrap();
    // what plays is saved (beside the show, `ShowFile`); the rest of the live state is not
    assert_eq!(loaded.layers.iter().map(|l| l.playing).collect::<Vec<_>>(), show.layers.iter().map(|l| l.playing).collect::<Vec<_>>());
    (show.master.blackout, show.layers[3].solo, show.groups[0].solo, show.layers[2].held) = (false, false, false, None);
    (show.layers[0].fade, show.layers[3].clock) = (None, None);
    assert_eq!(loaded, show);
    let old_patch: Patch = serde_json::from_str(
        r#"{"nodes":[{"id":1,"kind":"Output","pos":[0,0],"ports":[{"param":{"value":0.5},"exposed":true}]}],"wires":[]}"#,
    )
    .unwrap();
    assert!(
        !old_patch.nodes[0].bypass
            && old_patch.nodes[0].ports[0].label.is_none()
            && !old_patch.nodes[0].ports[0].on_node
            && old_patch.snapshots.is_none()
    );
    // a show file from before clip names, effect switches and bypass loads with them off
    let old = r#"{"width":8,"height":8,"layers":[{"name":"A","blend":"Normal","opacity":{"value":1},"effects":[{"kind":"Hue","params":[]}],"clips":[{"generator":"Solid"}]}]}"#;
    // as a file, so its format steps run (a missing transition was a Cut before format 2)
    let old: Show = serde_json::from_str::<engine::ShowFile>(old).unwrap().show;
    assert!(old.layers[0].effects[0].enabled && !old.layers[0].bypass && old.layers[0].clips[0].as_ref().unwrap().name.is_none());
    // and from before show structure with one deck, no groups, black, 60 fps, and the master correction (format 6)
    assert!(
        old.groups.is_empty()
            && old.decks.is_empty()
            && old.effects == Effect::correction()
            && old.layers[0].group.is_none()
            && !old.layers[0].clips[0].as_ref().unwrap().fx
    );
    assert_eq!((old.fps, old.background.rgb(), old.deck, old.name.as_str()), (60, [0.0; 3], 0, ""));
    // and from before transitions: cuts, no side, the crossfader in the middle
    assert!(
        old.layers[0].transition.cuts() && old.layers[0].side.is_none() && old.layers[0].clips[0].as_ref().unwrap().transition.is_none()
    );
    assert_eq!(old.crossfader, Crossfader::default());
    assert!(
        old.layers[0].clips[0].as_ref().unwrap().shape.is_none()
            && old.layers[0].clips[0].as_ref().unwrap().transport.is_default()
            && old.layers[0].clips[0].as_ref().unwrap().text.is_none()
    );
}

/// A group draws its layers apart, then blends them on with its own opacity and effects; a
/// bypassed group is not drawn, a soloed one is drawn alone.
#[test]
fn groups_blend_their_layers_together() {
    let mut e = engine();
    let white = || layer("Solid", Blend::Normal, 1.0);
    let grouped = |group: Group, layers: Vec<Layer>| {
        let mut show = show(layers.into_iter().map(|layer| Layer { group: Some(0), ..layer }).collect());
        show.groups.push(group);
        show
    };
    let half = Group { opacity: Param::new(0.5), ..Group::new("G") };
    near(centre_of(&mut e, &grouped(half.clone(), vec![white(), white()]), &Signals::default()), 128);
    let inverted = Group { effects: vec![Effect::new("Invert").unwrap()], ..Group::new("G") };
    near(centre_of(&mut e, &grouped(inverted, vec![white()]), &Signals::default()), 0);
    near(centre_of(&mut e, &grouped(Group { bypass: true, ..Group::new("G") }, vec![white()]), &Signals::default()), 0);
    // a white layer outside a soloed group of a black one stays dark
    let mut soloed =
        grouped(Group { solo: true, ..Group::new("G") }, vec![Layer { effects: vec![Effect::new("Invert").unwrap()], ..white() }]);
    soloed.layers.push(white());
    near(centre_of(&mut e, &soloed, &Signals::default()), 0);
    soloed.groups[0].solo = false;
    near(centre_of(&mut e, &soloed, &Signals::default()), 255);
}

/// An effect clip changes what is under it, mixed by its layer's opacity; the composition's
/// effects change everything; the background shows where nothing draws; a clip held from
/// another deck still draws.
#[test]
fn effect_clips_composition_effects_background_and_held_clips() {
    let mut e = engine();
    let white = || layer("Solid", Blend::Normal, 1.0);
    let fx = |opacity: f32| Layer { opacity: Param::new(opacity), clips: vec![Clip::effect("Invert")], ..white() };
    near(centre(&mut e, vec![white(), fx(1.0)]), 0);
    near(centre(&mut e, vec![white(), fx(0.5)]), 128);
    let mut inverted = show(vec![white()]);
    inverted.effects.push(Effect::new("Invert").unwrap());
    near(centre_of(&mut e, &inverted, &Signals::default()), 0);
    let red = Show { background: [1.0, 0.0, 0.0].into(), ..show(vec![]) };
    near(centre_of(&mut e, &red, &Signals::default()), 255);
    let held = Layer { playing: None, held: Some(Held { deck: 0, column: 0, clip: Clip::new("Solid") }), ..white() };
    near(centre(&mut e, vec![held.clone()]), 255);
    // a clip playing in the shown deck wins over the held one
    let dark = Clip { params: vec![Param::new(0.0), Param::new(0.0), Param::new(0.0)], ..Clip::new("Solid") };
    near(centre(&mut e, vec![Layer { clips: vec![Some(dark)], playing: Some(0), ..held }]), 0);
}

/// A bypassed layer is not drawn though its clip plays; while a layer is soloed only soloed layers
/// are drawn; an effect turned off stays in the chain but is skipped.
#[test]
fn bypass_solo_and_effects_turned_off() {
    let mut e = engine();
    let white = || layer("Solid", Blend::Normal, 1.0);
    near(centre(&mut e, vec![Layer { bypass: true, ..white() }]), 0);
    let mut inverted = white();
    inverted.effects.push(Effect::new("Invert").unwrap());
    near(centre(&mut e, vec![inverted.clone()]), 0);
    inverted.effects[0].enabled = false;
    near(centre(&mut e, vec![inverted]), 255);
    let black_on_top = Layer { effects: vec![Effect::new("Invert").unwrap()], ..white() };
    near(centre(&mut e, vec![white(), black_on_top.clone()]), 0);
    near(centre(&mut e, vec![Layer { solo: true, ..white() }, black_on_top]), 255);
}

#[test]
fn a_loaded_show_is_brought_within_what_the_gpu_and_the_decks_hold() {
    let mut show = Show { width: 0, height: 20_000, deck: 5, ..Show::new() };
    show.mend();
    assert_eq!((show.width, show.height, show.deck), (1, engine::MAX_SIDE, 0));
}

/// A group none of whose layers draws is not blended at all: bypassed, stopped or soloed-away
/// layers in a group above leave what is below as it is, even with the group's effects on.
#[test]
fn a_group_with_nothing_drawn_covers_nothing() {
    let mut e = engine();
    let white = || layer("Solid", Blend::Normal, 1.0);
    let grouped = |top: Layer| {
        let mut show = show(vec![white(), Layer { group: Some(0), ..top }]);
        show.groups.push(Group { effects: vec![Effect::new("Invert").unwrap()], ..Group::new("G") });
        show
    };
    near(centre_of(&mut e, &grouped(Layer { bypass: true, ..white() }), &Signals::default()), 255);
    near(centre_of(&mut e, &grouped(Layer { playing: None, ..white() }), &Signals::default()), 255);
    let mut soloed = grouped(white());
    soloed.layers[0].solo = true;
    near(centre_of(&mut e, &soloed, &Signals::default()), 255);
    // and a group that draws still does: white under an inverted white group is black
    near(centre_of(&mut e, &grouped(white()), &Signals::default()), 0);
}

/// A frame with more passes than the uniform buffer first holds grows it, and every pass keeps its
/// own values: 81 Invert effects leave white black; the background shows under a half layer.
#[test]
fn many_passes_keep_their_values_and_the_background_shows() {
    let mut e = engine();
    let mut inverted = layer("Solid", Blend::Normal, 1.0);
    inverted.effects = (0..81).map(|_| Effect::new("Invert").unwrap()).collect();
    near(centre(&mut e, vec![inverted]), 0);
    let half = Show { background: [1.0, 0.0, 0.0].into(), ..show(vec![layer("Solid", Blend::Normal, 0.5)]) };
    near(centre_of(&mut e, &half, &Signals::default()), 255);
    let blue = |e: &mut Engine, show: &Show| {
        e.render(show, 0.0, &Signals::default());
        let pixels = e.read_preview();
        pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize + 2] as i32
    };
    near(blue(&mut e, &half), 128);
    // a blend that reads below first, as the bottom layer: the background is there to read
    let difference = Show { background: [1.0, 0.0, 0.0].into(), ..show(vec![layer("Solid", Blend::Difference, 1.0)]) };
    near(centre_of(&mut e, &difference, &Signals::default()), 0);
    near(blue(&mut e, &difference), 255);
}
