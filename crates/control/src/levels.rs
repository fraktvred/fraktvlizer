//! What the audio thread hands the app: the bands, the gain, the spectrum and the beat it found (`Levels`).

use super::*;

/// Bins of the spectrum, low to high: bin i is centred on `LOWEST_HZ` · 2^(i · `OCTAVES` / (`SPECTRUM_BINS` − 1)) Hz,
/// so 30 Hz to 15 360 Hz. The engine has the same layout (`engine::SPECTRUM_BINS`, `engine::spectrum_hz`);
/// the app's tests hold the two together.
pub const SPECTRUM_BINS: usize = 64;

pub const LOWEST_HZ: f32 = 30.0;

pub const OCTAVES: f32 = 9.0;

/// Audio level 0..1 in three bands (bass, mid, high) plus the input gain, the spectrum, and the
/// tempo heard, shared between the audio thread and whoever reads them.
#[derive(Clone)]
pub struct Levels {
    pub(super) bands: Arc<[AtomicU32; 4]>,
    /// The bands before gain and unclipped, averaged over `HEARD_SECONDS`: what the music is like
    /// now, not this hit.
    pub(super) heard: Arc<[AtomicU32; 3]>,
    /// The bass now as `bands` has it, but before gain and unclipped.
    pub(super) raw_bass: Arc<AtomicU32>,
    pub(super) spectrum: Arc<[AtomicU32; SPECTRUM_BINS]>,
    /// Seconds for a level to fall to about a third after a hit (bands and spectrum).
    release: Arc<AtomicU32>,
    /// The analyzer sets the gain itself, so the loudest recent part fills `AUTO_TARGET`.
    auto_gain: Arc<AtomicBool>,
    /// Written by the estimate thread; the audio callback never locks it, so a reader never holds it up.
    pub(super) beat: Arc<Mutex<Beat>>,
    /// Why the input stopped (unplugged, taken by another program), until the app takes it to say so.
    pub(super) problem: Arc<Mutex<Option<String>>>,
    /// Where bass ends and where high begins, in Hz (`CROSSOVERS`, `set_crossovers`).
    crossovers: Arc<[AtomicU32; 2]>,
    /// The input's sound itself, for Capture; replaced each time an input starts (`listen`).
    pub(super) tap: Arc<Mutex<Option<Arc<Tap>>>>,
    /// The bass's biggest onset (auto tempo's `kicks`) since `take_kick`, as f32 bits: non-negative,
    /// so the bits order as the numbers do and `fetch_max` keeps the biggest without a lock.
    pub(super) kick: Arc<AtomicU32>,
    /// When the last kick began (`Analyzer::stamp_kick`), as nanoseconds after `epoch()` plus one;
    /// 0 before the first. For kick-started envelopes (A1).
    pub(super) kick_stamp: Arc<AtomicU64>,
    /// `raw_bass` summed once per audio block since `take_bass` (high 32 bits, f32) and the blocks
    /// counted (low 32): one word, so a take never splits a sum from its count.
    pub(super) bass_sum: Arc<AtomicU64>,
    /// The three raw bands' sum, summed and counted the same way since `take_level`.
    pub(super) level_sum: Arc<AtomicU64>,
    /// Audio blocks the input has handed over, ever: one that stops counting has stopped sending
    /// without an error (2026-11-22: 40 minutes at a show, `heard` frozen, nothing said).
    pub(super) blocks: Arc<AtomicU64>,
}

impl Default for Levels {
    fn default() -> Levels {
        let levels = Levels {
            bands: Arc::new(Default::default()),
            heard: Arc::new(Default::default()),
            raw_bass: Default::default(),
            spectrum: Arc::new([const { AtomicU32::new(0) }; SPECTRUM_BINS]),
            release: Arc::new(AtomicU32::new(RELEASE.to_bits())),
            auto_gain: Arc::new(AtomicBool::new(true)),
            beat: Default::default(),
            problem: Default::default(),
            crossovers: Arc::new(CROSSOVERS.map(|hz| AtomicU32::new(hz.to_bits()))),
            tap: Default::default(),
            kick: Default::default(),
            kick_stamp: Default::default(),
            bass_sum: Default::default(),
            level_sum: Default::default(),
            blocks: Default::default(),
        };
        levels.set_gain(2.0);
        // before any capture time it will be compared with
        epoch();
        levels
    }
}

/// What kick stamps count from: an `Instant` can't sit in an atomic, nanoseconds after this can.
pub(super) fn epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Adds `x` to a sum kept as one word (high 32 bits the f32 sum, low 32 the count), so a take
/// never splits a sum from its count. A compare-and-swap loop, no lock: a take between two tries
/// only starts the sum over.
pub(super) fn add_to_mean(packed: &AtomicU64, x: f32) {
    let _ = packed.try_update(Relaxed, Relaxed, |packed| {
        let (sum, blocks) = (f32::from_bits((packed >> 32) as u32), packed as u32);
        Some(((sum + x).to_bits() as u64) << 32 | blocks.saturating_add(1) as u64)
    });
}

/// The mean of what `add_to_mean` summed since the last take, None if nothing was.
fn take_mean(packed: &AtomicU64) -> Option<f32> {
    let packed = packed.swap(0, Relaxed);
    let (sum, blocks) = (f32::from_bits((packed >> 32) as u32), packed as u32);
    (blocks > 0).then(|| sum / blocks as f32)
}

