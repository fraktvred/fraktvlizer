//! What the patch editor does to a graph, apart from drawing it: line nodes up (Tidy), random
//! values (Dice, Mutate), put a node into a wire, copy and paste nodes, the graph a soloed node is
//! seen through, and turning a generator clip into a patch.
use engine::{CAMERA_NODE, Clip, EFFECTS, GENERATORS, Node, OPERATORS, OUTPUT, Patch, Port, SHADER, TEXT_NODE, Wire};

/// Left edge to left edge of nodes Tidy puts side by side, and top to top of nodes it stacks.
pub const COLUMN: f32 = 176.0;
pub const STACK: f32 = 230.0; // room for the tallest usual node: its picture, two inputs, two values

/// A small random number source (xorshift64*), so Dice needs no dependency.
pub struct Rng(pub u64);

impl Rng {
    /// 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// The patch has only its Output node: New patch offers what to start from.
pub fn empty(patch: &Patch) -> bool {
    patch.nodes.iter().all(|node| node.kind == OUTPUT)
}

/// Every kind of node by category, in the library's order.
pub fn categories() -> [(&'static str, Vec<&'static str>); 6] {
    let fields = |name: &&str| engine::FIELD_KIT.contains(name);
    [
        ("Generate", GENERATORS.iter().filter(|def| !def.steps() && !def.simulates()).map(|def| def.name).collect()),
        // not key effects: a patch has no alpha to make see-through. Effects that read earlier frames are nodes
        // since 2026-11-22: on the output they keep frames (`Patch::remembering`), in pictures they read only now
        // nor ones reading the depth: a patch binds no depth picture (`engine::DEPTH_STUB`), so they would draw black
        ("Filter", EFFECTS.iter().filter(|def| !def.keys() && !def.brightens() && !def.reads_depth()).map(|def| def.name).collect()),
        (
            "Operate",
            OPERATORS
                .iter()
                .map(|(name, _, _)| *name)
                .filter(|name| ![CAMERA_NODE, TEXT_NODE, engine::TEXTURE_NODE, engine::VIDEO_NODE, engine::OBJECT_NODE].contains(name))
                .filter(|name| !fields(name))
                .collect(),
        ),
        // the field kit's greys, apart from the operators that change a picture
        ("Fields", OPERATORS.iter().map(|(name, _, _)| *name).filter(fields).collect()),
        ("Live", vec![CAMERA_NODE, engine::TEXTURE_NODE, engine::VIDEO_NODE, engine::OBJECT_NODE]),
        ("Write", vec![TEXT_NODE, SHADER]),
    ]
}

/// Whether a node of `kind` reads a picture (has an input).
pub fn takes_picture(kind: &str) -> bool {
    Node::new(0, kind, [0.0; 2]).inputs() > 0
}

/// Whether `node` takes a picture to change it: an effect, operator or shader with an input. A generator's input
/// only colours it (its `vivid`, G2), so a generator never goes into a wire, after a node or between two when
/// one is deleted: the picture it would take is lost, only a row of it kept as colours.
pub fn changes_picture(node: &Node) -> bool {
    node.inputs() > 0 && !GENERATORS.iter().any(|def| def.name == node.kind)
}

/// How far each node is from the output, counted in wires along the longest way; nodes that do
/// not reach it count from the deepest that do.
fn depths(patch: &Patch) -> Vec<(u32, usize)> {
    let mut depth: Vec<(u32, usize)> = patch.nodes.iter().filter(|node| node.kind == OUTPUT).map(|node| (node.id, 0)).collect();
    // relax along the wires, but not round a loop by its Last frame node; another loop stops at the node count
    for _ in 0..patch.nodes.len() {
        for wire in patch.wires.iter().filter(|wire| !to_next_frame(patch, wire)) {
            let Some(to) = depth.iter().find(|(id, _)| *id == wire.to).map(|(_, d)| *d) else { continue };
            match depth.iter_mut().find(|(id, _)| *id == wire.from) {
                Some((_, d)) if *d < to + 1 => *d = (to + 1).min(patch.nodes.len()),
                Some(_) => {}
                None => depth.push((wire.from, to + 1)),
            }
        }
    }
    let deepest = depth.iter().map(|(_, d)| *d).max().unwrap_or(0);
    for node in &patch.nodes {
        if !depth.iter().any(|(id, _)| *id == node.id) {
            depth.push((node.id, deepest + 1));
        }
    }
    depth
}

/// Line nodes up left to right along their wires: the output on the right, each node a column
/// further left the further it is from it; `only` the given nodes, or all of them when empty.
pub fn tidy(patch: &mut Patch, only: &[u32]) {
    let depths = depths(patch);
    let chosen = |id: u32| only.is_empty() || only.contains(&id);
    let deepest = depths.iter().filter(|(id, _)| chosen(*id)).map(|(_, d)| *d).max().unwrap_or(0);
    let left = patch.nodes.iter().filter(|node| chosen(node.id)).map(|node| node.pos[0]).fold(f32::INFINITY, f32::min);
    let top = patch.nodes.iter().filter(|node| chosen(node.id)).map(|node| node.pos[1]).fold(f32::INFINITY, f32::min);
    if !left.is_finite() {
        return;
    }
    for column in 0..=deepest {
        let mut ids: Vec<(u32, f32)> = patch
            .nodes
            .iter()
            .filter(|node| chosen(node.id) && depths.iter().any(|(id, d)| *id == node.id && *d == column))
            .map(|node| (node.id, node.pos[1]))
            .collect();
        ids.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (row, (id, _)) in ids.into_iter().enumerate() {
            if let Some(node) = patch.nodes.iter_mut().find(|node| node.id == id) {
                node.pos = [left + (deepest - column) as f32 * COLUMN, top + row as f32 * STACK];
            }
        }
    }
}

/// Random values for the parameters of `ids` that are not shown in Perform (those are played
/// live and may be mapped, so they stay), or for all of them when every one is shown there (a
/// converted clip shows all its parameters, and Dice would do nothing). Returns how many changed.
pub fn dice(patch: &mut Patch, ids: &[u32], rng: &mut Rng) -> usize {
    let mut ports: Vec<&mut Port> = patch.nodes.iter_mut().filter(|node| ids.contains(&node.id)).flat_map(|node| &mut node.ports).collect();
    unshown(&mut ports);
    for port in &mut ports {
        port.param.value = rng.next();
    }
    ports.len()
}

/// Move every value of the patch by `nudge`; the ones shown in Perform stay, as with `dice`,
/// unless every one is shown there.
pub fn mutate(patch: &mut Patch, rng: &mut Rng) -> usize {
    let mut ports: Vec<&mut Port> = patch.nodes.iter_mut().flat_map(|node| &mut node.ports).collect();
    unshown(&mut ports);
    for port in &mut ports {
        port.param.value = nudge(port.param.value, rng);
    }
    ports.len()
}

/// Mutate's step for one 0..1 value: 0.15 to 0.3 either way, turned back where it would run past
/// an end, so every value visibly moves (user, 2026-12-18: at most ±0.1 often showed nothing).
pub fn nudge(value: f32, rng: &mut Rng) -> f32 {
    let step = 0.15 + rng.next() * 0.15;
    let step = if rng.next() < 0.5 { -step } else { step };
    let step = if (0.0..=1.0).contains(&(value + step)) { step } else { -step };
    (value + step).clamp(0.0, 1.0)
}

/// Leave out the ports shown in Perform, unless that would leave none.
fn unshown(ports: &mut Vec<&mut Port>) {
    if ports.iter().any(|port| !port.exposed) {
        ports.retain(|port| !port.exposed);
    }
}

/// Put node `id` into `wire`: what fed the wire feeds the node's first input, the node feeds
/// where the wire went. A node that changes no picture (`changes_picture`), or one already on the wire, is left alone.
pub fn insert(patch: &mut Patch, wire: &Wire, id: u32) -> bool {
    if wire.from == id || wire.to == id || !patch.node(id).is_some_and(changes_picture) {
        return false;
    }
    patch.connect(wire.from, id, 0);
    patch.connect(id, wire.to, wire.input);
    true
}

/// Whether `wire` runs into a Last frame node, so it carries its picture to the next frame.
pub fn to_next_frame(patch: &Patch, wire: &Wire) -> bool {
    patch.node(wire.to).is_some_and(|node| node.kind == engine::LAST_FRAME_NODE)
}

/// Wire `from` into input `input` of `to`. A wire that would close a loop goes through a new Last frame node, and
/// where the input has a picture already a Lighten takes both, as the wire alone would leave the loop with no source
/// and black. Returns whether it made a loop.
pub fn wire_up(patch: &mut Patch, from: u32, to: u32, input: usize) -> bool {
    if !patch.would_loop(from, to) {
        patch.connect(from, to, input);
        return false;
    }
    let place = |patch: &Patch, id: u32| patch.node(id).map_or([0.0; 2], |node| node.pos);
    if let Some(live) = patch.source(to, input).map(|node| node.id) {
        let at = place(patch, to);
        // room for the Lighten: everything from `to` on moves a column right
        if at[0] - place(patch, live)[0] < 2.0 * COLUMN {
            for node in patch.nodes.iter_mut().filter(|node| node.pos[0] >= at[0] && node.id != live) {
                node.pos[0] += COLUMN;
            }
        }
        let lighten = patch.add("Lighten", [place(patch, to)[0] - COLUMN, at[1]]);
        patch.connect(live, lighten, 0);
        patch.connect(lighten, to, input);
        return wire_up(patch, from, lighten, 1);
    }
    // under the nodes the loop runs back past
    let (a, b) = (place(patch, from)[0], place(patch, to)[0]);
    let under = patch.nodes.iter().filter(|node| (a.min(b)..=a.max(b)).contains(&node.pos[0])).map(|node| node.pos[1]);
    let last = patch.add(engine::LAST_FRAME_NODE, [(a + b) / 2.0, under.fold(f32::NEG_INFINITY, f32::max) + STACK]);
    patch.connect(from, last, 0);
    patch.connect(last, to, input);
    true
}

/// Remove node `id` and join the wires around it: what fed its first input feeds every input it fed,
/// so deleting a node in a chain keeps the chain. A node without an input wired leaves gaps, and so does a
/// generator (its input is a palette, `changes_picture`), and a Last frame node where joining would close its loop.
pub fn remove_joined(patch: &mut Patch, id: u32) {
    if patch.node(id).is_none_or(|node| node.kind == OUTPUT) {
        return;
    }
    let source = patch.source(id, 0).filter(|_| patch.node(id).is_some_and(changes_picture)).map(|node| node.id);
    let outgoing: Vec<Wire> = patch.wires.iter().filter(|wire| wire.from == id).cloned().collect();
    patch.remove(id);
    if let Some(source) = source {
        for wire in outgoing {
            if !patch.would_loop(source, wire.to) {
                patch.connect(source, wire.to, wire.input);
            }
        }
    }
}

/// Remove every wire into and out of a node.
pub fn disconnect(patch: &mut Patch, id: u32) {
    patch.wires.retain(|wire| wire.from != id && wire.to != id);
}

/// The nodes `ids` (not the output) and the wires between them, as a patch of their own.
pub fn copy(patch: &Patch, ids: &[u32]) -> Patch {
    let nodes: Vec<Node> = patch.nodes.iter().filter(|node| ids.contains(&node.id) && node.kind != OUTPUT).cloned().collect();
    let kept: Vec<u32> = nodes.iter().map(|node| node.id).collect();
    let wires = patch.wires.iter().filter(|wire| kept.contains(&wire.from) && kept.contains(&wire.to)).cloned().collect();
    Patch { nodes, wires, snapshots: None }
}

/// The offset that puts the top left of `copied` at `place`, in patch points.
pub fn offset_to(copied: &Patch, place: [f32; 2]) -> [f32; 2] {
    let left = copied.nodes.iter().map(|n| n.pos[0]).fold(f32::INFINITY, f32::min);
    let top = copied.nodes.iter().map(|n| n.pos[1]).fold(f32::INFINITY, f32::min);
    [place[0] - left, place[1] - top]
}

/// Paste `copied` into `patch`, moved by `offset`, with new ids; nothing comes out shown in
/// Perform (that belongs to the clip it was copied from). Returns the new ids.
pub fn paste(patch: &mut Patch, copied: &Patch, offset: [f32; 2]) -> Vec<u32> {
    let first = patch.nodes.iter().map(|node| node.id).max().unwrap_or(0) + 1;
    let mut new_ids = Vec::new();
    for (next, node) in (first..).zip(&copied.nodes) {
        let mut copy = Node { id: next, pos: [node.pos[0] + offset[0], node.pos[1] + offset[1]], ..node.clone() };
        for port in &mut copy.ports {
            (port.exposed, port.label) = (false, None);
        }
        new_ids.push((node.id, next));
        patch.nodes.push(copy);
    }
    let renamed = |old: u32| new_ids.iter().find(|(from, _)| *from == old).map(|(_, to)| *to);
    for wire in &copied.wires {
        if let (Some(from), Some(to)) = (renamed(wire.from), renamed(wire.to)) {
            patch.wires.push(Wire { from, to, input: wire.input });
        }
    }
    new_ids.into_iter().map(|(_, id)| id).collect()
}

/// The patch as the monitor shows it with `solo` soloed: the output reads that node.
pub fn soloed(patch: &Patch, solo: u32) -> Patch {
    let mut seen = patch.clone();
    if let Some(output) = seen.nodes.iter().find(|node| node.kind == OUTPUT).map(|node| node.id)
        && output != solo
    {
        seen.connect(solo, output, 0);
    }
    seen
}

/// A chain of nodes into the output, left to right, with the given parameters shown in Perform as
/// (node index in `kinds`, port).
fn chain(kinds: &[&str], shown: &[(usize, usize)]) -> Patch {
    let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [COLUMN * kinds.len() as f32 + 40.0, 60.0])], ..Patch::default() };
    let ids: Vec<u32> = kinds.iter().enumerate().map(|(i, kind)| patch.add(kind, [40.0 + COLUMN * i as f32, 60.0])).collect();
    for pair in ids.windows(2) {
        patch.connect(pair[0], pair[1], 0);
    }
    if let Some(last) = ids.last() {
        patch.connect(*last, 1, 0);
    }
    for (node, port) in shown {
        if let Some(port) = patch.nodes.iter_mut().find(|n| n.id == ids[*node]).and_then(|n| n.ports.get_mut(*port)) {
            port.exposed = true;
        }
    }
    patch
}

