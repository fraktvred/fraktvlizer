//! What each generator and effect costs this GPU, alone at a given size: Settings › Benchmark, which
//! Jam reads to leave out picks that would push the frame over its budget. The loop is
//! `tests/bench.rs`' `bench_each`, cut to the one number Jam needs.
use crate::{Clip, EFFECTS, Effect, Engine, GENERATORS, Layer, Show, Signals};
use std::time::Instant;

/// Frames drawn before timing a look: the first builds its pipeline, and `gpu_time` reads a few frames back.
const WARM_UP: usize = 8;
/// Frames timed per look; the median is its cost. A guess.
const TIMED: usize = 30;
/// What effects are timed over, and taken off again: the cheapest source.
const UNDER: &str = "Solid";

/// Every look a run measures, generators first (Solid among them, before any effect), and whether it is an effect.
pub fn looks() -> impl Iterator<Item = (&'static str, bool)> {
    GENERATORS.iter().map(|def| (def.name, false)).chain(EFFECTS.iter().map(|def| (def.name, true)))
}

/// How many looks a run measures.
pub fn count() -> usize {
    GENERATORS.len() + EFFECTS.len()
}

/// The GPU milliseconds of every look in `looks`, each alone at `size` with Heavy looks at half
/// size or not, by name; None when `going_on` said stop (it is told the index and the name of
/// the look about to be measured). An effect's cost is its frame over Solid less Solid's own frame.
/// Without `TIMESTAMP_QUERY` a frame is timed by the clock, encode to the GPU's end.
pub fn measure(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: (u32, u32),
    heavy_at_half: bool,
    looks: &[(&'static str, bool)],
    mut going_on: impl FnMut(usize, &str) -> bool,
) -> Option<Vec<(String, f32)>> {
    let mut engine = Engine::new(device.clone(), queue.clone(), size.0, size.1);
    engine.heavy_at_half = heavy_at_half;
    let timed = engine.time_passes();
    let mut frames = 0u32;
    let mut frame_of = |engine: &mut Engine, generator: &str, effect: Option<&str>| {
        // shortcut: each look at its default values, though some cost far more at others (Tunnel wrap's Sides);
        // time each at its dearest values if Jam still lags
        let mut layer = Layer { clips: vec![Some(Clip::new(generator))], playing: Some(0), ..Layer::new("Benchmark", 1) };
        layer.effects.extend(effect.and_then(Effect::new));
        let show = Show { width: size.0, height: size.1, layers: vec![layer], ..Show::new() };
        let mut times = Vec::with_capacity(TIMED);
        for at in 0..WARM_UP + TIMED {
            frames += 1;
            // the clock runs at 60 frames a second: particles and pens draw only while it moves
            let seconds = 1.0 + frames as f32 / 60.0;
            let start = Instant::now();
            engine.render(&show, seconds, &Signals::with_bands(seconds * 2.0, seconds, [0.5; 3]));
            // waiting each frame also keeps the run from crowding the output's frames off the GPU;
            // polled, never `PollType::Wait`, which holds the device lock the output's present needs
            engine.wait_for_the_gpu();
            if at >= WARM_UP {
                times.push(if timed { engine.gpu_time() } else { start.elapsed().as_secs_f32() * 1000.0 });
            }
        }
        median(&mut times)
    };
    let mut under = None;
    let mut costs = Vec::with_capacity(looks.len());
    for (index, &(name, effect)) in looks.iter().enumerate() {
        if !going_on(index, name) {
            return None;
        }
        let cost = if effect {
            let under = *under.get_or_insert_with(|| frame_of(&mut engine, UNDER, None));
            (frame_of(&mut engine, UNDER, Some(name)) - under).max(0.0)
        } else {
            let cost = frame_of(&mut engine, name, None);
            if name == UNDER {
                under = Some(cost);
            }
            cost
        };
        costs.push((name.to_string(), cost));
    }
    Some(costs)
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_measures_each_look_and_can_be_stopped() {
        let gpu = crate::Gpu::open();
        let looks = [("Solid", false), ("Mandelbox", false), ("Hue", true)];
        let mut told = Vec::new();
        let costs = measure(&gpu.device, &gpu.queue, (320, 180), true, &looks, |index, name| {
            told.push((index, name.to_string()));
            true
        })
        .expect("not stopped");
        assert_eq!(told.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Solid", "Mandelbox", "Hue"]);
        assert_eq!(costs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Solid", "Mandelbox", "Hue"]);
        assert!(costs.iter().all(|(_, ms)| ms.is_finite() && *ms >= 0.0), "{costs:?}");
        assert!(costs[1].1 > costs[0].1, "a fractal costs more than a flat colour: {costs:?}");
        // a stop before the second look keeps nothing
        assert!(measure(&gpu.device, &gpu.queue, (320, 180), true, &looks, |index, _| index < 1).is_none());
    }

    #[test]
    fn every_look_is_measured_once() {
        assert_eq!(looks().count(), count());
        let solid = looks().position(|(name, _)| name == UNDER).unwrap();
        assert!(looks().take(solid).all(|(_, effect)| !effect), "Solid comes before the effects");
    }
}
