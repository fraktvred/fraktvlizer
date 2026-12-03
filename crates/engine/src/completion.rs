//! Whether the GPU has finished, and reading its work back: a done report per submission (`Done`), one
//! read a caller may wait for (`Read`), and a ring of reads never waited for (`Ring`).
//!
//! Every one survives wgpu-core 30 dropping the map and done callbacks it collected when a surface
//! configure loses its race (`crates/output/CLAUDE.md`): the buffer is mapped, the work done, but no
//! callback fires. A callback dropped unfired is told by its `Report`'s drop and answered at once (a done
//! report asked for again, a buffer asked whether it is mapped); one neither fired nor dropped is answered
//! by time (`REARM`, a ring whose every slot waits, `GIVE_UP`). Maps are asked for on the encoder
//! (`map_buffer_on_submit`), so a reader needs no call after its encoder is submitted, whoever submits it.
//! The wgpu calls sit behind `seam`, which the tests replace with a fake that loses callbacks on demand.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

mod seam;
pub use seam::{Mappable, Queue};

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

/// How long a done report may stay unanswered before it is asked for again: rarely enough that a GPU
/// behind on a dear patch piles up few callbacks, soon enough that a held-back render loop goes on.
pub const REARM: Duration = Duration::from_millis(250);

/// How long a read not mapped yet is waited for before its slot is freed (one read lost): a lost map
/// callback must never hold a slot for good.
pub const GIVE_UP: Duration = Duration::from_secs(2);

/// How often a wait polls the device.
const POLL_EVERY: Duration = Duration::from_millis(1);

// A callback's answer, the low two bits of a `Signal` (the generation is above them).
const PENDING: u64 = 0;
const ANSWERED: u64 = 1;
const FAILED: u64 = 2;
/// The callback was dropped unfired.
const LOST: u64 = 3;

/// The answer to the newest request: a callback of an older one (a buffer used again) changes nothing.
#[derive(Default)]
struct Signal(Arc<AtomicU64>);

impl Signal {
    /// A new request: the report for its callback.
    fn ask(&self) -> Report {
        // one step, so nothing written between a read and a write is lost
        let before = self.0.try_update(Ordering::AcqRel, Ordering::Acquire, |was| Some((((was >> 2) + 1) << 2) | PENDING));
        let generation = (before.unwrap_or_else(|was| was) >> 2) + 1;
        Report { signal: self.0.clone(), generation, answered: false }
    }

    /// The same request asked again (a done report): either callback answers it. One that answered
    /// since it was looked at stays answered.
    fn ask_again(&self) -> Report {
        let mut was = self.0.load(Ordering::Acquire);
        while was & 3 != ANSWERED {
            match self.0.compare_exchange_weak(was, (was & !3) | PENDING, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break,
                Err(now) => was = now,
            }
        }
        Report { signal: self.0.clone(), generation: was >> 2, answered: false }
    }

    fn state(&self) -> u64 {
        self.0.load(Ordering::Acquire) & 3
    }
}

/// What a callback carries back: `answer` when it fires; dropped unfired, it says the callback was lost.
pub struct Report {
    signal: Arc<AtomicU64>,
    generation: u64,
    answered: bool,
}

impl Report {
    pub fn answer(mut self, ok: bool) {
        self.set(if ok { ANSWERED } else { FAILED });
    }

    fn set(&mut self, state: u64) {
        self.answered = true;
        let pending = self.generation << 2 | PENDING;
        let _ = self.signal.compare_exchange(pending, self.generation << 2 | state, Ordering::AcqRel, Ordering::Acquire);
    }
}

impl Drop for Report {
    fn drop(&mut self) {
        if !self.answered {
            self.set(LOST);
        }
    }
}

/// Whether the GPU has done everything submitted before it was made: ask `is_done` without waiting, or
/// `wait` with a deadline. A lost report is asked for again by itself.
pub struct Done<Q: Queue = wgpu::Queue> {
    queue: Q,
    signal: Signal,
    asked: Instant,
}

impl<Q: Queue + Clone> Done<Q> {
    /// Done once all work submitted to `queue` so far is.
    pub fn after(queue: &Q) -> Done<Q> {
        let signal = Signal::default();
        queue.on_done(signal.ask());
        Done { queue: queue.clone(), signal, asked: Instant::now() }
    }
}

