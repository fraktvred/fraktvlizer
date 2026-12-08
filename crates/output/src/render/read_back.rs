//! Clip pictures read back off the atlas for the phone companion (`Wanted::read_back`): its
//! live Jam tiles. On the pictures thread, which already waits for each batch to finish; the
//! read itself is never waited for: it is copied after a batch, mapped, and taken on a later batch
//! once mapped, as Capture's `Grabber` does. A map callback wgpu drops (`surface_race`) costs at most
//! one read (`engine::completion::Ring`).
use super::*;
use engine::completion::Ring;

/// A cell's bytes in a row: 256 × 4, already the 256-byte multiple a copy's rows need.
const ROW: u32 = THUMBNAIL_SIZE.0 * 4;

/// What a read is for: the clips' numbers, in the order their cells were copied, and where they go.
type Waiting = (Vec<usize>, SyncSender<Cells>);

pub(super) struct CellReads {
    /// One read at a time; its slot keeps its buffer's size.
    reads: Ring<u64, Waiting>,
    /// When the last read was copied, for `ReadBack::every`.
    last: Option<Instant>,
    /// `FRAKTVLIZER_PHONE_COST`: what each read costs the thread is written to stderr.
    tell: bool,
}

impl CellReads {
    pub(super) fn new() -> CellReads {
        CellReads { reads: Ring::new(1), last: None, tell: std::env::var_os("FRAKTVLIZER_PHONE_COST").is_some() }
    }

    /// After a finished batch: hand on a read the GPU has mapped, and copy a new one when one is due.
    pub(super) fn turn(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        atlas: (&wgpu::Texture, u32),
        cells: &HashMap<(usize, usize), u32>,
        wanted: Option<&ReadBack>,
    ) {
        let started = Instant::now();
        self.take_mapped();
        let Some(wanted) = wanted else { return };
        if self.reads.free() == 0 || self.last.is_some_and(|last| last.elapsed() < wanted.every) {
            return;
        }
        let (texture, grid) = atlas;
        let found: Vec<(usize, u32)> =
            wanted.numbers.iter().filter_map(|number| Some((*number, *cells.get(&(CLIP_SLOT, *number))?))).collect();
        if found.is_empty() {
            return;
        }
        let cell_bytes = u64::from(ROW * THUMBNAIL_SIZE.1);
        let size = cell_bytes * found.len() as u64;
        let make = || {
            let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
            (
                device.create_buffer(&wgpu::BufferDescriptor { label: Some("phone tiles read"), size, usage, mapped_at_creation: false }),
                size,
            )
        };
        let Some(index) = self.reads.claim(|made| *made == size, make) else { return };
        let buffer = &self.reads.slot(index).buffer;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("phone tiles read") });
        for (at, (_, cell)) in found.iter().enumerate() {
            let origin = wgpu::Origin3d { x: cell % grid * THUMBNAIL_SIZE.0, y: cell / grid * THUMBNAIL_SIZE.1, z: 0 };
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: at as u64 * cell_bytes,
                        bytes_per_row: Some(ROW),
                        rows_per_image: Some(THUMBNAIL_SIZE.1),
                    },
                },
                wgpu::Extent3d { width: THUMBNAIL_SIZE.0, height: THUMBNAIL_SIZE.1, depth_or_array_layers: 1 },
            );
        }
        let numbers = found.into_iter().map(|(number, _)| number).collect();
        self.reads.fill(index, (numbers, wanted.to.clone()), &encoder);
        engine::submit(queue, [encoder.finish()]);
        self.last = Some(Instant::now());
        if self.tell {
            eprintln!("phone tiles: copy encoded in {:.3} ms", started.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn take_mapped(&mut self) {
        let started = Instant::now();
        let tell = self.tell;
        self.reads.take_finished(|bytes, _, (numbers, to)| {
            let cell_bytes = (ROW * THUMBNAIL_SIZE.1) as usize;
            let pictures = numbers.iter().zip(bytes.chunks_exact(cell_bytes)).map(|(number, rgba)| (*number, rgba.to_vec())).collect();
            // a phone thread still busy with the last ones: this read is dropped, never waited for
            let _ = to.try_send(Cells { size: THUMBNAIL_SIZE, pictures });
            if tell {
                eprintln!("phone tiles: {} KB taken in {:.3} ms", bytes.len() / 1024, started.elapsed().as_secs_f64() * 1000.0);
            }
        });
    }
}
