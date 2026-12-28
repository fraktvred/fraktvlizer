//! How deep inside its letter each pixel of a rasterized text is, which the text's shader draws an outline from
//! at any width, so modulating Outline never rasterizes anew.

/// Further than any pixel is from an edge, squared.
const FAR: f64 = 1e20;

/// From this coverage on a pixel is inside its letter, not on its edge: the rasterizer sums coverage up along a row,
/// so inside a letter it is often a hair under 1, and taken for edges those pixels stayed solid in an outline.
const WHOLE: f32 = 0.99;

/// Each pixel's distance to the nearest edge of its letter in pixels, 0 outside: `coverage` is rows of `width`
/// pixels, 0..1. Felzenszwalb and Huttenlocher's distance transform, down the columns, then along the rows. A half
/// covered pixel starts part of a pixel deep, so a line drawn from the depth is as smooth as the letter's own edge.
pub(super) fn depths(coverage: &[f32], width: usize) -> Vec<f32> {
    let height = coverage.len() / width;
    let start = |c: &f32| if *c >= WHOLE { FAR } else { f64::from((c - 0.5).max(0.0)).powi(2) };
    let mut squared: Vec<f64> = coverage.iter().map(start).collect();
    let mut transform = Transform::default();
    let mut column = vec![0.0; height];
    for x in 0..width {
        for (y, value) in column.iter_mut().enumerate() {
            *value = squared[y * width + x];
        }
        transform.run(&mut column);
        for (y, value) in column.iter().enumerate() {
            squared[y * width + x] = *value;
        }
    }
    for row in squared.chunks_exact_mut(width) {
        transform.run(row);
    }
    // no edge anywhere leaves FAR
    squared.iter().map(|squared| squared.sqrt().min((width + height) as f64) as f32).collect()
}

/// One row's or column's transform, and what it works in, kept from one to the next.
#[derive(Default)]
struct Transform {
    from: Vec<f64>,
    /// The parabolas of the lower envelope by where each stands, and where each starts being the lowest.
    lowest: Vec<usize>,
    starts: Vec<f64>,
}

impl Transform {
    /// `line`'s squared distances, each made the least over the line of its value and how far away it is, squared.
    fn run(&mut self, line: &mut [f64]) {
        self.from.clear();
        self.from.extend_from_slice(line);
        self.lowest.clear();
        self.starts.clear();
        for (at, value) in self.from.iter().enumerate() {
            let height = |at: usize, value: f64| value + (at * at) as f64;
            let mut start = f64::NEG_INFINITY;
            while let Some(last) = self.lowest.last() {
                start = (height(at, *value) - height(*last, self.from[*last])) / (2 * (at - last)) as f64;
                if start > self.starts[self.starts.len() - 1] {
                    break;
                }
                self.lowest.pop();
                self.starts.pop();
                start = f64::NEG_INFINITY;
            }
            self.lowest.push(at);
            self.starts.push(start);
        }
        let mut current = 0;
        for (at, value) in line.iter_mut().enumerate() {
            while self.starts.get(current + 1).is_some_and(|start| *start < at as f64) {
                current += 1;
            }
            let stands = self.lowest[current];
            *value = self.from[stands] + (at.abs_diff(stands) as f64).powi(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the distance worked out pixel by pixel, on a shape with a hole and a slanted, half covered edge.
    #[test]
    fn a_depth_is_the_distance_to_the_nearest_edge() {
        let (width, height) = (23, 17);
        let coverage: Vec<f32> = (0..width * height)
            .map(|at| {
                let (x, y) = ((at % width) as f32, (at / width) as f32);
                let hole = (x - 8.0).abs() < 2.0 && (y - 8.0).abs() < 2.0;
                if hole || !(2.0..=14.0).contains(&y) || x < 2.0 { 0.0 } else { (19.3 - x - y * 0.25).clamp(0.0, 0.9999) }
            })
            .collect();
        let depths = depths(&coverage, width);
        for (at, depth) in depths.iter().enumerate() {
            let nearest = (0..coverage.len())
                .filter(|edge| coverage[*edge] < 0.99)
                .map(|edge| {
                    let (dx, dy) = ((at % width).abs_diff(edge % width) as f32, (at / width).abs_diff(edge / width) as f32);
                    dx * dx + dy * dy + (coverage[edge] - 0.5).max(0.0).powi(2)
                })
                .fold(f32::MAX, f32::min)
                .sqrt();
            assert!((depth - nearest).abs() < 1e-3, "pixel {at}: {depth} for {nearest}");
        }
        assert!(super::depths(&[1.0; 12], 4).iter().all(|depth| *depth == 7.0), "all letter, no edge: still a number");
    }
}
