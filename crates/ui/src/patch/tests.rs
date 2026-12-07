use super::inspector::*;
use super::*;

/// A shown value is followed by its order within its node while the node shows as many (a Ramp stop
/// removed renames the stops after it), by its name when one of the node's values is shown or hidden,
/// and not at all into another patch.
#[test]
fn a_shown_value_is_followed_through_a_ramp_stop_removed_and_another_value_shown() {
    let mut show = Show::demo();
    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
    let ramp = add_after(patch, Some(2), engine::RAMP_NODE);
    patch.add_ramp_stop(ramp, 0.5).unwrap(); // three stops
    patch.nodes.iter_mut().filter(|node| node.id != ramp).flat_map(|node| &mut node.ports).for_each(|port| port.exposed = false);
    patch.snapshots = None;
    fn node(patch: &mut Patch, id: u32) -> &mut engine::Node {
        patch.nodes.iter_mut().find(|node| node.id == id).unwrap()
    }
    node(patch, ramp).ports[engine::ramp_port(2, 0)].exposed = true;
    let before = patch_values(&show).remove(0);
    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
    patch.remove_ramp_stop(ramp, 1);
    let removed = patch_values(&show).remove(0);
    assert_eq!(removed.follow(&before, 0), Some(0), "the third stop is the second now, and still the one shown");
    let patch = show.layers[0].clips[4].as_mut().unwrap().patch.as_mut().unwrap();
    node(patch, ramp).ports[engine::RAMP_BLEND].exposed = true; // before the stops: the stop's place moves on
    let shown = patch_values(&show).remove(0);
    assert_eq!(shown.follow(&removed, 0), Some(1));
    assert!(shown.same_patch(&removed));
    let other = ClipValues { nodes: vec![(99, "Tunnel".into())], ..patch_values(&show).remove(0) };
    assert!(!other.same_patch(&shown), "a patch dropped in shares no node");
}

/// `unchanged` leaves a history exactly as `record` would for a frame that changed nothing:
/// a drag still going on keeps joining one step, a drag let go of ends it, and before any
/// value is known `record` must run.
#[test]
fn an_unchanged_frame_skips_the_comparing_and_keeps_the_history() {
    let frames = [(1, 2, true), (2, 2, true), (2, 3, true), (3, 3, false), (3, 4, true), (4, 4, false)];
    let (mut full, mut quick) = (History::<i32>::default(), History::<i32>::default());
    assert!(!quick.unchanged(false), "nothing seen yet");
    for (before, after, holding) in frames {
        full.record(&before, &after, holding);
        if before != after || !quick.unchanged(holding) {
            quick.record(&before, &after, holding);
        }
        assert_eq!((&full.undo, &full.redo, full.seen, full.gesture), (&quick.undo, &quick.redo, quick.seen, quick.gesture));
    }
    assert_eq!(full.undo, [1, 3], "the first drag is one step, the second another");
}

/// The wires as (from kind, to kind, input), sorted, so a test reads like the graph.
fn wiring(patch: &Patch) -> Vec<(String, String, usize)> {
    let kind = |id| patch.node(id).unwrap().kind.clone();
    let mut wires: Vec<_> = patch.wires.iter().map(|wire| (kind(wire.from), kind(wire.to), wire.input)).collect();
    wires.sort();
    wires
}
fn wire(from: &str, to: &str, input: usize) -> (String, String, usize) {
    (from.into(), to.into(), input)
}

#[test]
fn nodes_added_from_the_library_chain_after_the_picked_one() {
    let mut patch = Patch::starter(); // Output 1, Plasma 2 → Output
    let kaleido = add_after(&mut patch, Some(2), "Kaleido");
    assert_eq!(wiring(&patch), [wire("Kaleido", OUTPUT, 0), wire("Plasma", "Kaleido", 0)]);
    // the output picked: after whatever feeds it
    let mix = add_after(&mut patch, Some(1), "Mix");
    assert_eq!(wiring(&patch), [wire("Kaleido", "Mix", 0), wire("Mix", OUTPUT, 0), wire("Plasma", "Kaleido", 0)]);
    // a generator goes into the picked node's free input, one with a colour input too (Net, `vivid`)
    add_after(&mut patch, Some(mix), "Net");
    assert!(wiring(&patch).contains(&wire("Net", "Mix", 1)));
    // no free input: placed under it, not wired
    let bars = add_after(&mut patch, Some(kaleido), "Bars");
    assert!(patch.wires.iter().all(|wire| wire.from != bars && wire.to != bars));
    // nothing picked: not wired either
    let hue = add_after(&mut patch, None, "Hue");
    assert!(patch.wires.iter().all(|wire| wire.from != hue && wire.to != hue));
    let x = |id: u32| patch.node(id).unwrap().pos[0];
    assert!(x(2) < x(kaleido) && x(kaleido) < x(mix) && x(mix) < x(1));

    // an empty output takes the new node straight in
    let mut empty = Patch::starter();
    empty.remove(2);
    add_after(&mut empty, Some(1), "Grid");
    assert_eq!(wiring(&empty), [wire("Grid", OUTPUT, 0)]);
}