/// A generator clip as a patch with the same look: the generator node, its effects as nodes after
/// it in order, then the output. Every parameter is shown in Perform, in the order a mapping finds
/// it: the generator's, then each effect's. None for a clip that is not a generator.
pub fn convert(clip: &Clip) -> Option<Patch> {
    // as the library: a patch stubs a simulation's state and a clock-stepped generator's steps (`engine::patch::define`)
    let playable = GENERATORS.iter().any(|def| def.name == clip.generator && !def.steps() && !def.simulates());
    if clip.patch.is_some() || clip.video.is_some() || !playable {
        return None;
    }
    let kinds: Vec<&str> = std::iter::once(clip.generator.as_str()).chain(clip.effects.iter().map(|effect| effect.kind.as_str())).collect();
    let mut patch = chain(&kinds, &[]);
    let params = std::iter::once(&clip.params).chain(clip.effects.iter().map(|effect| &effect.params));
    for (node, params) in patch.nodes.iter_mut().skip(1).zip(params) {
        for (port, param) in node.ports.iter_mut().zip(params) {
            port.param = param.clone();
        }
        for port in &mut node.ports {
            port.exposed = true;
        }
    }
    for (node, effect) in patch.nodes.iter_mut().skip(2).zip(&clip.effects) {
        node.bypass = !effect.enabled;
    }
    Some(patch)
}

