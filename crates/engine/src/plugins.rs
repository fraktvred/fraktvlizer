//! FFGL effects in a chain and sources (`ffgl.rs`): each effect in a place of a chain that plays,
//! and each clip playing a source (its `generator` an `ffgl::kind`), has a helper of its own
//! (`Slot`), started on a thread of its own so the render thread never waits, and dropped (its
//! helper killed) once it is not drawn; a clip going out of a transition keeps its helpers. An
//! effect's step (`Step::Plugin`) draws the layer so far into the helper's input and shows its
//! newest output; until the plugin has drawn one, or once it stopped, the layer passes through as
//! it was. A source's (`Step::PluginSource`) gives the helper a frame without a picture and draws
//! its newest output, transparent until there is one.
//!
//! The thumbnails engine (`Engine::plugins_in_pictures`) runs them too, so Jam's tiles show what a
//! plugin does: a helper per picture slot and place, as on the output, its output a batch or two
//! behind. A picture whose plugin has not answered at all is reported not drawn, so it is asked for
//! again (`plugin_shown`); one showing the answer for an earlier clip (an edit, a Morph) is drawn,
//! but `picture_behind`, so a still is drawn again until it shows its own clip. At most
//! `PICTURE_HELPERS` run there at once; a picture past them is drawn without its plugin and behind
//! until a helper is free (one no picture drew is dropped after `PICTURE_SWEEP`). Never Try again
//! or the status bar's problems: those are the output's, so late frames don't stop a picture's
//! helper either (`Helper::be_patient`). The looks thread and the 3D view leave
//! plugins out (shortcut: Jam's profile learns from looks measured without their plugins; give the
//! looks thread helpers if plugin tiles are judged wrongly).
use super::*;
use std::hash::{Hash, Hasher};

/// An FFGL effect's place: its chain and its place there.
pub(crate) type PluginKey = (Chain, usize);

/// The most helpers a pictures engine keeps: two Jam rounds' tiles each with a plugin, and a few
/// thumbnails (a guess; each is a process with an OpenGL context).
const PICTURE_HELPERS: usize = 20;
/// A pictures engine drops the helpers no picture drew within this long: a batch holds only some
/// pictures, so it can't sweep after each.
const PICTURE_SWEEP: std::time::Duration = std::time::Duration::from_secs(5);
/// Frames that may be with a helper when its picture's clip changes (one copied, one away), so the
/// output after them is the new clip's.
const IN_FLIGHT: u64 = 2;

/// What a picture is, so its plugins' slots tell when the clip changed (a still thumbnail is drawn
/// once more after an edit, and must not keep the plugin's picture of the clip before).
pub(crate) fn fingerprint(clip: &Clip) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{clip:?}").hash(&mut hasher);
    hasher.finish()
}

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
    /// In a pictures engine: the picture last drawn (`fingerprint`), and the frames the helper must
    /// have finished before its output shows that picture.
    fingerprint: u64,
    ready_at: u64,
}

enum State {
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    Starting(std::sync::mpsc::Receiver<Result<ffgl::Helper, String>>),
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    Running(Box<ffgl::Helper>),
    Failed(String),
}

impl Slot {
    fn start(file: &str) -> Slot {
        let generation = ffgl::generation();
        let state = match ffgl::usable(file) {
            None => State::Failed(ffgl::why_not(file)),
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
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
            #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
            Some(_) => State::Failed("FFGL plugins do not run on this system yet".into()),
        };
        Slot {
            file: file.to_string(),
            state,
            generation,
            values: Vec::new(),
            time: (0.0, 0.0, 0.0),
            owed: false,
            fingerprint: 0,
            ready_at: 0,
        }
    }

    /// Frames the plugin has finished.
    fn finished(&self) -> u64 {
        match &self.state {
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Running(helper) => helper.finished,
            _ => 0,
        }
    }

    /// Whether a picture through this slot shows anything of the plugin's: an answer, for this clip
    /// or one before it, or, once it can't give one, the picture passed through.
    fn shown(&self) -> bool {
        match &self.state {
            State::Failed(_) => true,
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Starting(_) => false,
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Running(helper) => helper.health() != &ffgl::Health::Running || helper.output().is_some(),
        }
    }

