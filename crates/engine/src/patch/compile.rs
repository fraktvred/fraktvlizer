//! The graph turned into WGSL: its shape hash, which nodes draw passes of their own, and the shaders.

use super::*;

/// Textures a patch's passes may draw into (`Patch::passes`); a patch with more such nodes calls the rest as functions.
pub const MOST_PASSES: usize = 6;

/// Nodes of one patch that may keep a ring of their past inputs (`past`, `PAST_FRAMES` at `PAST_WIDTH`, about
/// 59 MB each; user, 2026-11-22), counted in the order they are drawn. Later ones read only now. A node keeping
/// only its own last output (`prev`, one texture) is not counted.
pub const MOST_PAST_RINGS: usize = 2;

/// Nodes of one patch that show media (a Texture or Text node), each drawn into a layer of the patch's media at the
/// composition's size first (`Patch::media_layers`). A guess (66 MB a layer at 4K, made only for as many as a patch
/// has; 4 until Text nodes joined, 2026-12-28); later ones draw black and are said.
pub const MOST_MEDIA: usize = 8;

/// A node of a patch drawn in passes that keeps frames (`Patch::remembering`): the pass that reads them, its id,
/// what it keeps, and which picture is copied into them when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Remembering {
    pub(crate) pass: usize,
    pub(crate) node: u32,
    /// Its effect, by index in `EFFECTS`; `LOOP` for a Last frame node.
    pub(crate) effect: usize,
    pub(crate) memory: Memory,
    pub(crate) from: Drawn,
    /// The pass it is copied after, or None for before `pass` is drawn (`Memory::Input`, whose newest frame is now).
    pub(crate) after: Option<usize>,
}

/// `Remembering::effect` of a Last frame node, which is no effect: apart from every index in `EFFECTS`.
pub(crate) const LOOP: usize = usize::MAX;

/// A texture a patch's node was drawn into before its passes read it: a pass, or a layer of its media.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drawn {
    Pass(usize),
    Media(usize),
}

/// A pass the main render draws its own way instead of with its own shader at the patch's size (`Patch::own_ways`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PassWay {
    pub(crate) pass: usize,
    pub(crate) node: u32,
    pub(crate) way: Way,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
    /// An effect drawn as its chain of passes (`crate::draw::is_chain`), from its input's texture into its pass's:
    /// as one pass its wide reads cost 20 to 120 ms at 4K (Neon, Bloom), the chain 1.5 to 4.
    Chain { effect: usize, input: Drawn },
    /// A `GeneratorDef::half_size` generator drawn smaller and scaled up into its pass's texture, as on a layer.
    Smaller { generator: usize },
}

/// Whether `node` is an effect the main render draws as a chain of passes, so it always gets a pass of its own.
fn chained(node: &Node) -> bool {
    !node.bypass && EFFECTS.iter().position(|def| def.name == node.kind).is_some_and(crate::draw::is_chain)
}

/// Whether `node` shows media, drawn into a layer of the patch's media (`Patch::media_layers`).
pub(crate) fn shows_media(node: &Node) -> bool {
    [TEXT_NODE, TEXTURE_NODE, VIDEO_NODE, OBJECT_NODE].contains(&node.kind.as_str())
}

/// What `node` keeps of earlier frames: its effect's `Memory`, one picture for a Last frame node, none when bypassed
/// or any other node.
fn memory_of(node: &Node) -> Memory {
    if loops(node) {
        return Memory::Output;
    }
    match EFFECTS.iter().find(|def| def.name == node.kind) {
        Some(def) if !node.bypass => def.memory(),
        _ => Memory::None,
    }
}

/// Whether `node` is a Last frame node that plays: its input is read a frame later, so it is drawn before it.
fn loops(node: &Node) -> bool {
    node.kind == LAST_FRAME_NODE && !node.bypass
}

