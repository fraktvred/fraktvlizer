//! Patches: compiling, wiring, broken edits, snapshots, node pictures, shader and text nodes, background builds.

use super::*;

#[test]
fn patches_compile_wire_and_keep_playing_through_a_broken_edit() {
    let mut e = engine();
    // Solid → Invert → Mix (against nothing) → Output
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let (solid, invert, mix) = (patch.add("Solid", [0.0; 2]), patch.add("Invert", [0.0; 2]), patch.add("Mix", [0.0; 2]));
    assert_eq!(patch.node(mix).map(|node| (node.inputs(), node.params())), Some((2, vec![("amount".to_string(), 0.5)])));
    assert_eq!((patch.node(solid).unwrap().inputs(), patch.node(invert).unwrap().inputs()), (0, 1));
    near(centre(&mut e, vec![patched(&patch)]), 0); // nothing wired to the output
    patch.connect(solid, 1, 0);
    near(centre(&mut e, vec![patched(&patch)]), 255);
    patch.connect(invert, 1, 0); // replaces the wire from Solid
    patch.connect(solid, invert, 0);
    near(centre(&mut e, vec![patched(&patch)]), 0);
    patch.nodes[2].ports[0].param.value = 0.25; // Invert's amount: a quarter of the way to black
    near(centre(&mut e, vec![patched(&patch)]), 191);
    patch.connect(mix, 1, 0);
    patch.connect(solid, mix, 1); // half way from nothing on input a to white on input b
    near(centre(&mut e, vec![patched(&patch)]), 128);
    // parameters follow modulators, each node its own
    patch.nodes[3].ports[0].param.modulation =
        Some(Modulation { source: Source::Bass, amount: 1.0, shape: Shape::Sine, beats: 1.0, gate: 0.0, ..Default::default() });
    near(centre_of(&mut e, &show(vec![patched(&patch)]), &Signals { bands: [0.25, 0.0, 0.0], ..Signals::default() }), 191);

    // two shader nodes with the same helper and parameter names do not clash
    let code = "uniform level: f32 = 0.5;\nfn helper(c: vec3f) -> vec3f { \
        return c * level; }\nfn node(uv: vec2f) -> vec3f { return \
        helper(in_a(uv)); }";
    let (first, second) = (patch.add(SHADER, [0.0; 2]), patch.add(SHADER, [0.0; 2]));
    for id in [first, second] {
        let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
        node.code = code.into();
        node.sync();
    }
    patch.connect(solid, first, 0);
    patch.connect(first, second, 0);
    patch.connect(second, 1, 0);
    assert_eq!(check_patch(&patch), Ok(()));
    near(centre(&mut e, vec![patched(&patch)]), 64); // white halved twice
    assert_eq!(patch.exposed().len(), 0);
    patch.nodes.last_mut().unwrap().ports[0].exposed = true;
    assert_eq!(patch.exposed()[0].0, "Shader: level");

    // a shader node that does not compile is reported, and the patch keeps playing as it last did
    patch.nodes.last_mut().unwrap().code = "fn node(uv: vec2f) -> vec3f { return in_a(uv) * ; }".into();
    assert!(check_patch(&patch).is_err());
    near(centre(&mut e, vec![patched(&patch)]), 64);
    // a loop is reported too
    patch.connect(second, first, 0);
    assert_eq!(patch.compile(), Err("The wires form a loop through Shader".to_string()));
    patch.remove(second);
    patch.remove(1); // the output stays
    assert!(patch.node(1).is_some() && patch.wires.iter().all(|wire| wire.from != second && wire.to != second));

    // every kind of node compiles, wired or not, and so does the patch a new clip starts with
    let kinds = GENERATORS
        .iter()
        .map(|def| def.name)
        .chain(EFFECTS.iter().map(|def| def.name))
        .chain(OPERATORS.iter().map(|(name, _, _)| *name))
        .chain([SHADER]);
    for kind in kinds {
        let mut patch = Patch::starter();
        let node = patch.add(kind, [0.0; 2]);
        patch.connect(node, 1, 0);
        assert_eq!(check_patch(&patch), Ok(()), "{kind} with nothing wired in");
        patch.connect(2, node, 0);
        patch.connect(2, node, 1);
        assert_eq!(check_patch(&patch), Ok(()), "{kind} wired");
    }
    assert_eq!(check_patch(&Patch::starter()), Ok(()));
}

/// A bypassed node passes its first input through; a shader node's error is found on its own
/// line of code, with a short message.
#[test]
fn bypassed_nodes_pass_through_and_shader_errors_name_their_line() {
    let mut e = engine();
    let mut patch = Patch::starter(); // Plasma → Output
    let invert = patch.add("Invert", [0.0; 2]);
    patch.connect(2, invert, 0);
    patch.connect(invert, 1, 0);
    let white = |patch: &Patch| {
        let solid = patch.nodes.iter().position(|node| node.kind == "Plasma").unwrap();
        let mut patch = patch.clone();
        patch.nodes[solid] = Node { kind: "Solid".into(), ..Node::new(2, "Solid", [0.0; 2]) };
        patch
    };
    near(centre(&mut e, vec![patched(&white(&patch))]), 0);
    patch.nodes.iter_mut().find(|node| node.id == invert).unwrap().bypass = true;
    near(centre(&mut e, vec![patched(&white(&patch))]), 255);

    let mut shader = Node::new(5, SHADER, [0.0; 2]);
    assert_eq!(engine::check_shader(&shader), Ok(()));
    shader.code = "uniform glow: f32 = 0.6;\n\nfn node(uv: vec2f) -> vec3f {\n    let x = 1.0;\n    return in_b(uv) * nothing;\n}".into();
    let (line, message) = engine::check_shader(&shader).unwrap_err();
    assert_eq!(line, Some(5), "{message}");
    assert!(!message.contains('\n') && message.contains("nothing"), "{message}");
}

