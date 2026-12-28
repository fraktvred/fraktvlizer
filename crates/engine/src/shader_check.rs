//! A patch or shader node as the whole shader the engine draws, and the checks the editor runs on it without a GPU.

use super::*;

/// A patch's WGSL (from `Patch::compile`, or the last of `Patch::compile_with_passes`) as the whole
/// shader the renderer draws.
pub(crate) fn patch_source(wgsl: &str) -> String {
    format!("{VERTEX}{UNIFORM}{CAMERA}{}{GENERATOR_FRAGMENT}{wgsl}", patch_passes())
}

/// One of a patch's passes (`Patch::compile_with_passes`): its node's picture into a texture, not
/// clipped, as the function call it replaces returned it.
pub(crate) fn patch_pass_source(wgsl: &str) -> String {
    format!(
        "{VERTEX}{UNIFORM}{CAMERA}{}\n@fragment fn fs(v: V) -> @location(0) vec4f {{ return vec4f(gen(v.uv, u.time), 1.0); }}\n{wgsl}",
        patch_passes()
    )
}

/// What a patch draws into before its output at one size (`Engine::patch_targets`), shared by every patch of
/// that size: each step draws its own just before it reads them.
pub(crate) struct PatchTargets {
    /// The textures its passes draw into, each with its binding for a copy into a node's frames to read it.
    pub(crate) passes: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    /// Its media (`Patch::media_layers`): each layer to draw into with its binding, and all of them to read.
    pub(crate) media: Option<(Vec<(wgpu::TextureView, wgpu::BindGroup)>, wgpu::TextureView)>,
    /// Group 3 of each pass k (the passes before it, the media), and last the output's.
    pub(crate) reads: Vec<wgpu::BindGroup>,
}

/// The binding in group 3 of `patch_hist0`: after the passes' textures and their sampler.
pub(crate) const PATCH_HIST_AT: usize = MOST_PASSES + 1;

/// The binding in group 3 of the patch's media (`patch_media`, a layer per media node, `Patch::media_layers`):
/// after the frames. The last group 3 binding: 14 of the 16 sampled textures a stage may have with the camera's.
pub(crate) const PATCH_MEDIA_AT: usize = PATCH_HIST_AT + MOST_PASSES;

/// Group 3 of every patch's shader: the textures its passes drew (`patch_pass0`...), their sampler, and the
/// frames kept by the node of each pass that keeps any (`patch_hist0`..., `Patch::remembering`).
fn patch_passes() -> String {
    let mut wgsl: String =
        (0..MOST_PASSES).map(|pass| format!("\n@group(3) @binding({pass}) var patch_pass{pass}: texture_2d<f32>;")).collect();
    wgsl += &format!("\n@group(3) @binding({MOST_PASSES}) var patch_smp: sampler;");
    for pass in 0..MOST_PASSES {
        wgsl += &format!("\n@group(3) @binding({}) var patch_hist{pass}: texture_2d_array<f32>;", PATCH_HIST_AT + pass);
    }
    wgsl += &format!(
        "\n@group(3) @binding({PATCH_MEDIA_AT}) var patch_media: texture_2d_array<f32>;
fn patch_media_at(uv: vec2f, layer: i32) -> vec3f {{
    let c = textureSampleLevel(patch_media, patch_smp, uv, layer, 0.0);
    return c.rgb * c.a;
}}"
    );
    // over black by its alpha: a 3D object's picture is see-through round it with soft edges, a picture or video
    // with alpha too; their colours alone drew the edges hard
    wgsl
}

/// What naga accepts in a patch's shader but its pipeline cannot hold: the pipeline has the
/// uniform, the camera's two bindings, the passes' and the frames' (`patch_passes`), and
/// sets no overrides. Said here so the editor does not call such a shader "compiles" while the engine
/// refuses to build it.
pub(crate) fn fits(module: &wgpu::naga::Module) -> Result<(), String> {
    if module.global_variables.iter().filter(|(_, variable)| variable.binding.is_some()).count() > 5 + 2 * MOST_PASSES {
        return Err("A shader node cannot declare bindings of its own (@group, @binding)".into());
    }
    if !module.overrides.is_empty() {
        return Err("A shader node cannot declare an `override`".into());
    }
    Ok(())
}

