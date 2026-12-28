//! A clip as the passes that draw it: its source, its effect chain, gliding stepped values and summed turns,
//! and how a fading clip carries on.

use super::*;

/// One render pass of a frame. A layer is a Generator, a Patch (by its graph's
/// `Patch::shape_hash`) or a Video (by its path), then its Effects (clip's
/// first, then the layer's), then a Composite onto the composition.
#[derive(Clone)]
pub(crate) enum Step {
    /// A generator, with the frames it keeps if it reads its own last one (`GeneratorDef::memory`).
    Generator(usize, Option<FramesKey>),
    /// A patch, with what its nodes that keep frames copy into them this render (empty in pictures, as one shader),
    /// and the camera its Camera node shows (None: the one Settings chose).
    Patch(u64, Vec<PatchRemember>, Option<String>),
    /// A source step (an image, a text, a clear for nothing to show) drawn into a layer of the next patch's media
    /// (`Patch::media_layers`) instead of the layer so far.
    IntoMedia(Box<Step>, usize),
    /// Pass `.1` of the next patch's graph `.0` drawn its own way (`patch::Way`) instead of with its shader at the
    /// patch's size. Its values are a chain effect's own, or the patch's for a generator drawn smaller.
    IntoPass(u64, usize, patch::Way),
    Video(VideoKey),
    /// A still picture, by its file's path (`Engine::stills`).
    Image(String),
    Text(TextKey),
    /// A clip playing from outside the app, drawn by the camera's pipeline from its feed's texture, of
    /// its camera or Kinect (None: the default).
    Camera(crate::Feed, Option<String>),
    /// A 3D clip: the picture its mesh pass drew this frame, by the pass's place (`three/draw.rs`).
    Object(usize),
    /// An effect, with the frames it keeps if it reads earlier ones, and the Kinect it reads the depth of
    /// (`EffectDef::reads_depth`; None: the first).
    Effect(usize, Option<FramesKey>, Option<String>),
    /// A run of point-wise effects drawn as one pass (`fused.rs`): its pipeline's key and the effects, in order.
    Fused(u64, Vec<usize>),
    /// An FFGL effect, drawn by its helper (`plugins.rs`).
    Plugin(crate::plugins::PluginKey),
    /// An FFGL source, drawn by its helper as a clip's own picture (`plugins.rs`): transparent until it answers.
    PluginSource(crate::plugins::PluginKey),
    /// Copy the layer so far into a layer of an effect's frames.
    Remember(FramesKey, usize),
    /// Blend the layer so far onto the composition, the open group or a part.
    Composite(Blend, Base),
    /// Start a group (its texture transparent black) or a part (black, as a composition's background).
    Clear(Base),
    /// Copy the composition (or the open group, or a part) so far into the layer, for effects to work on it.
    Grab(Base),
    /// Keep the layer so far (the clip going out) in the fade texture.
    Keep,
    /// Mix the kept clip into the layer so far (the clip coming in).
    Transition,
    /// Master opacity, on the composition or a part.
    Dim(Base),
    /// The master strobe's flash colour over all of the composition or a part (`StrobeShows::Flash`).
    Flash(Base),
}

impl Step {
    /// The pass's name in the GPU timings.
    pub(crate) fn label(&self) -> String {
        let base = |base: &Base| match base {
            Base::Comp => "composition",
            Base::Group => "group",
            Base::Part(_) => "part",
        };
        match self {
            Step::Generator(index, _) => GENERATORS[*index].name.to_string(),
            Step::Patch(..) => "Patch".into(),
            Step::IntoMedia(_, layer) => format!("Patch media {}", layer + 1),
            // "Patch…", so the editor's patch GPU time counts it
            Step::IntoPass(_, pass, _) => format!("Patch pass {}", pass + 1),
            Step::Video((layer, _, _, _)) => format!("Video, layer {}", layer + 1),
            Step::Image(_) => "Image".into(),
            Step::Text(_) => "Text".into(),
            Step::Camera(feed, _) => feed.name().into(),
            Step::Object(_) => "3D".into(),
            Step::Effect(index, ..) => EFFECTS[*index].name.to_string(),
            Step::Fused(_, effects) => effects.iter().map(|index| EFFECTS[*index].name).collect::<Vec<_>>().join(" + "),
            Step::Plugin(_) => "FFGL plugin".into(),
            Step::PluginSource(_) => "FFGL source".into(),
            Step::Remember((_, GENERATOR_PLACE, index), _) => format!("Keep frame for {}", GENERATORS[*index].name),
            Step::Remember((_, _, index), _) => format!("Keep frame for {}", EFFECTS[*index].name),
            Step::Composite(blend, onto) => format!("{} onto {}", blend.name(), base(onto)),
            Step::Clear(onto) => format!("Clear {}", base(onto)),
            Step::Grab(from) => format!("Copy {}", base(from)),
            Step::Keep => "Keep outgoing clip".into(),
            Step::Transition => "Transition".into(),
            Step::Dim(onto) => format!("Master dim {}", base(onto)),
            Step::Flash(onto) => format!("Strobe flash {}", base(onto)),
        }
    }

