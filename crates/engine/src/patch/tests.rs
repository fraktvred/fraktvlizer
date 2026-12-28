use super::*;

/// A `*Name*` in a description for people names one of its own parameters, so a renamed
/// parameter cannot leave the text pointing at nothing.
#[test]
fn descriptions_for_people_name_real_parameters() {
    let defs =
        GENERATORS.iter().map(|def| (def.name, def.params, def.about)).chain(EFFECTS.iter().map(|def| (def.name, def.params, def.about)));
    for (name, params, about) in defs {
        assert!(!about.is_empty(), "{name} has no description for people");
        for named in about.split('*').skip(1).step_by(2) {
            assert!(params.iter().any(|(param, _)| *param == named), "{name}'s description names *{named}*, not a parameter");
        }
    }
}

#[test]
fn a_uniform_line_can_give_a_range_and_steps() {
    // set on a new node, not through `set_code`, which would hand the template's port to `rings`
    let mut node = Node::new(1, SHADER, [0.0; 2]);
    node.ports.clear();
    node.code = String::from(
        "uniform rings: f32 = 6; // 2..16 step 1\nuniform turn: f32 = 90; // 0..360\nuniform plain: f32 = 0.3; // just a note\n\
         fn node(uv: vec2f) -> vec3f { return vec3f(rings * turn * plain); }",
    );
    node.sync();
    assert_eq!(node.problem(), None);
    let readings = node.readings();
    assert_eq!(readings[0], Reading::Steps(Steps::round(14.0, 2.0, 1.0)));
    assert_eq!(readings[0].show(node.ports[0].param.value), "6", "the default is in the range's units");
    assert_eq!(readings[1].show(node.ports[1].param.value), "90");
    assert_eq!((readings[2], node.ports[2].param.value), (Reading::Plain, 0.3));
    let mut patch = Patch { nodes: vec![Node::new(9, OUTPUT, [0.0; 2]), node], ..Patch::default() };
    patch.connect(1, 9, 0);
    let wgsl = patch.compile().unwrap();
    assert!(wgsl.contains("(2.0 + min(floor(u.q[0][0] * 14.0 + 0.5), 14.0) * 1.0)"), "{wgsl}");
    assert!(wgsl.contains("(0.0 + u.q[0][1] * 360.0)"), "{wgsl}");
}

#[test]
fn a_uniform_of_another_type_is_said_with_its_line() {
    let mut node = Node::new(1, SHADER, [0.0; 2]);
    node.set_code("// colour\nuniform colour: vec3f = vec3f(1.0);\nfn node(uv: vec2f) -> vec3f { return colour; }".into());
    let (line, why) = node.problem().unwrap();
    assert_eq!(line, 2);
    assert!(why.contains("one number"), "{why}");
    let mut patch = Patch { nodes: vec![Node::new(9, OUTPUT, [0.0; 2]), node], ..Patch::default() };
    patch.connect(1, 9, 0);
    assert!(patch.compile().is_err());
}

#[test]
fn faults_name_their_node() {
    let mut patch = Patch::starter();
    let gone = patch.add("Mix", [0.0; 2]);
    patch.nodes.last_mut().unwrap().kind = "Not here".into();
    let (a, b) = (patch.add("Add", [0.0; 2]), patch.add("Add", [0.0; 2]));
    patch.connect(a, b, 0);
    patch.connect(b, a, 0);
    for _ in 0..44 {
        patch.add("Tint", [0.0; 2]); // 3 parameters each: 132 more, past the 128
    }
    let faults = patch.faults();
    assert!(faults.iter().any(|(id, why)| *id == gone && why.contains("no Not here node")));
    assert!(faults.iter().any(|(id, why)| *id == a && why.contains("loop")));
    assert!(faults.iter().any(|(id, why)| *id == b && why.contains("loop")));
    let last = patch.nodes.last().unwrap().id;
    assert!(faults.iter().any(|(id, why)| *id == last && why.contains("red, green, blue")), "{faults:?}");
    assert!(patch.slots() > PATCH_PARAMS);
}

#[test]
fn a_wire_back_up_the_chain_would_loop() {
    let mut patch = Patch::starter();
    let (a, b, c) = (patch.add("Add", [0.0; 2]), patch.add("Add", [0.0; 2]), patch.add("Add", [0.0; 2]));
    patch.connect(a, b, 0);
    patch.connect(b, c, 0);
    assert!(patch.would_loop(c, a) && patch.would_loop(b, b));
    assert!(!patch.would_loop(a, c), "a second way down the chain is no loop");
}

