//! The audio callback's work: the bands, the spectrum and the onset curve for Auto tempo (`Analyzer`).

use super::*;

/// Follows the input's three bands (from the FFT, so their edges are sharp) and its spectrum, and
/// finds the tempo.
pub struct Analyzer {
    sample_rate: f32,
    envelope: [f32; 3],
    /// `envelope` before gain and unclipped (`Levels::heard`).
    raw: [f32; 3],
    levels: Levels,
    /// Samples per onset frame (`ONSET_RATE` a second), and samples so far in the frame being heard.
    hop: usize,
    hop_samples: usize,
    /// The onset curve's transforms of the newest samples, one each frame: bass over `FFT_SIZE` (a
    /// kick needs the frequency resolution), mid and high over about a frame (a hat needs the timing).
    onset_bass: Transform,
    onset_rest: Transform,
    /// The last frame's compressed band energies, for the rise.
    last_energy: [f32; 3],
    /// How much the bands rose per frame, newest last, at most `MAX_WINDOW` seconds.
    onsets: Vec<f32>,
    /// The bass's rise alone, frame for frame with `onsets`: where the beats fall.
    kicks: Vec<f32>,
    /// Frames since the last estimate (the onset list stops growing once full, so not its length).
    since_estimate: usize,
    /// Where the onset curve goes to be estimated, off the audio thread.
    estimates: Estimates,
    spectrum: Spectrum,
    /// The loudest band's recent peak before gain, falling over `AUTO_RELEASE`: what Auto aims by.
    auto_peak: f32,
    /// Whether the last onset frame's bass rose past `KICK_ONSET`, and when the last kick was
    /// stamped (`stamp_kick`).
    kick_up: bool,
    last_kick: Option<Instant>,
}

/// The least time between two kicks an envelope is started by: a kick's rise can span two onset
/// frames. A guess; 0.1 s is a 16th at 150 BPM.
const KICK_GAP: Duration = Duration::from_millis(100);

/// A copy of the onset curve on its way to the estimate thread, ending at `end`. There is only one:
/// the thread sends it back when done, so the audio callback never allocates, and holding it means
/// the thread is idle.
struct Window {
    onsets: Vec<f32>,
    kicks: Vec<f32>,
    end: Instant,
}

/// The audio callback's end of the estimate thread (`estimate_thread`).
struct Estimates {
    send: SyncSender<Window>,
    back: Receiver<Window>,
    /// The window, while the thread doesn't have it.
    spare: Option<Window>,
}

impl Estimates {
    /// Starts the thread; it ends when this is dropped (with the audio stream).
    fn start(levels: Levels) -> Estimates {
        let (send, windows) = sync_channel(1);
        let (done, back) = sync_channel(1);
        // a thread that can't start leaves Auto without estimates, which it already says as "no clear beat"
        let _ = std::thread::Builder::new().name("auto tempo".into()).spawn(move || estimate_thread(levels, windows, done));
        let most = (MAX_WINDOW * ONSET_RATE) as usize;
        let window = Window { onsets: Vec::with_capacity(most), kicks: Vec::with_capacity(most), end: Instant::now() };
        Estimates { send, back, spare: Some(window) }
    }
}

/// Estimates each window it is sent into `levels`' beat, then hands the window back. An estimate is
/// about a million multiply-adds, too long for the real-time audio callback.
fn estimate_thread(levels: Levels, windows: Receiver<Window>, done: SyncSender<Window>) {
    for window in windows {
        let settings = lock(&levels.beat).settings;
        let n = window.onsets.len();
        let frames = ((settings.window.clamp(2.0, MAX_WINDOW) * ONSET_RATE) as usize).min(n);
        let onsets = &window.onsets[n - frames..];
        // half a frame back: the rise is somewhere in the frame, not at its end
        let found = (!fading(onsets))
            .then(|| estimate(onsets, &window.kicks[n - frames..], ONSET_RATE, settings.min, settings.max))
            .flatten()
            .map(|(bpm, since)| Found { bpm, at: window.end - Duration::from_secs_f32((since + 0.5) / ONSET_RATE) });
        lock(&levels.beat).found = found;
        if done.send(window).is_err() {
            return;
        }
    }
}

