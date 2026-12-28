//! One frame of the show: encoding every layer, group and part into the composition, compositing with
//! blends, and copying the result out to previews and readback.

use super::*;

/// How a finished layer lands on the composition: fixed-function blending,
/// premultiplied by opacity in the composite shader.
pub(crate) fn blend_state(blend: Blend) -> wgpu::BlendState {
    use wgpu::{BlendFactor as F, BlendOperation as Op};
    let (src_factor, dst_factor, operation) = match blend.as_layer() {
        Blend::Normal | Blend::Cut | Blend::Fade => (F::One, F::OneMinusSrcAlpha, Op::Add),
        Blend::Add => (F::One, F::Zero, Op::Add),
        Blend::Screen => (F::OneMinusDst, F::One, Op::Add),
        Blend::Multiply => (F::Dst, F::Zero, Op::Add),
        Blend::Lighten | Blend::Merge => (F::One, F::One, Op::Max),
        // its source is faded towards white (mode 1), so at opacity 0 it is min(below, white): the picture under it
        Blend::Darken => (F::One, F::One, Op::Min),
        Blend::Subtract => (F::One, F::Zero, Op::Add),
        Blend::LumaKey => (F::One, F::OneMinusSrcAlpha, Op::Add),
        Blend::Mask => (F::Dst, F::Zero, Op::Add),
        // drawn by BELOW_FRAGMENT or TRANSITION_FRAGMENT without blending (Add and Subtract too, above)
        Blend::Overlay | Blend::Difference | Blend::Displace => (F::One, F::Zero, Op::Add),
        Blend::Zoom | Blend::Luma | Blend::Dissolve | Blend::Melt | Blend::Liquid | Blend::Morph => (F::One, F::Zero, Op::Add),
    };
    let component = wgpu::BlendComponent { src_factor, dst_factor, operation };
    wgpu::BlendState { color: component, alpha: component }
}

impl Engine {
    /// Draw the show's playing clips into the composition, bottom layer first.
    /// `time` drives the generators; `signals` drive the modulators.
    pub fn render(&mut self, show: &Show, time: f32, signals: &Signals) {
        self.render_with_parts(show, time, signals, &[])
    }

    /// `render`, and draw `parts` too, each into a texture of its own (`part`) in the same pass.
    /// Parts not asked for again are dropped.
    pub fn render_with_parts(&mut self, show: &Show, time: f32, signals: &Signals, parts: &[Part]) {
        self.encode(show, time, signals, parts);
        self.submit();
    }

    /// `render_with_parts` without sending it: the passes wait until `take_encoder` hands them
    /// out and `submit_encoder` sends them with whatever the caller added (the render loop's
    /// screens), so an output frame is one submission instead of one per screen more.
    pub fn encode_with_parts(&mut self, show: &Show, time: f32, signals: &Signals, parts: &[Part]) {
        self.encode(show, time, signals, parts);
    }

    /// The encoder holding the passes not sent yet (an empty one when there are none), their
    /// values written, for passes of the caller's after them. Send it with `submit_encoder`.
    pub fn take_encoder(&mut self) -> wgpu::CommandEncoder {
        if !self.uniform_bytes.is_empty() {
            self.queue.write_buffer(&self.uniform.0, 0, &self.uniform_bytes);
            self.uniform_bytes.clear();
        }
        self.three.write(&self.queue);
        self.pending.take().unwrap_or_else(|| self.device.create_command_encoder(&Default::default()))
    }

    /// Send an encoder from `take_encoder`, with this engine's timings.
    pub fn submit_encoder(&mut self, mut encoder: wgpu::CommandEncoder) {
        if let Some(timing) = &mut self.timing {
            timing.end_frame(&mut encoder);
        }
        // the reads encoded into it (timings, traces, the caller's) are mapped by the submit itself (`completion`)
        crate::submit(&self.queue, [encoder.finish()]);
        self.plugins_submitted();
    }

    /// Once this engine holds many patch pipelines (`pipelines::PATCHES_KEPT`: every edit to a patch's
    /// graph or shader code leaves one behind), let go of all but each slot's last good one.
    pub(crate) fn drop_old_patches(&mut self) {
        if self.pipelines.count(|key| matches!(key, Key::Patch(_))) > pipelines::PATCHES_KEPT {
            let last_good = &self.patch_last_good;
            let good = |graph: u64| last_good.values().any(|(good, _)| *good == graph);
            self.pipelines.drop_patches(good);
            self.patch_split.retain(|graph, _| good(*graph));
            self.patch_memory.retain(|graph, _| good(*graph));
            self.patch_ways.retain(|graph, _| good(*graph));
            self.patch_media.retain(|graph, _| good(*graph));
            self.patch_whole.clear();
        }
    }

    /// Send the passes encoded and not yet submitted, with all their values in one write.
    pub(crate) fn submit(&mut self) {
        if self.pending.is_some() {
            let encoder = self.take_encoder();
            self.submit_encoder(encoder);
        }
    }

