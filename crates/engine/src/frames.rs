//! Frames kept between renders: memory effects' and generators' history, simulation and particle state,
//! and the rings the pictures thread keeps for its cells.

use super::*;

/// Particles a particle generator has: a texel of its state each. `scope.wgsl` counts them as a constant.
pub(crate) const PARTICLE_STATE: (u32, u32) = (256, 256);

/// A particle's state is 32-bit: in 16 bits a position near 1 moves in steps of 1/2048, coarser
/// than a slow particle's step, and the particles snapped into lines. Read with `textureLoad`,
/// since 32-bit floats filter only with an optional feature (`Layouts::particle_bind`).
pub(crate) const PARTICLE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// The height of a simulation's state, its width by the composition's shape.
pub(crate) const SIM_HEIGHT: u32 = 360;

/// The most steps a simulation takes in one frame, and in one picture batch (a thumbnail falls
/// behind rather than cost the picture thread a full simulation per clip).
pub(crate) const MOST_SIM_STEPS: u32 = 32;

pub(crate) const MOST_PICTURE_SIM_STEPS: u32 = 4;

/// A simulation not drawn for this long is dropped, and starts from its seed when it comes back.
/// Not every frame: pictures take turns.
pub(crate) const SIM_KEPT: std::time::Duration = std::time::Duration::from_secs(2);

/// A queued simulation pass: a step writing state texture 0 or 1, or a particle generator's dots.
#[derive(Clone, Copy)]
pub(crate) enum SimPass {
    Step(usize),
    /// The dots, onto a cleared texture (`true`) or over the last frame's dimmed by the trail.
    Dots(bool),
}

/// A simulating generator's state: two textures it steps between, the one holding the newest
/// state, the time of its last step and when it was last drawn.
/// A texture's layers to draw into and all of them bound to read (`Engine::make_ring`).
pub(crate) type Ring = (Vec<wgpu::TextureView>, wgpu::BindGroup);

pub(crate) struct Sim {
    pub(crate) states: [Ring; 2],
    pub(crate) newest: usize,
    pub(crate) size: (u32, u32),
    /// A particle generator's dots, at the engine's size, and that size.
    pub(crate) dots: Option<(Ring, (u32, u32))>,
    /// The time the dots were last drawn, for the trail's fade.
    pub(crate) dots_at: f32,
    pub(crate) last: f32,
    pub(crate) seen: Instant,
    /// The Kinect (serial; None the first) whose depth the steps read, for one that reads it (`GeneratorDef::reads_depth`).
    pub(crate) kinect: Option<String>,
}

/// The frames an effect that reads earlier ones keeps: a ring of texture layers.
pub(crate) struct Frames {
    /// `u.time` and `u.beat` of the newest frame (a generator's step clock, `Values::after`).
    pub(crate) last: [f32; 2],
    /// The whole ring, for the effect's pass to read.
    pub(crate) bind: wgpu::BindGroup,
    /// The whole ring as one view, for a patch's group 3 (`patch_hist{k}`).
    pub(crate) ring: wgpu::TextureView,
    /// One view per layer, for a Remember pass to draw into.
    pub(crate) layers: Vec<wgpu::TextureView>,
    /// The layer of the newest frame, and how many frames are there.
    pub(crate) newest: usize,
    pub(crate) kept: usize,
}

/// One picture of a `render_pictures` batch: its cell in the atlas, its passes, where their
/// values start, its slot.
pub(crate) type PicturePlan = (u32, Vec<Step>, usize, (usize, usize));

/// A picture's motion effect: the picture's slot, the effect's pass in its chain, which effect.
pub(crate) type PictureKey = ((usize, usize), usize, usize);

/// The frames of motion effects in pictures (`render_pictures`): one ring shared by every picture,
/// each picture's effect a cell of every layer, moving on once per batch for all of them, so a
/// batch writes a ring in one pass per effect pass instead of one per picture.
pub(crate) struct PictureRing {
    /// Cells a side, and each cell's size.
    pub(crate) side: u32,
    pub(crate) cell: (u32, u32),
    /// Each effect's cell, how many frames it has, and the newest one's time and beat (`Values::after`).
    pub(crate) cells: HashMap<PictureKey, (u32, usize, [f32; 2])>,
    pub(crate) layers: Vec<wgpu::TextureView>,
    pub(crate) bind: wgpu::BindGroup,
    pub(crate) newest: usize,
}

/// Frames a picture's Slit-scan or Time displace keeps: at 30 pictures a second, half a second.
pub(crate) const PICTURE_PAST_FRAMES: u32 = 16;

