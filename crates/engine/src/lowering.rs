//! Drawing the costliest layers smaller while the GPU is over its frame budget, and back to full
//! size once it has room again. Engine state only: the show never changes. Every threshold below
//! is a guess, untried on a real show.

/// The scales a lowered layer steps through, each way; the generator, patch and effects of its clip
/// draw at that scale through `Engine::reduced` (`Engine::step_scale`). guess: 0.35 still reads as
/// the look on a projector, lower turns to mush.
pub const LADDER: [f32; 4] = [1.0, 0.75, 0.5, 0.35];

/// guess: a frame over this share of the budget counts as over.
const OVER: f32 = 1.0;
/// guess: this long over budget, one layer steps down; the times come back a few frames late, so
/// a step is judged only after this long again.
const DOWN_AFTER: f32 = 0.5;
/// guess: a frame under this share of the budget is well under.
const WELL_UNDER: f32 = 0.7;
/// guess: this long well under, one layer steps back up...
const UP_AFTER: f32 = 3.0;
/// guess: ...if its frame, worked out from the layer's cost at its scale (cost goes with the
/// pixels, the scale squared), stays under this share of the budget.
const UP_FITS: f32 = 0.85;
/// guess: a step down this soon after a step up doubles the wait before the next step up (up to
/// `LONGEST_WAIT`), so a show on the edge settles instead of going back and forth.
const BOUNCE: f32 = 10.0;
const LONGEST_WAIT: f32 = 60.0;
/// A pause in the reports (a stall, a hidden window) longer than this counts as this long.
const LONGEST_GAP: f32 = 0.25;

#[derive(Clone, Debug, Default)]
pub struct Lowering {
    /// The lowered layers and their scales, in the order they were lowered.
    pub layers: Vec<(usize, f32)>,
    over: f32,
    under: f32,
    seen: Option<f32>,
    up_wait: Option<f32>,
    raised_at: Option<f32>,
}

impl Lowering {
    /// The scale `layer` draws at: 1 unless it is lowered.
    pub fn scale(&self, layer: usize) -> f32 {
        self.layers.iter().find(|(lowered, _)| *lowered == layer).map_or(1.0, |(_, scale)| *scale)
    }