    /// Once the text cache is big, drop the texts not drawn since the last time: a Countdown makes a
    /// new one each second, and emptying it all re-rasterized every big static text in one frame.
    /// Only ever between renders: a render's earlier steps name their text by key, and a cache
    /// emptied under them killed the render thread.
    pub(crate) fn drop_old_texts(&mut self) {
        self.texts.sweep_over(32);
    }

    /// Encode one render's passes into `pending`.
    pub(crate) fn encode(&mut self, show: &Show, time: f32, signals: &Signals, parts: &[Part]) {
        self.drop_old_texts();
        if (show.width, show.height) != self.size && show.width > 0 && show.height > 0 {
            // a loaded show may have another composition size
            self.size = (show.width, show.height);
            (self.comp, self.comp_bind) = self.bound_target();
            self.group = self.bound_target();
            self.fade = self.bound_target();
            self.scratch = [self.bound_target(), self.bound_target()];
            self.reduced.clear();
            self.patch_targets.clear();
            self.bloom = None;
            self.blur = None;
            self.star = None;
            self.neon = None;
            self.parts.clear();
            self.frames.clear();
            self.three.resized();
        }
        self.parts.retain(|part, _| parts.contains(part));
        for part in parts {
            if !self.parts.contains_key(part) {
                let made = self.bound_target();
                self.parts.insert(*part, made);
            }
        }
        // first decide the passes and their values, then record them: building pipelines needs `&mut self`
        let plan = self.plan(show, time, signals);
        let base = self.stage_uniforms();
        // copies within the frame, and into the 8-bit frames motion effects keep
        for format in [WORK_FORMAT, PREVIEW_FORMAT] {
            self.blit_pipelines.entry(format).or_insert_with(|| pipeline(&self.device, &self.blit_layout, &self.blit_shader, format, None));
        }
        if self.pending.is_none()
            && let Some(timing) = &mut self.timing
        {
            timing.begin_frame();
        }
        // taken until the end of this function: the steps below need `&mut self` and get the encoder as
        // an argument. Nothing in between may `submit` (`stage_uniforms` does, so it runs above).
        let mut encoder = self.pending.take().unwrap_or_else(|| self.device.create_command_encoder(&labelled("frame")));
        self.encode_sims(&mut encoder, base, &plan.sims);
        self.encode_objects(&mut encoder);
        let [r, g, b] = show.background.at(signals).map(f64::from);
        self.record(&mut encoder, &plan, base, wgpu::Color { r, g, b, a: 1.0 });
        self.pending = Some(encoder);
    }

    /// Add a pass to the frame, or batch of pictures, being decided: for the layer set in
    /// `drawing_for`, drawn with `values` (which start from `frame`).
    pub(crate) fn step(&mut self, step: Step, values: Values) {
        self.steps.push((step, self.drawing_for));
        self.values.push(values);
    }

