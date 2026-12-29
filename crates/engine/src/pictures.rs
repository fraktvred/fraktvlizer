//! The pictures batch: clip thumbnails, node pictures and proposals drawn into the cells of one atlas.

use super::*;

/// Past this many image files, the ones no picture has asked for since the last batch are let go.
const STILLS_KEPT: usize = 8;

impl Engine {
    /// Draw each clip of `pictures` alone, with its own effects (as its slot's thumbnail shows it;
    /// no layer, no master), into its cell of `atlas`: a texture of `grid` × `grid` cells of `cell`
    /// pixels, whose other cells stay as they are. A picture is the clip, the slot its patch's last
    /// good version is kept under, and its cell's number, row by row. Returns which were drawn: not
    /// a video unless `picture_clock` is set (it starts a decoder of its own; an image is drawn), an effect clip (nothing is under it here), or a
    /// clip with nothing to draw yet (`clip_steps`).
    ///
    /// The whole batch is a handful of passes, however many pictures: all sources into one drawing
    /// atlas (each cell the engine's size), one pass per effect of the longest chain, one that
    /// scales every cell down into `atlas`. A pass each, and a texture each, cost the driver and
    /// the UI more than the drawing. Patches with pass nodes are the exception: each draws its own
    /// passes (`encode_picture_patches`), since one shader multiplied their reads.
    pub fn render_pictures(
        &mut self,
        pictures: &[(&Clip, (usize, usize), u32)],
        time: f32,
        signals: &Signals,
        atlas: &wgpu::TextureView,
        grid: u32,
        cell: (u32, u32),
    ) -> Vec<bool> {
        self.drop_old_patches();
        self.drop_old_texts();
        if self.plugins_in_pictures {
            self.tend_picture_plugins();
        }
        self.pictures_behind.clear();
        let aspect = self.size.0 as f32 / self.size.1 as f32;
        self.values.clear();
        self.steps.clear();
        self.drawing_for = None;
        self.frame = Values::of_frame(time, signals, aspect);
        // per picture drawn: its cell in `atlas`, its passes (the source, then its effects), and where their values start
        let mut plans: Vec<PicturePlan> = Vec::new();
        // per picture drawn: the media its patch reads, their values just before its first pass's
        let mut media: Vec<Vec<Step>> = Vec::new();
        let mut drawn = Vec::new();
        let mut playing = Vec::new();
        for (clip, slot, cell) in pictures {
            let first = self.values.len();
            let plugins_wanted = usize::from(ffgl::parse(&clip.generator).is_some())
                + clip.effects.iter().filter(|effect| effect.enabled && ffgl::parse(&effect.kind).is_some()).count();
            let has_plugin = self.plugins_in_pictures && plugins_wanted > 0;
            self.picture_fingerprint = if has_plugin { plugins::fingerprint(clip) } else { 0 };
            // an image decodes on a thread with no ffmpeg, so a Jam tile of one is drawn; a video only with
            // `picture_clock`, its pictures of one file sharing one player (kept by the slot's first half and path)
            let decoder = clip.video.as_deref().is_some_and(|path| !crate::is_still(path));
            self.pipelines.waited = false;
            let draws = (!decoder || self.picture_clock.is_some())
                && !clip.fx
                && self.clip_steps(clip, *slot, self.picture_clock, Base::Comp, false, signals, &mut playing);
            let mut steps: Vec<Step> = self.steps.drain(..).map(|(step, _)| step).collect();
            let fed = steps.iter().take_while(|step| matches!(step, Step::IntoMedia(..))).count();
            let feeds: Vec<Step> = steps.drain(..fed).collect();
            let first = first + fed;
            // a patch whose passes are still building is never drawn as one shader, where its sampling nodes multiply
            // each other's reads (White rush took 807 ms a picture and froze the app, 2026-12-02): the slot keeps the
            // graph it last drew in passes meanwhile, and one that has none waits
            let mut waits = false;
            if let (Some(Step::Patch(graph, ..)), Some(patch)) = (steps.first_mut(), &clip.patch) {
                if self.split_pending(*graph, patch) {
                    match self.picture_split.get(slot).filter(|had| self.patch_split.contains_key(had)) {
                        Some(had) => *graph = *had,
                        None => waits = true,
                    }
                } else if self.patch_split.contains_key(graph) {
                    self.picture_split.insert(*slot, *graph);
                }
            }
            let draws = draws && !waits;
            // an effect still building was left out (a show just opened): a still kept so would never show it
            if self.pipelines.waited {
                self.pictures_behind.insert(*slot);
            }
            // drawn all the same, so its plugins get the picture, but asked for again until they first answer
            let plugin_keys = || steps.iter().filter_map(Step::plugin);
            let shown = plugin_keys().all(|key| self.plugin_shown(key));
            drawn.push(draws && shown);
            if has_plugin {
                let behind = plugin_keys().any(|key| self.plugin_behind(key));
                if plugin_keys().count() < plugins_wanted || behind {
                    self.pictures_behind.insert(*slot);
                }
            }
            if draws {
                plans.push((*cell, steps, first, *slot));
                media.push(feeds);
            }
        }
        // a picture's player no picture of this batch plays stops, so a file stops decoding once its tiles are gone
        let gone: Vec<VideoKey> = self.picture_videos.iter().filter(|key| !playing.contains(key)).cloned().collect();
        self.videos.retain(|key, _| !gone.contains(key));
        self.picture_videos = playing;
        if plans.is_empty() {
            return drawn;
        }
        // the drawing atlas, square; made anew only when the batch outgrows it or would fit one half its side
        let needed = (plans.len() as f32).sqrt().ceil() as u32;
        // shortcut: motion effects keep their frames for later batches but not across one made with a new
        // drawing atlas size; nothing needs that, since a picture's frames are only its last half second
        if self.atlas.as_ref().is_none_or(|(side, _)| *side < needed || *side >= needed * 2) {
            let size = (self.size.0 * needed, self.size.1 * needed);
            let make = || {
                let view = target(&self.device, size, WORK_FORMAT, "drawing atlas").1;
                let bind = blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler);
                (view, bind)
            };
            self.atlas = Some((needed, [make(), make()]));
        }
        let side = self.atlas.as_ref().map_or(1, |(side, _)| *side);
        // every pass after a picture's source reads its cell of the drawing atlas: its effects, and the scaling down
        let scaling = self.values.len();
        // A heavy generator or effect (`Engine::step_scale`) draws into the top-left quarter of its cell,
        // about a quarter of the GPU time, and the pass after it reads only that quarter: still twice a
        // thumbnail's size. Not when that pass is an effect keeping its inputs, whose copy (with the
        // scaling pass's values) would take the whole cell.
        let scales: Vec<Vec<f32>> = plans
            .iter()
            .map(|(_, steps, _, _)| {
                // a 3D picture's chain stays in the quarter its mesh drew (`objects_at_half`), unless an effect
                // in it keeps frames: those are copied by the last pass's share, which stretched the quarter
                // over the ring's cell, so RGB delay's later frames read a black corner (red tiles)
                // (a Scope trace's phosphor too, which is at the engine's size)
                let keeps_frames = steps.iter().any(
                    |step| matches!(step, Step::Effect(effect, ..) if EFFECTS[*effect].memory() != Memory::None || trace::is_trace(*effect)),
                );
                let half = self.objects_at_half && matches!(steps.first(), Some(Step::Object(_))) && !keeps_frames;
                // an FFGL helper takes the whole cell and gives back a picture of the engine's size, which
                // the scaling pass's values must read whole too: such a picture draws at full size throughout
                let plugin = steps.iter().any(|step| step.plugin().is_some());
                (0..steps.len())
                    .map(|level| {
                        let keeps_input = matches!(steps.get(level + 1), Some(Step::Effect(effect, ..))
                            if matches!(EFFECTS[*effect].memory(), Memory::Input));
                        let scale = self.step_scale(&steps[level], None);
                        if keeps_input || plugin {
                            1.0
                        } else if half {
                            scale.min(0.5)
                        } else {
                            scale
                        }
                    })
                    .collect()
            })
            .collect();
        for (index, (_, steps, first, _)) in plans.iter().enumerate() {
            let at = [(index as u32 % side) as f32 / side as f32, (index as u32 / side) as f32 / side as f32, 1.0 / side as f32];
            let mut values = Values::of_cell(at);
            for values in &mut self.values[first + 1..first + steps.len()] {
                values.set_cell(at);
            }
            // each pass reads the share of its cell the pass before it drew
            for (level, scale) in scales[index].iter().enumerate() {
                let after = if level + 1 < steps.len() { &mut self.values[first + level + 1] } else { &mut values };
                after.shrink_cell(*scale);
            }
            self.values.push(values);
        }
        // each picture's patch drawn in passes or reading media (its graph, the passes' count, the media), as the
        // output draws it
        let splits: Vec<Option<(u64, usize, Vec<Step>)>> = plans
            .iter()
            .zip(media)
            .map(|((_, steps, _, _), media)| match steps.first() {
                Some(Step::Patch(graph, ..)) => {
                    let count = self.patch_split.get(graph).copied();
                    (count.is_some() || !media.is_empty()).then_some((*graph, count.unwrap_or(0), media))
                }
                _ => None,
            })
            .collect();
        if let Some(most) = splits.iter().flatten().map(|(_, count, _)| *count).max() {
            let layers = splits.iter().flatten().map(|(_, _, media)| media.len()).max().unwrap_or(0);
            self.patch_targets_for(self.size, most, layers);
        }
        let remembers = self.picture_frames(&plans);
        let sims = self.take_sim_queue();
        let base = self.stage_uniforms();
        if self.pending.is_none()
            && let Some(timing) = &mut self.timing
        {
            timing.begin_frame();
        }
        // taken until it is put back before `submit` at the end, as in `Engine::encode`: no early return
        // and no `submit` in between
        let mut encoder = self.pending.take().unwrap_or_else(|| self.device.create_command_encoder(&labelled("pictures")));
        self.encode_sims(&mut encoder, base, &sims);
        self.encode_objects(&mut encoder);
        // where each 3D picture's object is, for its Post rows that work about its centre (`centre.rs`)
        for (_, steps, first, _) in &plans {
            for (object, readers) in centre::centred(steps, &self.values[*first..*first + steps.len()]) {
                let Step::Object(index) = steps[object] else { unreachable!("`centred` names source steps of objects") };
                let readers: Vec<usize> = readers.iter().map(|reader| base + first + reader).collect();
                self.encode_centre(&mut encoder, index, base + first + object, &readers);
            }
        }
        // a copy (handles), so a Scope trace's pen can be encoded between the levels' passes with `&mut self`
        let textures = self.atlas.as_ref().expect("made above").1.clone();
        let stride = self.uniform_stride;
        let offset = |index: usize| [((base + index) as u64 * stride) as u32];
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        for level in 0..plans.iter().map(|(_, steps, _, _)| steps.len()).max().unwrap_or(0) {
            // a motion effect reading earlier inputs keeps this one before its pass (ring 1, from the
            // texture the level reads), one reading its own last output keeps that after it (ring 0)
            for phase in 0..3 {
                if phase == 1 {
                    // a Scope trace's copy and pen go before the level's pass, from the picture the level reads, as on the output
                    let mut phosphors: Vec<Option<wgpu::BindGroup>> = vec![None; plans.len()];
                    for (index, (_, steps, first, _)) in plans.iter().enumerate() {
                        if let Some(Step::Effect(effect, Some(key), _)) = steps.get(level)
                            && trace::is_trace(*effect)
                        {
                            phosphors[index] = self.feed_trace(&mut encoder, key, &offset(first + level), &textures[1 - level % 2].1, None);
                        }
                    }
                    // an FFGL step's cell goes to its helper before the pass, which shows the helper's newest picture
                    let mut plugged: Vec<Option<wgpu::BindGroup>> = vec![None; plans.len()];
                    for (index, (_, steps, _, _)) in plans.iter().enumerate() {
                        plugged[index] = match steps.get(level) {
                            Some(Step::Plugin(key)) => {
                                let cell = (&textures[1 - level % 2].1, &offset(scaling + index)[..]);
                                self.encode_picture_plugin(&mut encoder, key, Some(cell))
                            }
                            Some(Step::PluginSource(key)) => self.encode_picture_plugin(&mut encoder, key, None),
                            _ => None,
                        };
                    }
                    let slot = self
                        .timing
                        .as_mut()
                        .and_then(|timing| timing.pass(|| if level == 0 { "Pictures".into() } else { format!("Picture effects {level}") }));
                    let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
                    // from its second use on a texture holds the pictures whose chains ended in it: drawn over, not cleared
                    let mut pass =
                        begin_with(&mut encoder, &textures[level % 2].0, (level < 2).then_some(wgpu::Color::TRANSPARENT), writes);
                    for (index, (_, steps, first, _)) in plans.iter().enumerate() {
                        if let Some(step @ (Step::Plugin(_) | Step::PluginSource(_))) = steps.get(level) {
                            let (x, y) = ((index as u32 % side) as f32 * width, (index as u32 / side) as f32 * height);
                            pass.set_viewport(x, y, width, height, 0.0, 1.0);
                            match &plugged[index] {
                                Some(shown) => {
                                    pass.set_pipeline(&self.three.keep);
                                    pass.set_bind_group(0, shown, &[]);
                                }
                                // a source with nothing yet, or stopped, leaves its cell as the pass cleared it
                                None if matches!(step, Step::PluginSource(_)) => continue,
                                // nothing from the plugin yet, or it stopped: the cell as it was
                                None => {
                                    pass.set_pipeline(&self.picture_cell_pipeline);
                                    pass.set_bind_group(0, &self.uniform.1, &offset(scaling + index));
                                    pass.set_bind_group(1, &textures[1 - level % 2].1, &[]);
                                }
                            }
                            pass.draw(0..3, 0..1);
                            continue;
                        }
                        let (pipeline, source, frames) = match steps.get(level) {
                            Some(Step::Generator(generator, Some(key))) => {
                                (self.pipelines.get(Key::Generator(*generator)), None, Some(self.memory_bind(key)))
                            }
                            Some(Step::Generator(generator, None)) => {
                                let ring = GENERATORS[*generator].memory().then(|| self.picture_rings[0].as_ref()).flatten();
                                (self.pipelines.get(Key::Generator(*generator)), None, ring.map(|ring| &ring.bind))
                            }
                            // drawn after this pass, through its passes (below)
                            Some(Step::Patch(..)) if splits[index].is_some() => continue,
                            Some(Step::Patch(key, _, camera)) => {
                                let camera = self.feed_bind(crate::Feed::Camera, camera.as_deref());
                                (self.pipelines.get(Key::Patch(*key)), Some(camera), None)
                            }
                            Some(Step::Camera(feed, which)) => {
                                (self.feed_pipeline(*feed), Some(self.feed_bind(*feed, which.as_deref())), None)
                            }
                            Some(Step::Object(index)) => (&self.three.pipeline, Some(self.three.picture(*index)), None),
                            // Jam's tiles of a video (`picture_clock`) or an image; group 2 is HAP Q Alpha's alpha,
                            // the other HAP kinds' own texture again, as on the output
                            Some(Step::Video(key)) => match self.videos.get(key).and_then(Option::as_ref) {
                                Some(video @ Video { picture: Some((_, picture)), .. }) => {
                                    let alpha = video.hap.then(|| video.alpha.as_ref().map_or(picture, |(_, alpha)| alpha));
                                    (if video.hap { &self.hap_pipeline } else { &self.video_pipeline }, Some(picture), alpha)
                                }
                                _ => continue,
                            },
                            Some(Step::Image(path)) => match self.stills.get(path) {
                                Some(Still::Ready(bind, _)) => (&self.image_pipeline, Some(bind), None),
                                _ => continue,
                            },
                            // a later picture's text can have started the text cache over
                            Some(Step::Text(key)) => match self.texts.get(key) {
                                Some(text) => (&self.text_pipeline, Some(&text.bind), None),
                                None => continue,
                            },
                            Some(Step::Effect(effect, Some(_), _)) if trace::is_trace(*effect) => match &phosphors[index] {
                                Some(phosphor) => (self.trace_show(), Some(&textures[1 - level % 2].1), Some(phosphor)),
                                None => continue,
                            },
                            Some(Step::Effect(effect, _, kinect)) => {
                                let ring = match EFFECTS[*effect].memory() {
                                    Memory::None => None,
                                    Memory::Output => self.picture_rings[0].as_ref(),
                                    Memory::Input => self.picture_rings[1].as_ref(),
                                };
                                // a Depth mask's group 2 is the depth picture (`EffectDef::reads_depth`)
                                let group_2 = match EFFECTS[*effect].reads_depth() {
                                    true => Some(self.feed_bind(crate::Feed::Depth, kinect.as_deref())),
                                    false => ring.map(|ring| &ring.bind),
                                };
                                (self.pipelines.get(Key::Effect(*effect)), Some(&textures[1 - level % 2].1), group_2)
                            }
                            Some(_) => unreachable!("a clip alone is a source and its effects"),
                            None => continue,
                        };
                        let scale = scales[index][level];
                        pass.set_viewport(
                            (index as u32 % side) as f32 * width,
                            (index as u32 / side) as f32 * height,
                            width * scale,
                            height * scale,
                            0.0,
                            1.0,
                        );
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0, &self.uniform.1, &offset(first + level));
                        if let Some(source) = source {
                            pass.set_bind_group(1, source, &[]);
                        }
                        if let Some(frames) = frames {
                            pass.set_bind_group(2, frames, &[]);
                        }
                        // a patch with no passes worth drawing apart, and no words, is one shader
                        if let Some(Step::Patch(..)) = steps.get(level) {
                            pass.set_bind_group(3, &self.patch_none, &[]);
                        }
                        pass.draw(0..3, 0..1);
                    }
                    drop(pass);
                    self.encode_picture_patches(&mut encoder, &plans, &splits, &scales, (level, base, side), &textures[level % 2].0);
                    continue;
                }
                let (ring_index, read) = if phase == 0 { (1, (level + 1) % 2) } else { (0, level % 2) };
                let cells: Vec<(usize, u32)> = remembers
                    .iter()
                    .filter(|(l, _, r, _)| *l == level && *r == ring_index)
                    .map(|(_, plan, _, cell)| (*plan, *cell))
                    .collect();
                let Some(ring) = self.picture_rings[ring_index].as_ref().filter(|_| !cells.is_empty()) else { continue };
                let slot = self.timing.as_mut().and_then(|timing| timing.pass(|| "Picture frames".into()));
                let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
                let mut pass = begin_with(&mut encoder, &ring.layers[ring.newest], None, writes);
                pass.set_pipeline(&self.picture_ring_pipeline);
                pass.set_bind_group(1, &textures[read].1, &[]);
                for (plan, at) in cells {
                    let (x, y) = (at % ring.side * ring.cell.0, at / ring.side * ring.cell.1);
                    pass.set_viewport(x as f32, y as f32, ring.cell.0 as f32, ring.cell.1 as f32, 0.0, 1.0);
                    // the scaling pass's values read the picture's cell of the drawing atlas
                    pass.set_bind_group(0, &self.uniform.1, &offset(scaling + plan));
                    pass.draw(0..3, 0..1);
                }
            }
        }
        let slot = self.timing.as_mut().and_then(|timing| timing.pass(|| "Pictures to atlas".into()));
        let mut pass = begin_with(&mut encoder, atlas, None, slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))));
        pass.set_pipeline(if self.pictures_keep_alpha { &self.picture_alpha_pipeline } else { &self.picture_pipeline });
        for (index, (at, steps, _, _)) in plans.iter().enumerate() {
            pass.set_viewport((at % grid * cell.0) as f32, (at / grid * cell.1) as f32, cell.0 as f32, cell.1 as f32, 0.0, 1.0);
            pass.set_bind_group(0, &self.uniform.1, &offset(scaling + index));
            // a chain of an odd number of passes ends in the first texture
            pass.set_bind_group(1, &textures[(steps.len() - 1) % 2].1, &[]);
            pass.draw(0..3, 0..1);
        }
        drop(pass);
        self.pending = Some(encoder);
        self.submit();
        // a still tile is drawn once, so its file (up to 85 MB on the GPU) would otherwise stay for good; a few are
        // kept for tiles that take turns or move under the pointer
        self.stills.sweep_over(STILLS_KEPT);
        drawn
    }

    /// The pictures whose patch `level` draws in passes or reads media (`splits`): its words into the media layers
    /// and its pass nodes into the pass textures at the engine's size, then its output into its cell of `into` (the
    /// level's texture of the drawing atlas), with the values at `base` as `render_pictures` staged them. One
    /// picture after another: they share those textures.
    fn encode_picture_patches(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        plans: &[PicturePlan],
        splits: &[Option<(u64, usize, Vec<Step>)>],
        scales: &[Vec<f32>],
        (level, base, side): (usize, usize, u32),
        into: &wgpu::TextureView,
    ) {
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        for (index, (_, steps, first, _)) in plans.iter().enumerate() {
            let (Some(Step::Patch(_, _, camera)), Some((graph, count, media))) = (steps.get(level), &splits[index]) else { continue };
            let (graph, count) = (*graph, *count);
            for (at, step) in media.iter().enumerate() {
                let Step::IntoMedia(source, layer) = step else { unreachable!("`render_pictures` takes only these") };
                let slot = self.timing.as_mut().and_then(|timing| timing.pass(|| format!("Picture patch media {}", layer + 1)));
                let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
                let view = self.view_at(Place::PatchMedia(self.size, *layer));
                let text = if let Step::Text(key) = &**source { self.texts.get(key) } else { None };
                let Some(TextTexture { bind: text, .. }) = text else {
                    // nothing a picture shows: cleared, since the layer still holds another patch's
                    drop(begin_with(encoder, view, Some(wgpu::Color::TRANSPARENT), writes));
                    continue;
                };
                let mut drawing = begin_over(encoder, view, writes);
                drawing.set_pipeline(&self.text_pipeline);
                drawing.set_bind_group(0, &self.uniform.1, &[((base + first - media.len() + at) as u64 * self.uniform_stride) as u32]);
                drawing.set_bind_group(1, text, &[]);
                drawing.draw(0..3, 0..1);
            }
            let offset = [((base + first + level) as u64 * self.uniform_stride) as u32];
            for at in 0..=count {
                let label = || if at < count { format!("Picture patch pass {}", at + 1) } else { "Picture patch".into() };
                let slot = self.timing.as_mut().and_then(|timing| timing.pass(label));
                let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
                let targets = &self.patch_targets[&self.size];
                let (view, key) = match at {
                    _ if at < count => (&targets.passes[at].0, Key::PatchPass(graph, at)),
                    // no passes, only media: the whole patch as one shader
                    0 => (into, Key::Patch(graph)),
                    _ => (into, Key::PatchSplit(graph)),
                };
                let mut drawing = begin_over(encoder, view, writes);
                if at == count {
                    let scale = scales[index][level];
                    let (x, y) = ((index as u32 % side) as f32 * width, (index as u32 / side) as f32 * height);
                    drawing.set_viewport(x, y, width * scale, height * scale, 0.0, 1.0);
                }
                drawing.set_pipeline(self.pipelines.get(key));
                drawing.set_bind_group(0, &self.uniform.1, &offset);
                drawing.set_bind_group(1, self.feed_bind(crate::Feed::Camera, camera.as_deref()), &[]);
                drawing.set_bind_group(3, &targets.reads[at], &[]);
                drawing.draw(0..3, 0..1);
            }
        }
    }
}

