use super::*;

/// A knot with one row of every kind Jam touches, as the board's after seven picks.
fn knot() -> Object {
    let mut object = Object::crazy("Torus knot");
    for name in ["Spin", "Explode", "Ring", "Chrome", "Neon rim", "Bloom"] {
        let at = object.children.len();
        object.attach(Child::new(name).unwrap(), at);
    }
    object
}

fn full() -> Object {
    let mut object = Object::crazy("Torus knot");
    for name in ["Spin", "Pulse", "Wobble", "Twist", "Bend", "Melt", "Ring", "Grid", "Chrome", "Studio", "Bloom", "Edges"] {
        let at = object.children.len();
        object.attach(Child::new(name).unwrap(), at);
    }
    object
}

fn with_body(body: Body) -> Object {
    Object { body, ..knot() }
}

/// Objects, seeds, Heats and locks the rules are checked over.
fn rounds(each: impl Fn(&Object, &[Variant], f32, [bool; 4])) {
    let mut modulated = knot();
    modulated.children[1].params[0].modulation = Some(engine::Modulation {
        source: engine::Source::Lfo,
        amount: 0.3,
        shape: engine::Shape::Sine,
        beats: 4.0,
        gate: 0.0,
        ..Default::default()
    });
    modulated.children[3].enabled = false;
    // Neon rim coloured: a swapped Light must carry it
    modulated.children[4].params[2].value = 0.6;
    let objects = [
        Object::shape("Cube"),
        knot(),
        full(),
        modulated,
        with_body(Body::Generative { name: "Coral".into(), seed: 0.5, density: 0.5, swirl: 0.5, drift: engine::Param::new(0.3) }),
        Object::text("Hi"),
    ];
    for object in &objects {
        for seed in 0..40 {
            for heat in [0.0, 0.5, 0.9, 1.0] {
                for lock in 0..16u32 {
                    let locks = [0, 1, 2, 3].map(|bit| lock & (1 << bit) != 0);
                    each(object, &variants(object, seed, heat, locks, &[]), heat, locks);
                }
            }
        }
    }
}

fn surface_and_light(object: &Object) -> [usize; 2] {
    [PresetKind::Surface, PresetKind::Light].map(|kind| count(object, kind))
}