impl Levels {
    pub fn bands(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| f32::from_bits(self.bands[i].load(Relaxed)))
    }

    /// The bands averaged over the last few seconds (`HEARD_SECONDS`), for the music reader
    /// (`Sections`) and Jam's log: how much bass, mid and high the music has, where `bands` jumps
    /// with every hit. Before gain and unclipped, so neither the gain nor Auto moves what the
    /// reader compares (at the default gain 2, mid and high sat at 1 most of a drop).
    pub fn heard(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| f32::from_bits(self.heard[i].load(Relaxed)))
    }

    /// The bass now, as `bands()[0]` before gain and unclipped.
    pub fn raw_bass(&self) -> f32 {
        f32::from_bits(self.raw_bass.load(Relaxed))
    }

    /// Level 0..1 per bin, low to high (see `SPECTRUM_BINS`), following like the bands: up at once, down in `release`.
    pub fn spectrum(&self) -> [f32; SPECTRUM_BINS] {
        std::array::from_fn(|i| f32::from_bits(self.spectrum[i].load(Relaxed)))
    }

    /// The bass's biggest onset since the last call, for `Sections` once a beat.
    /// `raw_bass` averaged since the last take (over the beat, for the music reader: once a beat it
    /// is read where the bass sits between two kicks), or as it is now if no audio came since.
    pub fn take_bass(&self) -> f32 {
        take_mean(&self.bass_sum).unwrap_or_else(|| self.raw_bass())
    }

    /// How loud the whole mix was since the last take: the three bands before gain and unclipped,
    /// summed and averaged over the beat, for the music reader's quiet end of a drop. 0 if no audio came since.
    pub fn take_level(&self) -> f32 {
        take_mean(&self.level_sum).unwrap_or(0.0)
    }

    pub fn take_kick(&self) -> f32 {
        f32::from_bits(self.kick.swap(0, Relaxed))
    }

    /// When the last kick began, None before the first.
    pub(super) fn kick_at(&self) -> Option<Instant> {
        let stamp = self.kick_stamp.load(Relaxed);
        (stamp > 0).then(|| epoch() + Duration::from_nanos(stamp - 1))
    }

    /// Seconds since the last kick began, for `engine::Signals::kick_ago`; `never` before the
    /// first. Not below 0: a stamp dated a hair after now (the capture's clock) reads as now.
    pub fn kick_ago(&self, never: f32) -> f32 {
        self.kick_at().map_or(never, |at| Instant::now().saturating_duration_since(at).as_secs_f32())
    }

    /// Why the audio input stopped, once: the release build on Windows has no console to print it to.
    pub fn take_problem(&self) -> Option<String> {
        lock(&self.problem).take()
    }

    /// Audio blocks heard so far. Silence still counts; it stands still only while the input sends nothing.
    pub fn blocks(&self) -> u64 {
        self.blocks.load(Relaxed)
    }

    /// The running input's last `TAP_SECONDS` of sound; None before an input has started.
    pub fn tap(&self) -> Option<Arc<Tap>> {
        lock(&self.tap).clone()
    }

    pub fn gain(&self) -> f32 {
        f32::from_bits(self.bands[3].load(Relaxed))
    }

    /// How much the input is amplified before measuring; set by ear per venue.
    pub fn set_gain(&self, gain: f32) {
        self.bands[3].store(gain.to_bits(), Relaxed)
    }

    pub fn release(&self) -> f32 {
        f32::from_bits(self.release.load(Relaxed))
    }

    /// How fast levels fall back after a hit, clamped to `RELEASE_RANGE`.
    pub fn set_release(&self, seconds: f32) {
        let seconds = if seconds.is_finite() { seconds.clamp(*RELEASE_RANGE.start(), *RELEASE_RANGE.end()) } else { RELEASE };
        self.release.store(seconds.to_bits(), Relaxed)
    }

    pub fn auto_gain(&self) -> bool {
        self.auto_gain.load(Relaxed)
    }

    pub fn set_auto_gain(&self, on: bool) {
        self.auto_gain.store(on, Relaxed)
    }

    pub fn crossovers(&self) -> [f32; 2] {
        [0, 1].map(|i| f32::from_bits(self.crossovers[i].load(Relaxed)))
    }

    /// Where the bass band ends and the high band begins, in Hz: kept 20 Hz..20 kHz with the bass
    /// edge an octave under the high one, so the mid band never vanishes.
    pub fn set_crossovers(&self, [bass, high]: [f32; 2]) {
        let [bass, high] = if bass.is_finite() && high.is_finite() { [bass, high] } else { CROSSOVERS };
        let high = high.clamp(80.0, 20000.0);
        let bass = bass.clamp(20.0, high / 2.0);
        self.crossovers[0].store(bass.to_bits(), Relaxed);
        self.crossovers[1].store(high.to_bits(), Relaxed);
    }

    pub fn set_auto_tempo(&self, settings: AutoTempo) {
        lock(&self.beat).settings = settings;
    }

    /// The newest tempo heard; None while the input is silent or has no clear beat.
    pub fn found(&self) -> Option<Found> {
        lock(&self.beat).found
    }
}