/// `convert` with the source a shader node of its generator's code (Open as patch): the same look and
/// sliders, the code free to change. None where `convert` gives none, or for a generator a patch can't play.
pub fn fork(clip: &Clip) -> Option<Patch> {
    let code = engine::generator_as_shader(&clip.generator)?;
    let mut patch = convert(clip)?;
    // `chain` puts the source first after the output; its ports keep their places, one a `uniform` line
    let source = patch.nodes.get_mut(1).filter(|node| node.kind == clip.generator)?;
    let def = GENERATORS.iter().find(|def| def.name == clip.generator)?;
    // Perform keeps the values' own names ("Line width"), which the code spells as WGSL names ("Line_width")
    for (port, (name, _)) in source.ports.iter_mut().zip(def.params) {
        let spelt = name.chars().all(|c| c.is_ascii_alphanumeric()) && name.starts_with(|c: char| c.is_ascii_alphabetic());
        port.label = (!spelt).then(|| name.to_string());
    }
    (source.kind, source.code) = (SHADER.to_string(), code);
    Some(patch)
}

/// Where a converted clip's parameter went among the patch's shown parameters: generator
/// parameter `param` (effect None) or parameter `param` of effect `effect`.
pub fn converted_index(clip: &Clip, effect: Option<usize>, param: usize) -> usize {
    let generator = GENERATORS.iter().find(|def| def.name == clip.generator).map_or(0, |def| def.params.len());
    match effect {
        None => param,
        Some(effect) => {
            generator
                + clip
                    .effects
                    .iter()
                    .take(effect)
                    .map(|e| EFFECTS.iter().find(|def| def.name == e.kind).map_or(0, |def| def.params.len()))
                    .sum::<usize>()
                + param
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_a_node_joins_the_chain() {
        let mut patch = Patch::starter(); // Plasma 2 → Output 1
        let hue = crate::patch::add_after(&mut patch, Some(2), "Hue");
        let mirror = crate::patch::add_after(&mut patch, Some(hue), "Mirror");
        remove_joined(&mut patch, hue);
        assert_eq!(patch.source(mirror, 0).map(|n| n.id), Some(2), "what fed it feeds what it fed");
        remove_joined(&mut patch, 2); // a generator: nothing to join
        assert!(patch.source(mirror, 0).is_none());
        assert_eq!(patch.source(1, 0).map(|n| n.id), Some(mirror));
        // a generator coloured by a Ramp: its palette does not take its place
        let net = patch.add("Net", [0.0; 2]);
        let ramp = patch.add(engine::RAMP_NODE, [0.0; 2]);
        patch.connect(ramp, net, 0);
        patch.connect(net, mirror, 0);
        remove_joined(&mut patch, net);
        assert!(patch.source(mirror, 0).is_none(), "the Ramp's strip is not wired on");
    }

    /// A wire back up the chain goes through a Last frame node, with a Lighten where the input was taken; the patch
    /// compiles, Tidy keeps it in columns, and no delete closes the loop without it.
    #[test]
    fn a_wire_back_makes_a_loop_that_compiles() {
        let mut patch = Patch::starter(); // Plasma 2 → Output 1
        let hue = crate::patch::add_after(&mut patch, Some(2), "Hue");
        let kind = |patch: &Patch, id: u32, input: usize| patch.source(id, input).map(|node| node.kind.clone());
        assert!(!wire_up(&mut patch, 2, hue, 0), "down the chain is no loop");
        assert!(wire_up(&mut patch, hue, hue, 0));
        let lighten = patch.source(hue, 0).expect("the blend").id;
        assert_eq!(kind(&patch, hue, 0).as_deref(), Some("Lighten"));
        assert_eq!(patch.source(lighten, 0).map(|node| node.id), Some(2), "the live picture stays");
        assert_eq!(kind(&patch, lighten, 1).as_deref(), Some(engine::LAST_FRAME_NODE));
        assert_eq!(engine::check_patch(&patch), Ok(()));
        let apart = |patch: &Patch| {
            let at: Vec<[f32; 2]> = patch.nodes.iter().map(|node| node.pos).collect();
            (0..at.len()).all(|a| (0..a).all(|b| (at[a][0] - at[b][0]).abs() >= 140.0 || (at[a][1] - at[b][1]).abs() >= 170.0))
        };
        assert!(apart(&patch), "no node over another");
        tidy(&mut patch, &[]);
        let x = |id: u32| patch.node(id).unwrap().pos[0];
        assert!(x(2) < x(lighten) && x(lighten) < x(hue) && x(hue) < x(1) && apart(&patch), "in columns");

        let mut free = patch.clone();
        let mix = free.add("Mix", [0.0; 2]);
        free.connect(hue, mix, 0);
        assert!(wire_up(&mut free, mix, mix, 1));
        assert_eq!(kind(&free, mix, 1).as_deref(), Some(engine::LAST_FRAME_NODE), "a free input needs no blend");

        let last = patch.source(lighten, 1).unwrap().id;
        remove_joined(&mut patch, last);
        assert!(patch.source(lighten, 1).is_none(), "not joined into a loop");
        assert_eq!(engine::check_patch(&patch), Ok(()));
    }

    #[test]
    fn tidy_lines_nodes_up_along_their_wires() {
        let mut patch = Patch::starter(); // Plasma 2 → Output 1
        let hue = crate::patch::add_after(&mut patch, Some(2), "Hue");
        let rings = patch.add("Rings", [900.0, 700.0]);
        for node in &mut patch.nodes {
            node.pos = [500.0 - node.id as f32 * 50.0, 300.0];
        }
        tidy(&mut patch, &[]);
        let x = |id: u32| patch.node(id).unwrap().pos[0];
        assert!(x(2) < x(hue) && x(hue) < x(1), "left to right along the wires");
        assert!(x(rings) <= x(2), "a loose node goes in front");
    }

    #[test]
    fn a_nudge_always_moves_a_value_visibly_and_stays_in_range() {
        let mut rng = Rng(3);
        for start in [0.0, 0.05, 0.5, 0.9, 1.0] {
            for _ in 0..200 {
                let moved = nudge(start, &mut rng);
                assert!((0.0..=1.0).contains(&moved) && (moved - start).abs() >= 0.15 - 1e-6, "{start} → {moved}");
            }
        }
    }

    #[test]
    fn dice_and_mutate_leave_what_is_shown_in_perform() {
        let mut patch = Patch::starter();
        let kaleido = patch.add("Kaleido", [0.0; 2]);
        patch.nodes.iter_mut().find(|n| n.id == kaleido).unwrap().ports[0].exposed = true;
        let before = patch.clone();
        let mut rng = Rng(42);
        assert_eq!(dice(&mut patch, &[kaleido], &mut rng), 1);
        let node = patch.node(kaleido).unwrap();
        assert_eq!(node.ports[0], before.node(kaleido).unwrap().ports[0], "shown in Perform: kept");
        assert_ne!(node.ports[1], before.node(kaleido).unwrap().ports[1]);
        let diced = patch.clone();
        mutate(&mut patch, &mut rng);
        for (now, was) in patch.nodes.iter().flat_map(|n| &n.ports).zip(diced.nodes.iter().flat_map(|n| &n.ports)) {
            assert!((now.param.value - was.param.value).abs() <= 0.3 + 1e-6);
        }
    }

    /// A converted clip shows every parameter in Perform; Dice and Mutate then move them all.
    #[test]
    fn dice_moves_everything_when_everything_is_shown() {
        let mut patch = Patch::starter();
        let kaleido = patch.add("Kaleido", [0.0; 2]);
        for port in &mut patch.nodes.iter_mut().find(|n| n.id == kaleido).unwrap().ports {
            port.exposed = true;
        }
        let count = patch.node(kaleido).unwrap().ports.len();
        assert_eq!(dice(&mut patch, &[kaleido], &mut Rng(7)), count);
    }

    #[test]
    fn nodes_go_into_wires_copy_paste_and_solo() {
        let mut patch = Patch::starter();
        let hue = patch.add("Hue", [0.0; 2]);
        let wire = patch.wires[0].clone(); // Plasma → Output
        assert!(insert(&mut patch, &wire, hue));
        assert_eq!(patch.source(1, 0).map(|n| n.id), Some(hue));
        assert_eq!(patch.source(hue, 0).map(|n| n.id), Some(2));
        let rings = patch.add("Rings", [0.0; 2]);
        let first = patch.wires[0].clone();
        assert!(!insert(&mut patch, &first, rings), "a generator has no input to take the wire");
        let net = patch.add("Net", [0.0; 2]);
        assert!(!insert(&mut patch, &first, net), "nor one whose input only colours it");

        let copied = copy(&patch, &[2, hue, 1]);
        assert_eq!((copied.nodes.len(), copied.wires.len()), (2, 1), "the output is not copied; the wire between the two is");
        let mut other = Patch::starter();
        let pasted = paste(&mut other, &copied, [20.0, 20.0]);
        assert_eq!(pasted.len(), 2);
        assert!(other.wires.iter().any(|w| w.from == pasted[0] && w.to == pasted[1]));

        let solo = soloed(&patch, 2);
        assert_eq!(solo.source(1, 0).map(|n| n.id), Some(2));
        assert_eq!(patch.source(1, 0).map(|n| n.id), Some(hue), "the patch itself is untouched");
        disconnect(&mut patch, hue);
        assert!(patch.wires.iter().all(|w| w.from != hue && w.to != hue));
    }

    #[test]
    fn a_template_has_two_looks_and_a_clip_converts_with_its_look_and_parameter_order() {
        let mut looks = engine::templates().iter().find(|(name, _, _)| *name == "Halftone riot").unwrap().2.clone();
        assert!(looks.exposed().iter().any(|(name, _)| name == engine::BLEND_NAME), "the fader is shown in Perform");
        let a = looks.snapshot();
        looks.go_to(1.0);
        assert_ne!(looks.snapshot(), a, "B is another look");
        let mut clip = Clip::new("Tunnel");
        clip.params[0].value = 0.9;
        clip.effects.push(engine::Effect::new("Kaleido").unwrap());
        clip.effects.push(engine::Effect { enabled: false, ..engine::Effect::new("Hue").unwrap() });
        let patch = convert(&clip).unwrap();
        assert_eq!(engine::check_patch(&patch), Ok(()));
        assert_eq!(patch.nodes.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), [OUTPUT, "Tunnel", "Kaleido", "Hue"]);
        assert_eq!(patch.nodes[1].ports[0].param.value, 0.9);
        assert!(patch.nodes[3].bypass, "an effect that was off is bypassed");
        let tunnel = GENERATORS.iter().find(|d| d.name == "Tunnel").unwrap().params.len();
        assert_eq!((converted_index(&clip, None, 1), converted_index(&clip, Some(1), 0)), (1, tunnel + 2));
        let mut shown = patch.clone();
        assert_eq!(shown.exposed()[converted_index(&clip, Some(1), 0)].0, "Hue: Shift");
        assert!(convert(&Clip::patch()).is_none());
        // a patch stubs a simulation's state: Life stays a clip, as the library leaves it out
        assert!(convert(&Clip::new("Life")).is_none());
    }
}