/// The nine hard rules, over every lock and several Heats and seeds.
#[test]
fn every_tile_keeps_the_hard_rules() {
    rounds(|source, tiles, heat, locks| {
        assert_eq!(tiles.len(), 8);
        let mut offered = Vec::new();
        for tile in tiles {
            let object = &tile.object;
            // 9: every tile differs from the source, and lands as `mend` keeps it
            assert_ne!(object, source, "a tile at heat {heat}, locks {locks:?} is the source");
            let mut show = Show { objects: vec![landed(object.clone())], ..Show::default() };
            let before = show.clone();
            show.mend();
            assert_eq!(show.objects, before.objects, "{}", tile.label);
            // 1: one Surface and one Light at most
            assert!(surface_and_light(object).iter().all(|n| *n <= 1), "{}", tile.label);
            // text, a model and an SVG keep their body; another body is one of the known shapes
            if body_name(&source.body).is_none() {
                assert_eq!(std::mem::discriminant(&object.body), std::mem::discriminant(&source.body), "{}", tile.label);
            } else {
                assert!(body_name(&object.body).is_some(), "{}", tile.label);
            }
            for child in &source.children {
                let now = object.children.iter().find(|other| other.id == child.id);
                let def = preset(&child.kind).unwrap();
                // 2, 3, 8: Colour, modulated values and a closed eye's row stay; 5: a Clip row too
                if let Some(now) = now {
                    for (index, (name, _)) in def.params.iter().enumerate() {
                        let modulated = child.params[index].modulation.is_some();
                        if *name == "Colour" || modulated || !child.enabled {
                            // the tile that takes away may still a modulation, its value left where it was
                            let stilled = tile.less && now.params[index].modulation.is_none();
                            if stilled {
                                assert_eq!(now.params[index].value, child.params[index].value);
                            } else {
                                assert_eq!(now.params[index], child.params[index], "{}: {} {name}", tile.label, child.kind);
                            }
                        }
                    }
                } else {
                    assert!(child.enabled && child.params.iter().all(|param| param.modulation.is_none()), "{} dropped", child.kind);
                    // a swapped Surface or Light keeps its Colour: the new one has it
                    if let Some(colour) = def.params.iter().position(|(name, _)| *name == "Colour") {
                        let same_kind = object.children.iter().find(|other| kind_of(other) == Some(def.kind) && is_placeholder(other.id));
                        if let Some(new) = same_kind
                            && let Some(at) = preset(&new.kind).unwrap().params.iter().position(|(name, _)| *name == "Colour")
                        {
                            assert_eq!(new.params[at], child.params[colour]);
                        }
                    }
                }
            }
            // 4: rows that stay keep their ids; new ones carry a placeholder until the pick
            for child in &object.children {
                assert!(source.children.iter().any(|old| old.id == child.id) || is_placeholder(child.id));
            }
            // 6: only presets `presets()` has
            assert!(object.children.iter().all(|child| preset(&child.kind).is_some()));
            // nothing new the engine would leave out
            assert!(engine::not_drawn(object).len() <= engine::not_drawn(source).len(), "{}", tile.label);
            for child in object.children.iter().filter(|child| is_placeholder(child.id)) {
                assert!(source.children.iter().all(|old| old.kind != child.kind), "{} offered though there", child.kind);
                assert!(!crate::jam::NOT_OFFERED.contains(&child.kind.as_str()), "{} is never offered", child.kind);
                assert_ne!(kind_of(child), Some(PresetKind::Clone), "{}: Jam never adds a Clone", tile.label);
                offered.push(child.kind.clone());
            }
            // a Clone row stays as it was, unless the take-away tile drops it
            for child in source.children.iter().filter(|child| kind_of(child) == Some(PresetKind::Clone)) {
                let now = object.children.iter().find(|other| other.id == child.id);
                assert!(now == Some(child) || tile.less && now.is_none(), "{}: {} changed", tile.label, child.kind);
            }
            // locked kinds change nothing, unless the free ones have nothing left to change (a cube with
            // no rows: Tweak has nothing, Motion only its few own values): then the tile is the locked
            // kind's, the lock giving way rather than showing the source
            let gave_way = Kind::ALL.iter().zip(locks).any(|(kind, locked)| *kind == tile.kind && locked);
            if !gave_way {
                if locks[0] {
                    assert_eq!(body_name(&object.body), body_name(&source.body), "{} at {locks:?}", tile.label);
                }
                if locks[1] {
                    assert_eq!(surface_and_light(object), surface_and_light(source), "{}", tile.label);
                    assert!(object.children.iter().all(|child| !is_placeholder(child.id)), "{} at {locks:?}", tile.label);
                }
            }
        }
        // 7: no preset twice in the eight, so Strobe once at most
        let mut seen = offered.clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), offered.len(), "{offered:?}");
        assert!(tiles.iter().filter(|tile| tile.mesh).count() <= 1, "one mesh build a round");
    });
}

/// Growth stops at the caps: past three Animate, three Deform, two Post a tile swaps.
#[test]
fn rows_stop_at_the_caps() {
    rounds(|source, tiles, _, _| {
        for tile in tiles {
            for (kind, most) in CAPS {
                assert!(count(&tile.object, kind) <= count(source, kind).max(most), "{}: {kind:?}", tile.label);
            }
        }
    });
}

/// The same seed gives the same tiles; another seed others.
#[test]
fn the_same_seed_gives_the_same_tiles() {
    for object in [Object::shape("Cube"), knot(), full()] {
        assert_eq!(variants(&object, 7, 0.4, [false; 4], &[]), variants(&object, 7, 0.4, [false; 4], &[]));
        assert_ne!(variants(&object, 7, 0.4, [false; 4], &[]), variants(&object, 8, 0.4, [false; 4], &[]));
    }
}

/// Subdivision is never offered as a change (user, 2026-11-20): every tile, hot or mild, keeps it.
#[test]
fn no_tile_changes_the_subdivision() {
    for object in [Object::shape("Sphere"), full()] {
        let object = Object { subdivision: 2.0, ..object };
        for seed in 0..60 {
            for tile in variants(&object, seed, (seed % 4) as f32 / 3.0, [false; 4], &[]) {
                assert_eq!(tile.object.subdivision, 2.0, "{}", tile.label);
            }
        }
    }
}