/// Snapshots A and B of a patch: the blend moves every value that differs between them at once,
/// per frame, so a modulated blend moves the picture; values equal in both stay the node's own.
#[test]
fn a_patch_blends_between_its_snapshots() {
    let mut e = engine();
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let solid = patch.add("Solid", [0.0; 2]);
    patch.connect(solid, 1, 0);
    let level = |patch: &mut Patch, value: f32| patch.nodes.iter_mut().find(|node| node.id == solid).unwrap().ports[2].param.value = value;
    level(&mut patch, 0.0);
    patch.store(false);
    level(&mut patch, 1.0);
    patch.store(true);
    patch.snapshots.as_mut().unwrap().blend.param.value = 0.25;
    near(centre(&mut e, vec![patched(&patch)]), 64);
    // an LFO on the blend: a saw at beat 0.5 of 1 is half way
    patch.snapshots.as_mut().unwrap().blend.param = Param {
        value: 0.0,
        modulation: Some(Modulation { source: Source::Lfo, amount: 1.0, shape: Shape::Saw, beats: 1.0, gate: 0.0, ..Default::default() }),
    };
    near(centre_of(&mut e, &show(vec![patched(&patch)]), &Signals { beat: 0.5, ..Signals::default() }), 128);
    // go_to writes the look into the nodes, so the editor shows it
    patch.go_to(1.0);
    assert_eq!(patch.node(solid).unwrap().ports[2].param.value, 1.0);
    patch.go_to(0.0);
    assert_eq!(patch.node(solid).unwrap().ports[2].param.value, 0.0);
    // Perform sees the blend once it is shown there, after the nodes' own
    assert!(patch.exposed().is_empty());
    patch.snapshots.as_mut().unwrap().blend.exposed = true;
    assert_eq!(patch.exposed().into_iter().map(|(name, _)| name).collect::<Vec<_>>(), [engine::BLEND_NAME]);
}

/// A node's picture is its patch drawn with that node wired into the output: Solid → Invert →
/// Output draws black, Solid alone white, at the small size node pictures are drawn at.
#[test]
fn a_node_alone_draws_its_own_picture() {
    let mut e = engine();
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let (solid, invert) = (patch.add("Solid", [0.0; 2]), patch.add("Invert", [0.0; 2]));
    patch.connect(solid, invert, 0);
    patch.connect(invert, 1, 0);
    near(centre_of(&mut e, &Show::patch_alone(patch.clone(), (64, 36)), &Signals::default()), 0);
    patch.connect(solid, 1, 0); // what the editor's soloed form of the Solid node is
    near(centre_of(&mut e, &Show::patch_alone(patch, (64, 36)), &Signals::default()), 255);
}

/// A shader node's parameters keep their ports by name when a `uniform` line is added above
/// them, by place when renamed; a comment is not code; a default that is no number is refused.
#[test]
fn a_shader_nodes_code_keeps_its_parameters_and_ignores_comments() {
    let mut patch = Patch::starter();
    let id = patch.add(SHADER, [0.0; 2]);
    patch.connect(id, 1, 0);
    let body = "fn node(uv: vec2f) -> vec3f { var sum = 0.0; for (var i = 0; i < 2; i++) { sum += amount; } return vec3f(sum); }";
    let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.set_code(format!("uniform amount: f32 = 0.5;\n{body}"));
    (node.ports[0].param.value, node.ports[0].exposed) = (0.9, true);
    node.set_code(format!("uniform size: f32 = 0.2;\nuniform amount: f32 = 0.5;\n// a helper fn for in_b\n{body}"));
    assert_eq!(
        (node.ports[0].param.value, node.ports[0].exposed, node.ports[1].param.value, node.ports[1].exposed),
        (0.2, false, 0.9, true)
    );
    assert_eq!(node.inputs(), 0, "an input named in a comment is not read");
    node.set_code(format!("uniform size: f32 = nan;\nuniform amount: f32 = 0.5;\n// a helper fn for in_b\n{body}"));
    assert_eq!(node.ports[0].param.value, 0.2, "the same name keeps its port");
    node.set_code(format!("uniform fresh: f32 = nan;\n{body}").replace("amount", "strength") + "\nuniform strength: f32 = 0.5;");
    assert_eq!(node.ports[0].param.value, 0.2, "renamed in place, it keeps its port");
    node.set_code(format!("uniform amount: f32 = inf;\n{body}"));
    assert!(node.ports[0].param.value.is_finite());
    node.set_code(format!("uniform amount: f32 = 0.5;\n// a helper fn for the sum\n{body}"));
    check_patch(&patch).expect("`for` in a comment does not rename the loop");
    // a struct's field named like a parameter is a field where it is declared, too
    let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.set_code(
        "uniform amount: f32 = 0.5;\nstruct Wave { amount: f32, \
        speed: f32 }\nfn node(uv: vec2f) -> vec3f { let wave = \
        Wave(amount, 1.0); return vec3f(wave.amount * wave.speed); }"
            .into(),
    );
    check_patch(&patch).expect("the field keeps its name");
    // valid WGSL that the patch's pipeline cannot hold is refused here, not only by the GPU
    let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.set_code(
        "@group(1) @binding(0) var picture: texture_2d<f32>;\nfn \
        node(uv: vec2f) -> vec3f { return textureLoad(picture, \
        vec2i(0), 0).rgb; }"
            .into(),
    );
    assert!(check_patch(&patch).is_err_and(|error| error.contains("bindings")));
}