/// A Last frame node's `last_frame` and `since_last` where it keeps no frame (pictures, one shader, bypassed):
/// black, so a loop is open there and the picture is the patch without it.
const LAST_STUB: &str = "\nfn last_frame(uv: vec2f) -> vec3f { return vec3f(0.0); }\nfn since_last() -> f32 { return 0.0; }";

/// `LAST_STUB` with the frame kept for pass `k`. Held to 0..1: whatever a loop adds up comes round again, so an Add
/// in it would grow without end, and one pixel that is no number would spread over the picture for good.
fn last_reads(k: usize) -> String {
    format!(
        "
fn last_frame(uv: vec2f) -> vec3f {{
    if (u.chain[{k}].x < 0.5) {{ return vec3f(0.0); }}
    let c = textureSampleLevel(patch_hist{k}, patch_smp, uv, i32(u.chain[{k}].y), 0.0);
    return clamp(c.rgb * c.a, vec3f(0.0), vec3f(1.0));
}}
fn since_last() -> f32 {{ return u.chain[{k}].w; }}"
    )
}

/// `memory` reads of the ring bound at pass `k` (`patch_hist{k}`, kept and newest in `u.chain[k]`, written by
/// `Values::patch_memory`), in place of the stubs that read only now (`PAST_STUB`, `PREV_STUB`). As the clip
/// effects' `HISTORY`: before a first frame is kept both read the input as it is now. Kept frames are read over
/// black by their alpha, as `patch_media_at` reads a media layer live: a ring copied from one (a 3D object's,
/// see-through round it) keeps its alpha; a pass's frames are opaque, so for them it changes nothing.
fn memory_reads(k: usize) -> String {
    format!(
        "
fn past(uv: vec2f, age: f32) -> vec3f {{
    let m = u.chain[{k}];
    if (m.x < 0.5) {{ return in_a(uv); }}
    let kept = max(m.x, 1.0);
    let n = f32(textureNumLayers(patch_hist{k}));
    let back = clamp(age, 0.0, 1.0) * (kept - 1.0);
    let a = floor(back);
    let newer = i32((m.y - a + n) % n);
    let older = i32((m.y - min(a + 1.0, kept - 1.0) + n) % n);
    let edge = 0.5 / vec2f(textureDimensions(patch_hist{k}));
    let w = clamp(uv, edge, 1.0 - edge);
    let one = textureSampleLevel(patch_hist{k}, patch_smp, w, newer, 0.0);
    let other = textureSampleLevel(patch_hist{k}, patch_smp, w, older, 0.0);
    return mix(one.rgb * one.a, other.rgb * other.a, back - a);
}}
fn prev(uv: vec2f) -> vec3f {{
    let m = u.chain[{k}];
    if (m.x < 0.5) {{ return in_a(uv); }}
    let edge = 0.5 / vec2f(textureDimensions(patch_hist{k}));
    let c = textureSampleLevel(patch_hist{k}, patch_smp, clamp(uv, edge, 1.0 - edge), i32(m.y), 0.0);
    return c.rgb * c.a;
}}
fn every_beat(n: f32) -> bool {{
    let m = u.chain[{k}];
    return m.x < 0.5 || floor(u.beat * n) != floor(m.z * n);
}}"
    )
}

/// Whether generator `kind` colours through `vivid`, so a picture wired into its input colours it (`emit`).
pub(super) fn colours_through_vivid(kind: &str) -> bool {
    GENERATORS.iter().any(|def| def.name == kind && def.wgsl.contains("vivid("))
}

/// What a generator's `vivid(x)` becomes with a picture wired into its input: the picture along its middle row,
/// there and back as x goes from one whole number to the next, seamless as `vivid` (a cosine) is: read left to
/// right only, the last colour met the first in a hard edge wherever x passed a whole number. A Ramp alone draws
/// its colours across the frame, so it is a palette.
const VIVID_FROM_INPUT: &str = "\nfn vivid_in(x: f32) -> vec3f { return in_a(vec2f(1.0 - abs(1.0 - 2.0 * fract(x)), 0.5)); }";