/// A value moved by hand keeps every tile's kind and the presets it brings.
#[test]
fn a_moved_value_keeps_the_tiles() {
    let presets_of = |tiles: &[Variant]| -> Vec<(Kind, Vec<String>)> {
        tiles.iter().map(|tile| (tile.kind, tile.object.children.iter().map(|child| child.kind.clone()).collect())).collect()
    };
    for seed in 0..30 {
        let before = knot();
        let mut after = knot();
        after.children[1].params[0].value = 0.8; // Explode's Amount
        after.children[4].params[0].value = 0.2; // Neon rim's Strength
        assert_eq!(presets_of(&variants(&before, seed, 0.6, [false; 4], &[])), presets_of(&variants(&after, seed, 0.6, [false; 4], &[])));
    }
}

/// Eight tiles from a plain cube with no rows (Tweak has nothing to move, so its places go to
/// the others) and from a full tree (Effects swaps).
#[test]
fn eight_tiles_from_an_empty_and_a_full_tree() {
    for object in [Object::shape("Cube"), full()] {
        for seed in 0..20 {
            let tiles = variants(&object, seed, 0.2, [false; 4], &[]);
            assert_eq!(tiles.len(), 8);
            assert!(tiles.iter().all(|tile| tile.object != object && !tile.short.is_empty()));
        }
    }
    // a cube with nothing but Tweak and Motion free: the lock gives way rather than show the cube eight times
    let tiles = variants(&Object::shape("Cube"), 1, 0.2, [true, true, false, false], &[]);
    assert!(tiles.iter().all(|tile| tile.object != Object::shape("Cube") || tile.short.is_empty()));
    assert!(variants(&full(), 2, 0.2, [false; 4], &[]).iter().any(|tile| tile.short.contains('→')), "a full tree swaps");
}

/// A mapped value is never moved, and a row holding one is never swapped or dropped.
#[test]
fn mapped_values_stay() {
    let object = knot();
    let kept: Vec<(Option<u32>, usize)> = object
        .children
        .iter()
        .flat_map(|child| (0..6).map(move |index| (Some(child.id), index)))
        .chain([(None, engine::DEPTH_VALUE)])
        .collect();
    for seed in 0..40 {
        for tile in variants(&object, seed, 1.0, [false; 4], &kept) {
            for child in &object.children {
                assert_eq!(tile.object.children.iter().find(|other| other.id == child.id), Some(child), "{}", tile.label);
            }
            assert_eq!(tile.object.body, object.body);
        }
    }
}

/// One tile a round at most builds a mesh (a crazy or Generative body, or a crazy shape's Shape
/// moved, which goes on its steps), and it is the one marked so.
#[test]
fn one_mesh_build_a_round() {
    let mut seen = false;
    for seed in 0..40 {
        let tiles = variants(&knot(), seed, 0.5, [true, false, false, false], &[]);
        let builds: Vec<&Variant> = tiles.iter().filter(|tile| tile.object.body != knot().body).collect();
        assert!(builds.len() <= 1);
        for tile in builds {
            seen = true;
            assert!(tile.mesh);
            let Body::Crazy { shape, .. } = &tile.object.body else { panic!() };
            let steps = shape.value * engine::SHAPE_STEPS;
            assert!((steps - steps.round()).abs() < 1e-4, "on a step: {}", shape.value);
        }
        for object in [Object::shape("Cube"), knot()] {
            let tiles = variants(&object, seed, 0.9, [false; 4], &[]);
            let builds = |tile: &&Variant| tile.object.body != object.body && !matches!(tile.object.body, Body::Shape(_));
            assert!(tiles.iter().filter(builds).count() <= 1, "{:?}", tiles.iter().map(|tile| &tile.label).collect::<Vec<_>>());
            assert!(tiles.iter().filter(builds).all(|tile| tile.mesh));
        }
    }
    assert!(seen, "some round moves the Shape");
}