/// Wires may loop through a Last frame node: no fault, the node and its input each take a pass, and past the room
/// for passes it is said. Bypassed it opens the loop; unwired it is black without a word.
#[test]
fn a_loop_through_a_last_frame_node_compiles() {
    let mut patch = Patch::starter(); // Plasma 2 → Output 1
    let (lighten, last) = (patch.add("Lighten", [0.0; 2]), patch.add(LAST_FRAME_NODE, [0.0; 2]));
    assert!(patch.forgetful().is_empty(), "read by nothing");
    patch.connect(2, lighten, 0);
    patch.connect(last, lighten, 1);
    patch.connect(lighten, 1, 0);
    assert!(patch.forgetful().is_empty(), "nothing wired in");
    assert!(!patch.would_loop(lighten, last) && !patch.would_loop(last, last));
    patch.connect(lighten, last, 0);
    assert_eq!(crate::patch_problems(&patch), Vec::new());
    assert_eq!(patch.passes(), [last, lighten]);
    let kept = Remembering { pass: 0, node: last, effect: LOOP, memory: Memory::Output, from: Drawn::Pass(1), after: Some(1) };
    assert_eq!(patch.remembering(&patch.passes()), [kept]);
    let bypass = |patch: &mut Patch, on: bool| patch.nodes.iter_mut().find(|node| node.id == last).unwrap().bypass = on;
    bypass(&mut patch, true);
    assert_eq!(crate::patch_problems(&patch), Vec::new());
    assert!(patch.remembering(&patch.passes()).is_empty());
    bypass(&mut patch, false);
    // six Blurs of the Plasma before the loop take every pass
    let mut before = 2;
    for _ in 0..MOST_PASSES + 1 {
        let blur = patch.add("Spin blur", [0.0; 2]);
        patch.connect(before, blur, 0);
        before = blur;
    }
    patch.connect(before, lighten, 0);
    assert_eq!(patch.forgetful(), [last]);
}

#[test]
fn a_named_node_names_its_parameters_in_perform() {
    let mut patch = Patch::starter();
    let id = patch.add(SHADER, [0.0; 2]);
    let node = patch.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.ports[0].exposed = true;
    node.name = Some("Wobble".into());
    assert_eq!(patch.exposed()[0].0, "Wobble: amount");
    let hash = patch.shape_hash();
    patch.nodes.iter_mut().find(|node| node.id == id).unwrap().name = Some("Other".into());
    assert_eq!(patch.shape_hash(), hash, "a name changes no WGSL");
}

/// The field kit is enough for the generators it rebuilds, and cheap: each example compiles to one shader
/// without passes, every node reached from the output.
#[test]
fn the_kit_s_examples_compile_without_passes() {
    for kind in FIELD_KIT {
        assert!(OPERATORS.iter().any(|(name, _, _)| *name == kind), "{kind} is an operator");
    }
    for (name, _, patch) in kit_examples() {
        assert_eq!(crate::check_patch(&patch), Ok(()), "{name}");
        assert_eq!(patch.passes(), Vec::<u32>::new(), "{name} reads a node more than once");
        let mut reached = Vec::new();
        patch.order(patch.nodes.iter().find(|node| node.kind == OUTPUT).unwrap(), &mut reached);
        assert_eq!(reached.len(), patch.nodes.len(), "{name} has a node the output doesn't reach");
        assert!(patch.faults().is_empty(), "{name}: {:?}", patch.faults());
    }
}

/// A show from when Noise had three values gets the rest at their defaults; what it had stays, in its place.
#[test]
fn an_old_noise_node_gets_the_new_values_at_rest() {
    let fresh = Node::new(1, "Noise", [0.0; 2]);
    let mut old = fresh.clone();
    old.ports.truncate(3);
    old.ports[1].param.value = 0.9;
    old.ports[1].exposed = true;
    let had = old.ports.clone();
    old.mend_noise();
    assert_eq!(old.ports[..3], had);
    assert!(old.ports.len() > 3 && old.ports[3..] == fresh.ports[3..]);
}