/// Whether `reader` reads its `input` other than once at its own pixel: an effect that is not
/// point-wise (`EffectDef::fuses`), or code that calls the input twice, at another place, or in a loop.
/// A generator colouring through its input reads it wherever `vivid` is called (often in loops).
fn samples(reader: &Node, input: usize) -> bool {
    if reader.bypass {
        return false;
    }
    if colours_through_vivid(&reader.kind) {
        return input == 0;
    }
    // what it keeps is a copy of its input's texture
    if loops(reader) {
        return true;
    }
    if let Some(def) = EFFECTS.iter().find(|def| def.name == reader.kind) {
        return !def.fuses();
    }
    let code = define(reader).code;
    let name = ["in_a", "in_b"][input];
    let words = words(&code);
    let calls = words.iter().filter(|(word, field)| !field && word == name).count();
    let at_own_pixel = code.matches(&format!("{name}(")).count() == code.matches(&format!("{name}(uv)")).count();
    let loops = words.iter().any(|(word, field)| !field && ["for", "loop", "while"].contains(&word.as_str()));
    calls > 1 || !at_own_pixel || (calls > 0 && loops)
}

impl Patch {
    /// A hash of everything `compile` reads: each node's id, kind, code, bypass and number of ports,
    /// in order, and the wires in order. Two patches with the same hash compile to the same WGSL,
    /// so the renderer keys its shaders by it and compiles a graph only when it changes; a value,
    /// a position or a label changes no WGSL and is left out. Anything `compile` comes to read
    /// must be added here, or an edit to it would keep playing the old shader.
    pub fn shape_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.nodes.len().hash(&mut hasher);
        for node in &self.nodes {
            (node.id, &node.kind, &node.code, node.bypass, node.ports.len()).hash(&mut hasher);
        }
        self.wires.len().hash(&mut hasher);
        for wire in &self.wires {
            (wire.from, wire.to, wire.input).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// The graph as WGSL defining `fn gen(uv: vec2f, t: f32) -> vec3f`, or
    /// why it cannot be one. Whether that WGSL is valid is for
    /// `engine::check_patch` and the renderer to find out.
    pub fn compile(&self) -> Result<String, String> {
        Ok(self.compile_with_passes(&[])?.pop().expect("the output's shader"))
    }

    /// The nodes worth a pass of their own (`compile_with_passes`), in the order they must be
    /// drawn, at most `MOST_PASSES`: each one read more than once a pixel, through two wires or
    /// more, or by a node that samples its input (`samples`). As function calls, a node read n
    /// times ran everything above it n times a pixel, and chains multiplied (2026-11-17: Chladni,
    /// Tunnel wrap, Oil paint, RGB split ran the Chladni 195 times a pixel). A node that keeps frames
    /// (`remembering`) is always one: its pass's picture is what it keeps, or what reads its ring. A chain
    /// effect (`chained`) wanting one only to be drawn as its chain gets the room the others leave, never theirs.
    pub fn passes(&self) -> Vec<u32> {
        let wanting = self.wanting_passes();
        let mut needed_room = MOST_PASSES;
        let mut chains_room = MOST_PASSES.saturating_sub(wanting.iter().filter(|(_, needed)| *needed).count());
        let mut passes = Vec::new();
        for (id, needed) in wanting {
            let room = if needed { &mut needed_room } else { &mut chains_room };
            if *room > 0 {
                *room -= 1;
                passes.push(id);
            }
        }
        passes
    }

    /// The nodes that want a pass past `MOST_PASSES`: they run as function calls, everything above them as many
    /// times a pixel as they are read. The editor marks them. A chain effect left without one is not: as one pass
    /// it draws what it always did.
    pub fn passes_past_room(&self) -> Vec<u32> {
        (self.wanting_passes().into_iter()).filter(|(_, needed)| *needed).map(|(id, _)| id).skip(MOST_PASSES).collect()
    }

    /// Every node worth a pass (`passes`), in drawing order, however many, each with whether it needs it (read
    /// more than once a pixel, or keeping frames) or wants it only as a chain effect.
    fn wanting_passes(&self) -> Vec<(u32, bool)> {
        let Some(output) = self.nodes.iter().find(|node| node.kind == OUTPUT) else { return Vec::new() };
        let order = self.drawn();
        let rings: Vec<u32> = (order.iter().copied())
            .filter(|id| self.node(*id).is_some_and(|node| memory_of(node) == Memory::Input))
            .take(MOST_PAST_RINGS)
            .collect();
        let keeps = |id: u32| match self.node(id).map_or(Memory::None, memory_of) {
            Memory::None => false,
            Memory::Output => true,
            Memory::Input => rings.contains(&id),
        };
        let readers = |id: u32| -> Vec<(&Node, usize)> {
            (self.wires.iter().filter(|wire| wire.from == id && order.contains(&wire.to)))
                .filter(|wire| self.source(wire.to, wire.input).is_some_and(|source| source.id == id))
                .filter_map(|wire| Some((self.node(wire.to)?, wire.input)))
                .collect()
        };
        (order.iter().copied())
            .filter(|id| *id != output.id)
            // a media node is a texture already (its layer of the media): reading it again costs a sample
            .filter(|id| !self.node(*id).is_some_and(shows_media))
            .filter_map(|id| {
                let readers = readers(id);
                let needed = keeps(id) || readers.len() >= 2 || readers.iter().any(|(reader, input)| samples(reader, *input));
                (needed || self.node(id).is_some_and(chained)).then_some((id, needed))
            })
            .collect()
    }

    /// The nodes of `passes` the main render draws its own way (`Way`): a chain effect whose input is a pass or a
    /// media layer, and a heavy generator. Pictures draw every pass with its shader. Worked out once per graph
    /// (`want_patch_split`), from the passes it compiled with.
    pub(crate) fn own_ways(&self, passes: &[u32]) -> Vec<PassWay> {
        let media = self.media_layers();
        let drawn = |id: u32| {
            let pass = passes.iter().position(|had| *had == id).map(Drawn::Pass);
            pass.or_else(|| media.iter().find(|(node, _)| *node == id).map(|(_, layer)| Drawn::Media(*layer)))
        };
        let way = |node: &Node| {
            if node.bypass {
                return None;
            }
            if let Some(effect) = EFFECTS.iter().position(|def| def.name == node.kind).filter(|effect| crate::draw::is_chain(*effect)) {
                let input = drawn(self.source(node.id, 0)?.id)?;
                return Some(Way::Chain { effect, input });
            }
            let generator = GENERATORS.iter().position(|def| def.name == node.kind && def.half_size())?;
            Some(Way::Smaller { generator })
        };
        (passes.iter().enumerate()).filter_map(|(pass, id)| Some(PassWay { pass, node: *id, way: way(self.node(*id)?)? })).collect()
    }

    /// The nodes of `passes` that keep frames: every one keeping its own last output, the first
    /// `MOST_PAST_RINGS` keeping their inputs, every Last frame node, and of those two only one whose input is a
    /// pass too (a memory effect samples its input, so it always is unless the passes ran out). The engine works
    /// this out once per graph, from the same passes it compiles with (`want_patch_split`).
    pub(crate) fn remembering(&self, passes: &[u32]) -> Vec<Remembering> {
        let media = self.media_layers();
        let mut rings = 0;
        let mut kept = Vec::new();
        for (pass, id) in passes.iter().enumerate() {
            let Some(node) = self.node(*id) else { continue };
            let memory = memory_of(node);
            let input = self.source(*id, 0).and_then(|source| {
                let pass = passes.iter().position(|had| *had == source.id).map(Drawn::Pass);
                pass.or_else(|| media.iter().find(|(node, _)| *node == source.id).map(|(_, layer)| Drawn::Media(*layer)))
            });
            if loops(node) {
                let Some(from) = input else { continue };
                // never before its own pass has read the last one, which for an input outside the loop is drawn later
                let after = if let Drawn::Pass(source) = from { source.max(pass) } else { pass };
                kept.push(Remembering { pass, node: *id, effect: LOOP, memory, from, after: Some(after) });
                continue;
            }
            let (from, after) = match memory {
                Memory::None => continue,
                Memory::Output => (Drawn::Pass(pass), Some(pass)),
                Memory::Input if rings >= MOST_PAST_RINGS => continue,
                Memory::Input => {
                    rings += 1;
                    let Some(input) = input else { continue };
                    (input, None)
                }
            };
            let effect = EFFECTS.iter().position(|def| def.name == node.kind).expect("only an effect keeps frames");
            kept.push(Remembering { pass, node: *id, effect, memory, from, after });
        }
        kept
    }

    /// The media nodes the output reaches, in drawing order, each with its layer of the patch's media: the first
    /// `MOST_MEDIA`. `emit` bakes the layer into the node's shader and the engine draws the layer (`steps.rs`)
    /// from this one list, so the two never disagree.
    pub fn media_layers(&self) -> Vec<(u32, usize)> {
        (self.drawn().into_iter())
            .filter(|id| self.node(*id).is_some_and(|node| shows_media(node) && !node.bypass))
            .take(MOST_MEDIA)
            .enumerate()
            .map(|(layer, id)| (id, layer))
            .collect()
    }

    /// The media nodes past `MOST_MEDIA`, which draw black. The editor marks them.
    pub fn media_past_room(&self) -> Vec<u32> {
        let drawn = self.media_layers();
        (self.drawn().into_iter())
            .filter(|id| self.node(*id).is_some_and(|node| shows_media(node) && !node.bypass))
            .filter(|id| !drawn.iter().any(|(node, _)| node == id))
            .collect()
    }

    /// Whether drawing this patch opens a video player (a drawn Video node with a file), which engines that draw
    /// a clip alone for a moment (the looks thread, the Agent's looks) leave out, as they do video clips.
    pub fn plays_video(&self) -> bool {
        let video = |id: &u32| self.node(*id).is_some_and(|node| node.kind == VIDEO_NODE && node.path.is_some());
        self.media_layers().iter().any(|(id, _)| video(id))
    }

    /// The nodes whose effect keeps frames but that read only now on the output: past `MOST_PAST_RINGS`, or
    /// left without a pass of their own (for a Last frame node, its input too). The editor marks them. Nodes the
    /// output doesn't reach are left out, and a Last frame node with nothing wired in.
    pub fn forgetful(&self) -> Vec<u32> {
        let remembered = self.remembering(&self.passes());
        (self.drawn().into_iter())
            .filter(|id| self.node(*id).is_some_and(|node| memory_of(node) != Memory::None))
            .filter(|id| self.node(*id).is_some_and(|node| !loops(node) || self.source(*id, 0).is_some()))
            .filter(|id| !remembered.iter().any(|kept| kept.node == *id))
            .collect()
    }

    /// Every node that is drawn, in drawing order: what the output reads, then what only a Last frame node reads,
    /// whose picture is needed by the next frame.
    fn drawn(&self) -> Vec<u32> {
        let Some(output) = self.nodes.iter().find(|node| node.kind == OUTPUT) else { return Vec::new() };
        let mut order = Vec::new();
        self.order(output, &mut order);
        // `order` grows as it is walked: what a loop reads may hold another
        let mut at = 0;
        while let Some(id) = order.get(at).copied() {
            if let Some(source) = self.node(id).filter(|node| loops(node)).and_then(|_| self.source(id, 0)) {
                self.order(source, &mut order);
            }
            at += 1;
        }
        order
    }

    /// The nodes `node` reads, then `node`: the order `emit` writes them in. Stops at a loop, which `compile` refuses,
    /// and at a Last frame node, which reads the frame before.
    pub(super) fn order(&self, node: &Node, order: &mut Vec<u32>) {
        if order.contains(&node.id) {
            return;
        }
        order.push(node.id);
        if node.kind == LAST_FRAME_NODE {
            return;
        }
        for input in 0..2 {
            if let Some(source) = self.source(node.id, input) {
                self.order(source, order);
            }
        }
        // the inputs were pushed after: move this one behind them
        let at = order.iter().position(|id| *id == node.id).expect("pushed above");
        order.remove(at);
        order.push(node.id);
    }

    /// `compile`, with each node of `passes` drawn first into a texture of its own (`patch_pass0`,
    /// `patch_pass1`... in that order) that its readers sample instead of calling it: the shader of
    /// each pass (its `gen` that node), then the output's. With no passes, the one shader `compile` gives.
    pub fn compile_with_passes(&self, passes: &[u32]) -> Result<Vec<String>, String> {
        let output = self.nodes.iter().find(|node| node.kind == OUTPUT).ok_or("The patch has no Output node")?;
        // one line: a node's error is told by its line, counted from here (`shader_error`)
        let mut wgsl =
            String::from("fn none(uv: vec2f) -> vec3f { return vec3f(0.0); } fn across(uv: vec2f) -> vec3f { return vec3f(uv.x); }\n");
        let memory = self.remembering(passes);
        let mut done = Vec::new();
        self.emit(output, &mut wgsl, &mut done, &mut Vec::new(), (passes, &memory))?;
        // what only a Last frame node reads: no function calls it, but its pass draws it
        for node in self.drawn().into_iter().filter_map(|id| self.node(id)) {
            self.emit(node, &mut wgsl, &mut done, &mut Vec::new(), (passes, &memory))?;
        }
        let drawing = |node: &str| format!("{wgsl}fn gen(uv: vec2f, t: f32) -> vec3f {{ return {node}(uv); }}\n");
        let mut shaders: Vec<String> = passes.iter().map(|id| drawing(&format!("n{id}_draw"))).collect();
        shaders.push(drawing(&format!("n{}_node", output.id)));
        Ok(shaders)
    }

    /// Write `node` and everything it reads into `wgsl`. `done` are the nodes
    /// already written, `open` the ones being written further up the chain; `passes` and the nodes of them
    /// that keep frames (`remembering`).
    pub(super) fn emit(
        &self,
        node: &Node,
        wgsl: &mut String,
        done: &mut Vec<u32>,
        open: &mut Vec<u32>,
        (passes, memory): (&[u32], &[Remembering]),
    ) -> Result<(), String> {
        if done.contains(&node.id) {
            return Ok(());
        }
        // WGSL has no recursion, and a picture cannot be its own input within one frame
        if open.contains(&node.id) {
            return Err(format!("The wires form a loop through {}", node.kind));
        }
        open.push(node.id);
        for input in 0..2 {
            // its input is no call but a texture of the frame before, so wires through it make no recursion
            if node.kind != LAST_FRAME_NODE
                && let Some(source) = self.source(node.id, input)
            {
                self.emit(source, wgsl, done, open, (passes, memory))?;
            }
        }
        open.pop();
        done.push(node.id);

        let mut definition = define(node);
        if let Some((line, why)) = &definition.problem {
            return Err(format!("{}, line {line}: {why}", node.title()));
        }
        if node.kind == LAST_FRAME_NODE {
            let kept = memory.iter().find(|kept| kept.node == node.id);
            definition.code += &kept.map_or(LAST_STUB.to_string(), |kept| last_reads(kept.pass));
        } else if node.bypass && node.kind != OUTPUT {
            // its parameters keep their slots in `u.q`, so the values of the nodes after it stay where they are
            definition.code = "fn node(uv: vec2f) -> vec3f { return in_a(uv); }".into();
        }
        // a node keeping frames on the output reads its ring; everywhere else (pictures, one shader) only now
        if let Some(kept) = memory.iter().find(|kept| kept.node == node.id && kept.effect != LOOP) {
            let stubs = format!("{PAST_STUB}{PREV_STUB}");
            assert!(definition.code.contains(&stubs), "{}: a memory effect's code ends in the stubs", node.kind);
            definition.code = definition.code.replace(&stubs, &memory_reads(kept.pass));
        }
        // a media node samples its layer of the patch's media, one past the room draws black
        if shows_media(node) && !node.bypass {
            assert!(definition.code.contains("MEDIA_LAYER"), "{}: a media node's code names its layer", node.kind);
            definition.code = match self.media_layers().iter().find(|(id, _)| *id == node.id) {
                Some((_, layer)) => definition.code.replace("MEDIA_LAYER", &format!("{layer}")),
                None => "fn node(uv: vec2f) -> vec3f { return vec3f(0.0); }".into(),
            };
        }
        // a generator coloured by a picture wired into it; unwired it keeps `vivid`, so older patches are as they were
        if !node.bypass && colours_through_vivid(&node.kind) && self.source(node.id, 0).is_some() {
            definition.code = replace(&definition.code, &|word| (word == "vivid").then(|| "vivid_in".to_string())) + VIVID_FROM_INPUT;
        }
        // what the node defines at the top level gets the node's prefix, so two nodes never clash
        let words = words(&definition.code);
        let defined: Vec<&str> = words
            .windows(2)
            .filter(|pair| ["fn", "struct", "const"].contains(&pair[0].0.as_str()))
            .map(|pair| pair[1].0.as_str())
            .collect();
        let first_slot: usize = self.nodes.iter().take_while(|other| other.id != node.id).map(|other| other.ports.len()).sum();
        // nothing wired reads black, but a Ramp's input a grey across the frame, so alone it is a palette, and
        // Bands' too, so alone it is stripes
        let unwired = if [RAMP_NODE, BANDS_NODE].contains(&node.kind.as_str()) { "across" } else { "none" };
        let input = |input: usize| self.source(node.id, input).map_or(unwired.to_string(), |source| format!("n{}_node", source.id));
        let code = replace(&definition.code, &|word| {
            if word == "in_a" {
                return Some(input(0));
            }
            if word == "in_b" {
                return Some(input(1));
            }
            if let Some(index) = definition.params.iter().position(|(name, _, _, _)| name == word) {
                let (_, _, default, reading) = &definition.params[index];
                // a generator's own WGSL makes its steps; a range on a `uniform` line is worked out here
                let reading = if definition.parsed { *reading } else { Reading::Plain };
                let slot = first_slot + index;
                // a parameter without a port (a file edited by hand) or past the uniform's room stays at its default
                if index >= node.ports.len() || slot >= PATCH_PARAMS {
                    return Some(reading.wgsl(&format!("{default:?}")));
                }
                return Some(reading.wgsl(&format!("u.q[{}][{}]", slot / 4, slot % 4)));
            }
            defined.contains(&word).then(|| format!("n{}_{word}", node.id))
        });
        match passes.iter().position(|id| *id == node.id) {
            // drawn by its own pass as `_draw`; its readers sample what that pass drew
            Some(pass) => {
                let id = node.id;
                wgsl.push_str(&code.replace(&format!("fn n{id}_node("), &format!("fn n{id}_draw(")));
                wgsl.push_str(&format!(
                    "\nfn n{id}_node(uv: vec2f) -> vec3f {{ return textureSampleLevel(patch_pass{pass}, patch_smp, uv, 0.0).rgb; }}"
                ));
            }
            None => wgsl.push_str(&code),
        }
        wgsl.push('\n');
        Ok(())
    }
}