    /// One frame of `show` as its passes (`plan.rs`), their values in `values`, for `record`. Deciding
    /// moves the show on by a frame (frames kept, simulations, glides, turns, video players), so it is
    /// once a frame; the parts drawn are the ones `encode` made textures for.
    pub(crate) fn plan(&mut self, show: &Show, time: f32, signals: &Signals) -> Plan {
        self.set_objects(&show.objects);
        self.poll_plugins();
        let parts: Vec<Part> = self.parts.keys().copied().collect();
        self.drop_old_patches();
        self.report_to_lowering(show.layers.len());
        let aspect = self.size.0 as f32 / self.size.1 as f32;
        self.steps.clear();
        self.values.clear();
        self.drawing_for = None;
        self.frame = Values::of_frame(time, signals, aspect);
        // a pass with no numbers of its own: a copy, a clear
        let plain = self.frame;
        for part in &parts {
            self.step(Step::Clear(Base::Part(*part)), plain);
        }
        let mut playing_videos = Vec::new();
        let soloing = show.layers.iter().any(|layer| layer.solo) || show.groups.iter().any(|group| group.solo);
        // the group whose layers are being drawn into the group texture, and whether one of them drew:
        // a group none of whose layers drew is not blended at all, so it never covers what is below
        // with black (bypassed or stopped layers, or a layer shown alone in a part)
        let mut open: Option<usize> = None;
        let mut open_drew = false;
        // the parts that got a picture, which alone go through their group's effects at the end
        let mut drawn_parts: Vec<Part> = Vec::new();
        for (index, layer) in show.layers.iter().enumerate() {
            self.drawing_for = None;
            let group = layer.group.filter(|g| *g < show.groups.len());
            if group != open {
                if let Some(closing) = open
                    && open_drew
                {
                    self.close_group(show, closing, signals, Base::Group, Base::Comp);
                }
                open = group.filter(|g| !show.groups[*g].bypass);
                open_drew = false;
                if open.is_some() {
                    self.step(Step::Clear(Base::Group), plain);
                }
            }
            self.drawing_for = Some(index);
            let group_shown = group.is_none_or(|g| !show.groups[g].bypass);
            let group_solo = group.is_some_and(|g| show.groups[g].solo);
            let in_mix = group_shown && (layer.shown(soloing) || (group_solo && !layer.bypass));
            // a part takes its layers whatever is soloed, but not a bypassed one
            let layer_parts: Vec<Part> = if group_shown && !layer.bypass {
                [Some(Part::Layer(index)), group.map(Part::Group)].into_iter().flatten().filter(|part| parts.contains(part)).collect()
            } else {
                Vec::new()
            };
            if !in_mix && layer_parts.is_empty() {
                continue;
            }
            // an invisible layer is not drawn at all: every blend leaves what is below as it was at opacity 0,
            // and its parts take the same opacity. Like a bypassed layer it lets go of its video, frames and state.
            let mut opacity = layer.opacity.at(signals) * show.crossfader.weight(layer.side);
            if opacity <= 0.0 {
                continue;
            }
            let base = if open.is_some() { Base::Group } else { Base::Comp };
            // while a transition runs the clip going out is drawn first and kept, then the one coming in
            let fade = layer.fade.as_ref().filter(|fade| !fade.transition.cuts());
            let progress = fade.map_or(1.0, |fade| fade.progress(signals));
            // the transitions this one interrupted, still running: the picture going out is their mix
            let chain = fade.map(|fade| fade.chain(signals)).unwrap_or_default();
            // a Morph between two clips that differ only in values is one clip on its way: one picture, nothing to mix
            let morphed = fade
                .filter(|fade| fade.transition.kind == TransitionKind::Morph && chain.len() == 1)
                .and_then(|fade| morph(fade.from.as_ref()?, layer.live()?, progress));
            // a 3D Jam pick that glides (decided when it began): one picture, its object on its way; at
            // the end the show's own object, exactly
            let glided = fade.filter(|fade| fade.glides && progress < 1.0).and_then(|fade| {
                let id = layer.live()?.object?;
                let old = fade.objects.iter().find(|old| old.id == id)?;
                crate::morph_object(old, show.object(id)?, progress)
            });
            let outgoing = fade.and_then(|fade| fade.from.as_ref()).filter(|_| morphed.is_none() && glided.is_none());
            let incoming = morphed.as_ref().or(layer.live());
            // deepest first: each clip going out is mixed over what came before it by the transition into it
            let mut drew_out = false;
            if outgoing.is_some() {
                for (depth, going) in chain.iter().enumerate().rev() {
                    let Some(clip) = going.from.as_ref() else { continue };
                    if drew_out {
                        self.step(Step::Keep, plain);
                    }
                    // a 3D source going out as it was when the change began
                    self.three.stand_in = going.objects.iter().find(|object| Some(object.id) == clip.object).cloned();
                    let drew = self.clip_steps(clip, (index, FADING - depth), going.clock, base, true, signals, &mut playing_videos);
                    self.three.stand_in = None;
                    if drew && drew_out {
                        let into = going.under.as_deref().expect("a deeper one drew");
                        let kind = into.transition.kind.shader_mode();
                        self.step(Step::Transition, plain.transition(into.progress(signals), kind));
                    }
                    drew_out |= drew;
                }
            }
            if drew_out && incoming.is_some() {
                self.step(Step::Keep, plain);
            }
            // a clip held from another deck keeps its last good patch apart from the slot's own
            let column = layer.playing.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some)).unwrap_or(HELD);
            self.three.stand_in = glided.clone();
            let drew_in =
                incoming.is_some_and(|clip| self.clip_steps(clip, (index, column), layer.clock, base, true, signals, &mut playing_videos));
            self.three.stand_in = None;
            // to or from nothing the layer fades by opacity whatever the kind: there is no picture to wipe or slide against
            match (drew_out, drew_in) {
                (false, false) => continue,
                (true, true) => {
                    let kind = fade.map_or(0, |fade| fade.transition.kind.shader_mode());
                    self.step(Step::Transition, plain.transition(progress, kind));
                }
                (false, true) if morphed.is_none() && glided.is_none() => opacity *= progress,
                (false, true) => {}
                (true, false) => opacity *= 1.0 - progress,
            }
            for (place, effect) in layer.effects.iter().enumerate().filter(|(_, effect)| effect.enabled) {
                self.effect_step(effect, Some((Chain::Layer(index), place)), signals);
            }
            let shown = if drew_in { incoming } else { outgoing };
            let blend = if shown.is_some_and(|clip| clip.fx) { Blend::Normal } else { layer.blend };
            if in_mix {
                self.composite_step(blend, base, opacity);
                open_drew |= open.is_some();
            }
            // the same picture onto each part it belongs to; compositing reads only the layer's
            // scratch texture (a blend reading below draws into the other one), so it is still there
            for part in layer_parts {
                self.composite_step(blend, Base::Part(part), opacity);
                if !drawn_parts.contains(&part) {
                    drawn_parts.push(part);
                }
            }
        }
        self.drawing_for = None;
        if let Some(closing) = open
            && open_drew
        {
            self.close_group(show, closing, signals, Base::Group, Base::Comp);
        }
        // a part in a group (a layer of it, or the group itself) goes through the group as the composition's layers do
        for part in drawn_parts {
            let group = match part {
                Part::Layer(index) => show.layers[index].group,
                Part::Group(group) => Some(group),
            };
            if let Some(group) = group.filter(|g| *g < show.groups.len()) {
                self.close_group(show, group, signals, Base::Part(part), Base::Part(part));
            }
        }
        // the composition's own effects, over everything
        if !self.master_off && show.effects.iter().any(|effect| effect.enabled) {
            self.step(Step::Grab(Base::Comp), plain);
            for (place, effect) in show.effects.iter().enumerate().filter(|(_, effect)| effect.enabled) {
                self.effect_step(effect, Some((Chain::Comp, place)), signals);
            }
            // else the picture as it was shows round the moved one
            let moves = |effect: &Effect| effect.enabled && EFFECTS.iter().any(|def| def.name == effect.kind && def.moves());
            if show.effects.iter().any(moves) {
                self.step(Step::Clear(Base::Comp), plain);
            }
            self.composite_step(Blend::Normal, Base::Comp, 1.0);
        }
        self.videos.retain(|key, _| playing_videos.contains(key));
        self.stills.sweep();
        self.devices.sweep();
        self.turns.sweep();
        self.frames.sweep();
        self.sweep_plugins();
        // the strobe flashes or darkens whole frames by the beat here, so it is over the screens, every
        // part and the lights (which sample the composition) alike; Blackout wins over a flash
        let strobe = show.master.strobe_shows(signals.beat, signals.bpm);
        let dark = show.master.blackout || strobe == StrobeShows::Dark;
        let master = if dark { 0.0 } else { show.master.opacity.clamp(0.0, 1.0) };
        if strobe == StrobeShows::Flash && !show.master.blackout {
            let [r, g, b] = show.master.strobe_colour.at(signals);
            let flash = plain.p([r, g, b, 0.0]);
            self.step(Step::Flash(Base::Comp), flash);
            for part in &parts {
                self.step(Step::Flash(Base::Part(*part)), flash);
            }
        } else if master < 1.0 {
            self.step(Step::Dim(Base::Comp), plain.opacity(master));
            for part in &parts {
                self.step(Step::Dim(Base::Part(*part)), plain.opacity(master));
            }
        }
        let mut steps = std::mem::take(&mut self.steps);
        self.fuse(&mut steps);
        let split = |graph: u64| self.patch_split.get(&graph).copied();
        let passes = lay_out(&steps, self.size, |step, layer| self.step_scale(step, layer), split);
        Plan { steps, passes, sims: self.take_sim_queue() }
    }

    /// Record the passes of `plan`, whose values start at pass `base` of the uniform buffer.
    fn record(&mut self, encoder: &mut wgpu::CommandEncoder, plan: &Plan, base: usize, background: wgpu::Color) {
        // the textures the plan names that are made on first use
        for pass in &plan.passes {
            if let Place::Reduced(size, _) = pass.into
                && !self.reduced.contains_key(&size)
            {
                let made = [self.bound_target_of(size), self.bound_target_of(size)];
                self.reduced.insert(size, made);
            }
            // a patch's group 3 comes from its size's targets in passes or not, since they hold its media too
            if pass.what == What::Step
                && let Step::Patch(graph, ..) = &plan.steps[pass.step].0
            {
                let count = self.patch_split.get(graph).copied().unwrap_or(0);
                self.patch_targets_for(pass.size, count, 0);
            }
            // drawn into, or copied from into a node's frames
            for place in [Some(pass.into), pass.from] {
                if let Some(Place::PatchMedia(size, layer)) = place {
                    self.patch_targets_for(size, 0, layer + 1);
                }
            }
        }
        // where each 3D object is, for its Post rows that work about its centre, before any of them reads it
        for (object, readers) in centre::centred(plan.steps.iter().map(|(step, _)| step), &self.values) {
            let Step::Object(index) = plan.steps[object].0 else { unreachable!("`centred` names source steps of objects") };
            let readers: Vec<usize> = readers.iter().map(|reader| base + reader).collect();
            self.encode_centre(encoder, index, base + object, &readers);
        }
        for pass in &plan.passes {
            let offset = [((base + pass.step) as u64 * self.uniform_stride) as u32];
            let label = || match pass.what {
                What::Background => "Background".into(),
                What::ScaleUp => "Scale up".into(),
                What::PatchPass(index) => format!("Patch pass {}", index + 1),
                What::PatchRemember(_) => "Patch frames".into(),
                What::Step => plan.steps[pass.step].0.label(),
            };
            let slot = self.timing.as_mut().and_then(|timing| timing.pass_tagged(label, pass.layer));
            let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
            let step = match pass.what {
                What::Background => {
                    drop(begin_with(encoder, &self.comp, Some(background), writes));
                    continue;
                }
                What::ScaleUp => {
                    let from = pass.from.expect("a scale up reads the smaller layer");
                    let mut drawing = begin_over(encoder, self.view_at(pass.into), writes);
                    drawing.set_pipeline(&self.three.keep);
                    drawing.set_bind_group(0, self.bind_at(from), &[]);
                    drawing.draw(0..3, 0..1);
                    continue;
                }
                // a patch drawn in passes: each of its pass nodes into a texture first, at the patch's size
                What::PatchPass(index) => {
                    let Step::Patch(graph, remembers, camera) = &plan.steps[pass.step].0 else {
                        unreachable!("lay_out makes these for a patch")
                    };
                    // a node keeping frames reads its ring: a group 3 of its own, made each frame, since the ring is
                    // the slot's and the pass textures are remade when a patch with more passes comes
                    let own = remembers.iter().find(|remember| remember.pass == index).map(|remember| {
                        let rings = [(index, &self.frames[&remember.key].ring)];
                        self.patch_reads_with(&self.patch_targets[&pass.size], index, &rings)
                    });
                    let mut drawing = begin_over(encoder, self.view_at(pass.into), writes);
                    drawing.set_pipeline(self.pipelines.get(Key::PatchPass(*graph, index)));
                    drawing.set_bind_group(0, &self.uniform.1, &offset);
                    drawing.set_bind_group(1, self.feed_bind(crate::Feed::Camera, camera.as_deref()), &[]);
                    drawing.set_bind_group(3, own.as_ref().unwrap_or(&self.patch_targets[&pass.size].reads[index]), &[]);
                    drawing.draw(0..3, 0..1);
                    continue;
                }
                // a copy into a patch node's frames (`PatchRemember`), as a clip effect's `Step::Remember`
                What::PatchRemember(_) => {
                    let from = pass.from.expect("a copy reads a pass's picture");
                    let mut drawing = begin_over(encoder, self.view_at(pass.into), writes);
                    // a Last frame node's frame has the passes' own format (`make_loop_frame`)
                    let looped = matches!(pass.into, Place::Frames((_, _, effect), _) if effect == patch::LOOP);
                    drawing.set_pipeline(if looped { &self.three.keep } else { &self.three.remember });
                    drawing.set_bind_group(0, self.bind_at(from), &[]);
                    drawing.draw(0..3, 0..1);
                    continue;
                }
                What::Step => &plan.steps[pass.step].0,
            };
            // a source drawn into a patch's media is drawn as itself; `lay_out` chose where (`pass.into`)
            let step = match step {
                Step::IntoMedia(source, _) => source.as_ref(),
                step => step,
            };
            // chains of passes of their own: on the layer, from one scratch texture into the other; in a patch, from
            // the node's input into its pass
            if let Step::Effect(effect, None, _) | Step::IntoPass(_, _, patch::Way::Chain { effect, .. }) = step
                && is_chain(*effect)
            {
                let from = pass.from.expect("a chain reads the picture so far");
                self.encode_chain(encoder, *effect, &offset, (from, pass.into), slot);
                continue;
            }
            // a patch's heavy generator node, drawn smaller with the group 3 of the pass it stands for (`lay_out`)
            if let Step::IntoPass(graph, index, patch::Way::Smaller { .. }) = step {
                let Some(Place::PatchPass(size, _)) = pass.from else { unreachable!("lay_out names the pass it stands for") };
                let mut drawing = begin_over(encoder, self.view_at(pass.into), writes);
                drawing.set_pipeline(self.pipelines.get(Key::PatchPass(*graph, *index)));
                drawing.set_bind_group(0, &self.uniform.1, &offset);
                drawing.set_bind_group(1, &self.camera.2, &[]);
                drawing.set_bind_group(3, &self.patch_targets[&size].reads[*index], &[]);
                drawing.draw(0..3, 0..1);
                continue;
            }
            if let (Step::Effect(effect, Some(key), _), Place::Scratch(into)) = (step, pass.into)
                && trace::is_trace(*effect)
            {
                self.encode_trace(encoder, key, &offset, into, slot);
                continue;
            }
            if let Step::Plugin(key) = step {
                let from = pass.from.expect("a plugin reads the picture so far");
                self.encode_plugin(encoder, key, (from, pass.into), slot);
                continue;
            }
            if let Step::PluginSource(key) = step {
                self.encode_plugin_source(encoder, key, pass.into, slot);
                continue;
            }
            if let Step::Clear(base) = step {
                // a part is opaque black as the composition; a group starts see-through, as it always has
                let colour = if matches!(base, Base::Group) { wgpu::Color::TRANSPARENT } else { wgpu::Color::BLACK };
                drop(begin_with(encoder, self.view_at(pass.into), Some(colour), writes));
                continue;
            }
            let pipeline = match step {
                Step::Generator(generator, _) => self.pipelines.get(Key::Generator(*generator)),
                Step::Video(key) => {
                    let video = self.videos[key].as_ref().expect("a video step is only made for a video with a frame");
                    if video.hap { &self.hap_pipeline } else { &self.video_pipeline }
                }
                Step::Image(_) => &self.image_pipeline,
                Step::Text(_) => &self.text_pipeline,
                Step::Patch(key, ..) => self.patch_pipeline(*key),
                Step::Camera(feed, _) => self.feed_pipeline(*feed),
                Step::Object(_) => &self.three.pipeline,
                Step::Effect(effect, ..) => self.pipelines.get(Key::Effect(*effect)),
                Step::Fused(key, _) => self.pipelines.get(Key::Fused(*key)),
                Step::Remember(..) => &self.three.remember,
                Step::Composite(blend, _) => self.pipelines.composite(*blend),
                Step::Grab(_) => &self.blit_pipelines[&WORK_FORMAT],
                Step::Keep => &self.three.keep,
                Step::Transition => &self.transition_pipeline,
                Step::Dim(_) => &self.dim_pipeline,
                Step::Flash(_) => &self.flash_pipeline,
                Step::Clear(_) => unreachable!("drawn above"),
                Step::IntoMedia(..) => unreachable!("drawn as its source"),
                Step::IntoPass(..) | Step::Plugin(_) | Step::PluginSource(_) => unreachable!("drawn above"),
            };
            // group 1: a source's own picture, or the layer so far
            let source = match step {
                Step::Video(key) => {
                    let video = self.videos[key].as_ref().expect("a video step is only made for a video with a frame");
                    Some(&video.picture.as_ref().expect("a video step is only made for a video with a frame").1)
                }
                Step::Image(path) => {
                    let Some(Still::Ready(bind, _)) = self.stills.get(path) else {
                        unreachable!("an image step is only made for a decoded file")
                    };
                    Some(bind)
                }
                Step::Text(key) => Some(&self.texts[key].bind),
                Step::Object(index) => Some(self.three.picture(*index)),
                // a patch's group 1 is its camera, at any size
                Step::Patch(_, _, camera) => Some(self.feed_bind(crate::Feed::Camera, camera.as_deref())),
                Step::Camera(feed, which) => Some(self.feed_bind(*feed, which.as_deref())),
                Step::Effect(..) | Step::Fused(..) | Step::Transition | Step::Composite(..) => pass.from.map(|from| self.bind_at(from)),
                _ => None,
            };
            // most passes read their values at their offset; a copy reads the picture it copies there instead
            let copied = pass.from.filter(|_| matches!(step, Step::Remember(..) | Step::Grab(_) | Step::Keep));
            let onto_base = matches!(step, Step::Composite(blend, _) if !blend.reads_below()) || matches!(step, Step::Dim(..));
            let target = self.view_at(pass.into);
            // every other pass draws all of its target without blending, so what was there is never loaded
            let mut drawing = if pass.clears {
                begin_with(encoder, target, Some(background), writes)
            } else if onto_base {
                begin_with(encoder, target, None, writes)
            } else {
                begin_over(encoder, target, writes)
            };
            drawing.set_pipeline(pipeline);
            match copied {
                Some(from) => drawing.set_bind_group(0, self.bind_at(from), &[]),
                None => drawing.set_bind_group(0, &self.uniform.1, &offset),
            }
            if let Some(source) = source {
                drawing.set_bind_group(1, source, &[]);
            }
            if let Step::Composite(blend, base) = step
                && blend.reads_below()
            {
                drawing.set_bind_group(2, self.bind_of(*base), &[]);
            }
            if let Step::Patch(graph, ..) = step {
                // the output of a patch: the shader that samples its passes, or the whole patch as one, with its media
                let count = self.patch_split.get(graph).copied().unwrap_or(0);
                let reads = &self.patch_targets[&pass.size].reads[count];
                drawing.set_bind_group(3, reads, &[]);
            }
            // HAP Q Alpha's alpha; the other HAP kinds read none, and get their own texture again
            if let Step::Video(key) = step
                && let Some(video) = self.videos[key].as_ref().filter(|video| video.hap)
                && let Some((_, bind)) = video.alpha.as_ref().or(video.picture.as_ref())
            {
                drawing.set_bind_group(2, bind, &[]);
            }
            if let Step::Transition = step {
                drawing.set_bind_group(2, &self.fade.1, &[]);
            }
            if let Step::Effect(_, Some(key), _) | Step::Generator(_, Some(key)) = step {
                drawing.set_bind_group(2, self.memory_bind(key), &[]);
            }
            if let Step::Effect(effect, None, kinect) = step
                && EFFECTS[*effect].reads_depth()
            {
                drawing.set_bind_group(2, self.feed_bind(crate::Feed::Depth, kinect.as_deref()), &[]);
            }
            drawing.draw(0..3, 0..1);
            drop(drawing);
            if let (Step::Composite(blend, base), Place::Scratch(into)) = (step, pass.into)
                && blend.reads_below()
            {
                self.swap_with_scratch(*base, into);
            }
        }
    }

    /// The texture at `place`, for a pass to draw into.
    pub(crate) fn view_at(&self, place: Place) -> &wgpu::TextureView {
        match place {
            Place::Scratch(index) => &self.scratch[index].0,
            Place::Reduced(size, index) => &self.reduced[&size][index].0,
            Place::Base(base) => self.view_of(base),
            Place::Fade => &self.fade.0,
            Place::Frames(key, layer) => &self.frames[&key].layers[layer],
            Place::PatchPass(size, index) => &self.patch_targets[&size].passes[index].0,
            Place::PatchMedia(size, layer) => &self.patch_targets[&size].media.as_ref().expect("made for the layer").0[layer].0,
        }
    }

    /// The binding of the texture at `place`, for a pass to read it.
    pub(crate) fn bind_at(&self, place: Place) -> &wgpu::BindGroup {
        match place {
            Place::Scratch(index) => &self.scratch[index].1,
            Place::Reduced(size, index) => &self.reduced[&size][index].1,
            Place::Base(base) => self.bind_of(base),
            Place::Fade => &self.fade.1,
            // a copy into a patch node's frames reads its pass's picture
            Place::PatchPass(size, index) => &self.patch_targets[&size].passes[index].1,
            Place::PatchMedia(size, layer) => &self.patch_targets[&size].media.as_ref().expect("made for the layer").0[layer].1,
            Place::Frames(..) => unreachable!("lay_out only draws into these"),
        }
    }

    /// The pipeline that draws the patch `graph` on the output: its output pass when it is drawn in
    /// passes (`patch_split`), else the whole patch as one shader.
    fn patch_pipeline(&self, graph: u64) -> &wgpu::RenderPipeline {
        self.pipelines.get(if self.patch_split.contains_key(&graph) { Key::PatchSplit(graph) } else { Key::Patch(graph) })
    }

    /// The picture of `part` as the last render drew it; None if that render was not asked for it.
    pub fn part(&self, part: Part) -> Option<&wgpu::TextureView> {
        self.parts.get(&part).map(|(view, _)| view)
    }

    /// Add this render's pass values to the bytes `submit` writes, after the batched renders'
    /// ones, and return the pass index they start at. When they do not fit, the batch so far is
    /// submitted first (its passes are bound to the buffer they fit in) and the buffer grows.
    pub(crate) fn stage_uniforms(&mut self) -> usize {
        let stride = self.uniform_stride as usize;
        // the mesh passes' values the same way: what waits is sent first when this render's would not fit
        if (self.uniform_bytes.len() + self.values.len() * stride) as u64 > self.uniform.0.size() || !self.three.fits() {
            self.submit();
            if (self.values.len() * stride) as u64 > self.uniform.0.size() {
                self.uniform =
                    uniform_buffer(&self.device, &self.uniform_bind_layout, (self.values.len().next_power_of_two() * stride) as u64);
            }
        }
        let base = self.uniform_bytes.len() / stride;
        self.uniform_bytes.resize((base + self.values.len()) * stride, 0);
        for (index, values) in self.values.iter().enumerate() {
            for (at, value) in values.0.iter().enumerate() {
                let start = (base + index) * stride + at * 4;
                self.uniform_bytes[start..start + 4].copy_from_slice(&value.to_ne_bytes());
            }
        }
        base
    }

    /// The pass that blends the layer so far onto `base`.
    pub(crate) fn composite_step(&mut self, blend: Blend, base: Base, opacity: f32) {
        let blend = blend.as_layer();
        self.step(Step::Composite(blend, base), self.frame.opacity(opacity).blend(blend));
    }

    /// Make the scratch texture `index`, which a blend reading below just drew into, the texture of
    /// `base`, and the old base that scratch texture: all are the composition's size and format.
    fn swap_with_scratch(&mut self, base: Base, index: usize) {
        let scratch = &mut self.scratch[index];
        match base {
            Base::Comp => {
                std::mem::swap(&mut self.comp, &mut scratch.0);
                std::mem::swap(&mut self.comp_bind, &mut scratch.1);
            }
            Base::Group => std::mem::swap(&mut self.group, scratch),
            Base::Part(part) => std::mem::swap(self.parts.get_mut(&part).expect("a part drawn into exists"), scratch),
        }
    }

    /// The end of a group: its layers so far (in `from`), through the group's effects, blended onto
    /// `onto`: the group texture onto the composition, or a part onto itself, cleared to black first.
    /// shortcut: a group is drawn on black like a composition of its own (passes keep no alpha), so in
    /// Normal its empty parts cover what is below at the group's opacity; carry alpha through the
    /// passes when groups over partly transparent layers are wanted.
    pub(crate) fn close_group(&mut self, show: &Show, index: usize, signals: &Signals, from: Base, onto: Base) {
        let group = &show.groups[index];
        let part = match onto {
            Base::Part(part) => Some(part),
            _ => None,
        };
        self.step(Step::Grab(from), self.frame);
        for (place, effect) in group.effects.iter().enumerate().filter(|(_, effect)| effect.enabled) {
            self.effect_step(effect, Some((Chain::Group(index, part), place)), signals);
        }
        if from == onto {
            self.step(Step::Clear(onto), self.frame);
        }
        self.composite_step(group.blend, onto, group.opacity.at(signals));
    }

    /// The finished composition, for the `output` crate to map onto screens.
    pub fn composition(&self) -> &wgpu::TextureView {
        &self.comp
    }

    pub(crate) fn blit_into(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, format: wgpu::TextureFormat) {
        let slot = self.timing.as_mut().and_then(|timing| timing.pass(|| "Copy to preview".into()));
        let pipeline =
            self.blit_pipelines.entry(format).or_insert_with(|| pipeline(&self.device, &self.blit_layout, &self.blit_shader, format, None));
        let mut pass = begin_over(encoder, target, slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.comp_bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Draw the composition, scaled, into `target`, a view of a `preview_texture`. Submitted at
    /// once and never waited for: the UI draws the texture on the same GPU queue, so it always
    /// sees a whole frame, the one before this copy or this one.
    pub fn copy_to(&mut self, target: &wgpu::TextureView) {
        // after any passes not sent yet, in the same submission
        let mut encoder = self.take_encoder();
        self.blit_into(&mut encoder, target, PREVIEW_FORMAT);
        self.submit_encoder(encoder);
    }

    /// The composition scaled to `PREVIEW_SIZE`, as tightly packed RGBA rows. Waits for the GPU, so
    /// it is for tests; the looks thread takes `try_read_preview`, the render loop `copy_to`, which does not wait.
    pub fn read_preview(&mut self) -> Vec<u8> {
        self.try_read_preview().expect("the preview could not be read back")
    }

    /// `read_preview`, None when the GPU would not map the copy (a lost device) or not within 10 s.
    pub fn try_read_preview(&mut self) -> Option<Vec<u8>> {
        self.submit();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let preview = self.preview.clone();
        self.blit_into(&mut encoder, &preview, PREVIEW_FORMAT);
        encoder.copy_texture_to_buffer(
            self.preview_texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(PREVIEW_SIZE.0 * 4), rows_per_image: None },
            },
            self.preview_texture.size(),
        );
        let read = crate::completion::Read::on_submit(&encoder, &self.readback);
        crate::submit(&self.queue, [encoder.finish()]);
        // The looks thread reads here while the output plays, so never a waiting poll. The deadline only
        // bounds a hang (a callback never fired): it is no pace, so it is long enough for every frame queued
        // before this read.
        read.wait(&self.device, std::time::Duration::from_secs(10))
    }
}