/// The graph hash changes with everything the compiled WGSL depends on, and not with values,
/// positions or names, which the renderer passes as uniforms or does not draw at all.
#[test]
fn the_graph_hash_follows_what_compiles() {
    let patch = Patch::starter();
    let hash = patch.shape_hash();
    let mut moved = patch.clone();
    moved.nodes[1].pos = [9.0, 9.0];
    moved.nodes[1].ports[0].param.value = 0.9;
    (moved.nodes[1].ports[0].label, moved.nodes[1].ports[0].exposed) = (Some("Warm".into()), true);
    assert_eq!(moved.shape_hash(), hash);
    let mut changed = Vec::new();
    let mut bypassed = patch.clone();
    bypassed.nodes[1].bypass = true;
    changed.push(bypassed);
    let mut kind = patch.clone();
    kind.nodes[1].kind = "Noise flow".into();
    changed.push(kind);
    let mut unwired = patch.clone();
    unwired.wires.clear();
    changed.push(unwired);
    let mut fewer = patch.clone();
    fewer.nodes[1].ports.pop();
    changed.push(fewer);
    let mut shader = patch.clone();
    let id = shader.add(SHADER, [0.0; 2]);
    changed.push(shader.clone());
    shader.nodes.last_mut().unwrap().code.push_str("\n// edited");
    assert_ne!(shader.shape_hash(), changed.last().unwrap().shape_hash());
    for other in &changed {
        assert_ne!(other.shape_hash(), hash, "{other:?}");
    }
    let _ = id;
}

