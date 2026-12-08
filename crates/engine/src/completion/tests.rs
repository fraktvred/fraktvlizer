//! `completion` against the fake GPU (each callback fired, lost or held), and the ring once on a real one.
use super::fake::{Callbacks, FakeBuffer, FakeEncoder, FakeGpu};
use super::*;

type FakeRing = Ring<(), u8, FakeBuffer>;

/// Fill `count` slots of `ring` with copies of byte n + 1, in one encoder submitted to `gpu`.
fn fill(ring: &mut FakeRing, gpu: &FakeGpu, count: u8) {
    let encoder = FakeEncoder::default();
    for n in 1..=count {
        let index = ring.claim(|_| true, || (FakeBuffer::new(&[n; 4]), ())).expect("a slot is free");
        ring.fill(index, n, &encoder);
    }
    gpu.submit(encoder);
}

fn taken(ring: &mut FakeRing, at: Instant) -> Vec<(u8, Vec<u8>)> {
    let mut back = Vec::new();
    ring.take_finished_at(at, |bytes, _, n| back.push((n, bytes.to_vec())));
    back.sort();
    back
}

#[test]
fn reads_come_back_once_their_maps_report() {
    let (gpu, mut ring) = (FakeGpu::default(), FakeRing::new(3));
    fill(&mut ring, &gpu, 2);
    assert_eq!(taken(&mut ring, Instant::now()), [], "the GPU has not finished");
    gpu.finish(Callbacks::Fire);
    assert_eq!(taken(&mut ring, Instant::now()), [(1, vec![1; 4]), (2, vec![2; 4])]);
    assert_eq!(ring.free(), 3);
    assert!(ring.slots.iter().all(|slot| !slot.buffer.mapped()), "a slot stayed mapped");
}

/// wgpu drops the callbacks of a lost configure race: the buffer is asked at once, with slots to spare.
#[test]
fn a_lost_map_report_is_answered_at_once() {
    let (gpu, mut ring) = (FakeGpu::default(), FakeRing::new(3));
    fill(&mut ring, &gpu, 1);
    gpu.finish(Callbacks::Lose);
    assert_eq!(taken(&mut ring, Instant::now()), [(1, vec![1; 4])]);
    assert_eq!(ring.free(), 3);
}

/// A callback neither fired nor dropped: asked once every slot waits.
#[test]
fn a_held_map_report_is_answered_once_every_slot_waits() {
    let (gpu, mut ring) = (FakeGpu::default(), FakeRing::new(2));
    fill(&mut ring, &gpu, 1);
    gpu.finish(Callbacks::Hold);
    assert_eq!(taken(&mut ring, Instant::now()), [], "a slot to spare: no asking");
    fill(&mut ring, &gpu, 1);
    assert_eq!(ring.free(), 0);
    assert_eq!(taken(&mut ring, Instant::now()), [(1, vec![1; 4])], "the second is not mapped yet");
    gpu.finish(Callbacks::Hold);
    assert_eq!(taken(&mut ring, Instant::now()), [], "one slot to spare again");
    assert_eq!(taken(&mut ring, Instant::now() + GIVE_UP), [(1, vec![1; 4])], "a late one is asked");
}

/// A copy whose encoder was dropped unsubmitted is never mapped, and its report is lost with the
/// encoder: given up at once, not after `GIVE_UP`, its buffer made anew, never unmapped (the fake
/// panics where wgpu would report an error).
#[test]
fn a_read_never_mapped_is_given_up() {
    let mut ring = FakeRing::new(1);
    let index = ring.claim(|_| true, || (FakeBuffer::new(&[7; 4]), ())).unwrap();
    ring.fill(index, 7, &FakeEncoder::default());
    assert_eq!(taken(&mut ring, Instant::now()), []);
    assert_eq!(ring.free(), 1, "given up at once");
    let mut made = false;
    let make = || {
        made = true;
        (FakeBuffer::new(&[8; 4]), ())
    };
    ring.claim(|_| true, make).unwrap();
    assert!(made, "a given-up buffer is made anew");
}

/// A copy submitted but not finished by the GPU, its report still to come, waits for `GIVE_UP`.
#[test]
fn a_read_the_gpu_is_behind_on_waits_for_give_up() {
    let (gpu, mut ring) = (FakeGpu::default(), FakeRing::new(1));
    fill(&mut ring, &gpu, 1);
    let now = Instant::now();
    assert_eq!(ring.free(), 0);
    // starved (its one slot waits), asked whether mapped: not yet, and not late
    assert_eq!(taken(&mut ring, now), []);
    assert_eq!(ring.free(), 0, "still waiting");
    assert_eq!(taken(&mut ring, now + GIVE_UP), []);
    assert_eq!(ring.free(), 1, "given up");
}

/// A late callback of a buffer's last read leaves its next read waiting.
#[test]
fn an_old_reads_callback_changes_nothing() {
    let (gpu, mut ring) = (FakeGpu::default(), FakeRing::new(1));
    fill(&mut ring, &gpu, 1);
    gpu.finish(Callbacks::Hold);
    assert_eq!(taken(&mut ring, Instant::now()), [(1, vec![1; 4])], "starved: asked");
    fill(&mut ring, &gpu, 1);
    gpu.fire_held();
    assert_eq!(ring.slots[0].signal.state(), PENDING);
}