/// A picture drawn while its effect's pipeline still builds is behind, so a still is drawn again with it.
#[cfg(test)]
#[test]
fn a_picture_without_its_effect_yet_is_behind() {
    let Gpu { device, queue, .. } = Gpu::open();
    let mut engine = Engine::with_pipelines(device.clone(), queue, 128, 72, Pipelines::in_background(&device));
    let view = preview_texture(&device, (64, 36)).create_view(&Default::default());
    let last = EFFECTS.len() - 1;
    let clip = Clip { effects: vec![Effect::new(EFFECTS[last].name).unwrap()], ..Clip::new("Solid") };
    let started = Instant::now();
    while engine.render_pictures(&[(&clip, (0, 0), 0)], 0.0, &Signals::default(), &view, 1, (64, 36)) != [true]
        || engine.picture_behind((0, 0))
    {
        assert!(started.elapsed().as_secs() < 60, "never done");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(engine.pipelines.count(|key| *key == Key::Effect(last)), 1);
}

/// A heavy generator's picture drawn at half size looks like the one at full size: the same light
/// over the cell (only softer), not a quarter of it or a picture shifted into a corner.
#[cfg(test)]
#[test]
fn a_heavy_generator_s_picture_at_half_size_matches_full_size() {
    let Gpu { device, queue, .. } = Gpu::open();
    let mut engine = Engine::new(device.clone(), queue.clone(), 128, 72);
    let atlas = preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 64 * 4 * 36,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let picture = |engine: &mut Engine, clip: &Clip| -> Vec<f32> {
        assert_eq!(engine.render_pictures(&[(clip, (0, 0), 0)], 3.0, &Signals::default(), &view, 1, (64, 36)), [true]);
        let mut encoder = device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64 * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
        crate::submit(&queue, [encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        let pixels: Vec<f32> = readback.slice(..).get_mapped_range().expect("mapped").iter().map(|b| *b as f32).collect();
        readback.unmap();
        // each quarter's mean brightness: a picture squeezed into a corner would differ quarter by quarter
        (0..4)
            .map(|q| {
                let inside = |i: &usize| (i / 4 % 64 >= 32) == (q % 2 == 1) && (i / 4 / 64 >= 18) == (q >= 2) && i % 4 != 3;
                let values: Vec<f32> = (0..pixels.len()).filter(inside).map(|i| pixels[i]).collect();
                values.iter().sum::<f32>() / values.len() as f32
            })
            .collect()
    };
    for name in ["Clouds", "Nebula"] {
        let clip = Clip::new(name);
        assert!(GENERATORS.iter().any(|g| g.name == name && g.half_size()), "{name} is drawn at half size");
        engine.heavy_at_half = false;
        let full = picture(&mut engine, &clip);
        engine.heavy_at_half = true;
        let half = picture(&mut engine, &clip);
        for (full, half) in full.iter().zip(&half) {
            assert!((full - half).abs() < 0.1 * full.max(20.0), "{name}: quarters {full:?} at full size, {half:?} at half");
        }
        // and with an effect after it, which reads the quarter it drew
        let inverted = Clip { effects: vec![Effect::new("Invert").unwrap()], ..clip.clone() };
        engine.heavy_at_half = false;
        let full = picture(&mut engine, &inverted);
        engine.heavy_at_half = true;
        let half = picture(&mut engine, &inverted);
        for (full, half) in full.iter().zip(&half) {
            assert!((full - half).abs() < 0.1 * full.max(20.0), "{name} inverted: {full:?} at full size, {half:?} at half");
        }
        // and heavy effects after it (`EffectDef::half_size`), each reading the quarter the one before drew
        let effects = ["Oil paint", "Zoom blur", "Invert"].map(|kind| Effect::new(kind).unwrap()).to_vec();
        assert!(EFFECTS.iter().any(|def| def.name == "Oil paint" && def.half_size()));
        let painted = Clip { effects, ..clip.clone() };
        engine.heavy_at_half = false;
        let full = picture(&mut engine, &painted);
        engine.heavy_at_half = true;
        let half = picture(&mut engine, &painted);
        for (full, half) in full.iter().zip(&half) {
            assert!((full - half).abs() < 0.1 * full.max(20.0), "{name} painted: {full:?} at full size, {half:?} at half");
        }
    }
}

/// A 3D picture drawn at half size (`objects_at_half`) with a Post effect that keeps frames (RGB delay,
/// Trails) looks as at full size: its frames were copied from the quarter alone, stretched, so a white
/// still cube's delayed green and blue read the black corner and 3D Jam's tiles came out red (user,
/// 2026-11-20).
#[cfg(test)]
#[test]
fn a_3d_picture_with_frames_kept_keeps_its_colours_at_half_size() {
    let Gpu { device, queue, .. } = Gpu::open();
    let atlas = preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 64 * 4 * 36,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    for post in ["RGB delay", "Trails"] {
        let mut cube = crate::Object::shape("Cube");
        cube.children = vec![crate::Child::new(post).unwrap()];
        let clip = Clip::of_object(&cube);
        // each channel's sum over the cell, once frames of the still cube have filled the ring
        let channels = |at_half: bool| -> [f32; 3] {
            let mut engine = Engine::new(device.clone(), queue.clone(), 128, 72);
            engine.objects_at_half = at_half;
            engine.set_objects(std::slice::from_ref(&cube));
            let mut drawn = 0;
            for _ in 0..400 {
                if engine.render_pictures(&[(&clip, (0, 0), 0)], 1.0, &Signals::default(), &view, 1, (64, 36)) == [true] {
                    drawn += 1;
                    if drawn == 40 {
                        break;
                    }
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
            assert_eq!(drawn, 40, "the cube's picture never drew");
            let mut encoder = device.create_command_encoder(&Default::default());
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64 * 4), rows_per_image: None };
            encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
            crate::submit(&queue, [encoder.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
            let pixels: Vec<u8> = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
            readback.unmap();
            [0, 1, 2].map(|channel| pixels.iter().skip(channel).step_by(4).map(|value| *value as f32).sum())
        };
        let (full, half) = (channels(false), channels(true));
        assert!(full[0] > 1000.0, "{post}: the cube shows ({full:?})");
        for channel in 0..3 {
            assert!((full[channel] - half[channel]).abs() < 0.2 * full[channel], "{post}: {full:?} at full size, {half:?} at half");
        }
        assert!(half[1] > 0.6 * half[0] && half[2] > 0.6 * half[0], "{post}: a white cube stays white at half size: {half:?}");
    }
}

/// On the output too: a run of heavy effects at half size (one scale up after the run) looks like the
/// chain at full size, quarter by quarter.
#[cfg(test)]
#[test]
fn heavy_effects_at_half_size_match_full_size() {
    let Gpu { device, queue, .. } = Gpu::open();
    let mut clip = Clip::new("Clouds");
    clip.effects = ["Oil paint", "Spin blur", "Hue", "Oil paint"].map(|kind| Effect::new(kind).unwrap()).to_vec();
    let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Heavy", 1) };
    let show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
    let quarters = |heavy_at_half: bool| -> Vec<f32> {
        let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
        engine.heavy_at_half = heavy_at_half;
        engine.render(&show, 2.0, &Signals::default());
        let pixels = engine.read_preview();
        (0..4)
            .map(|q| {
                let inside = |i: &usize| (i / 4 % 320 >= 160) == (q % 2 == 1) && (i / 4 / 320 >= 90) == (q >= 2) && i % 4 != 3;
                let values: Vec<f32> = (0..pixels.len()).filter(inside).map(|i| pixels[i] as f32).collect();
                values.iter().sum::<f32>() / values.len() as f32
            })
            .collect()
    };
    let (full, half) = (quarters(false), quarters(true));
    for (full, half) in full.iter().zip(&half) {
        assert!((full - half).abs() < 0.1 * full.max(20.0), "quarters {full:?} at full size, {half:?} at half");
    }
}

/// A Scope trace's picture (a Jam tile) is drawn by the pen as on the output, not every outline at once: after
/// the same second of frames both light the same parts of the picture (user, 2026-11-30: they should look 1:1).
/// `FRAKTVLIZER_SHOT=<dir>` saves the two.
#[cfg(test)]
#[test]
fn a_scope_trace_picture_draws_as_the_output() {
    let Gpu { device, queue, .. } = Gpu::open();
    let (width, height) = (512, 288);
    let mut clip = Clip::new("Rings");
    clip.effects.push(Effect::new(trace::NAME).unwrap());
    let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Trace", 1) };
    let show = Show { width, height, layers: vec![layer], ..Show::new() };
    let atlas = preview_texture(&device, PREVIEW_SIZE);
    let view = atlas.create_view(&Default::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (PREVIEW_SIZE.0 * 4 * PREVIEW_SIZE.1) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut output = Engine::new(device.clone(), queue.clone(), width, height);
    let mut pictures = Engine::new(device.clone(), queue.clone(), width, height);
    let (mut shown, mut tile) = (Vec::new(), Vec::new());
    // a second at 60 fps and 120 BPM, ending mid-round, so the pen has drawn only its stretch
    for frame in 0..=60 {
        let seconds = 2.0 + frame as f32 / 60.0;
        let signals = Signals { beat: seconds * 2.0 + 0.3, seconds, ..Signals::default() };
        output.render(&show, seconds, &signals);
        shown = output.read_preview();
        pictures.render_pictures(&[(&clip, (0, 0), 0)], seconds, &signals, &view, 1, PREVIEW_SIZE);
        let mut encoder = device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(PREVIEW_SIZE.0 * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
        crate::submit(&queue, [encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        tile = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
        readback.unmap();
    }
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        let dir = std::path::Path::new(&dir);
        save_picture(&dir.join("trace-output.png"), PREVIEW_SIZE, &shown).unwrap();
        save_picture(&dir.join("trace-picture.png"), PREVIEW_SIZE, &tile).unwrap();
    }
    // the light of each of 16 × 9 cells: the pen's stretch lights some of them, every outline at once all
    let cells = |pixels: &[u8]| -> Vec<f32> {
        let (w, h) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let mut sums = vec![0.0f32; 16 * 9];
        for y in 0..h {
            for x in 0..w {
                let at = (y * w + x) * 4;
                sums[y * 9 / h * 16 + x * 16 / w] += (pixels[at] as f32 + pixels[at + 1] as f32 + pixels[at + 2] as f32) / 765.0;
            }
        }
        sums
    };
    let (shown, tile) = (cells(&shown), cells(&tile));
    let total: f32 = shown.iter().sum();
    let apart: f32 = shown.iter().zip(&tile).map(|(a, b)| (a - b).abs()).sum();
    assert!(total > 10.0, "the output draws the trace ({total})");
    assert!(apart < 0.35 * total, "the picture lights other parts than the output: {apart} apart of {total}");
}

/// Patch pictures are drawn in passes as the output draws the patch, so a tile looks as the output does. Two in one
/// batch (they share the pass textures), each region's light within 12% of the output's. `FRAKTVLIZER_SHOT=<dir>`
/// saves the pictures and the outputs.
#[cfg(test)]
#[test]
fn patch_pictures_draw_as_the_output() {
    let Gpu { device, queue, .. } = Gpu::open();
    let (width, height) = (512, 288);
    let (cell_w, cell_h) = PREVIEW_SIZE;
    let atlas = preview_texture(&device, (cell_w * 2, cell_h));
    let view = atlas.create_view(&Default::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (cell_w * 2 * 4 * cell_h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let names = ["White rush", "Bulb grid"];
    let patch = |name: &str| crate::templates().iter().find(|(had, _, _)| *had == name).expect("a template").2.clone();
    let clips = names.map(|name| Clip { patch: Some(patch(name)), ..Clip::new("Patch") });
    let signals = Signals { beat: 2.6, seconds: 1.3, ..Signals::default() };
    let mut pictures = Engine::new(device.clone(), queue.clone(), width, height);
    let batch: Vec<(&Clip, (usize, usize), u32)> = clips.iter().enumerate().map(|(i, clip)| (clip, (i, 0), i as u32)).collect();
    assert_eq!(pictures.render_pictures(&batch, 1.3, &signals, &view, 2, PREVIEW_SIZE), [true, true]);
    assert_eq!(pictures.patch_split.len(), 2, "both pictures took the passes' path");
    let mut encoder = device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cell_w * 2 * 4), rows_per_image: None };
    encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
    crate::submit(&queue, [encoder.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
    let both: Vec<u8> = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
    readback.unmap();
    let (w, h) = (cell_w as usize, cell_h as usize);
    // the light of each of 4 × 4 regions of a `w` × `h` picture
    let regions = |pixels: &[u8]| -> Vec<f32> {
        let mut sums = vec![0.0f32; 16];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                sums[y * 4 / h * 4 + x * 4 / w] += (pixels[i] as f32 + pixels[i + 1] as f32 + pixels[i + 2] as f32) / 765.0;
            }
        }
        sums
    };
    for (index, clip) in clips.iter().enumerate() {
        let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Patch", 1) };
        let show = Show { width, height, layers: vec![layer], ..Show::new() };
        let mut output = Engine::new(device.clone(), queue.clone(), width, height);
        output.render(&show, 1.3, &signals);
        let shown = output.read_preview();
        let tile: Vec<u8> = (0..h).flat_map(|y| both[(y * w * 2 + index * w) * 4..][..w * 4].to_vec()).collect();
        if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
            let dir = std::path::Path::new(&dir);
            save_picture(&dir.join(format!("{}-output.png", names[index])), PREVIEW_SIZE, &shown).unwrap();
            save_picture(&dir.join(format!("{}-picture.png", names[index])), PREVIEW_SIZE, &tile).unwrap();
        }
        let (shown, tile) = (regions(&shown), regions(&tile));
        let total: f32 = shown.iter().sum();
        assert!(total > 100.0, "{}: the output shows ({total})", names[index]);
        for (a, b) in tile.iter().zip(&shown) {
            assert!(
                (a - b).abs() < 0.12 * b.max(total / 64.0),
                "{}: regions {tile:?} in the picture, {shown:?} on the output",
                names[index]
            );
        }
    }
}

/// As in the app, pipelines building in the background: a patch picture appears only once its passes are built
/// (never as one shader), and an edit of its graph never blanks it: it keeps the graph it last drew in passes
/// until the new one's are built.
#[cfg(test)]
#[test]
fn a_patch_picture_never_blanks_while_an_edit_s_passes_build() {
    let Gpu { device, queue, .. } = Gpu::open();
    let mut engine = Engine::with_pipelines(device.clone(), queue, 128, 72, crate::Pipelines::in_background(&device));
    let atlas = preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let mut patch = crate::templates().iter().find(|(name, _, _)| *name == "White rush").expect("a template").2.clone();
    let draw = |engine: &mut Engine, patch: &Patch| -> bool {
        let clip = Clip { patch: Some(patch.clone()), ..Clip::new("Patch") };
        let drawn = engine.render_pictures(&[(&clip, (0, 0), 0)], 1.0, &Signals::default(), &view, 1, (64, 36)) == [true];
        std::thread::sleep(std::time::Duration::from_millis(2));
        drawn
    };
    let start = std::time::Instant::now();
    while !draw(&mut engine, &patch) {
        assert!(!engine.patch_split.contains_key(&patch.shape_hash()), "drawn once its passes are built");
        assert!(start.elapsed().as_secs() < 20, "never drawn");
    }
    assert!(engine.patch_split.contains_key(&patch.shape_hash()), "first drawn in passes, never as one shader");
    patch.add("Rings", [0.0; 2]); // wired nowhere: a new graph, the same picture
    let new = patch.shape_hash();
    while !engine.patch_split.contains_key(&new) {
        assert!(draw(&mut engine, &patch), "the picture went blank while the edit's passes built");
        assert!(start.elapsed().as_secs() < 40, "the edit's passes never built");
    }
    assert!(draw(&mut engine, &patch), "drawn with the edit's passes");
}

/// Pictures of a video are drawn only with a `picture_clock`, and Jam's tiles of one file share one
/// player (user, 2026-12-04: one more decoder, not eight); a batch without them stops it. Plays a
/// real file through ffmpeg, so it is skipped on a machine without it.
#[cfg(test)]
#[test]
fn pictures_of_one_video_share_a_player_until_none_plays_it() {
    use crate::program::{Program, available, command};
    if !available(Program::Ffmpeg) {
        return eprintln!("skipped: ffmpeg is not installed");
    }
    let path = std::env::temp_dir().join("fraktvlizer-test-tiles.mp4");
    let made = command(Program::Ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=white:s=64x36:r=30:d=1", "-pix_fmt", "yuv420p"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let Gpu { device, queue, .. } = Gpu::open();
    let mut engine = Engine::new(device.clone(), queue.clone(), 128, 72);
    let atlas = preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let video = Clip::video(&path);
    let tiles = [(&video, (7, 0), 0), (&video, (7, 1), 1)];
    let draw = |engine: &mut Engine, batch: &[(&Clip, (usize, usize), u32)]| {
        engine.render_pictures(batch, 1.0, &Signals::default(), &view, 2, (64, 36))
    };
    assert_eq!(draw(&mut engine, &tiles), [false, false], "no clock, no video");
    assert!(engine.videos.is_empty());
    engine.picture_clock = Some(Clock { beat: 0.0, seconds: 0.0, at: None });
    let mut drawn = Vec::new();
    for _ in 0..300 {
        drawn = draw(&mut engine, &tiles);
        if drawn == [true, true] {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!((drawn, engine.videos.len()), (vec![true, true], 1), "both tiles from one player");
    draw(&mut engine, &[(&Clip::new("Tunnel"), (7, 0), 0)]);
    assert!(engine.videos.is_empty(), "no tile plays it any more: the player stops");
    // an image needs no clock: it decodes on a thread and is drawn once it has
    let png = std::env::temp_dir().join("fraktvlizer-test-tile.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 255, 255, 255])).save(&png).unwrap();
    let still = Clip::video(&png);
    engine.picture_clock = None;
    let drawn = (0..300).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        draw(&mut engine, &[(&still, (7, 0), 0)]) == [true]
    });
    assert!(drawn, "the image's picture is drawn");
}