/// Samples per transform: at 48 kHz 43 ms, 23 Hz apart, so the lowest bins share their FFT bins
/// (they are interpolated); longer would blur kicks in time.
const FFT_SIZE: usize = 2048;

/// Samples between two transforms: about 94 a second at 48 kHz, more than any frame rate.
const FFT_HOP: usize = 512;

/// The quietest level shown, in dB of a full-scale sine after the gain; 6 dB under full scale is 1.
const FLOOR_DB: f32 = -60.0;

/// The input's spectrum in `SPECTRUM_BINS` log-spaced bins, from a Hann-windowed FFT of the last
/// `FFT_SIZE` samples every `FFT_HOP`. Every buffer is made in `new`, so the audio callback never allocates.
struct Spectrum {
    transform: Transform,
    /// The last `FFT_SIZE` mono samples; `at` is where the next one goes.
    ring: Vec<f32>,
    at: usize,
    since: usize,
    /// Each bin's edges in FFT bins, and its centre frequency.
    edges: [(f32, f32, f32); SPECTRUM_BINS],
    level: [f32; SPECTRUM_BINS],
}

impl Spectrum {
    fn new(sample_rate: f32) -> Spectrum {
        let step = OCTAVES / (SPECTRUM_BINS - 1) as f32;
        let edges = std::array::from_fn(|i| {
            let hz = LOWEST_HZ * (i as f32 * step).exp2();
            let to_bin = FFT_SIZE as f32 / sample_rate;
            (hz * (-0.5 * step).exp2() * to_bin, hz * (0.5 * step).exp2() * to_bin, hz)
        });
        Spectrum { transform: Transform::new(FFT_SIZE), ring: vec![0.0; FFT_SIZE], at: 0, since: 0, edges, level: [0.0; SPECTRUM_BINS] }
    }

    /// Take one mono sample; true when a new spectrum is in `level`. `decay`: how much a level falls per transform.
    fn push(&mut self, x: f32, gain: f32, decay: f32) -> bool {
        self.ring[self.at] = x;
        self.at = (self.at + 1) % FFT_SIZE;
        self.since += 1;
        if self.since < FFT_HOP {
            return false;
        }
        self.since = 0;
        self.transform.run(&self.ring, self.at);
        // a sine of amplitude a peaks at a · N / 4 under a Hann window
        let magnitude = |k: usize| self.transform.buffer[k.min(FFT_SIZE / 2)].norm() * 4.0 / FFT_SIZE as f32;
        for (level, (lo, hi, hz)) in self.level.iter_mut().zip(self.edges) {
            let peak = if hi - lo < 1.0 {
                // narrower than an FFT bin: read between the two around its middle
                let k = 0.5 * (lo + hi);
                let (below, frac) = (k.floor() as usize, k.fract());
                magnitude(below) * (1.0 - frac) + magnitude(below + 1) * frac
            } else {
                (lo.ceil() as usize..=hi.floor() as usize).map(magnitude).fold(0.0, f32::max)
            };
            // music has far less energy up high: +3 dB an octave above 100 Hz brings it to a similar range
            let tilt = (hz / 100.0).max(1.0).sqrt();
            let db = 20.0 * (peak * gain * tilt).max(1e-9).log10();
            let now = ((db - FLOOR_DB) / (-6.0 - FLOOR_DB)).clamp(0.0, 1.0);
            *level = now.max(*level * decay);
        }
        true
    }

    /// Bass, mid and high of the last transform as amplitudes (see `Transform::bands`).
    fn bands(&self, crossovers: [f32; 2], sample_rate: f32) -> [f32; 3] {
        self.transform.bands(crossovers, sample_rate).map(f32::sqrt)
    }
}

/// A Hann-windowed FFT of the newest `size` samples of a ring, its buffers made in `new` so the
/// audio callback never allocates.
struct Transform {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    buffer: Vec<rustfft::num_complex::Complex<f32>>,
    scratch: Vec<rustfft::num_complex::Complex<f32>>,
}