/// Shape tiles swap the body: the mild one for another of its family, the bold one for one of
/// another; a source named after its body takes the new name, one named by the user keeps its own.
/// Text keeps its body.
#[test]
fn shape_tiles_swap_the_body() {
    let only_shape = [false, true, true, true];
    for seed in 0..40 {
        let cube = Object::shape("Cube");
        let tiles = variants(&cube, seed, 0.5, only_shape, &[]);
        // the eight are Shape's when the others are locked; the places are mild and bold in turn
        let mild = &tiles[0].object;
        assert!(matches!(&mild.body, Body::Shape(name) if name != "Cube" && *name == mild.name), "{}", tiles[0].label);
        assert_ne!(std::mem::discriminant(&tiles[1].object.body), std::mem::discriminant(&cube.body), "{}", tiles[1].label);
        let names: Vec<&str> = tiles.iter().filter_map(|tile| body_name(&tile.object.body)).collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "no shape twice a round: {names:?}");
        let named = Object { name: "My cube".into(), ..cube.clone() };
        assert!(variants(&named, seed, 0.5, only_shape, &[]).iter().all(|tile| tile.object.name == "My cube"));
        let text = Object::text("Hi");
        assert!(variants(&text, seed, 0.5, [false; 4], &[]).iter().all(|tile| matches!(tile.object.body, Body::Text { .. })));
    }
}

/// Shape on text and an SVG keeps the words and the drawing: the Depth moves, or (bold, one a round)
/// the font or the Bevel, which builds a mesh; a font file of the user's stays.
#[test]
fn shape_on_text_and_svg_keeps_words_and_drawing() {
    let only_shape = [false, true, true, true];
    let (mut fonts, mut depths, mut bevels) = (0, 0, 0);
    let mut own_font = Object::text("Hi");
    if let Body::Text { font, .. } = &mut own_font.body {
        *font = "/fonts/Mine.ttf".into();
    }
    for seed in 0..40 {
        for source in [Object::text("Hi"), Object::svg("logo.svg"), own_font.clone()] {
            let tiles = variants(&source, seed, 0.5, only_shape, &[]);
            assert!(tiles.iter().filter(|tile| tile.mesh).count() <= 1, "one mesh build a round");
            for tile in &tiles {
                match (&source.body, &tile.object.body) {
                    (Body::Text { words, font, depth, .. }, Body::Text { words: now, font: font_now, depth: depth_now, .. }) => {
                        assert_eq!(words, now, "{}", tile.label);
                        if font != font_now {
                            assert!(engine::FONTS.contains(&font.as_str()), "a font file was swapped: {}", tile.label);
                            assert!(tile.mesh, "{}", tile.label);
                            fonts += 1;
                        }
                        depths += usize::from(depth.value != depth_now.value);
                    }
                    (Body::Svg { path, bevel, .. }, Body::Svg { path: now, bevel: bevel_now, .. }) => {
                        assert_eq!(path, now, "{}", tile.label);
                        bevels += usize::from(bevel != bevel_now);
                    }
                    (before, after) => panic!("{before:?} became {after:?}"),
                }
            }
        }
    }
    assert!(fonts > 20 && depths > 100 && bevels > 20, "fonts {fonts}, depths {depths}, bevels {bevels}");
}

/// Colour is a mood: up, the tiles bring colourful presets, rows in colour and colours moving;
/// down, monochrome presets and colours taken out; at 0 the tiles are exactly those without it.
#[test]
fn the_colour_mood_leans_the_tiles() {
    let sources = [Object::shape("Cube"), Object::text("Hi"), knot()];
    // over many rounds: colourful presets brought, monochrome ones brought, colours on or moving
    let tally = |colour: f32| {
        let (mut bright, mut grey, mut coloured) = (0.0, 0.0, 0);
        for source in &sources {
            for seed in 0..150 {
                for tile in variants_in(source, seed, 0.5, colour, [false; 4], &[]) {
                    for child in tile.object.children.iter().filter(|child| source.children.iter().all(|old| old.id != child.id)) {
                        let leans = colourful(&child.kind);
                        (bright, grey) = (bright + leans.max(0.0), grey + (-leans).max(0.0));
                    }
                    for (row, index, _) in colour_spots(&tile.object, &[]) {
                        let param = &tile.object.children[row].params[index];
                        coloured += usize::from(param.value > 0.0 || param.modulation.is_some());
                    }
                }
            }
        }
        (bright, grey, coloured)
    };
    let (up, middle, down) = (tally(1.0), tally(0.0), tally(-1.0));
    assert!(up.0 > middle.0 * 1.5 && middle.0 > down.0, "colourful presets: {} {} {}", up.0, middle.0, down.0);
    assert!(down.1 > middle.1 * 1.5 && middle.1 > up.1, "monochrome presets: {} {} {}", up.1, middle.1, down.1);
    assert!(up.2 > middle.2 * 3, "colours on or moving: {} against {}", up.2, middle.2);
    // a coloured source loses colours in a grey mood
    let mut lit = knot();
    for child in &mut lit.children {
        if let Some(index) = preset(&child.kind).unwrap().params.iter().position(|(name, _)| *name == "Colour") {
            child.params[index].value = 0.3;
        }
    }
    let whitened = (0..100)
        .flat_map(|seed| variants_in(&lit, seed, 0.5, -1.0, [false; 4], &[]))
        .filter(|tile| tile.short.starts_with("White"))
        .count();
    assert!(whitened > 20, "{whitened} tiles took a colour out");
    for source in &sources {
        assert_eq!(variants_in(source, 3, 0.5, 0.0, [false; 4], &[]), variants(source, 3, 0.5, [false; 4], &[]));
    }
}