/// Whether a patch compiles to a valid shader, and if not, why, in words
/// for the user. Needs no GPU, so the UI can ask while the user edits.
pub fn check_patch(patch: &Patch) -> Result<(), String> {
    let source = patch_source(&patch.compile()?);
    let module = wgpu::naga::front::wgsl::parse_str(&source).map_err(|error| error.emit_to_string(&source))?;
    let mut validator =
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty());
    validator.validate(&module).map_err(|error| error.emit_to_string(&source))?;
    fits(&module)
}

/// Whether one shader node's code compiles, with nothing wired into it, and if not the line of its
/// code at fault (from 1, when the error has one) and a one-line message for the user.
pub fn check_shader(node: &Node) -> Result<(), (Option<usize>, String)> {
    if let Some((line, why)) = node.problem() {
        return Err((Some(line), why));
    }
    let mut alone = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2]), Node { id: 2, ..node.clone() }], ..Patch::default() };
    alone.connect(2, 1, 0);
    let wgsl = alone.compile().map_err(|e| (None, e))?;
    let source = patch_source(&wgsl);
    // the node's code starts after the line `compile` puts first
    let first = patch_source("\u{0}").lines().position(|line| line.contains('\u{0}')).unwrap_or(0) + 2;
    let line = |location: Option<wgpu::naga::SourceLocation>| {
        location.map(|l| l.line_number as usize).filter(|l| *l >= first).map(|l| l - first + 1).filter(|l| *l <= node.code.lines().count())
    };
    let module =
        wgpu::naga::front::wgsl::parse_str(&source).map_err(|error| (line(error.location(&source)), error.message().to_string()))?;
    let mut validator =
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty());
    validator.validate(&module).map_err(|error| (line(error.location(&source)), error.as_inner().to_string()))?;
    fits(&module).map_err(|error| (None, error))
}

/// Every shader a patch makes, whole as the renderer builds them: each pass's (`Patch::passes`, in drawing order)
/// and last the output's; or why it compiles to none. For tools that show or check the WGSL.
pub fn patch_shaders(patch: &Patch) -> Result<Vec<String>, String> {
    let mut shaders = patch.compile_with_passes(&patch.passes())?;
    let output = shaders.pop().expect("the output's shader");
    let mut whole: Vec<String> = shaders.iter().map(|wgsl| patch_pass_source(wgsl)).collect();
    whole.push(patch_source(&output));
    Ok(whole)
}

/// Everything wrong with a patch, each at the node it comes from where that can be told (by id): what `faults`
/// finds, a shader node's own error at its line, the room for passes, media and frames running out, and naga's
/// errors in every shader it makes, the passes' too, which `check_patch` (the one shader) never sees. The
/// node of a naga error is the `n<id>_` function its line is in, so an error in shared code has none.
pub fn patch_problems(patch: &Patch) -> Vec<(Option<u32>, String)> {
    let mut found: Vec<(Option<u32>, String)> = patch.faults().into_iter().map(|(id, why)| (Some(id), why)).collect();
    for node in patch.nodes.iter().filter(|node| node.kind == SHADER) {
        if let Err((line, why)) = check_shader(node) {
            found.push((Some(node.id), line.map_or(why.clone(), |line| format!("line {line} of its code: {why}"))));
        }
    }
    found.extend(patch.passes_past_room().into_iter().map(|id| {
        (Some(id), format!("wants a pass past the room for {MOST_PASSES}: runs as a call, its inputs as often as it reads them"))
    }));
    found.extend(patch.media_past_room().into_iter().map(|id| (Some(id), format!("past the room for {MOST_MEDIA} media: draws black"))));
    found.extend(patch.forgetful().into_iter().map(|id| (Some(id), "keeps frames but reads only now here".to_string())));
    let shaders = match patch_shaders(patch) {
        Ok(shaders) => shaders,
        Err(why) => {
            found.push((None, format!("does not compile: {why}")));
            return found;
        }
    };
    let names = patch.passes();
    // naga's errors, each once with the shaders it is in: code every shader holds fails in each
    let mut naga: Vec<(Option<u32>, String, Vec<String>)> = Vec::new();
    let mut add = |node: Option<u32>, why: String, which: String| match naga.iter_mut().find(|(n, w, _)| *n == node && *w == why) {
        Some((_, _, all)) => all.push(which),
        None => naga.push((node, why, vec![which])),
    };
    for (k, source) in shaders.iter().enumerate() {
        let which = names.get(k).map_or("the output's shader".to_string(), |id| format!("pass {k} (node {id})"));
        // the node whose function holds `line`: the nearest `fn n<id>_` above it
        let node_at = |line: usize| {
            source.lines().take(line).collect::<Vec<_>>().into_iter().rev().find_map(|text| {
                let rest = text.trim_start().strip_prefix("fn n")?;
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                rest[digits.len()..].starts_with('_').then(|| digits.parse().ok()).flatten()
            })
        };
        let at = |location: Option<wgpu::naga::SourceLocation>| location.map(|l| l.line_number as usize);
        let module = match wgpu::naga::front::wgsl::parse_str(source) {
            Ok(module) => module,
            Err(error) => {
                let line = at(error.location(source));
                add(line.and_then(node_at), error.message().to_string(), format!("{which} line {}", line.unwrap_or(0)));
                continue;
            }
        };
        let mut validator =
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty());
        if let Err(error) = validator.validate(&module) {
            let line = at(error.location(source));
            add(line.and_then(node_at), error.as_inner().to_string(), format!("{which} line {}", line.unwrap_or(0)));
            continue;
        }
        if let Err(why) = fits(&module) {
            add(None, why, which);
        }
    }
    // a shader node whose own code failed above has said why already
    let said: Vec<Option<u32>> = found.iter().map(|(node, _)| *node).collect();
    for (node, why, all) in naga {
        if node.is_some() && said.contains(&node) && patch.node(node.unwrap()).is_some_and(|n| n.kind == SHADER) {
            continue;
        }
        found.push((node, format!("{why} (in {})", all.join(", "))));
    }
    found
}