impl Transform {
    fn new(size: usize) -> Transform {
        let fft = rustfft::FftPlanner::new().plan_fft_forward(size);
        Transform {
            window: (0..size).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos()).collect(),
            buffer: vec![Default::default(); size],
            scratch: vec![Default::default(); fft.get_inplace_scratch_len()],
            fft,
        }
    }

    /// Transform the newest samples of `ring`, whose oldest is at `at` (it must be at least as long).
    fn run(&mut self, ring: &[f32], at: usize) {
        let (size, len) = (self.buffer.len(), ring.len());
        for (i, slot) in self.buffer.iter_mut().enumerate() {
            *slot = rustfft::num_complex::Complex::new(ring[(at + len - size + i) % len] * self.window[i], 0.0);
        }
        self.fft.process_with_scratch(&mut self.buffer, &mut self.scratch);
    }

    /// Bass, mid and high of the last transform as squared amplitudes: a sine of amplitude a inside
    /// one band reads a² there, noise the energy of every FFT bin in the band. `crossovers` in Hz;
    /// DC is left out.
    fn bands(&self, crossovers: [f32; 2], sample_rate: f32) -> [f32; 3] {
        let size = self.buffer.len();
        let to_bin = |hz: f32| ((hz * size as f32 / sample_rate).round() as usize).clamp(1, size / 2 + 1);
        let [bass, high] = crossovers.map(to_bin);
        // a sine of amplitude a peaks at a · N / 4 under a Hann window, which spreads its energy
        // over 1.5 times its peak bin's
        let scale = (4.0 / size as f32).powi(2) / 1.5;
        let power = |bins: std::ops::Range<usize>| self.buffer[bins].iter().map(|c| c.norm_sqr()).sum::<f32>() * scale;
        [power(1..bass), power(bass..high), power(high..size / 2 + 1)]
    }
}

/// Onset frames a second, so a lag of one frame is 10 ms.
const ONSET_RATE: f32 = 100.0;

/// The longest window `AutoTempo` may ask for (seconds).
pub const MAX_WINDOW: f32 = 16.0;

/// How well the beat must match itself, against the onset curve's match with itself at no lag, for
/// an estimate to count. 0.15 held back 5.7 % of estimates on 15 drum and bass tracks and 3.2 % on 34
/// others, and 78 % of a room microphone's wrong ones (2026-11-15).
pub(super) const CLEAR_BEAT: f32 = 0.15;

/// A window whose newer half has less than this share of its older half's onsets is a fade, and one
/// whose newer half averages under `SILENT_ONSET` a frame is silence: neither is read, so the tempo
/// holds. `CLEAR_BEAT` is relative, so faint noise passes it: on 2026-12-05 a track's echo out read
/// 192 (the range's top), held through 12 minutes of silence. 0.25 a guess.
const FADING: f32 = 0.25;
/// A frame's onset (log energy, before gain) that only noise stays under; a kick's passes 1 (`KICK_ONSET`).
const SILENT_ONSET: f32 = 1e-3;

fn fading(onsets: &[f32]) -> bool {
    let (older, newer) = onsets.split_at(onsets.len() / 2);
    let (older, newer) = (older.iter().sum::<f32>(), newer.iter().sum::<f32>());
    newer < SILENT_ONSET * onsets.len().div_ceil(2) as f32 || newer < FADING * older
}

/// Frames between two tempo estimates: two a second.
const ESTIMATE_EVERY: usize = 50;

/// Bass below, mid between, high above (Hz).
pub const CROSSOVERS: [f32; 2] = [150.0, 2500.0];

/// Music carries far less energy up high; these bring the bands to a similar range.
const BAND_GAIN: [f32; 3] = [1.0, 2.0, 6.0];

/// Seconds for a level to fall to about a third after a hit, by default, and the range offered.
pub const RELEASE: f32 = 0.15;

/// Seconds over which `Levels::heard` averages the bands: a phrase, so a breakdown shows but a single hit doesn't.
const HEARD_SECONDS: f32 = 4.0;

pub const RELEASE_RANGE: std::ops::RangeInclusive<f32> = 0.03..=1.0;

/// The highest gain, set by hand or by Auto.
pub const MAX_GAIN: f32 = 10.0;

/// Auto gain brings the loudest band's recent peak to this level, under the orange of the meters.
pub(super) const AUTO_TARGET: f32 = 0.8;

/// Seconds for Auto's remembered peak to fall to about a third: long enough that a breakdown doesn't
/// pump the gain up before the drop comes back.
const AUTO_RELEASE: f32 = 8.0;