/// The presets a tile brings suit the body: text gets its deforms along the line and rarely an
/// Explode, a sculpture rarely a Wireframe.
#[test]
fn presets_suit_the_body() {
    let only_effects = [true, false, true, true];
    let count = |source: &Object, name: &str| {
        (0..300).flat_map(|seed| variants(source, seed, 0.5, only_effects, &[])).filter(|tile| tile.short == format!("+ {name}")).count()
    };
    let text = Object::text("Hi");
    let (twists, explodes) = (count(&text, "Twist"), count(&text, "Explode"));
    assert!(twists > explodes * 4, "on text: Twist {twists}, Explode {explodes}");
    let cube = Object::shape("Cube");
    assert!(count(&cube, "Explode") > explodes * 4, "a cube takes Explode more than text");
    let coral = Object {
        body: Body::Generative { name: "Coral".into(), seed: 0.5, density: 0.5, swirl: 0.5, drift: engine::Param::new(0.3) },
        ..cube.clone()
    };
    assert!(count(&cube, "Wireframe") > count(&coral, "Wireframe") * 2, "lines tangle on a sculpture");
    for tile in (0..100).flat_map(|seed| variants(&text, seed, 0.5, only_effects, &[])) {
        for child in tile.object.children.iter().filter(|child| ALONG_THE_LINE.contains(&child.kind.as_str())) {
            let axis = preset(&child.kind).unwrap().params.iter().position(|(name, _)| *name == "Axis").unwrap();
            assert_eq!(child.params[axis].value, engine::AXES.value(1), "{} runs along the line", child.kind);
        }
    }
}

/// Drums hit only sizes and amounts and always push up; no modulation goes on a mapped, stepped,
/// Colour or beat-rate value or one already moving; Motion locked, no tile adds one.
#[test]
fn motion_keeps_its_rules() {
    // each value by name, with whether it is stepped
    let modulations = |object: &Object| -> Vec<(String, engine::Param, bool)> {
        let rows = object.children.iter().flat_map(|child| {
            let def = preset(&child.kind).unwrap();
            child.params.iter().enumerate().map(move |(index, param)| {
                let stepped = matches!(def.reading(index), Reading::Steps(_));
                (format!("{} {}", child.kind, def.params[index].0), param.clone(), stepped)
            })
        });
        let own = object.placement.iter().enumerate().map(|(index, param)| (engine::PLACEMENT[index].0.to_string(), param.clone(), false));
        rows.chain(own).collect()
    };
    let mut source = knot();
    // a Strobe in place of Neon rim: never set moving
    source.children[4] = Child::new("Strobe").unwrap();
    let kept: Vec<(Option<u32>, usize)> = vec![(Some(source.children[2].id), 1), (None, 4)]; // Ring Radius, Turn
    let mut seen = [false; 2];
    for seed in 0..80 {
        for heat in [0.2, 0.9] {
            // no two tiles of a round set the same value moving
            let mut set_moving: Vec<String> = Vec::new();
            for tile in variants(&source, seed, heat, [false; 4], &kept) {
                let before = modulations(&source);
                for (name, param, stepped) in modulations(&tile.object) {
                    let Some(modulation) = &param.modulation else { continue };
                    if before.iter().any(|(had, old, _)| *had == name && old.modulation.as_ref() == Some(modulation)) {
                        continue;
                    }
                    assert!(!set_moving.contains(&name), "{name} set moving twice in a round");
                    set_moving.push(name.clone());
                    let value = name.rsplit(' ').next().unwrap();
                    assert!(!stepped && !["Colour", "Every"].contains(&value), "{name} set moving");
                    assert!(name != "Ring Radius" && name != "Turn", "{name} is mapped");
                    assert!(!name.starts_with("Strobe"), "{name}: Strobe's latch holds no modulator");
                    if matches!(modulation.source, engine::Source::Kick | engine::Source::Bass | engine::Source::Hats) {
                        seen[0] = true;
                        assert!(HIT.contains(&value), "a drum on {name}");
                        assert!(modulation.amount > 0.0 && param.value + modulation.amount <= 1.0 + 1e-6, "{name} hit goes up and shows");
                    } else {
                        seen[1] = true;
                    }
                }
            }
            for tile in variants(&source, seed, heat, [false, false, false, true], &kept) {
                let new = |object: &Object| modulations(object).iter().filter(|(_, param, _)| param.modulation.is_some()).count();
                assert!(new(&tile.object) <= new(&source), "Motion locked: {}", tile.label);
            }
        }
    }
    assert_eq!(seen, [true; 2], "drums and LFO / Random both come up");
}