impl Engine {
    /// The scale a step draws at, each way: 1, or 0.5 for a heavy generator (`GeneratorDef::half_size`; some two thirds, `heavy_scale`)
    /// or effect (`EffectDef::half_size`) while `heavy_at_half`, or lower for a step of a `layer`
    /// drawn smaller while over budget (`lowering.rs`): its generator, patch and effects. Never a
    /// step that keeps frames or state (they are at the composition's size): those carry a key, and
    /// a picture's are not lowered. Nor Bloom, Star flare, Neon, FM or the Track effects, chains of their own at their own sizes.
    pub(crate) fn step_scale(&self, step: &Step, layer: Option<usize>) -> f32 {
        let heavy: f32 = match step {
            Step::Generator(generator, None) | Step::IntoPass(_, _, patch::Way::Smaller { generator })
                if self.heavy_at_half && GENERATORS[*generator].half_size() =>
            {
                GENERATORS[*generator].heavy_scale()
            }
            Step::Effect(effect, None, _) if self.heavy_at_half && EFFECTS[*effect].half_size() => 0.5,
            _ => 1.0,
        };
        let lowers = match step {
            Step::Generator(_, None) | Step::Fused(..) => true,
            // a patch whose nodes keep frames is not, as a clip effect keeping them is not
            Step::Patch(_, remembers, _) => remembers.is_empty(),
            Step::Effect(effect, None, _) => !is_chain(*effect),
            _ => false,
        };
        let lowered = layer.filter(|_| lowers).map_or(1.0, |layer| self.lowering.scale(layer));
        heavy.min(lowered)
    }