impl<Q: Queue> Done<Q> {
    /// Never waits; asks for the report again when it was lost or has not come for `REARM` (it then comes
    /// once all work so far is done, this included).
    pub fn is_done(&mut self) -> bool {
        self.is_done_at(Instant::now())
    }

    /// Whether its report has come, without asking again: for the older of several in order, whose
    /// newest alone asks (`is_done`), since a report comes once all work before it is done.
    pub fn answered(&self) -> bool {
        self.signal.state() == ANSWERED
    }

    fn is_done_at(&mut self, now: Instant) -> bool {
        match self.signal.state() {
            ANSWERED => return true,
            LOST => {}
            _ if now.saturating_duration_since(self.asked) < REARM => return false,
            _ => {}
        }
        self.queue.on_done(self.signal.ask_again());
        self.asked = now;
        false
    }

    /// Poll `device` without waiting until done or `within` has passed; whether it is done. A waiting poll
    /// would hold the device's lock, which the output's `present` needs, for as long as the GPU takes with
    /// everything queued.
    pub fn wait(&mut self, device: &wgpu::Device, within: Duration) -> bool {
        self.wait_polling(device, within, POLL_EVERY)
    }

    /// `wait`, polling only `every` so often: for a wait that is no hurry, which then takes the device's
    /// lock less often from the render thread's `present` (the pictures thread's, 4 ms).
    pub fn wait_polling(&mut self, device: &wgpu::Device, within: Duration, every: Duration) -> bool {
        wait_until(|| drop(device.poll(wgpu::PollType::Poll)), within, every, || self.is_done())
    }
}

/// Poll with `poll` every `every` until `done` says so or `within` has passed; whether `done` did.
fn wait_until(mut poll: impl FnMut(), within: Duration, every: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() >= within {
            return false;
        }
        poll();
        std::thread::sleep(every);
    }
}

/// One read the caller waits for: `on_submit` while encoding, submit, then `wait`.
pub struct Read<B: Mappable = wgpu::Buffer> {
    buffer: B,
    signal: Signal,
}

impl<B: Mappable + Clone> Read<B> {
    /// Map `buffer` once `encoder`, which copies into it, is submitted.
    pub fn on_submit(encoder: &B::Encoder, buffer: &B) -> Read<B> {
        let signal = Signal::default();
        buffer.map_on_submit(encoder, signal.ask());
        Read { buffer: buffer.clone(), signal }
    }
}

impl<B: Mappable> Read<B> {
    /// The buffer's bytes, polling `device` without waiting for at most `within`; None when the map failed
    /// (a lost device) or never came. The buffer is left unmapped, ready for the next read.
    pub fn wait(self, device: &wgpu::Device, within: Duration) -> Option<Vec<u8>> {
        self.wait_polling(|| drop(device.poll(wgpu::PollType::Poll)), within)
    }

    fn wait_polling(self, poll: impl FnMut(), within: Duration) -> Option<Vec<u8>> {
        wait_until(poll, within, POLL_EVERY, || self.signal.state() != PENDING);
        let state = self.signal.state();
        // a lost callback still leaves the buffer mapped; a failed map leaves nothing to read
        let mut bytes = None;
        if state != FAILED && self.buffer.read_mapped(&mut |mapped| bytes = Some(mapped.to_vec())) {
            self.buffer.unmap();
        } else if state == PENDING {
            // a map still pending is aborted, or the next read's map would be refused
            self.buffer.unmap();
        }
        bytes
    }
}

/// Buffers the GPU copies into, each holding what its copy is for (`M`) until the CPU has read it back.
/// A slot also keeps what its owner made beside its buffer (`K`: a uniform, the size the buffer is for).
/// Per frame: `take_finished`, then `claim` and `fill` as the copies are encoded. Nothing to do after
/// the submit: a slot's map rides on its encoder.
pub struct Ring<K, M, B: Mappable = wgpu::Buffer> {
    slots: Vec<Slot<K, M, B>>,
    most: usize,
}

pub struct Slot<K, M, B = wgpu::Buffer> {
    pub buffer: B,
    pub kept: K,
    signal: Signal,
    /// What the copy is for and when it was filled, until it is read back; None while free.
    waiting: Option<(M, Instant)>,
    /// Given up on (`GIVE_UP`): its buffer may still have a map pending, so `claim` makes it anew.
    spoilt: bool,
}