impl Engine {
    /// The graph (its `Patch::shape_hash`) to draw for the patch in `slot` (layer, column): its own
    /// if that is a valid shader and built, else the last valid one it had. Whatever is returned has
    /// a pipeline (`Key::Patch`). This is the live recompile: a changed graph has a new hash,
    /// which is compiled and built once (off this thread with `Pipelines::in_background`, the last
    /// good one playing meanwhile); an unchanged one is only hashed.
    pub(crate) fn patch_shader(&mut self, slot: (usize, usize), patch: &Patch) -> Option<u64> {
        let graph = patch.shape_hash();
        if self.pipelines.want(Key::Patch(graph), || patch.compile().ok()) == Some(true) {
            if self.patch_last_good.get(&slot).is_none_or(|(good, _)| *good != graph) {
                // remembered with its WGSL, to build it again should the pipelines start over
                let wgsl = patch.compile().ok()?;
                self.patch_last_good.insert(slot, (graph, wgsl));
            }
            return Some(graph);
        }
        let (last, wgsl) = self.patch_last_good.get(&slot)?.clone();
        (self.pipelines.want(Key::Patch(last), || Some(wgsl)) == Some(true)).then_some(last)
    }

    /// Ask for `patch`'s passes (its `graph` is the one it plays) to be built, and note it once
    /// all are, so the output and pictures draw it in passes from then on. A graph without nodes worth a pass,
    /// or whose passes would not build, stays one shader.
    pub(crate) fn want_patch_split(&mut self, graph: u64, patch: &Patch) {
        if !self.split_patches || self.patch_split.contains_key(&graph) || self.patch_whole.contains(&graph) {
            return;
        }
        let passes = patch.passes();
        if passes.is_empty() {
            self.patch_whole.insert(graph);
            return;
        }
        // compiled once, the first time a pipeline is asked for
        let mut sources: Option<Vec<String>> = None;
        let mut source = |at: usize| sources.get_or_insert_with(|| patch.compile_with_passes(&passes).unwrap_or_default()).get(at).cloned();
        let mut states: Vec<Option<bool>> = Vec::new();
        for at in 0..passes.len() {
            states.push(self.pipelines.want(Key::PatchPass(graph, at), || source(at)));
        }
        states.push(self.pipelines.want(Key::PatchSplit(graph), || source(passes.len())));
        if states.contains(&Some(false)) {
            self.patch_whole.insert(graph);
        } else if states.iter().all(|state| *state == Some(true)) {
            self.patch_split.insert(graph, passes.len());
            // from the passes it was compiled with, so a ring's pass is the one its shader reads
            self.patch_memory.insert(graph, patch.remembering(&passes));
            self.patch_ways.insert(graph, patch.own_ways(&passes));
        }
    }