    /// Take in one frame's report at `now` seconds: its GPU milliseconds, the budget, and what each
    /// layer's passes cost in it. Steps one layer down or up when it is time.
    pub fn report(&mut self, now: f32, frame: f32, budget: f32, costs: &[(usize, f32)]) {
        let gap = self.seen.map_or(0.0, |seen| (now - seen).clamp(0.0, LONGEST_GAP));
        self.seen = Some(now);
        self.over = if frame > budget * OVER { self.over + gap } else { 0.0 };
        self.under = if frame < budget * WELL_UNDER { self.under + gap } else { 0.0 };
        let cost = |layer: usize| costs.iter().filter(|(of, _)| *of == layer).map(|(_, ms)| ms).sum::<f32>();
        if self.over >= DOWN_AFTER {
            self.over = 0.0;
            let lowest = LADDER[LADDER.len() - 1];
            let costliest = (costs.iter().map(|(layer, _)| *layer))
                .filter(|layer| self.scale(*layer) > lowest)
                .max_by(|a, b| cost(*a).total_cmp(&cost(*b)));
            if let Some(layer) = costliest {
                let next = LADDER.iter().copied().find(|step| *step < self.scale(layer)).unwrap_or(lowest);
                self.layers.retain(|(lowered, _)| *lowered != layer);
                self.layers.push((layer, next));
                if self.raised_at.is_some_and(|at| now - at < BOUNCE) {
                    self.up_wait = Some((self.up_wait.unwrap_or(UP_AFTER) * 2.0).min(LONGEST_WAIT));
                }
            }
        }
        if self.under >= self.up_wait.unwrap_or(UP_AFTER)
            && let Some(&(layer, scale)) = self.layers.last()
        {
            self.under = 0.0;
            let up = LADDER.iter().rev().copied().find(|step| *step > scale).unwrap_or(1.0);
            if frame + cost(layer) * ((up / scale).powi(2) - 1.0) < budget * UP_FITS {
                self.layers.pop();
                if up < 1.0 {
                    self.layers.push((layer, up));
                }
                self.raised_at = Some(now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `cost` ms per layer at full size, each layer's cost going with its pixels.
    fn frame(lowering: &Lowering, full: &[(usize, f32)]) -> (f32, Vec<(usize, f32)>) {
        let costs: Vec<(usize, f32)> = full.iter().map(|(layer, ms)| (*layer, ms * lowering.scale(*layer).powi(2))).collect();
        (costs.iter().map(|(_, ms)| ms).sum(), costs)
    }

    /// Over budget, the costliest layer steps down first, one step each half second, until the
    /// frame fits; then it stays where it is, never flipping back and forth.
    #[test]
    fn the_costliest_layer_steps_down_until_the_frame_fits_and_stays() {
        let mut lowering = Lowering::default();
        let full = [(0, 4.0), (1, 26.0)];
        let mut scales = Vec::new();
        for tick in 0..60 * 60 {
            let (ms, costs) = frame(&lowering, &full);
            lowering.report(tick as f32 / 60.0, ms, 16.7, &costs);
            if scales.last() != Some(&lowering.layers) {
                scales.push(lowering.layers.clone());
            }
        }
        // 30 ms: 26 → 14.6 (0.75) → 10.5 ms in all at 0.5, under budget
        assert_eq!(scales, [vec![], vec![(1, 0.75)], vec![(1, 0.5)]]);
    }

    /// Well under for a few seconds, a lowered layer steps back up, but only where it fits.
    #[test]
    fn a_lowered_layer_steps_up_again_only_where_it_fits() {
        let mut lowering = Lowering { layers: vec![(1, 0.5)], ..Lowering::default() };
        // the show got lighter: 8 ms at full size fits
        for tick in 0..60 * 20 {
            let (ms, costs) = frame(&lowering, &[(1, 8.0)]);
            lowering.report(tick as f32 / 60.0, ms, 16.7, &costs);
        }
        assert!(lowering.layers.is_empty(), "{:?}", lowering.layers);
        // one that would go over budget at full size again stays lowered
        let mut lowering = Lowering { layers: vec![(1, 0.5)], ..Lowering::default() };
        for tick in 0..60 * 20 {
            let (ms, costs) = frame(&lowering, &[(1, 20.0)]);
            lowering.report(tick as f32 / 60.0, ms, 16.7, &costs);
        }
        assert_eq!(lowering.layers, [(1, 0.75)]);
    }

    /// On a real render: with a budget no frame can meet, the playing layer is drawn smaller, by
    /// its own measured passes, and still draws its picture; without a budget it is whole again.
    #[test]
    fn an_engine_over_budget_draws_its_layer_smaller() {
        use crate::*;
        let Gpu { device, queue, .. } = Gpu::open();
        let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
        if !engine.time_passes() {
            return;
        }
        let mut full = Engine::new(device.clone(), queue, 320, 180);
        let mut clip = Clip::new("Plasma");
        clip.effects.push(Effect::new("Hue").unwrap());
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("A", 1) };
        let show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
        let lit = |engine: &mut Engine| engine.read_preview().chunks(4).filter(|pixel| pixel[0].max(pixel[1]).max(pixel[2]) > 24).count();
        full.render(&show, 1.0, &Signals::default());
        let whole = lit(&mut full);
        engine.budget_ms = Some(0.0001);
        let start = std::time::Instant::now();
        while engine.lowered().is_empty() && start.elapsed().as_secs_f32() < 5.0 {
            engine.render(&show, 1.0, &Signals::default());
            device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        }
        assert_eq!(engine.lowered(), [(0, 0.75)]);
        engine.render(&show, 1.0, &Signals::default());
        assert!(engine.pass_times().iter().any(|(name, _)| name == "Scale up"), "{:?}", engine.pass_times());
        let smaller = lit(&mut engine);
        assert!(smaller.abs_diff(whole) < whole / 20, "{smaller} lit pixels smaller, {whole} whole");
        engine.budget_ms = None;
        engine.render(&show, 1.0, &Signals::default());
        assert!(engine.lowered().is_empty());
    }

    /// A 3D layer lowered to the ladder's last step draws its mesh smaller and still shows its
    /// object where the whole one is: around the same middle, solid with about as many lit pixels
    /// (Particles' dots add up differently when smaller). Wireframe's lines stay whole: lowered, it
    /// is the same picture. With `FRAKTVLIZER_SHOT=<dir>` both ways
    /// are written as `lowered-3d-*.png`.
    #[test]
    fn a_lowered_3d_layer_draws_its_object_where_the_whole_one_is() {
        use crate::*;
        let Gpu { device, queue, .. } = Gpu::open();
        let lowest = LADDER[LADDER.len() - 1];
        for surface in [None, Some("Particles"), Some("Wireframe")] {
            let mut object = Object::shape("Torus");
            (object.placement[4].value, object.placement[5].value) = (0.56, 0.42);
            object.children.extend(surface.and_then(Child::new));
            let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
            let show = Show { width: 1280, height: 720, layers: vec![layer], objects: vec![object], ..Show::new() };
            let picture = |scale: f32| {
                let mut engine = Engine::new(device.clone(), queue.clone(), 1280, 720);
                // a budget never reached and no timing: the lowering set here stays as it is
                engine.budget_ms = Some(f32::MAX);
                engine.lowering.layers = if scale < 1.0 { vec![(0, scale)] } else { Vec::new() };
                engine.render(&show, 1.0, &Signals::default());
                engine.render(&show, 1.0, &Signals::default());
                assert_eq!(engine.lowered().len(), usize::from(scale < 1.0));
                engine.read_preview()
            };
            let (whole, lowered) = (picture(1.0), picture(lowest));
            let name = surface.unwrap_or("solid");
            if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
                for (way, pixels) in [("whole", &whole), ("lowered", &lowered)] {
                    let path = std::path::Path::new(&dir).join(format!("lowered-3d-{name}-{way}.png"));
                    crate::save_picture(&path, PREVIEW_SIZE, pixels).unwrap();
                }
            }
            // lit pixels: how many, and their middle
            let lit = |pixels: &[u8]| {
                let (mut count, mut x, mut y) = (0usize, 0.0, 0.0);
                for (index, pixel) in pixels.chunks(4).enumerate() {
                    if pixel[0].max(pixel[1]).max(pixel[2]) > 40 {
                        count += 1;
                        x += (index % PREVIEW_SIZE.0 as usize) as f32;
                        y += (index / PREVIEW_SIZE.0 as usize) as f32;
                    }
                }
                (count, x / count.max(1) as f32, y / count.max(1) as f32)
            };
            if surface == Some("Wireframe") {
                assert!(whole == lowered, "Wireframe's lines are never drawn smaller");
                continue;
            }
            let ((count, x, y), (lowered_count, lowered_x, lowered_y)) = (lit(&whole), lit(&lowered));
            assert!(count > 500, "{name}: the whole object draws ({count} lit)");
            assert!(lowered_count > count / 2, "{name}: {lowered_count} lit lowered, {count} whole");
            assert!(surface.is_some() || lowered_count.abs_diff(count) < count / 6, "{name}: {lowered_count} lit lowered, {count} whole");
            assert!(
                (lowered_x - x).abs() < 2.0 && (lowered_y - y).abs() < 2.0,
                "{name}: middle {lowered_x},{lowered_y} lowered, {x},{y} whole"
            );
            assert_ne!(whole, lowered, "{name}: the lowered one is drawn smaller, so not quite the same");
        }
    }

    /// A show whose cost swings each time it steps up waits longer and longer before trying again.
    #[test]
    fn a_step_up_that_goes_over_again_waits_longer() {
        let mut lowering = Lowering { layers: vec![(0, 0.75)], ..Lowering::default() };
        let mut changes = 0;
        let mut last = lowering.layers.clone();
        for tick in 0..60 * 120 {
            let now = tick as f32 / 60.0;
            // fits by the numbers, but at full size the layer costs twice what its share said
            let ms = if lowering.scale(0) >= 1.0 { 20.0 } else { 6.0 };
            lowering.report(now, ms, 16.7, &[(0, ms)]);
            if lowering.layers != last {
                changes += 1;
                last = lowering.layers.clone();
            }
        }
        // ups after 3, 6, 12, 24, 48 s of room: a handful of changes in two minutes, not one every 3.5 s
        assert!((2..=10).contains(&changes), "{changes} changes");
    }
}