    /// The chain of passes of `effect` (`is_chain`) from the picture at `from` into `into`.
    fn encode_chain(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        effect: usize,
        offset: &[u32],
        places: (Place, Place),
        slot: Option<u32>,
    ) {
        match effect {
            effect if bloom::is_bloom(effect) => self.encode_bloom(encoder, offset, places, slot),
            effect if blur::is_blur(effect) => self.encode_blur(encoder, offset, places, slot),
            effect if star::is_star(effect) => self.encode_star(encoder, offset, places, slot),
            effect if neon::is_neon(effect) => self.encode_neon(encoder, offset, places, slot),
            effect if fm::is_fm(effect) => self.encode_fm(encoder, offset, places, slot),
            effect => self.encode_track(encoder, effect, offset, places, slot),
        }
    }
}

/// Whether the main render draws `effect` as a chain of passes of its own (`Engine::encode_chain`), on a layer and as
/// a patch node; pictures run its one pass. Never lowered, never fused.
pub(crate) fn is_chain(effect: usize) -> bool {
    bloom::is_bloom(effect)
        || blur::is_blur(effect)
        || star::is_star(effect)
        || neon::is_neon(effect)
        || fm::is_fm(effect)
        || track::is_track(effect)
}

/// `size` times `scale` each way, rounded up, at least 1: `half_of` at 0.5.
pub(crate) fn scaled((width, height): (u32, u32), scale: f32) -> (u32, u32) {
    let side = |side: u32| ((side as f32 * scale).ceil() as u32).max(1);
    (side(width), side(height))
}