/// Mutate and Motion move values that show: a faint one (a Twist's Centre, a Pulse's Decay) never
/// moves while the tree has a stronger one, and Post-Processing that barely shows on an object is
/// never offered.
#[test]
fn tiles_move_values_that_show() {
    let mut source = knot();
    for name in ["Twist", "Pulse"] {
        let at = row_for(&source, kind_of(&Child::new(name).unwrap()).unwrap());
        source.attach(Child::new(name).unwrap(), at);
    }
    let faint = |child: &Child, index: usize| {
        let def = preset(&child.kind).unwrap();
        shows(def, def.params[index].0) < crate::jam::WEAK
    };
    let mut moved = 0;
    for seed in 0..200 {
        for heat in [0.0, 0.5, 1.0] {
            for tile in variants(&source, seed, heat, [false; 4], &[]) {
                assert!(
                    tile.object.children.iter().all(|child| !FAINT_POST.contains(&child.kind.as_str())),
                    "a faint Post offered: {}",
                    tile.label
                );
                if !(tile.short.starts_with("Mutate") || matches!(tile.kind, Kind::Motion)) || tile.label.contains(';') {
                    continue;
                }
                for child in &tile.object.children {
                    let Some(before) = source.children.iter().find(|old| old.id == child.id) else { continue };
                    for (index, param) in child.params.iter().enumerate() {
                        let old = before.params.get(index);
                        let changed = old.is_none_or(|old| old.value != param.value || old.modulation != param.modulation);
                        if changed {
                            moved += 1;
                            assert!(!faint(child, index), "{}: a faint value moved", tile.label);
                        }
                    }
                }
            }
        }
    }
    assert!(moved > 100, "Mutate and Motion moved values ({moved})");
}

/// A tree of three rows or more always offers a simpler tile at key 2: a row fewer, or a modulation
/// fewer, and nothing added; with fewer rows key 2 is Build's bold tile.
#[test]
fn three_rows_always_offer_a_simpler_tile() {
    let moving =
        |object: &Object| object.children.iter().flat_map(|child| &child.params).filter(|param| param.modulation.is_some()).count();
    for source in [knot(), full()] {
        for seed in 0..60 {
            let tiles = variants(&source, seed, 1.0, [false; 4], &[]);
            let tile = &tiles[1];
            assert!(tile.less, "{}", tile.label);
            let simpler = tile.object.children.len() + 1 == source.children.len() || moving(&tile.object) + 1 == moving(&source);
            assert!(simpler && tile.label.starts_with(['−', 'S']), "{}", tile.label);
            assert!(tile.object.children.iter().all(|child| source.children.iter().any(|old| old.id == child.id)));
            assert!(tiles.iter().filter(|tile| tile.less).count() == 1);
        }
    }
    let mut two = knot();
    two.children.truncate(2);
    assert!(variants(&two, 1, 0.5, [false; 4], &[]).iter().all(|tile| !tile.less));
}

/// A new seed is never one handed out before: Reroll, Back, Reroll does not show the tiles just
/// turned down again.
#[test]
fn a_new_round_never_repeats_an_old_seed() {
    let mut state = State::default();
    let object = knot();
    state.was = Some(object.clone());
    state.turn();
    let first = state.seed;
    state.leave(&object);
    state.turn();
    let rerolled = state.seed;
    // Back: the first round's seed again, then a Reroll
    state.seed = first;
    state.turn();
    assert!(state.seed != first && state.seed != rerolled, "{} after {first} and {rerolled}", state.seed);
    state.forget();
    assert!(!state.can_go(object.id, true) && state.was.is_none(), "another show: nothing of this one's rounds");
}

