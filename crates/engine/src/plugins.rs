//! FFGL effects in a chain (`ffgl.rs`): each effect in a place of a chain that plays has a helper
//! of its own (`Slot`), started on a thread of its own so the render thread never waits, and
//! dropped (its helper killed) once the effect is not drawn. Its step (`Step::Plugin`) draws the
//! layer so far into the helper's input and shows its newest output; until the plugin has drawn
//! one, or once it stopped, the layer passes through as it was.
//!
//! Plugins run in the show alone: pictures (thumbnails, Jam's tiles, looks) leave them out
//! (shortcut: a helper per picture would be many; Jam offers plugins since 2026-12-04, so a tile
//! adding one shows the look without it, named only in its label: give the pictures thread a
//! helper per plugin file next, before FFGL sources, whose thumbnails would be black).
use super::*;

/// An FFGL effect's place: its chain and its place there.
pub(crate) type PluginKey = (Chain, usize);

/// One FFGL effect playing, and its helper.
pub(crate) struct Slot {
    /// The plugin's file, as the show names it.
    file: String,
    state: State,
    /// The scan the slot was started from (`ffgl::generation`), so one missing then is looked for again.
    generation: u64,
    /// This frame's values (the show's 0..1), time in seconds, tempo and place in the bar.
    values: Vec<f32>,
    time: (f64, f32, f32),
    /// The layer was drawn into the helper's input: `copied` is owed once it is submitted.
    owed: bool,
}

enum State {
    #[cfg(target_os = "macos")]
    Starting(std::sync::mpsc::Receiver<Result<ffgl::Helper, String>>),
    #[cfg(target_os = "macos")]
    Running(Box<ffgl::Helper>),
    Failed(String),
}

impl Slot {
    fn start(file: &str) -> Slot {
        let generation = ffgl::generation();
        let state = match ffgl::usable(file) {
            None => State::Failed(ffgl::why_not(file)),
            #[cfg(target_os = "macos")]
            Some((path, _)) => {
                let (tell, started) = std::sync::mpsc::channel();
                let spawned = std::thread::Builder::new().name("ffgl start".into()).spawn(move || {
                    let _ = tell.send(ffgl::Helper::start(&path));
                });
                match spawned {
                    Ok(_) => State::Starting(started),
                    Err(e) => State::Failed(format!("no thread to start the plugin: {e}")),
                }
            }
            #[cfg(not(target_os = "macos"))]
            Some(_) => State::Failed("FFGL plugins do not run on this system yet".into()),
        };
        Slot { file: file.to_string(), state, generation, values: Vec::new(), time: (0.0, 0.0, 0.0), owed: false }
    }

    /// Why it draws nothing, if it is not starting or running.
    fn problem(&self) -> Option<String> {
        match &self.state {
            State::Failed(why) => Some(why.clone()),
            #[cfg(target_os = "macos")]
            State::Running(helper) => match helper.health() {
                ffgl::Health::Stopped(why) => Some(why.clone()),
                ffgl::Health::Running => None,
            },
            #[cfg(target_os = "macos")]
            State::Starting(_) => None,
        }
    }
}

impl Engine {
    /// The step of the FFGL effect `effect` (in the file `file`) at `at`; none without `at` (a picture).
    pub(crate) fn plugin_step(&mut self, effect: &Effect, file: &str, at: Option<(Chain, usize)>, signals: &Signals) {
        let Some(key) = at else { return };
        self.plugins.mark(&key);
        let slot = self.plugins.entry(key).or_insert_with(|| Slot::start(file));
        if slot.file != file {
            *slot = Slot::start(file);
        }
        slot.values = effect.params.iter().map(|param| param.at(signals)).collect();
        slot.time = (f64::from(signals.seconds), signals.bpm, (signals.beat / crate::beats_per_bar()).rem_euclid(1.0));
        let frame = self.frame;
        self.step(Step::Plugin(key), frame);
    }

    /// Before a frame is planned: start again what was asked to (Try again) or what a new scan may
    /// have found, take in helpers that started, and what each helper answered.
    pub(crate) fn poll_plugins(&mut self) {
        let retries = ffgl::take_retries();
        let generation = ffgl::generation();
        for slot in self.plugins.values_mut() {
            let missing = matches!(slot.state, State::Failed(_)) && slot.generation != generation;
            if missing || retries.contains(&slot.file) {
                *slot = Slot::start(&slot.file);
            }
            #[cfg(target_os = "macos")]
            match &mut slot.state {
                State::Starting(started) => match started.try_recv() {
                    Ok(Ok(helper)) => slot.state = State::Running(Box::new(helper)),
                    Ok(Err(why)) => slot.state = State::Failed(why),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => slot.state = State::Failed("the plugin did not start".into()),
                },
                State::Running(helper) => helper.poll(&self.device),
                State::Failed(_) => {}
            }
        }
    }

    /// After a frame is planned: drop the plugins it did not draw, and say what is wrong with the rest.
    pub(crate) fn sweep_plugins(&mut self) {
        self.plugins.sweep();
        let problems = self.plugins.values().filter_map(|slot| Some(ffgl::Problem { file: slot.file.clone(), why: slot.problem()? }));
        let mut problems: Vec<_> = problems.collect();
        problems.sort_by(|a, b| (&a.file, &a.why).cmp(&(&b.file, &b.why)));
        problems.dedup();
        ffgl::set_problems(problems);
    }

    /// The plugin at `key`: the layer at `from` into its input when it can take a frame, and its newest
    /// picture (or, without one, the layer as it was) into `into`; `slot` is its GPU timing's.
    pub(crate) fn encode_plugin(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        key: &PluginKey,
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        let (input, output) = self.plugin_views(key);
        let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
        if let Some(input) = &input {
            let mut drawing = begin_over(encoder, input, None);
            drawing.set_pipeline(&self.three.keep);
            drawing.set_bind_group(0, self.bind_at(from), &[]);
            drawing.draw(0..3, 0..1);
        }
        let shown = output.map(|view| blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler));
        let mut drawing = begin_over(encoder, self.view_at(into), writes);
        drawing.set_pipeline(&self.three.keep);
        drawing.set_bind_group(0, shown.as_ref().unwrap_or_else(|| self.bind_at(from)), &[]);
        drawing.draw(0..3, 0..1);
    }

    /// The helper's input to draw this frame into (when it can take one) and its newest output.
    #[cfg(target_os = "macos")]
    fn plugin_views(&mut self, key: &PluginKey) -> (Option<wgpu::TextureView>, Option<wgpu::TextureView>) {
        let Some(slot) = self.plugins.get_mut(key) else { return (None, None) };
        let State::Running(helper) = &mut slot.state else { return (None, None) };
        let input = helper.input(&self.device, self.size.0, self.size.1).map(|texture| texture.create_view(&Default::default()));
        slot.owed |= input.is_some();
        (input, helper.output().map(|texture| texture.create_view(&Default::default())))
    }

    #[cfg(not(target_os = "macos"))]
    fn plugin_views(&mut self, _: &PluginKey) -> (Option<wgpu::TextureView>, Option<wgpu::TextureView>) {
        (None, None)
    }

    /// After a submission: each helper whose input it drew into is told the frame may go.
    pub(crate) fn plugins_submitted(&mut self) {
        for slot in self.plugins.values_mut().filter(|slot| slot.owed) {
            slot.owed = false;
            #[cfg(target_os = "macos")]
            if let State::Running(helper) = &mut slot.state {
                let (time, bpm, bar_phase) = slot.time;
                helper.copied(&self.queue, slot.values.clone(), time, bpm, bar_phase);
            }
        }
    }
}