impl Engine {
    /// Queue the steps a simulating generator is due this render: one that seeds it when its state
    /// is new, else as many as its rate (`GeneratorDef::sim_rate`) gives since its last step, at most
    /// `MOST_SIM_STEPS` (`MOST_PICTURE_SIM_STEPS` for a picture, `remember` false). `values` are its
    /// picture pass's; the newest state is then the one that pass reads. `kinect` is the one whose depth its steps read.
    pub(crate) fn queue_sim(&mut self, key: FramesKey, values: Values, params: &[f32], remember: bool, kinect: Option<String>) {
        let particles = GENERATORS[key.2].particles();
        let size = if particles {
            GENERATORS[key.2].particle_state()
        } else {
            let height = GENERATORS[key.2].sim_height();
            (((height * self.size.0) as f32 / self.size.1.max(1) as f32).round().max(1.0) as u32, height)
        };
        let time = values.time();
        if self.sims.get(&key).is_none_or(|sim| sim.size != size) {
            let format = if particles { PARTICLE_FORMAT } else { WORK_FORMAT };
            let states = [self.make_ring(1, size, format), self.make_ring(1, size, format)];
            // `last` past `time` marks it new: it seeds below
            self.sims.insert(
                key,
                Sim {
                    states,
                    newest: 0,
                    size,
                    dots: None,
                    dots_at: f32::INFINITY,
                    last: f32::INFINITY,
                    seen: Instant::now(),
                    kinect: None,
                },
            );
        }
        if particles && self.sims[&key].dots.as_ref().is_none_or(|(_, size)| *size != self.size) {
            let dots = (self.make_ring(1, self.size, WORK_FORMAT), self.size);
            let sim = self.sims.get_mut(&key).expect("made above");
            (sim.dots, sim.dots_at) = (Some(dots), f32::INFINITY);
        }
        let sim = self.sims.get_mut(&key).expect("made above");
        sim.seen = Instant::now();
        sim.kinect = kinect;
        let rate = GENERATORS[key.2].sim_rate(params);
        // a step can be a cycle of passes (a fluid's advection, pressure rounds and projection): the cap counts passes
        let cycle = GENERATORS[key.2].sim_cycle();
        let most = (if remember { MOST_SIM_STEPS } else { MOST_PICTURE_SIM_STEPS } / cycle).max(1);
        let (seed, due) = if sim.last.is_infinite() {
            (true, 1)
        } else {
            // the same rate on both sides, so a new rate changes how many steps come, not a jump; a clock that went back takes none
            (false, ((time * rate).floor() - (sim.last * rate).floor()).clamp(0.0, most as f32) as u32)
        };
        sim.last = time;
        let passes = if seed { 1 } else { due * cycle };
        for number in 0..passes {
            sim.newest = 1 - sim.newest;
            self.sim_queue.push((key, SimPass::Step(sim.newest), values.sim_step(seed, number, cycle)));
        }
        // the dots once a frame (a clip drawn twice in one, for a slice's part, would add them twice), over the last
        // ones dimmed by the trail's fade for the time since, frame rate or not; afresh when there is no trail or time went back
        if particles && sim.dots_at != time {
            let trail = GENERATORS[key.2].trail(params);
            let since = time - sim.dots_at;
            let afresh = trail <= 0.0 || !since.is_finite() || since <= 0.0;
            // the trail's fade since the last dots: the master dim's pass scales them by it (`encode_sims`)
            let fade = if afresh { 0.0 } else { (-since / trail).exp() };
            sim.dots_at = time;
            self.sim_queue.push((key, SimPass::Dots(afresh), values.opacity(fade)));
        }
    }

    /// Add the queued simulation steps' values after this render's others (from `first` in
    /// `values`) and return them, for `encode_sims` once the uniforms are staged.
    pub(crate) fn take_sim_queue(&mut self) -> (usize, Vec<(FramesKey, SimPass)>) {
        let first = self.values.len();
        let queue = std::mem::take(&mut self.sim_queue);
        self.values.extend(queue.iter().map(|(_, _, values)| *values));
        (first, queue.into_iter().map(|(key, to, _)| (key, to)).collect())
    }