/// Every template compiles, fits its passes, media and memory in the room the output has, and has values in Perform.
#[test]
fn the_templates_compile_and_fit() {
    for (name, _, patch) in templates() {
        assert_eq!(crate::check_patch(patch), Ok(()), "{name}");
        assert!(patch.passes_past_room().is_empty(), "{name} wants too many passes");
        assert!(patch.media_past_room().is_empty() && patch.forgetful().is_empty(), "{name}");
        assert!(patch.faults().is_empty(), "{name}: {:?}", patch.faults());
        assert!(!patch.clone().exposed().is_empty(), "{name} shows values in Perform");
    }
}

/// Every shader a template or kit example makes is valid, its passes' too (`check_patch` reads only the one
/// shader); a broken shader node is told once, at that node, by the line of its own code.
#[test]
fn every_shader_of_the_templates_is_valid_and_a_broken_node_is_named() {
    let examples = kit_examples().into_iter().map(|(name, _, patch)| (name, patch));
    for (name, patch) in templates().iter().map(|(name, _, patch)| (*name, patch.clone())).chain(examples) {
        assert_eq!(crate::patch_problems(&patch), Vec::new(), "{name}");
    }
    let mut broken = templates().iter().find(|(name, _, _)| *name == "Shader starter").expect("a shader starter").2.clone();
    let shader = broken.nodes.iter_mut().find(|node| node.kind == SHADER).expect("the starter has a shader node");
    let id = shader.id;
    let code = shader.code.replacen("return", "retrun", 1);
    shader.set_code(code);
    let problems = crate::patch_problems(&broken);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, Some(id));
    assert!(problems[0].1.starts_with("line "), "{problems:?}");
}

/// The signal greys (Value, Beat, Audio) and Channel and Overlay read their inputs once at their own pixel, as the
/// kit does, so a patch of them needs no pass.
#[test]
fn signal_greys_channel_and_overlay_need_no_pass() {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let plasma = patch.add("Plasma", [0.0; 2]);
    let channel = patch.add("Channel", [0.0; 2]);
    patch.connect(plasma, channel, 0);
    let mut last = channel;
    for grey in ["Value", "Beat", "Audio"] {
        let source = patch.add(grey, [0.0; 2]);
        let overlay = patch.add("Overlay", [0.0; 2]);
        patch.connect(last, overlay, 0);
        patch.connect(source, overlay, 1);
        last = overlay;
    }
    patch.connect(last, 1, 0);
    assert_eq!(crate::check_patch(&patch), Ok(()));
    assert_eq!(patch.passes(), Vec::<u32>::new());
}

/// A chain effect is a pass even where nothing samples it, so the main render can draw it as its chain from its
/// input's pass; a heavy generator that is a pass draws smaller; a bypassed chain effect is neither.
#[test]
fn chain_effects_and_heavy_generators_are_drawn_their_own_way() {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let heavy = patch.add("Clouds", [0.0; 2]);
    let neon = patch.add("Neon", [0.0; 2]);
    let bloom = patch.add("Bloom", [0.0; 2]);
    patch.connect(heavy, neon, 0);
    patch.connect(neon, bloom, 0);
    patch.connect(bloom, 1, 0);
    let effect = |name: &str| EFFECTS.iter().position(|def| def.name == name).unwrap();
    let passes = patch.passes();
    assert_eq!(passes, [heavy, neon, bloom]);
    let generator = GENERATORS.iter().position(|def| def.name == "Clouds").unwrap();
    assert_eq!(
        patch.own_ways(&passes),
        [
            PassWay { pass: 0, node: heavy, way: Way::Smaller { generator } },
            PassWay { pass: 1, node: neon, way: Way::Chain { effect: effect("Neon"), input: Drawn::Pass(0) } },
            PassWay { pass: 2, node: bloom, way: Way::Chain { effect: effect("Bloom"), input: Drawn::Pass(1) } },
        ]
    );
    patch.nodes.iter_mut().find(|node| node.id == bloom).unwrap().bypass = true;
    let passes = patch.passes();
    assert_eq!(passes, [heavy, neon]);
    assert_eq!(patch.own_ways(&passes).len(), 2);
}

