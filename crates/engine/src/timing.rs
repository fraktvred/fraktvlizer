//! GPU time of each render pass, from timestamp queries the GPU writes at the start and end of a
//! pass. Results come back a few frames late through mapped buffers the render thread never waits
//! for; a frame finding no free buffer goes untimed. Needs `wgpu::Features::TIMESTAMP_QUERY`
//! (Apple GPUs have it at pass boundaries, which is all this asks for).
use crate::completion::Ring;

/// Passes timed per submission; later ones run untimed. A thumbnail batch is the largest: up to
/// 64 thumbnails of a few passes each.
pub const MAX_PASSES: u32 = 512;

/// Readback buffers in flight: the GPU is at most a few frames behind, so a frame finds one free.
const READS: usize = 4;

/// Bytes of every pass's two timestamps.
const SIZE: u64 = MAX_PASSES as u64 * 2 * wgpu::QUERY_SIZE as u64;

/// A pass's name and tag (`Timing::pass_tagged`).
type Counted = (String, Option<usize>);

pub struct Timing {
    device: wgpu::Device,
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    /// Each holds the times of the passes it names, by name and tag (`Timing::pass_tagged`).
    reads: Ring<(), Vec<Counted>>,
    /// Nanoseconds per timestamp tick.
    period: f32,
    /// The read the frame being encoded resolves into, and its passes so far.
    current: Option<(usize, Vec<Counted>)>,
    /// The newest frame read back: each pass's name and its own GPU milliseconds, in order. Apple
    /// GPUs start a pass before the one it reads from has finished, so a pass's own time is from its
    /// end back to its start or the previous pass's end, whichever is later; end minus start would
    /// count the wait too, and the passes would add up to several times the frame.
    pub last: Vec<(String, f32)>,
    /// The tag each of `last`'s passes was counted with (the engine's: the layer it drew for).
    pub last_tags: Vec<Option<usize>>,
    /// Frames read back so far: a new one when this moves.
    pub taken: u64,
    /// The same frame's GPU milliseconds from the first pass's start to the last one's end.
    pub span: f32,
}

impl Timing {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Timing {
        Timing {
            device: device.clone(),
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: MAX_PASSES * 2,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: SIZE,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            reads: Ring::new(READS),
            period: queue.get_timestamp_period(),
            current: None,
            last: Vec::new(),
            last_tags: Vec::new(),
            taken: 0,
            span: 0.0,
        }
    }

    /// Take in the frames the GPU has finished, then start timing a new one if a buffer is free.
    pub fn begin_frame(&mut self) {
        let period = self.period;
        self.reads.take_finished(|bytes, _, labels| {
            let ticks: Vec<u64> = bytes.as_chunks::<8>().0.iter().take(labels.len() * 2).map(|b| u64::from_ne_bytes(*b)).collect();
            let (own, span) = own_times(&ticks, period);
            let (labels, tags): (Vec<String>, Vec<Option<usize>>) = labels.into_iter().unzip();
            self.last = labels.into_iter().zip(own).collect();
            self.last_tags = tags;
            self.span = span;
            self.taken += 1;
        });
        let device = &self.device;
        let make = || {
            let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
            (device.create_buffer(&wgpu::BufferDescriptor { label: None, size: SIZE, usage, mapped_at_creation: false }), ())
        };
        self.current = self.reads.claim(|_| true, make).map(|index| (index, Vec::new()));
    }

    /// Count the next pass, named `label`, and return its slot for `writes`; None when this frame
    /// is untimed or full. Split from `writes` so the caller can hold other borrows of its owner.
    pub fn pass(&mut self, label: impl FnOnce() -> String) -> Option<u32> {
        self.pass_tagged(label, None)
    }

    /// `pass`, with a tag `last_tags` gives back with its time.
    pub fn pass_tagged(&mut self, label: impl FnOnce() -> String, tag: Option<usize>) -> Option<u32> {
        let (_, labels) = self.current.as_mut().filter(|(_, labels)| labels.len() < MAX_PASSES as usize)?;
        labels.push((label(), tag));
        Some(labels.len() as u32 - 1)
    }

    /// The timestamp writes of the pass in `slot`.
    pub fn writes(&self, slot: u32) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(slot * 2),
            end_of_pass_write_index: Some(slot * 2 + 1),
        }
    }

    /// Copy the frame's timestamps out, at the end of its encoder; a later `begin_frame` takes them in once
    /// the encoder is submitted and the GPU has done it.
    pub fn end_frame(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some((index, labels)) = self.current.take().filter(|(_, labels)| !labels.is_empty()) else { return };
        let count = labels.len() as u32 * 2;
        encoder.resolve_query_set(&self.queries, 0..count, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.reads.slot(index).buffer, 0, count as u64 * wgpu::QUERY_SIZE as u64);
        self.reads.fill(index, labels, encoder);
    }
}

/// Each pass's own milliseconds and the frame's span, from (start, end) tick pairs in pass order
/// and nanoseconds per tick; see `Timing::last`.
fn own_times(ticks: &[u64], period: f32) -> (Vec<f32>, f32) {
    let ms = |ticks: u64| ticks as f32 * period / 1e6;
    let mut previous_end = 0;
    let own = ticks
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[start, end]| {
            let own = end.saturating_sub(*start.max(&previous_end));
            previous_end = previous_end.max(*end);
            ms(own)
        })
        .collect();
    let first = ticks.iter().step_by(2).copied().min().unwrap_or(0);
    (own, ms(previous_end.saturating_sub(first)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a GPU with timestamp queries. Every read used, then waited for: the times come back and
    /// timing goes on. (A lost map callback is `readback`'s test.)
    #[test]
    fn times_come_back_and_timing_goes_on() {
        let crate::Gpu { device, queue, .. } = crate::Gpu::open();
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return;
        }
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut timing = Timing::new(&device, &queue);
        for _ in 0..READS {
            timing.begin_frame();
            let slot = timing.pass(|| "pass".into()).expect("a read is free");
            let mut encoder = device.create_command_encoder(&Default::default());
            drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                timestamp_writes: Some(timing.writes(slot)),
                ..Default::default()
            }));
            timing.end_frame(&mut encoder);
            crate::submit(&queue, [encoder.finish()]);
        }
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        timing.begin_frame();
        assert_eq!(timing.last.len(), 1, "no times taken in");
        assert_eq!(timing.taken, READS as u64);
        assert_eq!(timing.reads.free(), READS, "a read stayed in use");
        assert!(timing.current.is_some());
    }

    #[test]
    fn overlapping_passes_count_once() {
        // in ms at 1e6 ns a tick: the second pass starts at 1 but waits for the first to end at 4
        let (own, span) = super::own_times(&[0, 4, 1, 6, 6, 7], 1e6);
        assert_eq!(own, [4.0, 2.0, 1.0]);
        assert_eq!(span, 7.0);
    }
}