    /// Encode the queued simulation steps, each reading the state the one before wrote.
    pub(crate) fn encode_sims(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        base: usize,
        (first, queue): &(usize, Vec<(FramesKey, SimPass)>),
    ) {
        for (index, (key, kind)) in queue.iter().enumerate() {
            let name = GENERATORS[key.2].name;
            let slot = self.timing.as_mut().and_then(|timing| {
                timing.pass(|| if let SimPass::Dots(_) = kind { format!("Particles of {name}") } else { format!("Simulate {name}") })
            });
            let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
            let sim = &self.sims[key];
            let offset = [((base + first + index) as u64 * self.uniform_stride) as u32];
            match kind {
                SimPass::Step(to) => {
                    let mut pass = begin_over(encoder, &sim.states[*to].0[0], writes);
                    pass.set_pipeline(self.pipelines.get(Key::Simulation(key.2)));
                    pass.set_bind_group(0, &self.uniform.1, &offset);
                    pass.set_bind_group(2, &sim.states[1 - to].1, &[]);
                    if GENERATORS[key.2].reads_depth() {
                        pass.set_bind_group(1, self.feed_bind(crate::Feed::Depth, sim.kinect.as_deref()), &[]);
                    }
                    pass.draw(0..3, 0..1);
                }
                SimPass::Dots(afresh) => {
                    let ((dots, _), _) = sim.dots.as_ref().expect("made with a particle generator's state");
                    let mut pass = begin_with(encoder, &dots[0], afresh.then_some(wgpu::Color::TRANSPARENT), writes);
                    if !afresh {
                        // the trail: the master dim's pass scales what is there by `u.opacity`, the fade
                        pass.set_pipeline(&self.dim_pipeline);
                        pass.set_bind_group(0, &self.uniform.1, &offset);
                        pass.draw(0..3, 0..1);
                    }
                    pass.set_pipeline(self.pipelines.get(Key::Particles(key.2)));
                    pass.set_bind_group(0, &self.uniform.1, &offset);
                    pass.set_bind_group(2, &sim.states[sim.newest].1, &[]);
                    pass.draw(0..6, 0..sim.size.0 * sim.size.1);
                }
            }
        }
        self.sims.retain(|_, sim| sim.seen.elapsed() < SIM_KEPT);
        // here since this runs every frame: Scope traces not drawn for as long go too
        self.traces.retain(|_, trace| trace.seen.elapsed() < SIM_KEPT);
    }

    /// What a generator or effect with memory reads in group 2: its frames, or a simulation's newest state.
    pub(crate) fn memory_bind(&self, key: &FramesKey) -> &wgpu::BindGroup {
        match self.frames.get(key) {
            Some(frames) => &frames.bind,
            None => {
                let sim = &self.sims[key];
                match &sim.dots {
                    Some(((_, dots), _)) => dots,
                    None => &sim.states[sim.newest].1,
                }
            }
        }
    }

    /// Move the ring of `key` (made for `memory` if it is new) on by one frame for this render:
    /// returns the layer of the newest frame and how many there were before, and the layer the
    /// frame kept this render goes into.
    pub(crate) fn next_frame(&mut self, key: FramesKey, memory: Memory) -> (usize, usize, usize) {
        if !self.frames.contains_key(&key) {
            let made = self.make_frames(memory);
            self.frames.insert(key, made);
        }
        self.frames.mark(&key);
        let frames = self.frames.get_mut(&key).expect("made above");
        let count = frames.layers.len();
        let (newest, kept) = (frames.newest, frames.kept);
        let next = (newest + 1) % count;
        (frames.newest, frames.kept) = (next, (kept + 1).min(count));
        (newest, kept, next)
    }