    /// Whether `patch`, playing `graph`, will be drawn in passes but they are not built yet. Its last good
    /// version (another graph) never waits: its passes may never be asked for.
    pub(crate) fn split_pending(&self, graph: u64, patch: &Patch) -> bool {
        self.split_patches && graph == patch.shape_hash() && !self.patch_split.contains_key(&graph) && !self.patch_whole.contains(&graph)
    }

    /// What patches draw into at `size`: at least `count` pass textures and `media` layers, and their group 3s.
    /// Made anew, all of it, when a patch needs more than there are.
    pub(crate) fn patch_targets_for(&mut self, size: (u32, u32), count: usize, media: usize) {
        let layers = |targets: &PatchTargets| targets.media.as_ref().map_or(0, |(layers, _)| layers.len());
        if self.patch_targets.get(&size).is_some_and(|targets| targets.passes.len() >= count && layers(targets) >= media) {
            return;
        }
        let (count, media) = match self.patch_targets.get(&size) {
            Some(had) => (count.max(had.passes.len()), media.max(layers(had))),
            None => (count, media),
        };
        let passes: Vec<(wgpu::TextureView, wgpu::BindGroup)> = (0..count).map(|_| self.bound_target_of(size)).collect();
        let media = (media > 0).then(|| self.media_layers_of(size, media as u32));
        let mut targets = PatchTargets { passes, media, reads: Vec::new() };
        targets.reads = (0..=count).map(|before| self.patch_reads_with(&targets, before, &[])).collect();
        self.patch_targets.insert(size, targets);
    }