/// With `Pipelines::in_background` no render waits for a shader: a clip appears once its
/// pipeline is built, and an edited patch plays as it last did until the edit is.
#[test]
fn pipelines_built_in_the_background_arrive_and_an_edited_patch_plays_on_meanwhile() {
    let (device, queue) = gpu();
    let pipelines = Pipelines::in_background(&device);
    let mut e = Engine::with_pipelines(device.clone(), queue.clone(), 64, 36, pipelines.clone());
    // renders until the centre is `want`, giving the worker time; panics if it never is
    let until = |e: &mut Engine, layers: Vec<Layer>, want: i32| {
        let start = std::time::Instant::now();
        loop {
            let got = centre(e, layers.clone());
            if (got - want).abs() <= 2 {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "still {got}, not {want}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    until(&mut e, vec![layer("Solid", Blend::Normal, 1.0)], 255);
    let mut inverted = layer("Solid", Blend::Normal, 1.0);
    inverted.effects.push(Effect::new("Invert").unwrap());
    until(&mut e, vec![inverted], 0);

    let grey = |level: &str| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let node = patch.add(SHADER, [0.0; 2]);
        patch.nodes.iter_mut().find(|n| n.id == node).unwrap().code = format!("fn node(uv: vec2f) -> vec3f {{ return vec3f({level}); }}");
        patch.connect(node, 1, 0);
        patch
    };
    until(&mut e, vec![patched(&grey("1.0"))], 255);
    // the edit is a new shader: the very next frame still shows the old one or already the new, never nothing
    let edited = centre(&mut e, vec![patched(&grey("0.5"))]);
    assert!(edited >= 126, "an edited patch went dark: {edited}");
    until(&mut e, vec![patched(&grey("0.5"))], 128);

    // a second engine on the same store draws at once what the first one had built
    let mut second = Engine::with_pipelines(device, queue, 64, 36, pipelines);
    near(centre(&mut second, vec![patched(&grey("0.5"))]), 128);
}

/// The browser's Shader is a patch of one shader node, which compiles as it starts and shows its
/// parameters in Perform; a patch of anything else is not one.
#[test]
fn a_shader_clip_is_one_shader_node_with_its_parameters_shown() {
    let mut clip = Clip::shader();
    let patch = clip.patch.as_mut().unwrap();
    check_patch(patch).unwrap();
    assert!(!patch.exposed().is_empty());
    assert_eq!(clip.lone_shader(), Some(2));
    assert_eq!(Clip::patch().lone_shader(), None);
    assert_eq!(Clip::new("Solid").lone_shader(), None);
    // it draws something on its own, with nothing wired into it
    let mut e = engine();
    let layers = vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Shader", 1) }];
    let pixels = (0..100)
        .map(|_| {
            e.render(&show(layers.clone()), 0.0, &Signals::default());
            e.read_preview()
        })
        .find(|pixels| pixels.iter().any(|v| *v > 200))
        .expect("the shader draws once its pipeline is built");
    assert!(pixels.chunks(4).any(|p| p[0] < 50), "rings, not a white screen");
}

/// A Text node (the second node) showing `text`, wired through `then` into the output.
fn text_patch(text: engine::Text, then: &[&str]) -> Patch {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let mut last = patch.add(engine::TEXT_NODE, [0.0; 2]);
    patch.nodes.last_mut().unwrap().text = Some(text);
    for kind in then {
        let node = patch.add(kind, [0.0; 2]);
        patch.connect(last, node, 0);
        last = node;
    }
    patch.connect(last, 1, 0);
    patch
}

/// A Text node draws what a Text clip with its settings draws: font, align, colour, motion, one line a beat and
/// {bpm} (user, 2026-12-28: the same system for both). Its values follow a snapshot blend.
#[test]
fn a_text_node_draws_as_a_text_clip() {
    use engine::{Advance, Align, Flash, Font, Motion, Text};
    let mut e = engine();
    let text = Text {
        lines: "ONE €\n{bpm} BPM".into(),
        font: Font::Monoton,
        align: Align::Left,
        colour: [1.0, 0.3, 0.1].into(),
        motion: Motion::ScrollUp,
        every: 4.0,
        advance: Advance::Beat,
        flash: Flash::Bar,
        ..Text::default()
    };
    let signals = Signals { beat: 1.7, bpm: 174.0, ..Signals::default() };
    let mut draw = |clip: Clip| {
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Text", 1) };
        e.render(&show(vec![layer]), 0.0, &signals);
        e.read_preview()
    };
    let mut clip = Clip { text: Some(text.clone()), ..Clip::text() };
    clip.params[0].value = 0.8;
    clip.params[2].value = 0.2;
    (clip.params[4].value, clip.params[5].value) = (0.6, 0.2);
    let of_clip = draw(clip.clone());
    let mut patch = text_patch(text, &[]);
    assert_eq!(
        patch.nodes[1].params().iter().map(|(_, default)| *default).collect::<Vec<_>>(),
        engine::TEXT_PARAMS.map(|(_, value)| value)
    );
    patch.nodes[1].ports[2].param.value = 0.2;
    (patch.nodes[1].ports[4].param.value, patch.nodes[1].ports[5].param.value) = (0.6, 0.2);
    // Size half way from A's 0.6 to B's 1
    for (b, size) in [(false, 0.6), (true, 1.0)] {
        patch.nodes[1].ports[0].param.value = size;
        patch.store(b);
    }
    patch.snapshots.as_mut().unwrap().blend.param.value = 0.5;
    let of_node = draw(Clip { patch: Some(patch), ..Clip::new("Patch") });
    assert!(of_clip.chunks(4).filter(|p| p[0] > 50).count() > 200, "the clip's words show");
    let most = of_clip.iter().zip(&of_node).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(most <= 1, "{most} off the clip's picture");
}

/// Outline hollows the letters from the inside out, down to a line that is still bright, and Line spacing moves the
/// lines apart without touching their letters, nor cutting them where they overlap.
/// `FRAKTVLIZER_SHOT=<file.png>` saves Outline 0, 0.5, 0.8 and 1, then Line spacing 0 and 1, below each other.
#[test]
fn an_outline_hollows_the_letters_and_line_spacing_moves_the_lines() {
    let (device, queue) = gpu();
    let mut e = Engine::new(device, queue, 640, 360);
    let mut draw = |outline: f32, spacing: f32| {
        let text = engine::Text { lines: "BASS\nWURST".into(), colour: [1.0; 3].into(), ..Default::default() };
        let mut clip = Clip { text: Some(text), ..Clip::text() };
        for (param, value) in clip.params.iter_mut().zip([0.8, 0.1, 0.5, 0.5, outline, spacing]) {
            param.value = value;
        }
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Text", 1) };
        e.render(&Show { width: 640, height: 360, ..show(vec![layer]) }, 0.0, &Signals::default());
        e.read_preview()
    };
    let pictures = [(0.0, 0.5), (0.5, 0.5), (0.8, 0.5), (1.0, 0.5), (0.0, 0.0), (0.0, 1.0)].map(|(o, s)| draw(o, s));
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        let size = (PREVIEW_SIZE.0, PREVIEW_SIZE.1 * pictures.len() as u32);
        engine::save_picture(std::path::Path::new(&path), size, &pictures.concat()).unwrap();
    }
    let light = |picture: &[u8]| picture.chunks(4).map(|p| u64::from(p[0])).sum::<u64>();
    let [filled, half, thinner, thin, tight, wide] = &pictures;
    assert!(light(filled) > light(half) && light(half) > light(thinner) && light(thinner) > light(thin), "hollower and hollower");
    assert!(light(thin) > light(filled) / 20 && thin.chunks(4).any(|p| p[0] > 150), "a line is left");
    // nowhere solid: no block of 5 × 5 pixels stays whole (a stroke of these letters is about 9 wide)
    let across = PREVIEW_SIZE.0 as usize;
    let whole = |at: usize| (0..25).all(|i| thin.get((at + i / 5 * across + i % 5) * 4).is_some_and(|v| *v > 200));
    assert_eq!((0..across * PREVIEW_SIZE.1 as usize).filter(|at| whole(*at)).count(), 0, "hollow all over");
    // never light where the filled letter has none
    assert!(thin.iter().zip(filled).step_by(4).all(|(thin, filled)| *thin <= filled.saturating_add(1)));
    let row_lit = |picture: &[u8]| picture.chunks(PREVIEW_SIZE.0 as usize * 4).filter(|row| light(row) > 2000).count();
    assert!(light(tight).abs_diff(light(filled)) < light(filled) / 10 && light(wide).abs_diff(light(filled)) < light(filled) / 50);
    let rows = |picture: &[u8]| {
        let lit: Vec<bool> = picture.chunks(PREVIEW_SIZE.0 as usize * 4).map(|row| light(row) > 2000).collect();
        lit.iter().rposition(|lit| *lit).unwrap() - lit.iter().position(|lit| *lit).unwrap()
    };
    assert!(rows(tight) < rows(filled) && rows(filled) < rows(wide), "{} {} {}", rows(tight), rows(filled), rows(wide));
    assert!(row_lit(wide) >= row_lit(filled) - 2, "both lines whole");
}

/// A text in the user's own font file draws as the bundled font of the same bytes, on the output once the file is
/// read, and in a picture only then; a file that is gone draws in the bundled font.
#[test]
fn a_text_draws_in_a_font_file() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-own-font-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("mine.ttf");
    std::fs::write(&file, engine::Font::Anton.bytes()).unwrap();
    let (device, queue) = gpu();
    let mut e = Engine::new(device.clone(), queue.clone(), 128, 72);
    let text = |font, file: Option<&std::path::Path>| engine::Text {
        font,
        font_file: file.map(|path| path.to_string_lossy().into_owned()),
        ..Default::default()
    };
    // draws until the file is read (or known to be gone) and the picture is there
    let mut draw = |text: engine::Text| {
        let layer = Layer { clips: vec![Some(Clip { text: Some(text), ..Clip::text() })], playing: Some(0), ..Layer::new("Text", 1) };
        let show = show(vec![layer]);
        for _ in 0..2000 {
            e.render(&show, 0.0, &Signals::default());
            let picture = e.read_preview();
            if picture.chunks(4).any(|p| p[0] > 100) {
                return picture;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the text never showed");
    };
    let (anton, russo) = (draw(text(engine::Font::Anton, None)), draw(text(engine::Font::RussoOne, None)));
    assert!(anton != russo);
    assert!(draw(text(engine::Font::RussoOne, Some(&file))) == anton, "the file's letters");
    assert!(draw(text(engine::Font::RussoOne, Some(&dir.join("gone.ttf")))) == russo, "no file: the bundled font");
    // a file no one asked for yet: the patch's picture waits for it, and is whole when it comes
    let later = dir.join("later.ttf");
    std::fs::write(&later, engine::Font::Anton.bytes()).unwrap();
    let clip = Clip { patch: Some(text_patch(text(engine::Font::RussoOne, Some(&later)), &[])), ..Clip::new("Patch") };
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let mut waited = 0;
    while e.render_pictures(&[(&clip, (0, 0), 0)], 0.0, &Signals::default(), &view, 1, (64, 36)) != [true] {
        waited += 1;
        assert!(waited < 2000, "the picture never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(waited > 0, "not drawn without its words");
    assert!(texture_pixels(&device, &queue, &atlas).chunks(4).any(|p| p[0] > 100), "the words are in it");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A thumbnail or node picture of a patch shows its words, each patch of the batch its own though they share the
/// media layers, in passes (through Kaleido) and as one shader; a patch without words beside them draws as before.
#[test]
fn a_text_node_shows_in_pictures() {
    let (device, queue) = gpu();
    let mut e = Engine::new(device.clone(), queue.clone(), 128, 72);
    let block =
        |colour: [f32; 3]| engine::Text { lines: "█".into(), font: engine::Font::GeistMono, colour: colour.into(), ..Default::default() };
    let clip = |mut patch: Patch| {
        if let Some(node) = patch.nodes.iter_mut().find(|node| node.kind == engine::TEXT_NODE) {
            node.ports[0].param.value = 1.0;
        }
        Clip { patch: Some(patch), ..Clip::new("Patch") }
    };
    let mut wordless = Patch::starter();
    wordless.nodes[1] = Node::new(2, SHADER, [0.0; 2]);
    wordless.nodes[1].set_code("fn node(uv: vec2f) -> vec3f { return vec3f(0.0, 1.0, 1.0); }".into());
    let clips = [
        clip(text_patch(block([1.0, 0.0, 0.0]), &[])),
        clip(text_patch(block([0.0, 1.0, 0.0]), &["Kaleido"])),
        clip(text_patch(block([0.0, 0.0, 1.0]), &["Invert"])),
        clip(wordless),
    ];
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let batch: Vec<_> = clips.iter().enumerate().map(|(i, clip)| (clip, (i, 0), i as u32)).collect();
    assert_eq!(e.render_pictures(&batch, 0.0, &Signals::default(), &view, 2, (32, 18)), [true; 4]);
    let pixels = texture_pixels(&device, &queue, &atlas);
    let centre = |cell: usize| {
        let at = ((cell / 2 * 18 + 9) * 64 + cell % 2 * 32 + 16) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]].map(|v| v > 127)
    };
    assert_eq!([0, 1, 2, 3].map(centre), [[true, false, false], [false, true, false], [true, true, false], [false, true, true]]);
}

/// A Text node of a show from before 2026-12-28 has its words in `code`: they are still drawn, white, in the font it
/// had, and other nodes can colour them; no words, black. `FRAKTVLIZER_SHOT=<file.png>` saves the picture to look at.
#[test]
fn a_text_node_of_an_older_show_writes_its_words() {
    let (device, queue) = gpu();
    let mut e = Engine::new(device, queue, 640, 360);
    let mut draw = |words: &str| {
        let mut patch = text_patch(engine::Text::default(), &["Tint"]);
        (patch.nodes[1].text, patch.nodes[1].code) = (None, words.into());
        patch.nodes[1].ports.truncate(4); // before Outline and Spacing
        patch.nodes[2].ports[2].param.value = 0.0;
        let mut show = Show { width: 640, height: 360, master: Master::default(), layers: vec![patched(&patch)], ..Show::new() };
        show.mend();
        let node = &show.layers[0].clips[0].as_ref().unwrap().patch.as_ref().unwrap().nodes[1];
        assert_eq!((node.code.as_str(), node.text.as_ref().unwrap().lines.as_str()), ("", words));
        assert_eq!(node.ports[4..].iter().map(|port| port.param.value).collect::<Vec<_>>(), [0.0, 0.5], "values that came since");
        check_patch(&patch).expect("a Text node compiles");
        e.render(&show, 0.0, &Signals::default());
        e.read_preview()
    };
    let pixels = draw("FRAKTVRED\nÄß?");
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        engine::save_picture(std::path::Path::new(&path), PREVIEW_SIZE, &pixels).unwrap();
    }
    let lit = pixels.chunks(4).filter(|p| p[0] > 200 && p[1] > 200).count();
    let total = (PREVIEW_SIZE.0 * PREVIEW_SIZE.1) as usize;
    assert!(lit > total / 50 && lit < total / 2, "{lit} of {total} lit");
    assert!(pixels.chunks(4).all(|p| p[2] < 8), "Tint took the blue out");
    // the top-left corner is outside the words
    assert!(pixels[..4 * 8].iter().step_by(4).all(|r| *r < 8));
    assert!(draw("  \n").chunks(4).all(|p| p[0] < 8), "no words, black");
}

/// A Texture node shows its picture in a patch (P3): drawn into the patch's media first, sampled by the node; as
/// one shader (it takes no pass) and wired through an effect alike. A node with no picture is black.
#[test]
fn a_texture_node_shows_its_picture() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-texture-node-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("orange.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 128, 0, 255])).save(&file).unwrap();
    let texture = |path: Option<String>, then: &[&str]| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add(engine::TEXTURE_NODE, [0.0; 2]);
        patch.nodes.iter_mut().find(|n| n.id == id).unwrap().path = path;
        let mut last = id;
        for kind in then {
            let effect = patch.add(kind, [0.0; 2]);
            patch.connect(last, effect, 0);
            last = effect;
        }
        patch.connect(last, 1, 0);
        patch
    };
    let mut e = engine();
    // the picture decodes on a thread: draw until `shows` says it shows, or give up
    let until = |e: &mut Engine, patch: &Patch, shows: &dyn Fn(&[u8]) -> bool| {
        let start = std::time::Instant::now();
        loop {
            e.render(&show(vec![patched(patch)]), 1.0, &Signals::default());
            let pixels = e.read_preview();
            let centre = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
            let rgb = pixels[centre..centre + 3].to_vec();
            if shows(&rgb) || start.elapsed().as_secs() > 10 {
                return rgb;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let path = Some(file.to_string_lossy().into_owned());
    let alone = until(&mut e, &texture(path.clone(), &[]), &|rgb| rgb[0] > 200);
    assert!(alone[0] > 200 && (100..160).contains(&alone[1]) && alone[2] < 20, "orange: {alone:?}");
    let inverted = until(&mut e, &texture(path.clone(), &["Invert"]), &|rgb| rgb[2] > 200);
    assert!(inverted[0] < 50 && inverted[2] > 200, "through Invert: {inverted:?}");
    // Kaleido read by RGB split, which samples: Kaleido is a pass of its own, reading the media from there
    let in_passes = texture(path, &["Kaleido", "RGB split"]);
    assert_eq!(in_passes.passes().len(), 1, "Kaleido's pass");
    let kaleido = until(&mut e, &in_passes, &|rgb| rgb[0] > 200);
    assert!(kaleido[0] > 200 && kaleido[2] < 20, "through a pass: {kaleido:?}");
    let empty = until(&mut e, &texture(None, &[]), &|_| true);
    assert!(empty.iter().all(|c| *c < 8), "no picture is black: {empty:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Ramp's shader draws what its CPU twin `ramp_colour` says, which the inspector's bar shows: alone (the
/// grey across the frame), four stops out of port order, two at one place, in each Blend; and a 4-colour Ramp of
/// before, upgraded, draws its old colours.
#[test]
fn a_ramp_draws_what_its_bar_shows() {
    let mut e = engine();
    let (width, height) = (engine::PREVIEW_SIZE.0 as usize, engine::PREVIEW_SIZE.1 as usize);
    let check = |e: &mut Engine, patch: &Patch, want: &dyn Fn(f32) -> [f32; 3], what: &str| {
        e.render(&show(vec![patched(patch)]), 1.3, &Signals { beat: 2.6, ..Signals::default() });
        let pixels = e.read_preview();
        let row = &pixels[height / 2 * width * 4..(height / 2 + 1) * width * 4];
        // the preview scales the 64-wide composition up 5 times: its pixel k's middle is preview pixel 5k + 2
        let scale = width / 64;
        for k in 0..64 {
            let (pixel, colour) = (&row[(scale * k + scale / 2) * 4..][..3], want((k as f32 + 0.5) / 64.0));
            let near = (0..3).all(|i| (colour[i] * 255.0 - pixel[i] as f32).abs() <= 3.0);
            assert!(near, "{what}: pixel {k} drew {pixel:?}, the bar says {colour:?}");
        }
    };
    let alone = |values: &[(usize, f32)]| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add(engine::RAMP_NODE, [0.0; 2]);
        patch.connect(id, 1, 0);
        for (port, value) in values {
            patch.nodes[1].ports[*port].param.value = *value;
        }
        patch
    };
    let p = engine::ramp_port;
    // Stops 4 (2/6 of 2..8); white at 0.8, then red at 0.2, blue and green both at 0.5, black at 0 by default
    let mut values = vec![(engine::RAMP_STOPS, 2.0 / 6.0), (p(1, 0), 0.8)];
    values.extend([(p(2, 0), 0.2), (p(2, 1), 0.0), (p(2, 2), 1.0), (p(2, 3), 1.0)]);
    values.extend([(p(3, 0), 0.5), (p(3, 1), 0.66), (p(3, 2), 1.0), (p(3, 3), 1.0)]);
    for blend in 0..3 {
        values.push((engine::RAMP_BLEND, blend as f32 / 2.0));
        let patch = alone(&values);
        let (stops, read) = engine::ramp_stops(&patch.nodes[1], &Signals::default());
        assert_eq!((stops.len(), read), (4, blend));
        check(&mut e, &patch, &|t| engine::ramp_colour(&stops, blend, t), engine::RAMP_BLENDS[blend]);
    }
    // a Ramp of before: Colours 4, (Hue, Light) each; drawn `wheel(hue)` darkened or lightened, evenly spaced
    let old = [1.0, 0.1, 0.2, 0.4, 0.5, 0.7, 0.8, 0.95, 0.5];
    let mut patch = alone(&[]);
    patch.nodes[1].ports = old.iter().map(|value| engine::Port::new(*value)).collect();
    patch.upgrade_ramps();
    let stop = |i: usize| {
        let (hue, light) = (old[1 + 2 * i], old[2 + 2 * i]);
        let wheel = [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|shift: f32| 0.5 + 0.5 * (std::f32::consts::TAU * (hue - shift)).cos());
        wheel.map(|c| if light < 0.5 { c * light * 2.0 } else { c + (1.0 - c) * (light * 2.0 - 1.0) })
    };
    let was = |t: f32| {
        let at = t * 3.0;
        let i = (at.floor() as usize).min(2);
        let (from, to) = (stop(i), stop(i + 1));
        std::array::from_fn(|c| from[c] + (to[c] - from[c]) * (at - i as f32))
    };
    check(&mut e, &patch, &was, "an old Ramp");
}

/// A Ramp colours by brightness (Tunnel → Ramp, black to red), and wired into a generator that colours through
/// `vivid` (Net) it is that generator's palette; unwired, Net keeps its own colours (G2).
#[test]
fn a_ramp_colours_by_brightness_and_is_a_generator_s_palette() {
    let mut e = engine();
    // a two-stop Ramp, each stop's Hue, Saturation and Brightness: Hue 0 is red
    let ramp = |patch: &mut Patch, stops: [[f32; 3]; 2]| {
        let id = patch.add(engine::RAMP_NODE, [0.0; 2]);
        let node = patch.nodes.iter_mut().find(|n| n.id == id).unwrap();
        for (stop, colour) in stops.iter().enumerate() {
            for (value, x) in colour.iter().enumerate() {
                node.ports[engine::ramp_port(stop, 1 + value)].param.value = *x;
            }
        }
        id
    };
    let draw = |e: &mut Engine, patch: &Patch| {
        e.render(&show(vec![patched(patch)]), 1.3, &Signals { beat: 2.6, ..Signals::default() });
        e.read_preview()
    };
    let reddish = |p: &[u8]| p[0] >= p[1] && p[1].abs_diff(p[2]) <= 2;

    let mut tunnel = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let source = tunnel.add("Tunnel", [0.0; 2]);
    let coloured = ramp(&mut tunnel, [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0]]);
    tunnel.connect(source, coloured, 0);
    tunnel.connect(coloured, 1, 0);
    let pixels = draw(&mut e, &tunnel);
    assert!(pixels.chunks(4).all(reddish), "black to red");
    assert!(pixels.chunks(4).any(|p| p[0] > 150 && p[1] < 80), "the lit lines red");

    // Net at full Colour: unwired its own colours, a red-only Ramp wired in makes it red, red to cyan both
    let net = |palette: Option<[f32; 2]>| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add("Net", [0.0; 2]);
        patch.nodes.iter_mut().find(|n| n.id == id).unwrap().ports[7].param.value = 1.0;
        if let Some(hues) = palette {
            let colours = ramp(&mut patch, hues.map(|hue| [hue, 1.0, 1.0]));
            patch.connect(colours, id, 0);
        }
        patch.connect(id, 1, 0);
        patch
    };
    assert_eq!(Node::new(0, "Net", [0.0; 2]).inputs(), 1, "a generator colouring through vivid takes a picture");
    let own = draw(&mut e, &net(None));
    assert!(own.chunks(4).any(|p| !reddish(p)), "Net's own colours");
    let red = draw(&mut e, &net(Some([0.0, 0.0])));
    assert!(red.chunks(4).all(reddish) && red.chunks(4).any(|p| p[0] > 100), "Net coloured by the Ramp");
    // Hue 0.5 is cyan: Net's lines take colours from along the palette, not one place of it
    let both = draw(&mut e, &net(Some([0.0, 0.5])));
    let (r, g) = (|p: &[u8]| p[0] as i32, |p: &[u8]| p[1] as i32);
    assert!(both.chunks(4).any(|p| r(p) > g(p) + 40), "red lines");
    assert!(both.chunks(4).any(|p| g(p) > r(p) + 40), "cyan lines");
}

/// The field kit's sources draw a picture alone (Bands alone stripes), and each rebuilt generator draws both dark
/// and lit parts, the plasma (lit all over, as Plasma is) in colour.
#[test]
fn the_field_kit_draws_alone_and_its_examples_draw_their_looks() {
    let mut e = engine();
    let mut draw = |patch: &Patch| {
        e.render(&show(vec![patched(patch)]), 1.3, &Signals { beat: 2.6, ..Signals::default() });
        e.read_preview()
    };
    let spread = |pixels: &[u8]| {
        let greys: Vec<u8> = pixels.chunks(4).map(|p| p[0].max(p[1]).max(p[2])).collect();
        (*greys.iter().min().unwrap(), *greys.iter().max().unwrap())
    };
    for kind in ["Noise", "Shape", "Linear", "Distance", "Angle", "Bands"] {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add(kind, [0.0; 2]);
        patch.connect(id, 1, 0);
        let (dark, lit) = spread(&draw(&patch));
        assert!(lit - dark > 100, "{kind} alone draws a picture: {dark}..{lit}");
    }
    for (name, _, patch) in engine::kit_examples().into_iter().filter(|(name, _, _)| !name.starts_with("Plasma")) {
        let (dark, lit) = spread(&draw(&patch));
        assert!(dark < 60 && lit > 200, "{name}: {dark}..{lit}");
    }
    let (_, _, plasma) = engine::kit_examples().pop().unwrap();
    let pixels = draw(&plasma);
    let colourful = pixels.chunks(4).filter(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 100).count();
    assert!(colourful > 1000, "the plasma is coloured by its Ramp: {colourful}");
    assert!(spread(&pixels).0 > 100, "the plasma is lit all over");
}

/// Each of Noise's kinds draws its own picture, dark and lit, and every other value but Speed moves the picture.
#[test]
fn every_value_of_the_noise_node_shows() {
    let mut e = engine();
    let mut draw = |values: &[(&str, f32)]| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let id = patch.add("Noise", [0.0; 2]);
        patch.connect(id, 1, 0);
        let node = patch.nodes.last_mut().unwrap();
        let names = node.params();
        for (name, value) in values {
            node.ports[names.iter().position(|(had, _)| had == name).unwrap()].param.value = *value;
        }
        e.render(&show(vec![patched(&patch)]), 1.3, &Signals::default());
        e.read_preview()
    };
    let moved = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 8).count() * 50 > a.len();
    let mut kinds: Vec<Vec<u8>> = Vec::new();
    for kind in 0..5 {
        let picture = draw(&[("kind", kind as f32 / 4.0)]);
        let greys = || picture.chunks(4).map(|pixel| pixel[0]);
        assert!(greys().max().unwrap() - greys().min().unwrap() > 100, "kind {kind} is flat");
        assert!(kinds.iter().all(|other| moved(other, &picture)), "kind {kind} looks like another");
        kinds.push(picture);
    }
    for (name, default) in Node::new(1, "Noise", [0.0; 2]).params() {
        // far from its default, and no whole turn
        let far = if default > 0.5 { 0.0 } else { 0.9 };
        assert!(["speed", "kind"].contains(&name.as_str()) || moved(&kinds[0], &draw(&[(&name, far)])), "{name} changes nothing");
    }
}

/// Every template of New patch draws a picture at rest, with no camera and no sound: a fifth of the light it may
/// want is enough, near-black is a broken look (Sand to colour was, at first, and only an eye on its sheet caught it).
#[test]
fn every_template_draws_a_picture_at_rest() {
    let mut e = engine();
    for (name, _, patch) in engine::templates() {
        e.render(&show(vec![patched(patch)]), 1.3, &Signals { beat: 2.6, ..Signals::default() });
        let pixels = e.read_preview();
        let lit = pixels.chunks(4).filter(|p| p[0].max(p[1]).max(p[2]) > 100).count();
        assert!(lit * 100 > pixels.len() / 4, "{name} is near black: {lit} lit pixels");
    }
}