    /// Whether the answer shown is still of a clip before this one (`ready_at`).
    fn behind(&self) -> bool {
        match &self.state {
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Running(helper) => helper.health() == &ffgl::Health::Running && helper.finished < self.ready_at,
            _ => false,
        }
    }

    /// Why it draws nothing, if it is not starting or running.
    fn problem(&self) -> Option<String> {
        match &self.state {
            State::Failed(why) => Some(why.clone()),
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Running(helper) => match helper.health() {
                ffgl::Health::Stopped(why) => Some(why.clone()),
                ffgl::Health::Running => None,
            },
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            State::Starting(_) => None,
        }
    }
}

impl Engine {
    /// The step of the FFGL plugin in the file `file` at `key`, with the values `params`: an effect on
    /// the layer so far, or a `source` drawing the clip's own picture. False, and no step, for a
    /// picture past `PICTURE_HELPERS`.
    pub(crate) fn plugin_step(&mut self, params: &[Param], file: &str, key: PluginKey, signals: &Signals, source: bool) -> bool {
        self.carry_plugin_into_fade(key);
        if self.plugins_in_pictures && !self.plugins.contains_key(&key) && self.plugins.len() >= PICTURE_HELPERS {
            return false;
        }
        self.plugins.mark(&key);
        let slot = self.plugins.entry(key).or_insert_with(|| Slot::start(file));
        if slot.file != file {
            *slot = Slot::start(file);
        }
        slot.values = params.iter().map(|param| param.at(signals)).collect();
        slot.time = (f64::from(signals.seconds), signals.bpm, (signals.beat / crate::beats_per_bar()).rem_euclid(1.0));
        if self.plugins_in_pictures && slot.fingerprint != self.picture_fingerprint {
            slot.fingerprint = self.picture_fingerprint;
            slot.ready_at = slot.finished() + IN_FLIGHT + 1;
        }
        let frame = self.frame;
        self.step(if source { Step::PluginSource(key) } else { Step::Plugin(key) }, frame);
        true
    }

    /// A clip going out of a transition keeps its plugins' helpers, as `carry_into_fade` keeps its
    /// frames: a new helper would show nothing (a source) or pass the layer through (an effect) for
    /// as long as it takes to start.
    fn carry_plugin_into_fade(&mut self, key: PluginKey) {
        let (Chain::Clip(layer, column), place) = key else { return };
        if !going_out(column) || self.plugins.contains_key(&key) {
            return;
        }
        let own = |other: &PluginKey| match other {
            (Chain::Clip(l, other), p) if *l == layer && *p == place => {
                if column == FADING {
                    !going_out(*other)
                } else {
                    *other == column + 1
                }
            }
            _ => false,
        };
        if let Some(from) = self.plugins.keys().find(|other| own(other)).copied() {
            let slot = self.plugins.remove(&from).expect("found above");
            self.plugins.insert(key, slot);
        }
    }

    /// Whether the picture's plugin at `key` shows anything of the plugin's yet (`Slot::shown`); a
    /// picture past the helpers (no slot) is drawn without it, and `plugin_behind`.
    pub(crate) fn plugin_shown(&self, key: &PluginKey) -> bool {
        self.plugins.get(key).is_none_or(Slot::shown)
    }

    /// Whether the picture's plugin at `key` shows an earlier clip, or none for want of a helper:
    /// the picture is kept, but not as a still that is done (`Engine::picture_behind`).
    pub(crate) fn plugin_behind(&self, key: &PluginKey) -> bool {
        self.plugins.get(key).is_none_or(Slot::behind)
    }

    /// Whether the last batch drew the picture of `slot` with a plugin's answer of an earlier clip,
    /// without a plugin for want of a helper, or without an effect whose pipeline was still building:
    /// show it, but draw it again, as a still too.
    pub fn picture_behind(&self, slot: (usize, usize)) -> bool {
        self.pictures_behind.contains(&slot)
    }

    /// Before a batch of pictures: what the helpers answered, a scan's news, and, every
    /// `PICTURE_SWEEP`, the helpers no picture drew since dropped.
    pub(crate) fn tend_picture_plugins(&mut self) {
        self.poll_plugin_slots(&[]);
        if self.plugins_swept.elapsed() > PICTURE_SWEEP {
            self.plugins.sweep();
            self.plugins_swept = Instant::now();
        }
    }