    /// `count` layers of `size` for a patch's media nodes to be drawn into: each with its binding, and all of them.
    fn media_layers_of(&self, (width, height): (u32, u32), count: u32) -> (Vec<(wgpu::TextureView, wgpu::BindGroup)>, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("patch media"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: count },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORK_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let layers = (0..count)
            .map(|layer| {
                let view = texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                let bind = blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler);
                (view, bind)
            })
            .collect();
        let all = texture
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        (layers, all)
    }

    /// Group 3 of a patch's pass `before` (the output's when it is the count): the textures of the passes before
    /// it, the frames each node keeping any has (`rings`, by pass), the media.
    pub(crate) fn patch_reads_with(&self, targets: &PatchTargets, before: usize, rings: &[(usize, &wgpu::TextureView)]) -> wgpu::BindGroup {
        let drawn: Vec<&wgpu::TextureView> = targets.passes[..before].iter().map(|(view, _)| view).collect();
        let media = targets.media.as_ref().map(|(_, all)| all);
        let dummies = ((&drawn[..], &self.patch_dummy), (rings, &self.patch_dummy_ring));
        patch_reads(&self.device, &self.patch_bind_layout, &self.sampler, dummies.0, dummies.1, media)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kinds` wired one into the next, the last into the Output.
    fn chain(kinds: &[&str]) -> Patch {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let mut last = None;
        for kind in kinds {
            let id = patch.add(kind, [0.0; 2]);
            if let Some(from) = last {
                patch.connect(from, id, 0);
            }
            last = Some(id);
        }
        patch.connect(last.expect("a node"), 1, 0);
        patch
    }

    /// Engines at `size` drawing a show of `patch` alone, in passes and as one shader.
    fn both(size: (u32, u32), patch: &Patch) -> (Show, [Engine; 2]) {
        let Gpu { device, queue, .. } = Gpu::open();
        let clip = Clip { patch: Some(patch.clone()), ..Clip::new("Patch") };
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Patch", 1) };
        let show = Show { width: size.0, height: size.1, layers: vec![layer], ..Show::new() };
        let engines = [true, false].map(|split| {
            let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
            engine.split_patches = split;
            engine
        });
        (show, engines)
    }

    /// On the output a chain effect node draws as its chain and a heavy generator node at its heavy size, as on a
    /// clip, so a patch of them draws the clip's picture. Rings into each chain effect, and Clouds alone (a pass of
    /// its own only when something samples it, so through Bloom, at 0 Amount and both ways).
    #[test]
    fn a_patch_s_chain_effects_and_heavy_generators_draw_as_on_a_clip() {
        let Gpu { device, queue, .. } = Gpu::open();
        let signals = Signals { beat: 1.3, seconds: 1.7, ..Signals::default() };
        let picture = |clip: Clip| {
            let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
            let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("A", 1) };
            let show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
            engine.render(&show, 1.7, &signals);
            engine.render(&show, 1.7, &signals);
            engine.read_preview()
        };
        let mean_off = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / a.len() as f32;
        let names = EFFECTS.iter().enumerate().filter(|(effect, _)| crate::draw::is_chain(*effect)).map(|(_, def)| def.name);
        for name in names {
            let on_clip = picture(Clip { effects: vec![Effect::new(name).unwrap()], ..Clip::new("Rings") });
            let in_patch = picture(Clip { patch: Some(chain(&["Rings", name])), ..Clip::new("Patch") });
            // the same passes on the same pictures: exact on the M3, a hair of room for other GPUs
            let mean = mean_off(&on_clip, &in_patch);
            assert!(mean < 0.05, "{name}: mean {mean} off the clip's chain");
            assert!(in_patch.iter().any(|value| *value > 16), "{name} drew a picture");
        }
        let mut clouds = Clip { effects: vec![Effect::new("Bloom").unwrap()], ..Clip::new("Clouds") };
        clouds.effects[0].params[0].value = 0.0;
        let on_clip = picture(clouds);
        let mut patch = chain(&["Clouds", "Bloom"]);
        patch.nodes.iter_mut().find(|node| node.kind == "Bloom").unwrap().ports[0].param.value = 0.0;
        let in_patch = picture(Clip { patch: Some(patch), ..Clip::new("Patch") });
        // drawn at full size it would be sharper than the clip's
        let mean = mean_off(&on_clip, &in_patch);
        assert!(mean < 0.05, "Clouds: mean {mean} off the clip's");
        // lowered to half over budget: the chain reads and writes the passes at that size, and Clouds, already at
        // its heavy half there, is left to its shader
        let patch = chain(&["Clouds", "Neon"]);
        let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
        engine.budget_ms = Some(1000.0);
        engine.lowering.layers = vec![(0, 0.5)];
        let layer = Layer { clips: vec![Some(Clip { patch: Some(patch), ..Clip::new("Patch") })], playing: Some(0), ..Layer::new("A", 1) };
        let show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
        engine.render(&show, 1.7, &signals);
        engine.render(&show, 1.7, &signals);
        assert!(engine.patch_targets.contains_key(&(160, 90)), "passes at half size");
        assert!(engine.read_preview().iter().any(|value| *value > 16), "a lowered patch drew a picture");
    }

    /// The nodes a sampling node reads, and one read through two wires, get passes; a chain of
    /// point-wise nodes none. Drawn in passes, the patch looks as it did as one shader: within a
    /// step where a pass is read at its own pixels; close where it is sampled between them (filtered
    /// there, where the function was exact). A read outside the picture (Kaleido's corners) gets the
    /// pass's edge, where the function went on; and Oil paint turns line art's small differences into
    /// other brush strokes. Both as the same chain of clip effects has always drawn.
    #[test]
    fn a_patch_in_passes_draws_as_it_did_in_one_shader() {
        let point_wise = chain(&["Plasma", "Hue", "Invert"]);
        assert!(point_wise.passes().is_empty());
        let heavy = chain(&["Chladni", "Tunnel wrap", "Oil paint", "RGB split"]);
        assert_eq!(heavy.passes(), [2, 3, 4], "Chladni, Tunnel wrap and Oil paint each feed a node that samples");
        let mut fan = chain(&["Plasma", "Mix"]);
        fan.connect(2, 3, 1);
        assert_eq!(fan.passes(), [2], "Plasma, read through both of Mix's inputs");
        // (patch, most mean steps off, share of values more than 8 steps off)
        let cases = [(fan, 0.05, 0.0), (chain(&["Plasma", "Kaleido", "RGB split"]), 1.0, 0.03), (heavy, 3.0, 0.1)];
        for (patch, most_mean, most_far) in cases {
            let (show, [mut split, mut whole]) = both((320, 180), &patch);
            let signals = Signals { beat: 1.3, ..Signals::default() };
            let picture = |engine: &mut Engine| {
                engine.render(&show, 1.7, &signals);
                engine.render(&show, 1.7, &signals);
                engine.read_preview()
            };
            let (a, b) = (picture(&mut split), picture(&mut whole));
            assert_eq!(split.patch_split.len(), 1, "drawn in passes");
            assert!(whole.patch_split.is_empty());
            // a pass read at another place is filtered between its pixels, where the function was exact
            let off: Vec<u8> = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).collect();
            let mean = off.iter().map(|d| *d as f32).sum::<f32>() / off.len() as f32;
            let far = off.iter().filter(|d| **d > 8).count() as f32 / off.len() as f32;
            assert!(mean <= most_mean && far <= most_far, "{:?}: mean {mean} off, {far} more than 8", patch.passes());
            assert!(b.iter().any(|value| *value > 16), "drew a picture");
        }
        // on a layer drawn smaller over budget its passes are at that size too
        let (show, [mut split, mut whole]) = both((320, 180), &chain(&["Plasma", "Kaleido", "RGB split"]));
        let pictures = [&mut split, &mut whole].map(|engine| {
            engine.budget_ms = Some(1000.0);
            engine.lowering.layers = vec![(0, 0.5)];
            engine.render(&show, 1.7, &Signals::default());
            engine.render(&show, 1.7, &Signals::default());
            engine.read_preview()
        });
        assert!(split.patch_targets.contains_key(&(160, 90)), "passes at half size");
        let mean = pictures[0].iter().zip(&pictures[1]).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / pictures[0].len() as f32;
        assert!(mean < 1.5, "lowered: mean {mean} off");
    }

    /// A memory effect in a patch keeps frames on the output (P1, 2026-11-22): Feedback's echoes build up over
    /// frames at a still clock, where as one shader (and before, everywhere) it read only now.
    #[test]
    fn feedback_in_a_patch_builds_up_over_frames() {
        let patch = chain(&["Plasma", "Feedback"]);
        let (show, [mut split, mut whole]) = both((320, 180), &patch);
        let signals = Signals { beat: 1.3, ..Signals::default() };
        let frames = |engine: &mut Engine| {
            (0..8)
                .map(|_| {
                    engine.render(&show, 1.7, &signals);
                    engine.read_preview()
                })
                .collect::<Vec<_>>()
        };
        let (kept, now) = (frames(&mut split), frames(&mut whole));
        assert_eq!(split.patch_memory.values().next().map(|kept| kept.len()), Some(1), "Feedback keeps frames");
        assert_eq!(split.frames.len(), 1, "one ring, for the node");
        assert!(kept[0] != kept[7], "echoes build up");
        assert!(now[1] == now[7], "as one shader it reads only now");
        let light = |pixels: &[u8]| pixels.iter().map(|value| *value as f32).sum::<f32>();
        assert!(light(&kept[7]) > light(&kept[1]), "Feedback only brightens");
    }

    /// A Last frame node outside a loop shows exactly what its input drew the frame before (Fade 0), black at first.
    #[test]
    fn a_last_frame_node_is_one_frame_late() {
        let mut patch = chain(&["Plasma", crate::LAST_FRAME_NODE]);
        patch.nodes[2].ports[0].param.value = 0.0;
        let (late, [mut engine, _]) = both((320, 180), &patch);
        let (live, [mut now, _]) = both((320, 180), &chain(&["Plasma"]));
        let mut before = None;
        for frame in 0..4 {
            let seconds = 1.0 + frame as f32 * 0.2;
            let signals = Signals { beat: seconds * 2.0, seconds, ..Signals::default() };
            engine.render(&late, seconds, &signals);
            let shown = engine.read_preview();
            now.render(&live, seconds, &signals);
            let drawn = now.read_preview();
            match before.replace(drawn.clone()) {
                Some(before) => {
                    let most = |a: &[u8]| a.iter().zip(&shown).map(|(a, b)| a.abs_diff(*b)).max();
                    assert!(most(&before) <= Some(1), "frame {frame}: {:?} off the frame before", most(&before));
                    assert!(most(&drawn) > Some(8), "the Plasma moves");
                }
                None => assert!(shown.chunks(4).all(|pixel| pixel[..3] == [0, 0, 0]), "nothing kept yet"),
            }
        }
    }

    /// Wires in a loop through a Last frame node: each frame changes the last one, also where only the loop reads a
    /// node, an Add in it stays a picture, and Fade takes it to black. As one shader (and in pictures) it is open.
    #[test]
    fn a_loop_through_a_last_frame_node_builds_up_and_fades() {
        // Plasma 2 and the loop into a blend 3, out; only the loop reads the Transform 4 that shrinks it
        let looped = |blend: &str, fade: f32| {
            let mut patch = chain(&["Plasma", blend]);
            let shrink = patch.add("Transform", [0.0; 2]);
            let last = patch.add(crate::LAST_FRAME_NODE, [0.0; 2]);
            patch.nodes[3].ports[0].param.value = 0.4;
            patch.nodes[4].ports[0].param.value = fade;
            patch.connect(3, shrink, 0);
            patch.connect(shrink, last, 0);
            patch.connect(last, 3, 1);
            assert_eq!(crate::patch_problems(&patch), Vec::new());
            patch
        };
        let at = |seconds: f32| Signals { beat: 1.3, seconds, ..Signals::default() };
        let light = |pixels: &[u8]| pixels.iter().map(|value| *value as f32).sum::<f32>();
        let (show, [mut split, mut whole]) = both((320, 180), &looped("Lighten", 0.0));
        let frames = |engine: &mut Engine| -> Vec<Vec<u8>> {
            (0..8)
                .map(|_| {
                    engine.render(&show, 1.7, &at(1.7));
                    engine.read_preview()
                })
                .collect()
        };
        let (kept, open) = (frames(&mut split), frames(&mut whole));
        assert_eq!(split.frames.len(), 1, "one frame kept, for the node");
        assert!(light(&kept[1]) > light(&kept[0]) && light(&kept[7]) > light(&kept[1]), "the loop builds up");
        assert!(open[0] == open[7] && open[0] == kept[0], "without frames the loop is open");

        // an Add whose source goes black after a while: whatever it added up is gone soon after
        let (mut show, [mut engine, _]) = both((320, 180), &looped("Add", 0.5));
        for frame in 0..60 {
            engine.render(&show, 1.7 + frame as f32 / 60.0, &at(1.7));
        }
        assert!(light(&engine.read_preview()) > light(&open[0]), "added up");
        let patch = show.layers[0].clips[0].as_mut().and_then(|clip| clip.patch.as_mut()).expect("the patch");
        patch.disconnect(3, 0);
        for frame in 60..180 {
            engine.render(&show, 1.7 + frame as f32 / 60.0, &at(1.7));
        }
        let rest = engine.read_preview();
        assert!(rest.chunks(4).all(|pixel| pixel[..3] == [0, 0, 0]), "Fade takes the loop to black");
    }

    /// An edit of the graph keeps a memory node's frames: while the new graph's passes build in the background
    /// the slot plays its last graph drawn in passes, so its frames are moved on every render and not swept.
    #[test]
    fn an_edit_keeps_a_memory_node_s_frames_while_its_passes_build() {
        let Gpu { device, queue, .. } = Gpu::open();
        let mut engine = Engine::with_pipelines(device.clone(), queue, 64, 36, Pipelines::in_background(&device));
        let show_of = |patch: &Patch| {
            let clip = Clip { patch: Some(patch.clone()), ..Clip::new("Patch") };
            Show {
                width: 64,
                height: 36,
                layers: vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("P", 1) }],
                ..Show::new()
            }
        };
        let kept = |engine: &Engine| engine.frames.values().map(|frames| frames.kept).max();
        let until = |engine: &mut Engine, show: &Show, done: &dyn Fn(&Engine) -> bool, each: &dyn Fn(&Engine)| {
            let start = std::time::Instant::now();
            while !done(engine) {
                engine.render(show, 1.0, &Signals::default());
                each(engine);
                assert!(start.elapsed().as_secs() < 20, "never done");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        let mut patch = chain(&["Plasma", "Feedback"]);
        let first = show_of(&patch);
        until(&mut engine, &first, &|engine| kept(engine).is_some(), &|_| {});
        let graph = patch.shape_hash();
        patch.add("Rings", [0.0; 2]); // wired nowhere: a new graph, the same picture
        let edited = show_of(&patch);
        let new = patch.shape_hash();
        assert_ne!(graph, new);
        until(&mut engine, &edited, &|engine| engine.patch_split.contains_key(&new), &|engine| {
            assert_eq!(engine.frames.len(), 1, "the ring went while the edit built");
        });
        engine.render(&edited, 1.0, &Signals::default());
        assert!(kept(&engine) == Some(1) && engine.patch_drawn.values().any(|drawn| *drawn == new), "the edit plays, its ring kept");
    }

    /// A node keeping its past inputs reads them as the same effect does on a clip, on a moving clock.
    #[test]
    fn rgb_delay_in_a_patch_matches_rgb_delay_on_a_clip() {
        let (patch_show, [mut engine, mut inert]) = both((320, 180), &chain(&["Plasma", "RGB delay"]));
        let clip = Clip { effects: vec![Effect::new("RGB delay").unwrap()], ..Clip::new("Plasma") };
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Clip", 1) };
        let clip_show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
        let Gpu { device, queue, .. } = Gpu::open();
        let mut on_clip = Engine::new(device, queue, 320, 180);
        let mut last = [Vec::new(), Vec::new(), Vec::new()];
        for frame in 0..20 {
            let seconds = 1.0 + frame as f32 / 30.0;
            let signals = Signals { beat: seconds * 2.0, seconds, ..Signals::default() };
            let engines = [(&mut engine, &patch_show), (&mut on_clip, &clip_show), (&mut inert, &patch_show)];
            for (at, (engine, show)) in engines.into_iter().enumerate() {
                engine.render(show, seconds, &signals);
                last[at] = engine.read_preview();
            }
        }
        let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / a.len() as f32;
        let (clip, now) = (apart(&last[0], &last[1]), apart(&last[0], &last[2]));
        assert!(clip < 1.0, "patch against clip: mean {clip} off");
        // as one shader the node reads only now: what the delay adds is far more than the patch and clip differ
        assert!(now > 4.0 * clip.max(0.25), "the delay showed nothing: {now} off what reads only now");
    }

    /// A memory node reading a Texture node (which takes no pass, being a layer of the media already) keeps its
    /// ring of past inputs, copied from that layer.
    #[test]
    fn a_memory_node_after_a_texture_keeps_frames() {
        let mut patch = chain(&[crate::TEXTURE_NODE, "RGB delay"]);
        assert!(patch.passes().iter().all(|id| *id != 2), "the Texture node takes no pass");
        let kept = patch.remembering(&patch.passes());
        assert_eq!(kept.iter().map(|kept| (kept.from, kept.after)).collect::<Vec<_>>(), [(patch::Drawn::Media(0), None)]);
        patch.nodes[1].path = Some("/nowhere/at/all.png".into());
        let (show, [mut engine, _]) = both((64, 36), &patch);
        for _ in 0..3 {
            engine.render(&show, 1.7, &Signals::default());
        }
        assert_eq!(engine.frames.len(), 1, "the ring");
        assert!(engine.frames.values().all(|frames| frames.kept > 1), "moved on each render");
    }

    /// At most `MOST_PAST_RINGS` nodes of a patch keep their past inputs; a third reads only now and is said.
    #[test]
    fn a_third_past_ring_in_one_patch_stays_inert() {
        let patch = chain(&["Plasma", "Time clone", "Time clone", "Time clone"]);
        let remembered: Vec<u32> = patch.remembering(&patch.passes()).iter().map(|kept| kept.node).collect();
        assert_eq!(remembered, [3, 4]);
        assert_eq!(patch.forgetful(), [5]);
        let (show, [mut engine, _]) = both((320, 180), &patch);
        for _ in 0..3 {
            engine.render(&show, 1.7, &Signals::default());
        }
        assert_eq!(engine.frames.len(), 2, "two rings");
        // a node keeping only its last output is not counted
        assert!(chain(&["Plasma", "Time clone", "Time clone", "Feedback"]).forgetful().is_empty());
    }

    /// In passes a chain of Spin blurs costs about one more pass per blur; as one shader each blur
    /// ran everything before it 24 times a pixel. (A chain of RGB splits was no test: each of its reads
    /// keeps one channel, and the compiler already cut the calls to three paths.)
    #[test]
    fn a_patch_in_passes_costs_by_its_nodes_not_by_their_reads() {
        let gpu_ms = |blurs: usize, split: bool| {
            let kinds: Vec<&str> = std::iter::once("Plasma").chain(std::iter::repeat_n("Spin blur", blurs)).collect();
            let (show, [mut in_passes, mut whole]) = both((640, 360), &chain(&kinds));
            let engine = if split { &mut in_passes } else { &mut whole };
            if !engine.time_passes() {
                return None;
            }
            let mut times: Vec<f32> = (0..40)
                .map(|_| {
                    engine.render(&show, 1.0, &Signals::default());
                    engine.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
                    engine.gpu_time()
                })
                .skip(10)
                .collect();
            times.sort_by(f32::total_cmp);
            Some(times[times.len() / 2])
        };
        let (Some(one), Some(three)) = (gpu_ms(1, true), gpu_ms(3, true)) else { return };
        let whole = gpu_ms(3, false).expect("timed above");
        assert!(three < one * 5.0, "in passes: 1 blur {one} ms, 3 blurs {three} ms");
        assert!(three * 10.0 < whole, "3 blurs: {three} ms in passes, {whole} ms as one shader");
    }
}
