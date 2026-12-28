//! What one pass's shader reads in `struct U` (`wgsl.rs` `UNIFORM`), by name. `u.opacity` and `u.mode`
//! are two floats each kind of pass reads its own way (a composite's opacity and blend, a
//! transition's progress and kind, how many frames an effect has and which is the newest, a
//! simulation's seed and pass number); the methods here are the one place that says which, and the
//! only code that writes a pass's floats by their offsets (the `*_AT` constants in `wgsl.rs`).

use super::*;
use crate::fused::FUSED_ROWS;

/// Where a 3D object's centre lands in a Post pass's values (`centre.rs`): `u.last`, which no effect pass reads
/// but Scope trace's (it reads no centre). The GPU copies it there in the uniform buffer, after the frame's values
/// are written, with `w` 1 (`effect_centre()` in WGSL); the CPU leaves it 0.
pub(crate) const CENTRE_AT: usize = LAST_AT;

// a copy into a buffer starts on a whole texel of its format (16 bytes for Rgba32Float); the stride is 256
const _: () = assert!((CENTRE_AT * 4).is_multiple_of(16));

/// How many values a generator may have: `u.p` and `u.q[0]` to `u.q[2]`, as a patch node gets them. An effect keeps
/// to 12, since a fused chain rewrites `u.p`, `u.q[0]` and `u.q[1]` alone (`only_generators_use_q2`). It was 12 for
/// clips until 2026-12-04, which silently left Tunnel lines' thirteenth value (Hole) at 0 on a clip.
pub(crate) const MOST_VALUES: usize = 16;

/// Added to a transition's `u.mode` where a layer blends with a transition's look
/// (`Blend::draws_as_transition`): the picture going out is then the one below, and the layer goes
/// over it before the mix. `TRANSITION_FRAGMENT` names the same number (`as_layer_matches_the_wgsl`).
pub(crate) const AS_LAYER: f32 = 100.0;

/// One pass's values, as they go into the uniform buffer.
#[derive(Clone, Copy)]
pub(crate) struct Values(pub(crate) [f32; UNIFORM_FLOATS]);

impl Values {
    /// A pass of the frame at `time` with no numbers of its own: opacity 1, its cell the whole
    /// texture, `HISTORY` reading the whole ring. Every pass of a frame starts from this.
    pub(crate) fn of_frame(time: f32, signals: &Signals, aspect: f32) -> Values {
        let mut values = [0.0; UNIFORM_FLOATS];
        values[..CELL_AT].copy_from_slice(&[time, signals.beat, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, aspect]);
        values[CELL_AT + 2] = 1.0;
        values[AUDIO_AT..AUDIO_AT + 3].copy_from_slice(&signals.bands);
        values[AUDIO_AT + 3] = crate::beats_per_bar();
        values[HIST_AT + 2] = 1.0;
        values[SPEC_AT..OWN_AT].copy_from_slice(&signals.spectrum);
        Values(values)
    }

    /// All zero but the cell `at` (`cx`, `cy`, `cs`): the pass that copies a picture out of its cell.
    pub(crate) fn of_cell(at: [f32; 3]) -> Values {
        let mut values = Values([0.0; UNIFORM_FLOATS]);
        values.set_cell(at);
        values
    }

    pub(crate) fn time(&self) -> f32 {
        self.0[0]
    }

    /// `u.p`: a source's or effect's first four parameters.
    pub(crate) fn p(mut self, p: [f32; 4]) -> Values {
        self.0[4..8].copy_from_slice(&p);
        self
    }

    /// `u.q` from its start: a patch's values, or what a source's shader reads there.
    pub(crate) fn q(mut self, q: &[f32]) -> Values {
        self.0[Q_AT..Q_AT + q.len()].copy_from_slice(q);
        self
    }

    /// A generator's or effect's parameters by position: the first four in `u.p`, the rest in `u.q[0]`,
    /// `u.q[1]` and `u.q[2]`.
    pub(crate) fn params(self, all: &[f32; MOST_VALUES]) -> Values {
        self.p([all[0], all[1], all[2], all[3]]).q(&all[4..])
    }

    /// `u.own` for a clip's or effect's own colours as they are this frame: RGB 0..1, the count in the first `w`.
    pub(crate) fn own(mut self, colours: &[crate::Colour], signals: &crate::Signals) -> Values {
        let own = &mut self.0[OWN_AT..CHAIN_AT];
        for (slot, colour) in own.chunks_mut(4).zip(colours) {
            // `Colour::at` clamps and turns NaN to 0
            slot[..3].copy_from_slice(&colour.at(signals));
        }
        own[3] = colours.len().min(OWN_COLOURS) as f32;
        self
    }

    /// A 3D clip's source step (`OBJECT_FRAGMENT`): the share of its mesh picture, each way, that
    /// its mesh pass drew into, from the top left (less than 1 for a layer lowered over budget).
    pub(crate) fn drawn_share(self, share: [f32; 2]) -> Values {
        self.p([share[0], share[1], 0.0, 0.0])
    }