    /// The FFGL plugin's place, for an effect or source its helper draws.
    pub(crate) fn plugin(&self) -> Option<&crate::plugins::PluginKey> {
        match self {
            Step::Plugin(key) | Step::PluginSource(key) => Some(key),
            _ => None,
        }
    }

    /// Whether the pass reads or draws `base`.
    pub(crate) fn touches(&self, base: Base) -> bool {
        matches!(self, Step::Composite(_, b) | Step::Clear(b) | Step::Grab(b) | Step::Dim(b) | Step::Flash(b) if *b == base)
    }
}

/// What a layer is drawn onto: the composition, the group it belongs to, or a part a slice shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Base {
    Comp,
    Group,
    Part(Part),
}

/// Where an effect sits, so each keeps its own frames: a clip's chain by its slot (layer, column),
/// a layer's, a group's (once for the composition, once more for each part it is drawn into),
/// the composition's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Chain {
    Clip(usize, usize),
    Layer(usize),
    Group(usize, Option<Part>),
    Comp,
}

/// An effect's frames: its chain, its place in it, and which effect (so another effect in that
/// place starts afresh). A generator's: its clip, `GENERATOR_PLACE`, and which generator.
pub(crate) type FramesKey = (Chain, usize, usize);

pub(crate) const GENERATOR_PLACE: usize = usize::MAX;

/// A 3D clip's Post row's place is this plus its child's id: clear of the clip's own effects, and
/// kept by the row through a reorder, so Trails keeps its frames.
pub(crate) const POST_PLACE: usize = 1 << 40;

/// The place of the frames a patch's node keeps, before its node id (`Engine::patch_frames`).
pub(crate) const PATCH_PLACE: usize = 1 << 41;

/// A copy into the frames a patch's node keeps (`Patch::remembering`): the picture `from` (a pass, or a layer of
/// the media) into layer `layer` of `key`, before pass `pass` draws (its input, for `past`) or after it (its own,
/// for `prev`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PatchRemember {
    pub(crate) pass: usize,
    pub(crate) key: FramesKey,
    pub(crate) layer: usize,
    pub(crate) from: patch::Drawn,
    pub(crate) before: bool,
}

/// The values a clip's gliding parameters (`GeneratorDef::glides`, `EffectDef::glides`) last went to
/// the shader with, and the `Signals::seconds` of then.
pub(crate) struct Glide {
    pub(crate) values: [f32; MOST_VALUES],
    pub(crate) seconds: f32,
}

/// Ease the gliding parameters in `all` (by position) from where they last were towards their value
/// now, settling in about 0.3 s: a stepped setting whose shader morphs then changes in a short morph
/// whatever moved it (a slider that snaps, a key, the Agent). A modulated one does not glide: its
/// shader already morphs along a smooth modulation, and a square LFO's beat-synced flip stays sharp. A new glide, or a clock that went back
/// or skipped over a second (a pause, a clip not drawn for a while), starts at the value.
pub(crate) fn glide(glide: &mut Option<Glide>, all: &mut [f32; MOST_VALUES], glides: impl Fn(usize) -> bool, seconds: f32) {
    let last = glide.get_or_insert(Glide { values: *all, seconds });
    let dt = seconds - last.seconds;
    let ease = if (0.0..=1.0).contains(&dt) { 1.0 - (-dt / 0.1).exp() } else { 1.0 };
    last.seconds = seconds;
    for (index, value) in all.iter_mut().enumerate().filter(|(index, _)| glides(*index)) {
        last.values[index] += (*value - last.values[index]) * ease;
        *value = last.values[index];
    }
}

/// Put each gliding parameter (by position) on its nearest step, as the WGSL rounded it before it
/// morphed: a MIDI knob, the Agent, Dice or an old show can leave one between steps, which would
/// otherwise rest as a half-morph the value box does not name. Morphs happen only on the way.
pub(crate) fn on_steps(all: &mut [f32; MOST_VALUES], gliding: impl Fn(usize) -> bool, reading: impl Fn(usize) -> Reading) {
    for (index, value) in all.iter_mut().enumerate().filter(|(index, _)| gliding(*index)) {
        *value = reading(index).snap(*value);
    }
}

/// A turning generator's turn so far, in its own units (Tunnel lines: lines), the beat of the last
/// frame and the step the beat took then.
pub(crate) struct Turn {
    pub(crate) lanes: f64,
    pub(crate) beat: f32,
    pub(crate) step: f32,
}

/// Patch slots that are not a column: a clip held from another deck, and a clip going out in a
/// transition, so each keeps its own last good shader. A transition interrupted under the running
/// one draws its clip going out at `FADING - depth` (`Fade::under`).
pub(crate) const HELD: usize = usize::MAX;