/// A chain effect takes only the room the nodes needing a pass leave: early in a full patch it stays one pass,
/// a memory node at the end keeps its pass and its frames, and the editor marks nothing.
#[test]
fn a_chain_effect_never_takes_a_needed_pass() {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let both = |patch: &mut Patch, from: u32, kind: &str| {
        let mix = patch.add(kind, [0.0; 2]);
        patch.connect(from, mix, 0);
        patch.connect(from, mix, 1);
        mix
    };
    // Plasma read through both of a Mix's inputs, that Mix sampled by Bloom, Bloom read once by a Mix (it wants
    // a pass only as a chain), two more Mixes each read through both inputs of the next, and Feedback keeping frames
    let plasma = patch.add("Plasma", [0.0; 2]);
    let first = both(&mut patch, plasma, "Mix");
    let bloom = patch.add("Bloom", [0.0; 2]);
    patch.connect(first, bloom, 0);
    let once = patch.add("Mix", [0.0; 2]);
    patch.connect(bloom, once, 0);
    let second = both(&mut patch, once, "Mix");
    let third = both(&mut patch, second, "Mix");
    let feedback = patch.add("Feedback", [0.0; 2]);
    patch.connect(third, feedback, 0);
    patch.connect(feedback, 1, 0);
    let needed = [plasma, first, once, second, third, feedback];
    assert_eq!(needed.len(), MOST_PASSES);
    let passes = patch.passes();
    assert_eq!(passes, needed, "Bloom left as one pass");
    assert!(patch.passes_past_room().is_empty());
    assert_eq!(patch.remembering(&passes).iter().map(|kept| kept.node).collect::<Vec<_>>(), [feedback]);
    // with room left it gets a pass, in drawing order
    patch.wires.retain(|wire| !(wire.from == second && wire.input == 1));
    assert_eq!(patch.passes(), [plasma, first, bloom, once, third, feedback]);
}

/// Nodes wanting a pass past `MOST_PASSES` are named for the editor, the rest are the passes.
#[test]
fn passes_past_the_room_are_named() {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    // each node read through both inputs of the next Mix: every one but the last wants a pass
    let mut last = patch.add("Plasma", [0.0; 2]);
    let mut wanting = vec![last];
    for _ in 0..MOST_PASSES + 1 {
        let mix = patch.add("Mix", [0.0; 2]);
        patch.connect(last, mix, 0);
        patch.connect(last, mix, 1);
        wanting.push(mix);
        last = mix;
    }
    patch.connect(last, 1, 0);
    wanting.pop();
    assert_eq!(patch.passes(), wanting[..MOST_PASSES]);
    assert_eq!(patch.passes_past_room(), wanting[MOST_PASSES..]);
}

/// A 3D object node keeps its patch when its source is deleted (drawing black), and forgets an id no source has
/// when a file is mended, so a source made later with that id never shows in it. It is no clip of the source.
#[test]
fn a_3d_object_node_follows_its_source() {
    let torus = crate::Object::shape("Torus");
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let id = patch.add(OBJECT_NODE, [0.0; 2]);
    patch.connect(id, 1, 0);
    patch.nodes.iter_mut().find(|node| node.id == id).unwrap().object = Some(torus.id);
    let mut show = crate::Show::demo();
    show.objects.push(torus.clone());
    show.layers[0].clips[0] = Some(crate::Clip { patch: Some(patch), ..crate::Clip::new("Patch") });
    let object_of = |show: &crate::Show| show.layers[0].clips[0].as_ref().unwrap().patch.as_ref().unwrap().node(id).unwrap().object;
    assert_eq!(show.object_users(torus.id), 0, "deleting the source empties no slot");
    let mut deleted = show.clone();
    assert_eq!(deleted.delete_object(torus.id), 0, "the patch clip stays");
    assert_eq!(object_of(&deleted), None);
    let mut lost = show.clone();
    lost.objects.clear();
    lost.mend();
    assert_eq!(object_of(&lost), None, "an id no source has is forgotten");
    show.mend();
    assert_eq!(object_of(&show), Some(torus.id), "a source that is there stays");
}

/// The looks thread and the Agent's looks leave out a patch that would open a video player there.
#[test]
fn only_a_drawn_video_node_with_a_file_plays_video() {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
    let video = patch.add(VIDEO_NODE, [0.0; 2]);
    assert!(!patch.plays_video(), "not wired to the output");
    patch.connect(video, 1, 0);
    assert!(!patch.plays_video(), "no file yet");
    patch.nodes.iter_mut().find(|node| node.id == video).unwrap().path = Some("loop.mov".into());
    assert!(patch.plays_video());
    patch.nodes.iter_mut().find(|node| node.id == video).unwrap().kind = TEXTURE_NODE.into();
    assert!(!patch.plays_video(), "a picture opens no player");
}