/// The lowest gain Auto sets. At the first show (2026-11-21) the laptop microphone heard the club
/// 35 to 40 dB louder than music at home (bands 4 to 8 before gain, against 0.05 to 0.1): Auto
/// wanted about 0.05, held at the old floor of 0.1, and every band stayed clipped at full all night.
const AUTO_LEAST: f32 = 0.005;

/// Below this remembered peak (before gain) the input counts as silent and Auto holds its gain.
const AUTO_SILENCE: f32 = 1e-3;

impl Analyzer {
    pub fn new(sample_rate: f32, levels: Levels) -> Analyzer {
        let hop = (sample_rate / ONSET_RATE).round().max(1.0) as usize;
        let (hop_samples, last_energy, onsets) = (0, [0.0; 3], Vec::new());
        Analyzer {
            sample_rate,
            envelope: [0.0; 3],
            raw: [0.0; 3],
            levels: levels.clone(),
            hop,
            hop_samples,
            onset_bass: Transform::new(FFT_SIZE),
            // at least a frame, so no hat falls between two transforms
            onset_rest: Transform::new(hop.next_power_of_two().min(FFT_SIZE)),
            last_energy,
            onsets,
            kicks: Vec::new(),
            since_estimate: 0,
            estimates: Estimates::start(levels.clone()),
            spectrum: Spectrum::new(sample_rate),
            auto_peak: 0.0,
            kick_up: false,
            last_kick: None,
        }
    }

    /// A kick begins where the bass first rises past `KICK_ONSET` (the music reader's kick, a
    /// guess for envelopes), at most once per `KICK_GAP`: stamped at `end` for `Levels::kick_ago`.
    fn stamp_kick(&mut self, bass_rise: f32, end: Instant) {
        let up = bass_rise > KICK_ONSET;
        if up && !self.kick_up && self.last_kick.is_none_or(|last| end.saturating_duration_since(last) >= KICK_GAP) {
            self.last_kick = Some(end);
            let nanos = end.saturating_duration_since(epoch()).as_nanos().min(u64::MAX as u128 - 1) as u64;
            self.levels.kick_stamp.store(nanos + 1, Relaxed);
        }
        self.kick_up = up;
    }

    /// Feed interleaved samples, the first captured at `first`; updates the shared levels.
    pub fn process(&mut self, samples: &[f32], channels: usize, first: Instant) {
        let gain = self.levels.gain();
        let crossovers = self.levels.crossovers();
        let release = self.levels.release();
        let decay = (-(FFT_HOP as f32) / (release * self.sample_rate)).exp();
        let auto_fall = (-(FFT_HOP as f32) / (AUTO_RELEASE * self.sample_rate)).exp();
        for (at, frame) in samples.chunks(channels.max(1)).enumerate() {
            let x = frame.iter().sum::<f32>() / frame.len() as f32;
            if self.spectrum.push(x, gain, decay) {
                for (slot, level) in self.levels.spectrum.iter().zip(self.spectrum.level) {
                    slot.store(level.to_bits(), Relaxed);
                }
                let bands = self.spectrum.bands(crossovers, self.sample_rate);
                // before gain, so Auto's own changes never feed back into what it measures
                let loudest = (0..3).map(|i| bands[i] * BAND_GAIN[i]).fold(0.0_f32, f32::max);
                self.auto_peak = loudest.max(self.auto_peak * auto_fall);
                for i in 0..3 {
                    // jump up on a hit, fall slowly: modulation should snap to the beat, not flicker
                    self.envelope[i] = (bands[i] * gain * BAND_GAIN[i]).max(self.envelope[i] * decay);
                    self.raw[i] = (bands[i] * BAND_GAIN[i]).max(self.raw[i] * decay);
                }
            }
            self.hop_samples += 1;
            if self.hop_samples == self.hop {
                self.end_hop(first + Duration::from_secs_f32((at + 1) as f32 / self.sample_rate), crossovers);
            }
        }
        // once per block: the block's last level stands for the block, fine for a seconds-long average
        let follow = 1.0 - (-((samples.len() / channels.max(1)) as f32) / (HEARD_SECONDS * self.sample_rate)).exp();
        for i in 0..3 {
            let level = self.envelope[i].min(1.0);
            self.levels.bands[i].store(level.to_bits(), Relaxed);
            let heard = f32::from_bits(self.levels.heard[i].load(Relaxed));
            self.levels.heard[i].store((heard + follow * (self.raw[i] - heard)).to_bits(), Relaxed);
        }
        self.levels.raw_bass.store(self.raw[0].to_bits(), Relaxed);
        add_to_mean(&self.levels.bass_sum, self.raw[0]);
        add_to_mean(&self.levels.level_sum, self.raw.iter().sum());
        self.levels.blocks.fetch_add(1, Relaxed);
        // Auto: the gain that brings the remembered peak to the target; silence keeps the gain it had
        if self.levels.auto_gain() && self.auto_peak > AUTO_SILENCE {
            self.levels.set_gain((AUTO_TARGET / self.auto_peak).clamp(AUTO_LEAST, MAX_GAIN));
        }
    }