    /// Before a frame is planned: start again what was asked to (Try again) or what a new scan may
    /// have found, take in helpers that started, and what each helper answered.
    pub(crate) fn poll_plugins(&mut self) {
        self.poll_plugin_slots(&ffgl::take_retries());
    }

    fn poll_plugin_slots(&mut self, retries: &[String]) {
        let generation = ffgl::generation();
        for slot in self.plugins.values_mut() {
            let missing = matches!(slot.state, State::Failed(_)) && slot.generation != generation;
            if missing || retries.contains(&slot.file) {
                *slot = Slot::start(&slot.file);
            }
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            match &mut slot.state {
                State::Starting(started) => match started.try_recv() {
                    Ok(Ok(mut helper)) => {
                        if self.plugins_in_pictures {
                            helper.be_patient();
                        }
                        slot.state = State::Running(Box::new(helper));
                    }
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

    /// The source at `key`: its helper given a frame to draw when it can take one (the input left as it
    /// is, a source reads none), and its newest picture into `into`, transparent while it has none or
    /// once it stopped.
    pub(crate) fn encode_plugin_source(&mut self, encoder: &mut wgpu::CommandEncoder, key: &PluginKey, into: Place, slot: Option<u32>) {
        let (_, output) = self.plugin_views(key);
        let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
        let Some(view) = output else {
            drop(begin_with(encoder, self.view_at(into), Some(wgpu::Color::TRANSPARENT), writes));
            return;
        };
        let shown = blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler);
        let mut drawing = begin_over(encoder, self.view_at(into), writes);
        drawing.set_pipeline(&self.three.keep);
        drawing.set_bind_group(0, &shown, &[]);
        drawing.draw(0..3, 0..1);
    }

    /// A picture's plugin step at `key` (`render_pictures`): an effect's `cell` (the cell of the bind
    /// group the values at the offset name, the whole cell, as a plugin picture draws at full size)
    /// into the helper's input when it takes a frame (a source's input is left as it is), and the
    /// newest output to show; None while there is none, to pass the cell on as it is (an effect) or
    /// leave it clear (a source).
    pub(crate) fn encode_picture_plugin(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        key: &PluginKey,
        cell: Option<(&wgpu::BindGroup, &[u32])>,
    ) -> Option<wgpu::BindGroup> {
        let (input, output) = self.plugin_views(key);
        if let (Some(input), Some((read, offset))) = (&input, cell) {
            let mut drawing = begin_over(encoder, input, None);
            drawing.set_pipeline(&self.picture_cell_pipeline);
            drawing.set_bind_group(0, &self.uniform.1, offset);
            drawing.set_bind_group(1, read, &[]);
            drawing.draw(0..3, 0..1);
        }
        output.map(|view| blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler))
    }

    /// The helper's input to draw this frame into (when it can take one) and its newest output.
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    fn plugin_views(&mut self, key: &PluginKey) -> (Option<wgpu::TextureView>, Option<wgpu::TextureView>) {
        let Some(slot) = self.plugins.get_mut(key) else { return (None, None) };
        let State::Running(helper) = &mut slot.state else { return (None, None) };
        let input = helper.input(&self.device, self.size.0, self.size.1).map(|texture| texture.create_view(&Default::default()));
        slot.owed |= input.is_some();
        (input, helper.output().map(|texture| texture.create_view(&Default::default())))
    }

    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    fn plugin_views(&mut self, _: &PluginKey) -> (Option<wgpu::TextureView>, Option<wgpu::TextureView>) {
        (None, None)
    }

    /// After a submission: each helper whose input it drew into is told the frame may go.
    pub(crate) fn plugins_submitted(&mut self) {
        for slot in self.plugins.values_mut().filter(|slot| slot.owed) {
            slot.owed = false;
            #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
            if let State::Running(helper) = &mut slot.state {
                let (time, bpm, bar_phase) = slot.time;
                helper.copied(&self.queue, slot.values.clone(), time, bpm, bar_phase);
            }
        }
    }
}
