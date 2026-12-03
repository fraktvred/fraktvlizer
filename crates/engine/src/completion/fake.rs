//! A GPU for `completion`'s tests that answers, loses or holds its callbacks on demand, as wgpu-core 30
//! does on a lost configure race; it panics where wgpu would report an error (unmapping a buffer that has
//! no map, mapping one already mapped).
use super::*;
use std::sync::Mutex;

#[derive(Clone, Default)]
pub(super) struct FakeBuffer(Arc<Mutex<Bytes>>);

#[derive(Default)]
struct Bytes {
    bytes: Vec<u8>,
    mapped: bool,
    pending: bool,
}

impl FakeBuffer {
    pub(super) fn new(bytes: &[u8]) -> FakeBuffer {
        FakeBuffer(Arc::new(Mutex::new(Bytes { bytes: bytes.to_vec(), ..Bytes::default() })))
    }

    pub(super) fn mapped(&self) -> bool {
        self.0.lock().unwrap().mapped
    }
}

/// Maps waiting for their submit.
#[derive(Default)]
pub(super) struct FakeEncoder(Mutex<Vec<(FakeBuffer, Report)>>);

/// What the GPU does with a callback when its work is done.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Callbacks {
    Fire,
    /// Dropped unfired, as a lost configure race does.
    Lose,
    /// Kept, neither fired nor dropped.
    Hold,
}

#[derive(Clone, Default)]
pub(super) struct FakeGpu(Arc<Mutex<Work>>);

#[derive(Default)]
struct Work {
    maps: Vec<(FakeBuffer, Report)>,
    dones: Vec<Report>,
    held: Vec<Report>,
    /// Done reports asked for so far.
    asked: usize,
}

impl FakeGpu {
    pub(super) fn submit(&self, encoder: FakeEncoder) {
        let maps = encoder.0.into_inner().unwrap();
        for (buffer, _) in &maps {
            let mut state = buffer.0.lock().unwrap();
            assert!(!state.mapped && !state.pending, "a map asked for a buffer already mapped");
            state.pending = true;
        }
        self.0.lock().unwrap().maps.extend(maps);
    }

    /// The GPU finishes everything submitted: buffers are mapped, callbacks treated as `callbacks` says.
    pub(super) fn finish(&self, callbacks: Callbacks) {
        let mut work = self.0.lock().unwrap();
        let maps = std::mem::take(&mut work.maps);
        let mut reports: Vec<Report> = std::mem::take(&mut work.dones);
        for (buffer, report) in maps {
            let mut state = buffer.0.lock().unwrap();
            (state.mapped, state.pending) = (true, false);
            reports.push(report);
        }
        match callbacks {
            Callbacks::Fire => reports.into_iter().for_each(|report| report.answer(true)),
            Callbacks::Lose => drop(reports),
            Callbacks::Hold => work.held.extend(reports),
        }
    }

    /// The held callbacks fire at last.
    pub(super) fn fire_held(&self) {
        let held = std::mem::take(&mut self.0.lock().unwrap().held);
        held.into_iter().for_each(|report| report.answer(true));
    }

    pub(super) fn asked(&self) -> usize {
        self.0.lock().unwrap().asked
    }
}

impl Mappable for FakeBuffer {
    type Encoder = FakeEncoder;

    fn map_on_submit(&self, encoder: &FakeEncoder, report: Report) {
        encoder.0.lock().unwrap().push((self.clone(), report));
    }

    fn read_mapped(&self, read: &mut dyn FnMut(&[u8])) -> bool {
        let state = self.0.lock().unwrap();
        if state.mapped {
            read(&state.bytes);
        }
        state.mapped
    }

    fn unmap(&self) {
        let mut state = self.0.lock().unwrap();
        assert!(state.mapped || state.pending, "unmapped a buffer with no map: wgpu reports an error");
        (state.mapped, state.pending) = (false, false);
    }
}

impl Queue for FakeGpu {
    fn on_done(&self, report: Report) {
        let mut work = self.0.lock().unwrap();
        work.asked += 1;
        work.dones.push(report);
    }
}