    /// One onset frame: how much the bands rose (log energy, so a kick in a quiet break counts like
    /// one in a loud part), bass counted fullest; every `ESTIMATE_EVERY` frames a new estimate.
    /// `end` is when the frame's last sample was captured. The bands come from the FFT, as the
    /// levels do: the one-pole filters before them let a kick into mid and high and hats into the
    /// bass, and the sharp bands read more tracks right (2026-11-16, `tests/tracks.rs` on 30 tracks:
    /// 85 % → 88 % in the default range, 87 % → 91 % in 115–192).
    fn end_hop(&mut self, end: Instant, crossovers: [f32; 2]) {
        let (ring, at) = (&self.spectrum.ring, self.spectrum.at);
        self.onset_bass.run(ring, at);
        self.onset_rest.run(ring, at);
        let [bass, ..] = self.onset_bass.bands(crossovers, self.sample_rate);
        let [_, mid, high] = self.onset_rest.bands(crossovers, self.sample_rate);
        let mut rise = [0.0; 3];
        for (i, rise) in rise.iter_mut().enumerate() {
            // half the squared amplitude: a sine's mean square, which the 1e4 was set for
            let energy = (1.0 + 1e4 * 0.5 * [bass, mid, high][i]).ln();
            *rise = (energy - self.last_energy[i]).max(0.0);
            self.last_energy[i] = energy;
        }
        self.hop_samples = 0;
        self.onsets.push(rise[0] + 0.5 * (rise[1] + rise[2]));
        self.kicks.push(rise[0]);
        self.levels.kick.fetch_max(rise[0].max(0.0).to_bits(), Relaxed);
        self.stamp_kick(rise[0], end);
        let most = (MAX_WINDOW * ONSET_RATE) as usize;
        if self.onsets.len() > most {
            self.onsets.drain(..self.onsets.len() - most);
            self.kicks.drain(..self.kicks.len() - most);
        }
        self.since_estimate += 1;
        if self.since_estimate < ESTIMATE_EVERY {
            return;
        }
        self.since_estimate = 0;
        let estimates = &mut self.estimates;
        if let Ok(window) = estimates.back.try_recv() {
            estimates.spare = Some(window);
        }
        // the thread is still on the last one: a missed estimate is followed by the next
        let Some(mut window) = estimates.spare.take() else { return };
        // within the capacity it was made with (`MAX_WINDOW`), so no allocation
        window.onsets.clear();
        window.onsets.extend_from_slice(&self.onsets);
        window.kicks.clear();
        window.kicks.extend_from_slice(&self.kicks);
        // a Hann window's energy rises fastest when a hit is a quarter of the way in from its newest
        // end, so that is when the kicks' rise peaks
        let quarter = Duration::from_secs_f32(self.onset_bass.buffer.len() as f32 / 4.0 / self.sample_rate);
        window.end = end.checked_sub(quarter).unwrap_or(end);
        // never full (there is one window); disconnected only if the thread never started
        let _ = estimates.send.try_send(window);
    }

    /// Waits until the estimate thread is done with the window it has, so its tempo is in `Levels`.
    /// For tests, which feed audio faster than real time.
    pub fn settle(&mut self) {
        if self.estimates.spare.is_none() {
            self.estimates.spare = self.estimates.back.recv().ok();
        }
    }
}