/// Mutate never moves a beat rate: Spin's Every stays where a tile mutates Spin.
#[test]
fn mutate_leaves_beat_rates() {
    for seed in 0..60 {
        for tile in variants(&knot(), seed, 0.2, [true, true, false, false], &[]) {
            if tile.short.starts_with("Mutate") {
                assert!(!tile.short.contains("Every"), "{}", tile.short);
                assert_eq!(tile.object.children[0].params[0], knot().children[0].params[0]);
            }
        }
    }
}

/// A pick's new rows get ids of their own, never a placeholder.
#[test]
fn landed_rows_get_fresh_ids() {
    for tile in variants(&Object::shape("Cube"), 4, 0.9, [false; 4], &[]) {
        let landed = landed(tile.object);
        assert!(landed.children.iter().all(|child| !is_placeholder(child.id) && child.id != 0));
    }
}

/// A cube jammed by a few picks, its eight tiles round it as Perform's 3 × 3, after 0, 4 and 12
/// picks: `jam-<picks>.png` in `FRAKTVLIZER_SHOT`, each tile's label printed. Each pick takes the
/// next tile round, at Heat 0.5. To look at, not a check:
/// `FRAKTVLIZER_SHOT=<dir> cargo test -p fraktvlizer render_jam_tiles -- --ignored --nocapture`
#[test]
#[ignore]
fn render_jam_tiles() {
    use engine::{Clip, Engine, Layer, PREVIEW_SIZE, Signals};
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { panic!("FRAKTVLIZER_SHOT=<dir> says where the sheets go") };
    let gpu = engine::Gpu::open();
    let (width, height) = PREVIEW_SIZE;
    let mut engine = Engine::new(gpu.device, gpu.queue, width, height);
    // drawn once its mesh is built (lit pixels), a second into its motion
    let mut draw = |object: &Object| {
        let layer = Layer { clips: vec![Some(Clip::of_object(object))], playing: Some(0), ..Layer::new("3D", 1) };
        let show = Show { width, height, objects: vec![object.clone()], layers: vec![layer], ..Show::new() };
        let mut pixels = Vec::new();
        for frame in 0..400 {
            let time = 1.0 + frame as f32 / 60.0;
            engine.render(&show, time, &Signals::with_bands(time * 2.0, time, [0.5, 0.4, 0.3]));
            pixels = engine.read_preview();
            if frame > 10 && pixels.chunks(4).any(|pixel| pixel[0] > 60) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        pixels
    };
    let mut object = Object::shape("Cube");
    for picks in 0..=12 {
        let seed = picks as u64 + 1;
        let tiles = variants(&object, seed, 0.5, [false; 4], &[]);
        if [0, 4, 12].contains(&picks) {
            println!("after {picks} picks: {}", object.children.iter().map(|child| child.kind.as_str()).collect::<Vec<_>>().join(", "));
            let (sheet_width, sheet_height) = (width as usize * 3, height as usize * 3);
            let mut sheet = vec![0u8; sheet_width * sheet_height * 4];
            for place in 0..9 {
                let shown = if place == 4 { object.clone() } else { tiles[place - usize::from(place > 4)].object.clone() };
                if place != 4 {
                    let tile = &tiles[place - usize::from(place > 4)];
                    println!("  {} {:?}: {}", place - usize::from(place > 4) + 1, tile.kind, tile.label);
                }
                let pixels = draw(&shown);
                let (left, top) = ((place % 3) * width as usize, (place / 3) * height as usize);
                for row in 0..height as usize {
                    let from = row * width as usize * 4;
                    let to = ((top + row) * sheet_width + left) * 4;
                    sheet[to..to + width as usize * 4].copy_from_slice(&pixels[from..from + width as usize * 4]);
                }
            }
            let path = std::path::Path::new(&dir).join(format!("jam-{picks}.png"));
            engine::save_picture(&path, (sheet_width as u32, sheet_height as u32), &sheet).unwrap();
        }
        object = landed(tiles[picks % 8].object.clone());
    }
}