    /// Give each picture's motion effect its cell of the pictures' ring for its kind, move the
    /// rings on by one frame, and set the effect pass's values to read it. Returns what to keep this
    /// batch: (pass, picture, ring, cell), ring 0 for `Memory::Output` and 1 for `Memory::Input`.
    pub(crate) fn picture_frames(&mut self, plans: &[PicturePlan]) -> Vec<(usize, usize, usize, u32)> {
        let mut wanted: [Vec<(usize, usize, PictureKey)>; 2] = Default::default();
        for (plan, (_, steps, _, slot)) in plans.iter().enumerate() {
            for (level, step) in steps.iter().enumerate() {
                if let Step::Generator(generator, None) = step
                    && GENERATORS[*generator].memory()
                {
                    // a source is always a picture's first pass, where no effect is: its level keeps the keys apart
                    wanted[0].push((plan, level, (*slot, level, *generator)));
                }
                if let Step::Effect(effect, None, _) = step {
                    match EFFECTS[*effect].memory() {
                        Memory::None => {}
                        Memory::Output => wanted[0].push((plan, level, (*slot, level, *effect))),
                        Memory::Input => wanted[1].push((plan, level, (*slot, level, *effect))),
                    }
                }
            }
        }
        let mut remembers = Vec::new();
        for (ring_index, wants) in wanted.iter().enumerate() {
            if wants.is_empty() {
                continue;
            }
            let fits = self.picture_rings[ring_index].as_ref().is_some_and(|ring| {
                let new = wants.iter().filter(|(_, _, key)| !ring.cells.contains_key(key)).count();
                ring.cells.len() + new <= (ring.side * ring.side) as usize
            });
            // shortcut: a ring that runs out of cells starts over with this batch's pictures only (the others
            // lose their frames once); keep a free list if many motion-effect clips take turns
            if !fits {
                let side = (wants.len() as f32).sqrt().ceil() as u32;
                let (count, cell) = if ring_index == 1 {
                    (PICTURE_PAST_FRAMES, ((self.size.0 / 2).max(1), (self.size.1 / 2).max(1)))
                } else {
                    (1, self.size)
                };
                let (layers, bind) = self.make_ring(count, (cell.0 * side, cell.1 * side), PREVIEW_FORMAT);
                self.picture_rings[ring_index] =
                    Some(PictureRing { side, cell, cells: HashMap::new(), layers, bind, newest: count as usize - 1 });
            }
            let ring = self.picture_rings[ring_index].as_mut().expect("made above");
            let count = ring.layers.len();
            let newest = ring.newest;
            ring.newest = (newest + 1) % count;
            let share = 1.0 / ring.side as f32;
            for (plan, level, key) in wants {
                let free = ring.cells.len() as u32;
                let (at, kept, last) = ring.cells.entry(*key).or_insert((free, 0, [0.0; 2]));
                let before = *kept;
                *kept = (*kept + 1).min(count);
                // as in `effect_step`: an input is kept before it is read, an output after
                let (opacity, mode) = if ring_index == 1 { (*kept, ring.newest) } else { (before, newest) };
                let values = &mut self.values[plans[*plan].2 + level];
                let cell = [(*at % ring.side) as f32 * share, (*at / ring.side) as f32 * share, share];
                *values = values.frames(opacity, mode).history_cell(cell).after(last);
                remembers.push((*level, *plan, ring_index, *at));
            }
        }
        remembers
    }

    /// A ring of frames for an effect: its own last output at the composition's size, or its last
    /// `PAST_FRAMES` inputs at most `PAST_WIDTH` wide.
    pub(crate) fn make_frames(&self, memory: Memory) -> Frames {
        let (count, size) = if memory == Memory::Input {
            let width = self.size.0.min(PAST_WIDTH);
            (PAST_FRAMES, (width, (self.size.1 * width / self.size.0).max(1)))
        } else {
            (1, self.size)
        };
        let (layers, bind, ring) = self.make_viewed_ring(count, size, PREVIEW_FORMAT);
        Frames { last: [0.0; 2], bind, ring, layers, newest: count as usize - 1, kept: 0 }
    }

    /// The one frame a patch's Last frame node keeps, in `WORK_FORMAT`: a picture goes round a loop over and over, and
    /// 8 bits' rounding would add up to bands and leave ghosts no Fade takes to black.
    pub(crate) fn make_loop_frame(&self) -> Frames {
        let (layers, bind, ring) = self.make_viewed_ring(1, self.size, WORK_FORMAT);
        Frames { last: [0.0; 2], bind, ring, layers, newest: 0, kept: 0 }
    }

    /// `count` texture layers of `size`: a view of each to draw into, and all of them bound to read.
    pub(crate) fn make_ring(&self, count: u32, size: (u32, u32), format: wgpu::TextureFormat) -> (Vec<wgpu::TextureView>, wgpu::BindGroup) {
        let (layers, bind, _) = self.make_viewed_ring(count, size, format);
        (layers, bind)
    }

    /// `make_ring`, and all the layers as one view.
    fn make_viewed_ring(
        &self,
        count: u32,
        (width, height): (u32, u32),
        format: wgpu::TextureFormat,
    ) -> (Vec<wgpu::TextureView>, wgpu::BindGroup, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: count },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let layers = (0..count)
            .map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let ring = texture
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&ring) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
        ];
        // a particle state is read texel by texel, with no sampler
        let (layout, entries) =
            if format == PARTICLE_FORMAT { (&self.particle_bind_layout, &entries[..1]) } else { (&self.history_bind_layout, &entries[..]) };
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries });
        (layers, bind, ring)
    }
}