#[test]
fn a_duplicate_keeps_values_and_inner_wires_but_not_outer_wires_or_exposure() {
    let mut patch = Patch::starter();
    let hue = add_after(&mut patch, Some(2), "Hue");
    let port = &mut patch.nodes.iter_mut().find(|node| node.id == hue).unwrap().ports[0];
    (port.param.value, port.exposed) = (0.8, true);
    let [copy] = duplicate(&mut patch, &[hue])[..] else { panic!("one copy") };
    let node = patch.node(copy).unwrap();
    assert_eq!((node.kind.as_str(), node.ports[0].param.value, node.ports[0].exposed), ("Hue", 0.8, false));
    assert!(patch.wires.iter().all(|wire| wire.from != copy && wire.to != copy));
    assert!(duplicate(&mut patch, &[1]).is_empty()); // the output is not copied
    // a chain keeps the wire between its nodes
    let copies = duplicate(&mut patch, &[2, hue]);
    assert_eq!(copies.len(), 2);
    assert!(patch.wires.iter().any(|wire| copies.contains(&wire.from) && copies.contains(&wire.to)));
}

#[test]
fn one_gesture_is_one_undo_step_and_an_outside_edit_starts_over() {
    let mut history = History::<Patch>::default();
    let mut patch = Patch::starter();
    history.record(&patch, &patch, false); // first frame: seen
    let start = patch.clone();
    // a drag over three frames
    for step in 1..=3 {
        let before = patch.clone();
        patch.nodes[1].pos[0] += step as f32;
        history.record(&before, &patch, true);
    }
    history.record(&patch, &patch, false); // let go
    let dragged = patch.clone();
    let before = patch.clone();
    patch.remove(2);
    history.record(&before, &patch, false);

    assert!(history.step(&mut patch, false));
    assert_eq!(patch, dragged);
    assert!(history.step(&mut patch, false));
    assert_eq!(patch, start); // the whole drag at once
    assert!(!history.step(&mut patch, false));
    assert!(history.step(&mut patch, true));
    assert_eq!(patch, dragged);

    // changed elsewhere between frames: nothing left to undo
    history.record(&patch, &patch, false);
    let elsewhere = Patch::starter();
    history.record(&elsewhere, &elsewhere, false);
    assert!(!history.step(&mut patch, false));
}

#[test]
fn snippets_go_at_the_cursor_or_above_node_and_changed_lines_are_found() {
    let code = "uniform a: f32 = 0.5;\nfn node(uv: vec2f) -> vec3f {\n    return vec3f(a);\n}";
    let with_fn = with_snippet(code, 0, SNIPPETS[3]);
    assert!(with_fn.find("fn hash").unwrap() < with_fn.find("fn node").unwrap());
    assert_eq!(with_snippet(&with_fn, 0, SNIPPETS[3]), with_fn, "a function it has is not added twice");
    let cursor = code.find("return").unwrap();
    let with_line = with_snippet(code, cursor, SNIPPETS[0]);
    assert!(with_line.contains("let p = (uv - 0.5)") && with_line.find("let p").unwrap() < with_line.find("return").unwrap());
    let new = "uniform a: f32 = 0.5;\nuniform b: f32 = 0.5;\nfn node(uv: vec2f) -> vec3f {\n    return vec3f(a * b);\n}";
    assert_eq!(changed_lines(code, new), vec![2, 4]);
}

/// The editor's GPU time is its patch's passes on its layer while the layer plays it, and says nothing on a GPU
/// that times no passes.
#[test]
fn the_patch_s_gpu_time_is_its_passes_on_its_layer() {
    let mut show = Show::demo();
    show.layers[0].playing = Some(2);
    let times = |passes: &[(&str, f32, Option<usize>)]| output::GpuTimes {
        passes: passes.iter().map(|(label, ms, _)| (label.to_string(), *ms)).collect(),
        pass_layers: passes.iter().map(|(_, _, layer)| *layer).collect(),
        ..Default::default()
    };
    let timed = times(&[("Patch pass 1", 0.25, Some(0)), ("Patch", 0.5, Some(0)), ("Kaleido", 1.0, Some(0)), ("Patch", 4.0, Some(1))]);
    assert_eq!(canvas::patch_gpu_time(&timed, &show, (0, 2)), "GPU 0.75 ms");
    assert_eq!(canvas::patch_gpu_time(&timed, &show, (0, 1)), "not playing");
    assert_eq!(canvas::patch_gpu_time(&output::GpuTimes::default(), &show, (0, 2)), "");
    let soloed_out = times(&[("Patch", 4.0, Some(1))]);
    assert_eq!(canvas::patch_gpu_time(&soloed_out, &show, (0, 2)), "not drawn");
}

/// Perform's source folders sit under Sources and its effect folders under Effects, even where two
/// share a name ("Beat" put the effects Strobe, Bump, Shake and Iris under Sources).
#[test]
fn library_folders_sit_under_their_nodes_tab() {
    let sources = crate::view::SOURCE_FOLDERS.len();
    let effects = crate::view::EFFECT_FOLDERS.len();
    for (at, (folder, kinds)) in library_folders().into_iter().enumerate().take(sources + effects) {
        let want = if at < sources { 0 } else { 1 };
        assert!(kinds.is_empty() || library_tab(folder, &kinds) == want, "{folder}");
    }
}