impl<K, M, B: Mappable> Ring<K, M, B> {
    /// A ring of at most `most` slots, made as they are first needed.
    pub fn new(most: usize) -> Ring<K, M, B> {
        Ring { slots: Vec::new(), most }
    }

    pub fn slot(&self, index: usize) -> &Slot<K, M, B> {
        &self.slots[index]
    }

    /// Slots free, counting those not made yet.
    pub fn free(&self) -> usize {
        self.slots.iter().filter(|slot| slot.waiting.is_none()).count() + self.most - self.slots.len()
    }

    /// What the slots in use keep.
    pub fn in_use(&self) -> impl Iterator<Item = &K> {
        self.slots.iter().filter(|slot| slot.waiting.is_some()).map(|slot| &slot.kept)
    }

    /// A free slot whose `kept` `fits`; else a new one from `make` while there is room, else a free one
    /// remade by `make`. None when every slot is in use. The slot stays free until `fill`.
    pub fn claim(&mut self, fits: impl Fn(&K) -> bool, make: impl FnOnce() -> (B, K)) -> Option<usize> {
        let usable = |slot: &Slot<K, M, B>| slot.waiting.is_none() && !slot.spoilt;
        if let Some(index) = self.slots.iter().position(|slot| usable(slot) && fits(&slot.kept)) {
            return Some(index);
        }
        let made = |(buffer, kept)| Slot { buffer, kept, signal: Signal::default(), waiting: None, spoilt: false };
        if self.slots.len() < self.most {
            self.slots.push(made(make()));
            return Some(self.slots.len() - 1);
        }
        let free = |slot: &Slot<K, M, B>| slot.waiting.is_none();
        // a given-up slot first: its buffer is made anew anyway
        let index = self.slots.iter().position(|slot| free(slot) && slot.spoilt).or_else(|| self.slots.iter().position(free))?;
        self.slots[index] = made(make());
        Some(index)
    }

    /// The slot's copy is encoded into `encoder`, for `meta`: mapped once that encoder is submitted, in
    /// use until read back.
    pub fn fill(&mut self, index: usize, meta: M, encoder: &B::Encoder) {
        let slot = &mut self.slots[index];
        slot.buffer.map_on_submit(encoder, slot.signal.ask());
        slot.waiting = Some((meta, Instant::now()));
    }

    /// Hand each slot the GPU has finished to `each` (its bytes, what it keeps, what it was for), and
    /// free it. Never waits.
    pub fn take_finished(&mut self, each: impl FnMut(&[u8], &K, M)) {
        self.take_finished_at(Instant::now(), each);
    }

    fn take_finished_at(&mut self, now: Instant, mut each: impl FnMut(&[u8], &K, M)) {
        // A callback neither fired nor dropped would hold its slot; once every slot waits, each is asked
        // whether it is mapped (a take's every frame dropped, no GPU times at all, before the asking).
        let starved = self.slots.len() == self.most && self.slots.iter().all(|slot| slot.waiting.is_some());
        for slot in &mut self.slots {
            let Some((_, since)) = &slot.waiting else { continue };
            let late = now.saturating_duration_since(*since) >= GIVE_UP;
            let state = slot.signal.state();
            if state == FAILED {
                // nothing mapped (a lost device): the read is lost
                slot.waiting = None;
                continue;
            }
            if !(state == ANSWERED || state == LOST || starved || late) {
                continue;
            }
            let Slot { buffer, kept, waiting, .. } = slot;
            let read = buffer.read_mapped(&mut |bytes| {
                if let Some((meta, _)) = waiting.take() {
                    each(bytes, kept, meta);
                }
            });
            if read {
                buffer.unmap();
            } else if late || state == LOST {
                // not even mapped: dropped with its encoder, or the GPU this far behind. Unmapping a buffer
                // that has no map pending is an error, so the buffer is made anew instead. A lost callback
                // will never be answered, so it is given up at once: a one-slot ring (the Scope trace, the
                // phone tiles) held it for `GIVE_UP` each time.
                (slot.waiting, slot.spoilt) = (None, true);
            }
        }
    }
}
