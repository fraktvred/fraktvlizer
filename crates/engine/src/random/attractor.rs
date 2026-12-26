//! Chaotic orbits as tables. An orbit can only be followed step by step, and modulation keeps no state, so each
//! system is integrated once (`warm` as the app starts, else at its first use) and read by position from then on.

use std::sync::OnceLock;

use super::{Axis, System};

/// Orbits in a table, 3 MB a system. shortcut: then it repeats (at a beat an orbit and 128 BPM after 32 minutes);
/// more orbits if that shows.
pub const ORBITS: usize = 4096;
const SAMPLES: usize = 64;
const LENGTH: usize = ORBITS * SAMPLES;
/// Integration steps between two samples.
const FINER: usize = 4;
/// Samples over which the end of the table fades into what led up to its start, so it repeats without a jump.
const SEAM: usize = 2 * SAMPLES;

type Point = [f32; 3];

impl System {
    /// How the point moves.
    fn flow(self, [x, y, z]: Point) -> Point {
        match self {
            System::Lorenz => [10.0 * (y - x), x * (28.0 - z) - y, x * y - 8.0 / 3.0 * z],
            System::Rossler => [-y - z, x + 0.2 * y, 0.2 + z * (x - 5.7)],
            System::Thomas => [y.sin() - 0.19 * x, z.sin() - 0.19 * y, x.sin() - 0.19 * z],
        }
    }

    /// About how long one swing takes, in the system's own time.
    fn orbit(self) -> f32 {
        match self {
            System::Lorenz => 0.75,
            System::Rossler => 5.9,
            System::Thomas => 14.0,
        }
    }
}

/// One Runge-Kutta step of `dt`.
fn step(system: System, at: Point, dt: f32) -> Point {
    let on = |by: Point, t: f32| -> Point { std::array::from_fn(|i| at[i] + by[i] * t) };
    let a = system.flow(at);
    let b = system.flow(on(a, dt / 2.0));
    let c = system.flow(on(b, dt / 2.0));
    let d = system.flow(on(c, dt));
    std::array::from_fn(|i| at[i] + dt / 6.0 * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]))
}

fn table(system: System) -> Vec<Point> {
    let dt = system.orbit() / (SAMPLES * FINER) as f32;
    let mut at = [1.0, 0.5, 0.2];
    let mut follow = |count: usize| -> Vec<Point> {
        (0..count)
            .map(|_| {
                (0..FINER).for_each(|_| at = step(system, at, dt));
                at
            })
            .collect()
    };
    // the way onto the attractor is thrown away
    follow(20 * SAMPLES);
    let lead = follow(SEAM);
    let mut points = follow(LENGTH);
    for (i, lead) in lead.iter().enumerate() {
        let t = (i + 1) as f32 / SEAM as f32;
        let point = &mut points[LENGTH - SEAM + i];
        *point = std::array::from_fn(|axis| point[axis] + (lead[axis] - point[axis]) * t * t * (3.0 - 2.0 * t));
    }
    for axis in 0..3 {
        let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[axis]), high.max(p[axis])));
        points.iter_mut().for_each(|p| p[axis] = (p[axis] - low) / (high - low));
    }
    points
}

fn points(system: System) -> &'static [Point] {
    static TABLES: [OnceLock<Vec<Point>>; 3] = [const { OnceLock::new() }; 3];
    TABLES[system as usize].get_or_init(|| table(system))
}

/// Works the tables out on a thread of its own, so the first attractor picked never holds up a frame.
pub fn warm() {
    // a thread that won't start only means the first use works its table out
    let _ = std::thread::Builder::new().name("attractors".into()).spawn(|| {
        for system in System::ALL {
            points(system);
        }
    });
}

/// 0..1, `orbits` orbits in.
pub fn at(system: System, axis: Axis, orbits: f32) -> f32 {
    let points = points(system);
    let place = orbits.rem_euclid(ORBITS as f32) * SAMPLES as f32;
    let i = place as usize;
    let [a, b] = [points[i % LENGTH], points[(i + 1) % LENGTH]].map(|point| point[axis as usize]);
    a + (b - a) * place.fract()
}