pub(crate) const FADING: usize = usize::MAX - 1;

/// Whether a slot's column is a clip going out of a transition, at any depth.
pub(crate) fn going_out(column: usize) -> bool {
    (FADING - transition::MOST_UNDER..=FADING).contains(&column)
}

impl Engine {
    /// The passes that draw a clip's own picture and its effects into the layer, or false (and no
    /// pass) when it cannot be drawn this frame: a video that would not open, a patch that never
    /// compiled, a generator this build does not have. `slot` keys a patch's last good version.
    /// `remember` is false for a picture: its effects that read earlier frames are left out.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn clip_steps(
        &mut self,
        clip: &Clip,
        slot: (usize, usize),
        clock: Option<Clock>,
        base: Base,
        remember: bool,
        signals: &Signals,
        playing_videos: &mut Vec<VideoKey>,
    ) -> bool {
        // a shape effect lights the output's slices; it has no picture to draw here
        if clip.shape.is_some() {
            return false;
        }
        if clip.fx {
            // an effect clip works on what is drawn under it, and the layer's opacity mixes it in
            self.step(Step::Grab(base), self.frame);
        } else if let Some(id) = clip.object {
            if !self.object_step(id, slot.0, signals) {
                return false;
            }
        } else if let Some(folder) = clip.video.as_deref().filter(|path| is_still(path)) {
            let param = |i: usize| clip.params.get(i).map_or(IMAGE_PARAMS[i].1, |param| param.at(signals));
            let Some((step, values)) = self.still_step(folder, &param, signals.beat) else { return false };
            self.step(step, values);
        } else if let Some(path) = &clip.video {
            let Some((step, values)) = self.video_step((slot, path, None), &clip.transport, clock, signals, playing_videos) else {
                return false;
            };
            self.step(step, values);
        } else if let Some(text) = &clip.text {
            let param = |i: usize| clip.params.get(i).map_or(TEXT_PARAMS[i].1, |param| param.at(signals));
            let Some((step, values)) = self.text_step(text, &param, signals) else { return false };
            self.step(step, values);
        } else if let Some(feed) = clip.feed {
            let defaults = feed.params();
            // up to 9: a depth picture's band (`DEPTH_FRAGMENT`) sits past its own values
            let params: Vec<f32> = (0..defaults.len().max(9))
                .map(|i| clip.params.get(i).map_or(defaults.get(i).map_or(0.0, |d| d.1), |param| param.at(signals)))
                .collect();
            // only a layer's draw chooses the depth camera's mode: a Narrow clip's thumbnail must not switch the stream
            let mode = self.drawing_for.and_then(|_| crate::depth::mode_asked(feed, &params));
            self.update_feed(feed, mode, clip.device.as_deref());
            if feed == crate::Feed::Depth && params[crate::depth::DEPTH_PEOPLE] >= 0.5 {
                crate::depth::want_people(clip.device.as_deref());
            }
            // the depth's Colour, View and People in `u.q[0]`, the band in `u.q[1]` and its tint in `u.own[0]`
            let values = self.frame.p([params[0], params[1], params[2], params[3]]).q(&params[4..9]).own(&clip.colours, signals);
            self.step(Step::Camera(feed, clip.device.clone()), values);
        } else if let Some(patch) = &clip.patch {
            // a picture is drawn once and kept, so it waits for the words' font; the output plays on without them
            if !remember && patch.nodes.iter().filter_map(|node| node.text.as_ref()).any(crate::Text::font_loading) {
                return false;
            }
            // a patch that does not compile right now keeps playing as it last did
            let Some(mut graph) = self.patch_shader(slot, patch) else { return false };
            // drawn in passes once they are built: on the output, and in pictures (`render_pictures`)
            if graph == patch.shape_hash() {
                self.want_patch_split(graph, patch);
            }
            if remember {
                graph = self.patch_keeping_frames(slot, graph);
            }
            let camera = patch.nodes.iter().find(|node| node.kind == crate::CAMERA_NODE).map(|node| node.device.clone());
            if let Some(camera) = &camera {
                self.update_feed(crate::Feed::Camera, None, camera.as_deref());
            }
            // a Video node follows the clip's own play state: its launch, hold and retrigger
            let playing = (slot, clock, &clip.transport);
            self.patch_media_steps(graph, patch, playing, remember, signals, playing_videos);
            let values = self.frame.q(&patch.values(signals));
            let (values, remembers) = if remember { self.patch_frames(graph, slot, values) } else { (values, Vec::new()) };
            // pictures draw every pass with its own shader
            if remember {
                self.patch_way_steps(graph, patch, values, signals);
            }
            self.step(Step::Patch(graph, remembers, camera.flatten()), values);
        } else if let Some((_, file)) = ffgl::parse(&clip.generator) {
            // planned from the first frame, so its helper gets frames to answer; an engine that leaves plugins
            // out (the looks, the 3D view) has nothing to draw for it
            let key = (Chain::Clip(slot.0, slot.1), GENERATOR_PLACE);
            if !(remember || self.plugins_in_pictures) || !self.plugin_step(&clip.params, file, key, signals, true) {
                return false;
            }
        } else {
            // a show file can name a generator or effect this build does not have: draw nothing for it
            let Some(generator) = GENERATORS.iter().position(|def| def.name == clip.generator) else { return false };
            // not built yet: the clip is not drawn for a frame or two
            let simulates = GENERATORS[generator].simulates();
            if !self.pipelines.ready(Key::Generator(generator))
                || (simulates && !self.pipelines.ready(Key::Simulation(generator)))
                || (GENERATORS[generator].particles() && !self.pipelines.ready(Key::Particles(generator)))
            {
                return false;
            }
            // the first four go in `u.p`, the rest in `u.q[0]` to `u.q[2]` (`Values::params`)
            let mut all = [0.0; MOST_VALUES];
            for (slot, (_, default)) in all.iter_mut().zip(GENERATORS[generator].params) {
                *slot = *default;
            }
            for (slot, param) in all.iter_mut().zip(&clip.params) {
                *slot = param.at(signals);
            }
            let key = (Chain::Clip(slot.0, slot.1), GENERATOR_PLACE, generator);
            let modulated = |index: usize| clip.params.get(index).is_some_and(|param| param.modulation.is_some());
            let gliding = |index: usize| GENERATORS[generator].glides(index) && !modulated(index);
            on_steps(&mut all, gliding, |index| GENERATORS[generator].reading(index));
            if remember {
                self.glide(key, &mut all, gliding, signals.seconds);
            }
            let values = self.frame.params(&all).own(&clip.colours, signals);
            if simulates || GENERATORS[generator].memory() {
                self.carry_into_fade(key);
            }
            if simulates {
                // pictures simulate too: the state is a texture of its own, not a cell of the atlas
                // turned first: a particle generator's dots pass may turn too (Scope)
                let values = values.turned(self.turn(generator, slot, &all, signals));
                let kinect = GENERATORS[generator].reads_depth().then(|| clip.device.clone()).flatten();
                if GENERATORS[generator].reads_depth() {
                    self.update_feed(crate::Feed::Depth, None, kinect.as_deref());
                }
                if GENERATORS[generator].people_value().is_some_and(|at| all[at] >= 0.5) {
                    crate::depth::want_people(kinect.as_deref());
                }
                self.queue_sim(key, values, &all, remember, kinect);
                self.step(Step::Generator(generator, Some(key)), values);
            } else if GENERATORS[generator].memory() && remember {
                // without `remember` (a picture) its frames are `render_pictures`'s to set
                let (newest, kept, next) = self.next_frame(key, Memory::Output);
                let frames = self.frames.get_mut(&key).expect("made by next_frame");
                let values = values.frames(kept, newest).after(&mut frames.last);
                let values = values.turned(self.turn(generator, slot, &all, signals));
                self.step(Step::Generator(generator, Some(key)), values);
                self.step(Step::Remember(key, next), self.frame);
            } else {
                let values = values.turned(self.turn(generator, slot, &all, signals));
                self.step(Step::Generator(generator, None), values);
            }
        }
        // a 3D source's Post rows: effects on the drawn object, before the clip's own
        // a Scope trace keeps its pen per slot in pictures too, so a Jam tile draws what the output will
        // and an FFGL effect gets its helper there in the thumbnails engine (`plugins.rs`)
        let plugins = self.plugins_in_pictures;
        let keeps = |effect: &Effect| remember || effect.kind == trace::NAME || plugins && ffgl::parse(&effect.kind).is_some();
        for (child, effect) in clip.object.map(|id| self.post_effects(id)).unwrap_or_default() {
            let at = keeps(&effect).then_some((Chain::Clip(slot.0, slot.1), POST_PLACE + child as usize));
            self.object_effect_step(&effect, at, signals, true);
        }
        for (place, effect) in clip.effects.iter().enumerate().filter(|(_, effect)| effect.enabled) {
            self.effect_step(effect, keeps(effect).then_some((Chain::Clip(slot.0, slot.1), place)), signals);
        }
        true
    }

    /// The pass of one effect on the layer so far; `at` is where it sits, for an effect that keeps
    /// earlier frames, which is left out without it.
    pub(crate) fn effect_step(&mut self, effect: &Effect, at: Option<(Chain, usize)>, signals: &Signals) {
        self.object_effect_step(effect, at, signals, false);
    }

    /// `effect_step`, `on_object` for a 3D object's Post row (`Values::on_object`).
    fn object_effect_step(&mut self, effect: &Effect, at: Option<(Chain, usize)>, signals: &Signals, on_object: bool) {
        if let Some((_, file)) = ffgl::parse(&effect.kind) {
            if let Some(key) = at {
                self.plugin_step(&effect.params, file, key, signals, false);
            }
            return;
        }
        let Some(index) = EFFECTS.iter().position(|def| def.name == effect.kind) else { return };
        let memory = EFFECTS[index].memory();
        // not built yet: the picture goes without the effect for a frame or two
        if !self.pipelines.ready(Key::Effect(index)) {
            return;
        }
        let kinect = EFFECTS[index].reads_depth().then(|| effect.device.clone()).flatten();
        if EFFECTS[index].reads_depth() {
            self.update_feed(crate::Feed::Depth, None, kinect.as_deref());
        }
        // as a generator's (`Values::params`)
        let mut all = [0.0; MOST_VALUES];
        for (slot, (_, default)) in all.iter_mut().zip(EFFECTS[index].params) {
            *slot = *default;
        }
        for (slot, param) in all.iter_mut().zip(&effect.params) {
            *slot = param.at(signals);
        }
        if EFFECTS[index].people_value().is_some_and(|at| all[at] >= 0.5) {
            crate::depth::want_people(kinect.as_deref());
        }
        let modulated = |at: usize| effect.params.get(at).is_some_and(|param| param.modulation.is_some());
        let gliding = |at: usize| EFFECTS[index].glides(at) && !modulated(at);
        on_steps(&mut all, gliding, |at| EFFECTS[index].reading(at));
        if let Some((chain, place)) = at {
            self.glide((chain, place, index), &mut all, gliding, signals.seconds);
        }
        let values = self.frame.params(&all).own(&effect.colours, signals).on_object(on_object);
        // a Scope trace keeps its path and phosphor per slot (pictures too, `clip_steps`); a patch node (no `at`) draws the one pass
        if let Some((chain, place)) = at.filter(|_| trace::is_trace(index)) {
            let key = (chain, place, index);
            self.carry_into_fade(key);
            let values = self.trace_values(key, values, &all);
            self.step(Step::Effect(index, Some(key), kinect), values);
            return;
        }
        // without `at` (a picture) a motion effect's frames are `render_pictures`'s to set
        let Some((chain, place)) = at.filter(|_| memory != Memory::None) else {
            self.step(Step::Effect(index, None, kinect), values);
            return;
        };
        let key = (chain, place, index);
        // a clip's trails go out with it instead of starting over under the transition
        self.carry_into_fade(key);
        let (newest, kept, next) = self.next_frame(key, memory);
        let frames = self.frames.get_mut(&key).expect("made by next_frame");
        let count = frames.layers.len();
        // the beat of the frame `prev` holds, for `every_beat` (Hold)
        let values = values.after(&mut frames.last);
        // the input is kept before the effect reads it, so `past(uv, 0)` is now;
        // the output after, so `prev` is the effect's own last frame
        if memory == Memory::Input {
            self.step(Step::Remember(key, next), self.frame);
            self.step(Step::Effect(index, Some(key), kinect), values.frames((kept + 1).min(count), next));
        } else {
            self.step(Step::Effect(index, Some(key), kinect), values.frames(kept, newest));
            self.step(Step::Remember(key, next), self.frame);
        }
    }

    /// The frame of the video at `path` to show now for the clip in `slot` (or its patch's Video node `node`), at the
    /// place in the file its `transport` and `clock` say: its step and values. None until the player has a frame.
    /// The player is kept by layer, going out or not, path and node (`VideoKey`, listed in `playing_videos` so the
    /// rest are dropped); a clip going out keeps the player it had while it played (drawn before the clip coming in,
    /// which starts its own), instead of a new ffmpeg showing nothing until its first frame.
    fn video_step(
        &mut self,
        (slot, path, node): ((usize, usize), &str, Option<u32>),
        transport: &crate::Transport,
        clock: Option<Clock>,
        signals: &Signals,
        playing_videos: &mut Vec<VideoKey>,
    ) -> Option<(Step, Values)> {
        let key = (slot.0, going_out(slot.1), path.to_string(), node);
        playing_videos.push(key.clone());
        if !self.videos.contains_key(&key)
            && key.1
            && let Some(playing) = self.videos.remove(&(slot.0, false, path.to_string(), node))
        {
            self.videos.insert(key.clone(), playing);
        }
        if !self.videos.contains_key(&key) {
            let video = self.open_video(path);
            self.videos.insert(key.clone(), video);
        }
        let mut video = self.videos.get_mut(&key).and_then(Option::take)?;
        // the transport says where in the file; a clip with no clock (set by a file or a test) runs from 0
        let duration = video.player.duration();
        let clock = clock.unwrap_or(Clock { beat: 0.0, seconds: 0.0, at: None });
        video.player.want(transport.position(&clock, duration, signals).0, transport.next_pass(duration));
        self.upload_video(&mut video);
        let (drawable, values) = (video.picture.is_some(), video.values);
        self.videos.insert(key.clone(), Some(video));
        // nothing to draw before the first frame
        drawable.then(|| (Step::Video(key), self.frame.p(values)))
    }

    /// The picture of `folder` (an image file, or a folder of them) to show now, Size, X, Y, Turn and Every given by
    /// `param` (`IMAGE_PARAMS`): its step and values. None with no picture, or until it is decoded. The next
    /// picture decodes while this one shows, so a step never waits for its file.
    fn still_step(&mut self, folder: &str, param: &dyn Fn(usize) -> f32, beat: f32) -> Option<(Step, Values)> {
        let pictures = self.pictures_in(folder);
        if pictures.is_empty() {
            return None;
        }
        let at = stills::shown_at(beat, param(4), pictures.len());
        self.want_still(&pictures[(at + 1) % pictures.len()]);
        let (width, height) = self.want_still(&pictures[at])?;
        let values = self
            .frame
            .p([param(0), param(1), param(2), param(3)])
            .q(&[width as f32 / height.max(1) as f32, stills::BACKGROUND.index(param(5)) as f32]);
        Some((Step::Image(pictures[at].clone()), values))
    }

    /// `text` as it shows now, its values given by `param` (`TEXT_PARAMS`): its step and values, for a text clip and
    /// a patch's Text node alike. Its lines are rasterized the first time they show. None while its font file is
    /// being read.
    fn text_step(&mut self, text: &crate::Text, param: &dyn Fn(usize) -> f32, signals: &Signals) -> Option<(Step, Values)> {
        let own = match text.font_file.as_deref().map(text::font_file) {
            Some(text::FontFile::Loading) => return None,
            Some(text::FontFile::Ready(font)) => Some(font),
            Some(text::FontFile::Failed) | None => None,
        };
        let mut shown = text.shown(signals);
        shown.truncate(text::MOST_LINES);
        let outline = param(4);
        let key = TextKey {
            lines: shown.join("\n"),
            font: text.font,
            file: own.as_ref().and(text.font_file.clone()),
            align: text.align,
            tracking: (param(1) * 64.0).round() as u32,
            outlined: outline > 0.0,
        };
        if !self.texts.contains_key(&key) {
            let made = self.text_texture(&key, own.as_ref());
            self.texts.insert(key.clone(), made);
        }
        self.texts.mark(&key);
        let TextTexture { size: (width, height), deepest, .. } = self.texts[&key];
        let align = match text.align {
            Align::Left => 0.0,
            Align::Centre => 1.0,
            Align::Right => 2.0,
        };
        let [r, g, b] = text.colour.at(signals);
        let motion = Motion::ALL.iter().position(|m| *m == text.motion).unwrap_or(0);
        let (shape, lines, pitch) = (width as f32 / height.max(1) as f32, shown.len().max(1) as f32, text::line_pitch(param(5)));
        let values = (self.frame.text(text.brightness(signals.beat), motion))
            .p([param(0), param(2), param(3), text.scrolled(signals.beat)])
            .q(&[r, g, b, align, shape, lines, outline, deepest, pitch]);
        Some((Step::Text(key), values))
    }

    /// Draw each media node of `graph` (the one `patch` plays, maybe a last good one while an edit builds) into its
    /// layer of the patch's media (`Patch::media_layers`, kept per graph as it compiled, `patch_media`) before the
    /// patch reads it, path and values from the node of that id in `patch` as it is now: a Texture node's picture as
    /// an Image clip's (`IMAGE_PARAMS`), a Video node's frame as a video clip's, at the place the clip in `slot` with
    /// its `clock` and `transport` has reached, each node its own player, a 3D object node's source as a 3D clip
    /// of it on that layer draws it (`queue_object`, the engine's objects), a Text node's words as a text clip's
    /// (`text_step`). A layer with nothing to show, or whose node is gone, is cleared, since the layers are shared by
    /// every patch of the size.
    /// The looks thread draws them as the output does; it and the Agent's looks leave out patches with a Video node
    /// (`Patch::plays_video`), as they do video clips, so no player of their own starts there.
    /// shortcut: pictures (thumbnails, node pictures; no `remember`) draw a patch's words only, so any other media
    /// node is black there; draw its step in `encode_picture_patches` too if that is missed.
    fn patch_media_steps(
        &mut self,
        graph: u64,
        patch: &Patch,
        (slot, clock, transport): ((usize, usize), Option<Clock>, &crate::Transport),
        remember: bool,
        signals: &Signals,
        playing_videos: &mut Vec<VideoKey>,
    ) {
        if graph == patch.shape_hash() && !self.patch_media.contains_key(&graph) {
            self.patch_media.insert(graph, patch.media_layers());
        }
        let layers = self.patch_media.get(&graph).cloned().unwrap_or_default();
        // a picture with no words stays in the batch's shared pass
        if !remember && !layers.iter().any(|(id, _)| patch.node(*id).is_some_and(|node| node.kind == crate::TEXT_NODE)) {
            return;
        }
        for (id, layer) in layers {
            let node = patch.node(id);
            let drawn = node.and_then(|node| match node.kind.as_str() {
                crate::TEXT_NODE => {
                    let param = |i: usize| patch.port_at(node, i, signals).unwrap_or(TEXT_PARAMS[i].1);
                    self.text_step(node.text.as_ref()?, &param, signals)
                }
                _ if !remember => None,
                crate::TEXTURE_NODE => {
                    let param = |i: usize| patch.port_at(node, i, signals).unwrap_or(IMAGE_PARAMS[i].1);
                    self.still_step(node.path.as_deref()?, &param, signals.beat)
                }
                crate::VIDEO_NODE => self.video_step((slot, node.path.as_deref()?, Some(id)), transport, clock, signals, playing_videos),
                // keyed by the layer as a 3D clip there is, so Spin and the like run on with it. shortcut: the
                // object's Post rows (`post_effects`, a clip's effects) are left out; the patch's own effects are there
                // for that, draw them into the layer after the object if a Post look is missed in a patch
                crate::OBJECT_NODE => self.queue_object(node.object?, slot.0, signals),
                _ => None,
            });
            let (step, values) = drawn.unwrap_or((Step::Clear(Base::Comp), self.frame));
            self.step(Step::IntoMedia(Box::new(step), layer), values);
        }
    }

    /// A `Step::IntoPass` for each pass of `graph` (while it draws in passes) the main render draws its own way
    /// (`Patch::own_ways`), values from the node of that id in `patch` as it is now; a node gone or changed since
    /// `graph` compiled leaves its pass to its shader. A chain effect gets its own values, as a clip effect's but
    /// without glides (patch nodes never glide); a generator drawn smaller the patch's `values`, which its pass
    /// shader reads. Only with Settings › Heavy looks, as a generator clip.
    fn patch_way_steps(&mut self, graph: u64, patch: &Patch, values: Values, signals: &Signals) {
        if !self.patch_split.contains_key(&graph) {
            return;
        }
        for way in self.patch_ways.get(&graph).cloned().unwrap_or_default() {
            let Some(node) = patch.node(way.node) else { continue };
            let values = match way.way {
                patch::Way::Chain { effect, .. } if node.kind == EFFECTS[effect].name => {
                    let mut all = [0.0; MOST_VALUES];
                    for (slot, (_, default)) in all.iter_mut().zip(EFFECTS[effect].params) {
                        *slot = *default;
                    }
                    for (slot, port) in all.iter_mut().zip(&node.ports) {
                        *slot = port.param.at(signals);
                    }
                    self.frame.params(&all).own(&[], signals)
                }
                patch::Way::Smaller { generator } if self.heavy_at_half && node.kind == GENERATORS[generator].name => values,
                _ => continue,
            };
            self.step(Step::IntoPass(graph, way.pass, way.way), values);
        }
    }

    /// The graph to draw for the patch in `slot` once `graph` is the one it would play: while `graph`'s passes are
    /// still building, the slot's last graph drawn in passes if that one keeps frames, so an edit neither drops
    /// them (`frames` sweeps what a render doesn't move on) nor plays a flat picture meanwhile. Its values are the
    /// edited patch's for those frames, as for a last good graph.
    fn patch_keeping_frames(&mut self, slot: (usize, usize), graph: u64) -> u64 {
        let building = !self.patch_split.contains_key(&graph) && !self.patch_whole.contains(&graph) && self.split_patches;
        let keeping = |last: &u64| self.patch_split.contains_key(last) && self.patch_memory.get(last).is_some_and(|kept| !kept.is_empty());
        if building && let Some(last) = self.patch_drawn.get(&slot).copied().filter(keeping) {
            return last;
        }
        if self.patch_split.contains_key(&graph) {
            self.patch_drawn.insert(slot, graph);
        }
        graph
    }

    /// Move on the frames each node of patch `graph` in `slot` keeps (`Patch::remembering`, only while it is
    /// drawn in passes), set their numbers in `values` and say what each copies into its frames this render.
    /// Keyed by the node's id, so a node added elsewhere hands no node another's frames; carried into a fade
    /// like a clip effect's.
    fn patch_frames(&mut self, graph: u64, slot: (usize, usize), mut values: Values) -> (Values, Vec<PatchRemember>) {
        let mut remembers = Vec::new();
        if !self.patch_split.contains_key(&graph) {
            return (values, remembers);
        }
        for kept in self.patch_memory.get(&graph).cloned().unwrap_or_default() {
            let key = (Chain::Clip(slot.0, slot.1), PATCH_PLACE + kept.node as usize, kept.effect);
            self.carry_into_fade(key);
            let (newest, before, next) = self.next_frame(key, kept.memory);
            let frames = self.frames.get_mut(&key).expect("made by next_frame");
            let count = frames.layers.len();
            let last = &mut frames.last;
            // as `object_effect_step`: an input is kept before the node reads it, an output after
            match kept.input {
                Some(input) => {
                    values = values.patch_memory(kept.pass, (before + 1).min(count), next, last);
                    remembers.push(PatchRemember { pass: kept.pass, key, layer: next, from: input, before: true });
                }
                None => {
                    values = values.patch_memory(kept.pass, before, newest, last);
                    remembers.push(PatchRemember { pass: kept.pass, key, layer: next, from: patch::Drawn::Pass(kept.pass), before: false });
                }
            }
        }
        (values, remembers)
    }

    /// `glide` the parameters of the clip or effect at `key`; nothing is kept for one without gliding ones.
    pub(crate) fn glide(&mut self, key: FramesKey, all: &mut [f32; MOST_VALUES], glides: impl Fn(usize) -> bool, seconds: f32) {
        if !(0..12).any(&glides) {
            return;
        }
        let mut kept = self.glides.remove(&key);
        glide(&mut kept, all, glides, seconds);
        self.glides.extend(kept.map(|kept| (key, kept)));
    }

    /// Add this frame's turn to a turning generator's (`GeneratorDef::turn_rate`) and return it for
    /// its pass's values (`Values::turned`); None for a generator that does not turn. The beat's step since the last frame is used, except when
    /// the beat went back (a tap starts it over): then the last step again. A clip going out takes
    /// over its slot's turn, as `carry_into_fade` does its state, so it does not snap back to 0.
    pub(crate) fn turn(&mut self, generator: usize, slot: (usize, usize), params: &[f32], signals: &Signals) -> Option<f32> {
        let rate = GENERATORS[generator].turn_rate(params)?;
        self.turns.mark(&slot);
        let (layer, column) = slot;
        if going_out(column) && !self.turns.contains_key(&slot) {
            let own = |other: usize| if column == FADING { !going_out(other) } else { other == column + 1 };
            let from = self
                .turns
                .iter()
                .filter(|((l, other), _)| *l == layer && own(*other))
                .max_by(|a, b| a.1.beat.total_cmp(&b.1.beat))
                .map(|(from, _)| *from);
            if let Some(turn) = from.and_then(|from| self.turns.remove(&from)) {
                self.turns.insert(slot, turn);
            }
        }
        let turn = self.turns.entry(slot).or_insert(Turn { lanes: 0.0, beat: signals.beat, step: 0.0 });
        let step = signals.beat - turn.beat;
        // a clip drawn twice in a frame (a slice's part) gets a step of 0 the second time; one not
        // drawn for a while (thumbnails take turns) moves at most a beat's worth instead of jumping
        if step >= 0.0 {
            turn.step = step.min(1.0);
        }
        turn.beat = signals.beat;
        // shortcut: wrapped at 4096 to keep f32 precision, which moves Scatter's dashes to other
        // lines once every 4096 lines turned (half an hour at a line a beat); fine for a show
        turn.lanes = (turn.lanes + (turn.step * rate) as f64).rem_euclid(4096.0);
        Some(turn.lanes as f32)
    }

    /// A clip going out is drawn under its layer's `FADING` slot: on the first frame of its fade it
    /// takes over the state or frames its own slot kept, so a grown pattern fades out instead of
    /// starting from its seed. Its own slot's are the only ones of that layer and generator drawn
    /// last frame (the clip coming in is drawn after it, and starts afresh). A transition pushed
    /// under a new one (`Fade::under`) moves its clip one deeper, and its state with it: the
    /// deepest are drawn first, so each takes the one above's before that is drawn again.
    pub(crate) fn carry_into_fade(&mut self, key: FramesKey) {
        let (Chain::Clip(layer, column), place, generator) = key else { return };
        if !going_out(column) || self.sims.contains_key(&key) || self.frames.contains_key(&key) || self.traces.contains_key(&key) {
            return;
        }
        let own = |other: &FramesKey| match other {
            (Chain::Clip(l, other), p, g) if *l == layer && *p == place && *g == generator => {
                if column == FADING {
                    !going_out(*other)
                } else {
                    *other == column + 1
                }
            }
            _ => false,
        };
        if let Some(from) = self.sims.iter().filter(|(other, _)| own(other)).max_by_key(|(_, sim)| sim.seen).map(|(other, _)| *other) {
            let sim = self.sims.remove(&from).expect("found above");
            self.sims.insert(key, sim);
        }
        if let Some(from) = self.frames.keys().find(|other| own(other)).copied() {
            let frames = self.frames.remove(&from).expect("found above");
            self.frames.insert(key, frames);
        }
        if let Some(from) = self.traces.keys().find(|other| own(other)).copied() {
            let trace = self.traces.remove(&from).expect("found above");
            self.traces.insert(key, trace);
        }
    }
}