    /// The beat (`u.beat`).
    pub(crate) fn beat(&self) -> f32 {
        self.0[1]
    }

    /// A Scope trace's pass (`trace.rs`): the trail's fade in `u.opacity`, the path's points in `u.mode`, the pen's
    /// head in `u.last` (x, y in uv, z 1 when there is one).
    pub(crate) fn trace(mut self, fade: f32, points: usize, head: Option<[f32; 2]>) -> Values {
        (self.0[2], self.0[3]) = (fade, points as f32);
        self.0[LAST_AT..LAST_AT + 3].copy_from_slice(&head.map_or([0.0; 3], |[x, y]| [x, y, 1.0]));
        self
    }

    /// `u.opacity` as an opacity: a composite's, the master dim's, the fade of a particle trail.
    pub(crate) fn opacity(mut self, opacity: f32) -> Values {
        self.0[2] = opacity;
        self
    }

    /// `u.mode` of a composite: which branch of its shader the blend takes (`COMPOSITE_FRAGMENT` in `wgsl.rs`).
    pub(crate) fn blend(mut self, blend: Blend) -> Values {
        if blend.draws_as_transition() {
            // drawn by the transition shader, told it is a layer by the offset (`AS_LAYER` there too)
            self.0[3] = AS_LAYER + blend.shader_mode() as f32;
            return self;
        }
        self.0[3] = match blend.as_layer() {
            Blend::Multiply | Blend::Darken => 1.0,
            Blend::LumaKey => 2.0,
            Blend::Mask => 3.0,
            Blend::Overlay => 4.0,
            Blend::Difference => 5.0,
            Blend::Add => 6.0,
            Blend::Subtract => 7.0,
            Blend::Displace => 8.0,
            _ => 0.0,
        };
        self
    }

    /// A transition's pass: how far it is, and which mix (`Blend::shader_mode`).
    pub(crate) fn transition(mut self, progress: f32, kind: u32) -> Values {
        (self.0[2], self.0[3]) = (progress, kind as f32);
        self
    }

    /// A text's pass: its brightness now and its motion (the place in `Motion::ALL`).
    pub(crate) fn text(mut self, brightness: f32, motion: usize) -> Values {
        (self.0[2], self.0[3]) = (brightness, motion as f32);
        self
    }

    /// An effect's pass on a 3D object's picture (a Post row): `u.hist.w` 1 (`on_object` in WGSL, read by
    /// `OBJECT_EFFECT_FRAGMENT`, `effect_centre()` and `effect_reach()`), else 0. Not `u.mode`, which holds an effect's ring of frames.
    pub(crate) fn on_object(mut self, on: bool) -> Values {
        self.0[HIST_AT + 3] = if on { 1.0 } else { 0.0 };
        self
    }

    /// Whether this is an effect's pass on a 3D object's picture (`on_object`).
    pub(crate) fn is_on_object(&self) -> bool {
        self.0[HIST_AT + 3] > 0.5
    }

    /// A pass that reads frames it kept (`HISTORY`): how many there are and the layer of the newest.
    pub(crate) fn frames(mut self, kept: usize, newest: usize) -> Values {
        (self.0[2], self.0[3]) = (kept as f32, newest as f32);
        self
    }

    /// A patch whose node of pass `pass` keeps frames (`Patch::remembering`): `frames`' two numbers for that node,
    /// in row `pass` of `u.chain` (a patch fuses nothing, so the rows are free), read by its `past` / `prev`, and
    /// as `after` the beat of the frame it last kept in `z` (its `every_beat`), this one's going into `last`; in `w`
    /// the seconds since then (a Last frame node's Fade), 0 where the clock went back.
    pub(crate) fn patch_memory(mut self, pass: usize, kept: usize, newest: usize, last: &mut [f32; 2]) -> Values {
        let at = CHAIN_AT + pass * 4;
        let since = (self.0[0] - last[0]).max(0.0);
        self.0[at..at + 4].copy_from_slice(&[kept as f32, newest as f32, last[1], since]);
        *last = [self.0[0], self.0[1]];
        self
    }

    /// The cell of each layer of a ring that a picture's effect reads (`u.hist`), as `cx`, `cy`, `cs`.
    pub(crate) fn history_cell(mut self, at: [f32; 3]) -> Values {
        self.0[HIST_AT..HIST_AT + 3].copy_from_slice(&at);
        self
    }

    /// Give a pass that reads its own last frame the time and beat of that frame (`u.last`, its step
    /// clock), and keep this pass's own in `last` for the next frame.
    pub(crate) fn after(mut self, last: &mut [f32; 2]) -> Values {
        self.0[LAST_AT..LAST_AT + 2].copy_from_slice(last);
        *last = [self.0[0], self.0[1]];
        self
    }

    /// A turning generator's turn so far (`turn_so_far` in WGSL); None for one that does not turn.
    pub(crate) fn turned(mut self, lanes: Option<f32>) -> Values {
        if let Some(lanes) = lanes {
            self.0[LAST_AT + 2] = lanes;
        }
        self
    }