#[test]
fn a_lost_done_report_is_asked_for_again() {
    let gpu = FakeGpu::default();
    let mut done = Done::after(&gpu);
    assert!(!done.is_done());
    gpu.finish(Callbacks::Lose);
    assert!(!done.is_done());
    assert_eq!(gpu.asked(), 2, "asked again at once");
    gpu.finish(Callbacks::Fire);
    assert!(done.is_done());
}

/// `answered` only looks: a lost report is asked for again by `is_done` alone (the render loop's newest).
#[test]
fn answered_never_asks_again() {
    let gpu = FakeGpu::default();
    let mut done = Done::after(&gpu);
    gpu.finish(Callbacks::Lose);
    assert!(!done.answered());
    assert!(!done.answered());
    assert_eq!(gpu.asked(), 1);
    assert!(!done.is_done());
    assert_eq!(gpu.asked(), 2);
    gpu.finish(Callbacks::Fire);
    assert!(done.answered());
}

/// Asking again keeps an answer that came since the signal was looked at.
#[test]
fn asking_again_keeps_an_answer() {
    let signal = Signal::default();
    let report = signal.ask();
    report.answer(true);
    drop(signal.ask_again());
    assert_eq!(signal.state(), ANSWERED);
    drop(signal.ask());
    assert_eq!(signal.state(), LOST, "a new request starts pending, and its report dropped unfired says lost");
}

#[test]
fn a_held_done_report_is_asked_for_again_after_rearm() {
    let gpu = FakeGpu::default();
    let mut done = Done::after(&gpu);
    let now = Instant::now();
    gpu.finish(Callbacks::Hold);
    assert!(!done.is_done_at(now));
    assert_eq!(gpu.asked(), 1);
    assert!(!done.is_done_at(now + REARM));
    assert_eq!(gpu.asked(), 2);
    assert!(!done.is_done_at(now + REARM), "not again before another REARM");
    assert_eq!(gpu.asked(), 2);
    gpu.finish(Callbacks::Fire);
    assert!(done.is_done());
    // the first report, fired late, answers it too
    let mut done = Done::after(&gpu);
    gpu.finish(Callbacks::Hold);
    assert!(!done.is_done_at(Instant::now() + REARM));
    gpu.fire_held();
    assert!(done.is_done());
}

#[test]
fn a_read_whose_report_was_lost_comes_back() {
    let (gpu, encoder, buffer) = (FakeGpu::default(), FakeEncoder::default(), FakeBuffer::new(&[5; 4]));
    let read = Read::on_submit(&encoder, &buffer);
    gpu.submit(encoder);
    gpu.finish(Callbacks::Lose);
    let start = Instant::now();
    assert_eq!(read.wait_polling(|| {}, Duration::from_secs(10)), Some(vec![5; 4]));
    assert!(start.elapsed() < Duration::from_secs(1), "a lost report is no wait");
    assert!(!buffer.mapped());
}

/// Past its deadline a read's pending map is aborted, so the buffer's next map is not refused.
#[test]
fn a_read_past_its_deadline_is_none() {
    let (gpu, encoder, buffer) = (FakeGpu::default(), FakeEncoder::default(), FakeBuffer::new(&[5; 4]));
    let read = Read::on_submit(&encoder, &buffer);
    gpu.submit(encoder);
    assert_eq!(read.wait_polling(|| {}, Duration::from_millis(5)), None);
    let encoder = FakeEncoder::default();
    let _again = Read::on_submit(&encoder, &buffer);
    gpu.submit(encoder);
}

/// Needs a GPU. Every slot's map report never comes: once all of them wait, they are taken in anyway,
/// with their bytes, and are free again.
#[test]
fn reads_whose_map_reports_were_lost_still_come_back() {
    const MOST: usize = 3;
    let crate::Gpu { device, queue, .. } = crate::Gpu::open();
    let source = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 4 * MOST as u64,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&source, 0, &[1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3]);
    let mut ring: Ring<(), u8> = Ring::new(MOST);
    let mut encoder = device.create_command_encoder(&Default::default());
    for n in 0..MOST {
        let make = || {
            let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
            (device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 4, usage, mapped_at_creation: false }), ())
        };
        let index = ring.claim(|_| true, make).expect("a slot is free");
        encoder.copy_buffer_to_buffer(&source, 4 * n as u64, &ring.slot(index).buffer, 0, 4);
        ring.fill(index, n as u8 + 1, &encoder);
    }
    assert_eq!(ring.free(), 0);
    assert!(ring.claim(|_| true, || unreachable!()).is_none());
    crate::submit(&queue, [encoder.finish()]);
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
    // as if no report had come: each slot's newest request unanswered
    for slot in &ring.slots {
        let generation = slot.signal.0.load(Ordering::Acquire) >> 2;
        slot.signal.0.store(generation << 2 | PENDING, Ordering::Release);
    }
    let mut back = Vec::new();
    ring.take_finished(|bytes, _, n| back.push((n, bytes.to_vec())));
    back.sort();
    assert_eq!(back, (1..=MOST as u8).map(|n| (n, vec![n; 4])).collect::<Vec<_>>());
    assert_eq!(ring.free(), MOST, "a slot stayed in use");
}