    /// A simulation's step: whether it seeds the state, which pass of this frame's it is, and which
    /// of its cycle (`GeneratorDef::sim_cycle`).
    pub(crate) fn sim_step(mut self, seed: bool, number: u32, cycle: u32) -> Values {
        (self.0[2], self.0[3]) = (if seed { 0.0 } else { 1.0 }, number as f32);
        self.0[LAST_AT + 3] = (number % cycle) as f32;
        self
    }

    /// The cell of an atlas this pass reads (`src`): a picture's, in a batch of pictures.
    pub(crate) fn set_cell(&mut self, at: [f32; 3]) {
        self.0[CELL_AT..CELL_AT + 3].copy_from_slice(&at);
    }

    /// Read only the top-left `scale` of the cell each way: what a pass drawn smaller left there.
    pub(crate) fn shrink_cell(&mut self, scale: f32) {
        self.0[CELL_AT + 2] *= scale;
    }

    /// One fused pass's values from its effects' own passes' values, in order: the first's, with
    /// each effect's parameters and own colours in its rows of `u.chain`.
    pub(crate) fn fused(stages: &[Values]) -> Values {
        let mut values = stages[0];
        for (stage, Values(own)) in stages.iter().enumerate() {
            let at = CHAIN_AT + stage * FUSED_ROWS * 4;
            values.0[at..at + 4].copy_from_slice(&own[4..8]);
            values.0[at + 4..at + 12].copy_from_slice(&own[Q_AT..Q_AT + 8]);
            values.0[at + 12..at + 28].copy_from_slice(&own[OWN_AT..OWN_AT + 16]);
        }
        values
    }

    /// `u.last`'s time and beat (`after`).
    #[cfg(test)]
    pub(crate) fn last_clock(&self) -> [f32; 2] {
        [self.0[LAST_AT], self.0[LAST_AT + 1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_layer_matches_the_wgsl() {
        assert!(TRANSITION_FRAGMENT.contains(&format!("const AS_LAYER: f32 = {AS_LAYER:?};")));
    }

    /// Each kind of pass says what `u.opacity` and `u.mode` are for it, and nothing else moves them.
    #[test]
    fn each_kind_of_pass_names_its_opacity_and_mode() {
        let frame = Values::of_frame(2.0, &Signals { beat: 5.0, ..Signals::default() }, 1.5);
        let read = |values: Values| (values.0[2], values.0[3]);
        assert_eq!(read(frame), (1.0, 0.0));
        assert_eq!(read(frame.opacity(0.25).blend(Blend::Difference)), (0.25, 5.0));
        assert_eq!(read(frame.opacity(0.25).blend(Blend::Normal)), (0.25, 0.0));
        assert_eq!(read(frame.transition(0.5, 3)), (0.5, 3.0));
        assert_eq!(read(frame.opacity(0.25).blend(Blend::Displace)), (0.25, 8.0));
        assert_eq!(read(frame.opacity(0.25).blend(Blend::Melt)), (0.25, AS_LAYER + 9.0));
        // a transition's twin draws as its layer blend
        assert_eq!(read(frame.blend(Blend::Merge)), read(frame.blend(Blend::Lighten)));
        assert_eq!(read(frame.frames(4, 2)), (4.0, 2.0));
        // on a 3D object is in `u.hist.w`, beside the ring's newest frame in `u.mode`
        let ring = frame.on_object(true).frames(4, 2).history_cell([0.5, 0.0, 0.5]);
        assert_eq!((read(ring), ring.0[HIST_AT + 3]), ((4.0, 2.0), 1.0));
        assert_eq!(frame.on_object(false).0[HIST_AT + 3], 0.0);
        assert_eq!(read(frame.sim_step(true, 0, 3)), (0.0, 0.0));
        assert_eq!(read(frame.sim_step(false, 4, 3)), (1.0, 4.0));
        assert_eq!(frame.sim_step(false, 4, 3).0[LAST_AT + 3], 1.0);
        // parameters, colours and the turn leave them alone
        let mut all = [0.0; MOST_VALUES];
        all[5] = 0.7;
        let drawn = frame.params(&all).own(&[crate::Colour::from([1.0, f32::NAN, 2.0])], &crate::Signals::default()).turned(Some(9.0));
        assert_eq!(read(drawn), (1.0, 0.0));
        assert_eq!((drawn.0[Q_AT + 1], drawn.0[LAST_AT + 2]), (0.7, 9.0));
        assert_eq!(drawn.0[OWN_AT..OWN_AT + 4], [1.0, 0.0, 1.0, 1.0]);
    }

    /// A pass reading its own last frame gets that frame's clock and leaves its own for the next.
    #[test]
    fn a_pass_takes_the_clock_of_its_last_frame_and_leaves_its_own() {
        let mut last = [1.0, 3.0];
        let values = Values::of_frame(2.0, &Signals { beat: 5.0, ..Signals::default() }, 1.0).after(&mut last);
        assert_eq!((values.last_clock(), last), ([1.0, 3.0], [2.0, 5.0]));
    }
}
