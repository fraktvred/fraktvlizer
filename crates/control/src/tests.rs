use super::*;

/// A caught drop's first beat becomes a bar's first; the beats stay where they were.
#[test]
fn a_new_bpm_keeps_the_beat_where_it_was() {
    let mut tempo = Tempo::default();
    // 10 s at 120: beat 20, a bar's 1
    tempo.set_bpm(240.0, 10.0);
    assert_eq!(tempo.beat(10.0), 20.0, "×2 doesn't double the count");
    assert_eq!(tempo.beat(10.25), 21.0, "and runs on at the new tempo");
    assert!(!tempo.auto, "a typed tempo turns Auto off");
    tempo.set_bpm(f64::NAN, 11.0);
    assert_eq!(tempo.bpm, 240.0, "a NaN is ignored");
}

#[test]
fn a_beat_is_made_the_first_of_a_bar() {
    let mut tempo = Tempo::default();
    assert_eq!(tempo.bar_on(6.0), 2.0, "beat 6 is 2 past bar line 4");
    assert_eq!(tempo.beat(3.0), 4.0, "the old beat 6 (3 s at 120) is now bar line 4");
    assert_eq!(tempo.bar_on(4.0), 0.0, "already a bar's first");
}

#[test]
fn the_bass_is_taken_as_its_mean_since_the_last_take() {
    let levels = Levels::default();
    let mut analyzer = Analyzer::new(48000.0, levels.clone());
    let tone: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * 60.0 * std::f32::consts::TAU / 48000.0).sin()).collect();
    for chunk in tone.chunks(480) {
        analyzer.process(chunk, 1, Instant::now());
    }
    let loud = levels.take_bass();
    for chunk in vec![0.0; 48000].chunks(480) {
        analyzer.process(chunk, 1, Instant::now());
    }
    let mean = levels.take_bass();
    assert!(loud > 0.0 && mean < 0.2 * loud, "a second of silence after the tone: {mean} against {loud}");
    assert_eq!(levels.take_bass(), levels.raw_bass(), "nothing heard since: the bass as it is");
}

#[test]
fn taps_set_tempo_and_downbeat() {
    let mut tempo = Tempo { auto: false, ..Tempo::default() };
    tempo.tap(10.0); // a single tap only moves the downbeat
    assert_eq!((tempo.bpm, tempo.beat(10.5)), (120.0, 1.0));
    for i in 1..=6 {
        tempo.tap(10.0 + i as f64 * 0.4);
    }
    assert!((tempo.bpm - 150.0).abs() < 1e-6, "{}", tempo.bpm);
    assert!((tempo.beat(12.4 + 0.8) - 2.0).abs() < 1e-4);
    // uneven taps: 20 ms early and late in turn barely move the tempo once a few seconds are in
    for i in 7..=24 {
        tempo.tap(10.0 + i as f64 * 0.4 + if i % 2 == 0 { 0.02 } else { -0.02 });
        assert!((tempo.bpm - 150.0).abs() < 2.0, "tap {i}: {}", tempo.bpm);
    }
    tempo.tap(30.0); // after a pause: a new count, tempo kept
    assert!((tempo.bpm - 150.0).abs() < 2.0);
    assert_eq!(tempo.beat(30.0), 0.0);
    // a double hit (a bouncing pad) stays in the BPM field's range
    let mut bounced = Tempo { auto: false, ..Tempo::default() };
    bounced.tap(1.0);
    bounced.tap(1.03);
    assert_eq!(bounced.bpm, 400.0);
}

/// Kicks at 128 BPM (60 Hz bursts that die away) with hats on the offbeats: the analyzer finds
/// 128, not the hats' 256 or half of it; a range that leaves 128 out finds nothing near it.
#[test]
fn auto_tempo_hears_the_kick() {
    let heard = |bpm: f32, settings: AutoTempo| {
        let levels = Levels::default();
        levels.set_auto_tempo(settings);
        let rate = 48000.0;
        let beat = 60.0 / bpm;
        let samples: Vec<f32> = (0..(rate * 10.0) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let (kick, hat) = (t % beat, (t + beat / 2.0) % beat);
                0.5 * (-kick * 30.0).exp() * (kick * 60.0 * std::f32::consts::TAU).sin()
                    + 0.1 * (-hat * 200.0).exp() * (hat * 9000.0 * std::f32::consts::TAU).sin()
            })
            .collect();
        let (mut analyzer, start) = (Analyzer::new(rate, levels.clone()), Instant::now());
        for (i, chunk) in samples.chunks(512).enumerate() {
            analyzer.process(chunk, 1, start + Duration::from_secs_f32(i as f32 * 512.0 / rate));
            analyzer.settle();
        }
        levels.found().map(|found| (found.bpm, found.at.duration_since(start).as_secs_f32()))
    };
    for bpm in [92.0, 128.0, 140.0, 174.0] {
        // a range holding all four, so each is heard as itself
        let (found, at) = heard(bpm, AutoTempo { min: 88.0, max: 175.0, ..AutoTempo::default() }).unwrap();
        assert!((found - bpm).abs() < 0.5, "{bpm}: {found}");
        // the beat on a kick, not on a hat half a beat away
        let off = at % (60.0 / bpm);
        assert!(off.min(60.0 / bpm - off) < 0.012, "{bpm}: {off} s off the kick");
    }
    // drum and bass: kick on 1 and the "and" of 3, snare (noise in the mids) on 2 and 4, so the
    // pattern repeats every two beats; with 174 in the range it is 174, not 87
    let levels = Levels::default();
    levels.set_auto_tempo(AutoTempo { min: 115.0, max: 192.0, ..AutoTempo::default() });
    let (rate, beat) = (48000.0, 60.0 / 174.0);
    let mut noise = Rng(7);
    let samples: Vec<f32> = (0..(rate * 10.0) as usize)
        .map(|i| {
            let t = i as f32 / rate;
            let bar = t % (4.0 * beat);
            let kick = [0.0, 2.5 * beat].iter().map(|at| bar - at).filter(|d| *d >= 0.0).fold(f32::MAX, f32::min);
            let snare = [beat, 3.0 * beat].iter().map(|at| bar - at).filter(|d| *d >= 0.0).fold(f32::MAX, f32::min);
            0.6 * (-kick * 25.0).exp() * (kick * 55.0 * std::f32::consts::TAU).sin() + 0.4 * (-snare * 18.0).exp() * noise.next()
        })
        .collect();
    let (mut analyzer, start) = (Analyzer::new(rate, levels.clone()), Instant::now());
    for (i, chunk) in samples.chunks(512).enumerate() {
        analyzer.process(chunk, 1, start + Duration::from_secs_f32(i as f32 * 512.0 / rate));
        analyzer.settle();
    }
    let dnb = levels.found().unwrap().bpm;
    assert!((dnb - 174.0).abs() < 0.5, "{dnb}");
    // outside the range it is still heard as itself, not as its double, so it can be said
    let (fast, _) = heard(128.0, AutoTempo { min: 140.0, max: 200.0, ..AutoTempo::default() }).unwrap();
    assert!((fast - 128.0).abs() < 0.5, "{fast}");
    let silent = Levels::default();
    let mut analyzer = Analyzer::new(48000.0, silent.clone());
    for _ in 0..1000 {
        analyzer.process(&[0.0; 480], 1, Instant::now());
    }
    assert!(silent.found().is_none());
}

/// A track that fades out into faint noise is no new tempo: every estimate is the track's, and in
/// the quiet there is none, so the tempo holds (2026-12-05: an echo out read 192 and held it).
#[test]
fn a_fade_into_silence_reads_no_tempo() {
    let levels = Levels::default();
    levels.set_auto_tempo(AutoTempo { min: 115.0, max: 192.0, ..AutoTempo::default() });
    let (rate, beat) = (48000.0, 60.0 / 140.0);
    let mut noise = Rng(3);
    let samples: Vec<f32> = (0..(rate * 30.0) as usize)
        .map(|i| {
            let t = i as f32 / rate;
            // 10 s of kicks, 2 s fading out, then noise 80 dB down
            let fade = (1.0 - (t - 10.0) / 2.0).clamp(0.0, 1.0);
            let kick = t % beat;
            fade * 0.5 * (-kick * 30.0).exp() * (kick * 60.0 * std::f32::consts::TAU).sin() + 1e-4 * noise.next()
        })
        .collect();
    let (mut analyzer, start) = (Analyzer::new(rate, levels.clone()), Instant::now());
    let mut heard = Vec::new();
    for (i, chunk) in samples.chunks(512).enumerate() {
        analyzer.process(chunk, 1, start + Duration::from_secs_f32(i as f32 * 512.0 / rate));
        analyzer.settle();
        if let Some(found) = levels.found() {
            heard.push(found.bpm);
        }
    }
    assert!(heard.iter().any(|bpm| (bpm - 140.0).abs() < 0.5), "{heard:?}");
    assert!(heard.iter().all(|bpm| (bpm - 140.0).abs() < 0.5), "{heard:?}");
    assert!(levels.found().is_none(), "nothing read in the quiet");
}

/// Following keeps the beat count going through a tempo change and pulls the beats onto the heard ones.
#[test]
fn following_glides_and_keeps_the_count() {
    let (levels, start) = (Levels::default(), Instant::now());
    let mut tempo = Tempo { auto: true, ..Tempo::default() };
    let before = tempo.beat(100.0);
    levels.beat.lock().unwrap().found = Some(Found { bpm: 140.4, at: start + std::time::Duration::from_secs_f64(100.1) });
    tempo.follow(&levels, start, 100.0);
    assert_eq!(tempo.bpm, 140.0, "a new tempo is jumped to, rounded");
    assert!((tempo.beat(100.0) - before).abs() < 0.3, "the count goes on: {before} {}", tempo.beat(100.0));
    // the beats glide onto the heard ones: frame by frame for 8 s, an estimate twice a second, the beat
    // never jumping more than a frame of the tempo and a tenth (`MOST_PULL`)
    let mut last = tempo.beat(100.0);
    for frame in 1..=480 {
        let now = 100.0 + frame as f64 / 60.0;
        if frame % 30 == 0 {
            tempo.followed = None;
        }
        tempo.follow(&levels, start, now);
        let beat = tempo.beat(now);
        let most = (1.0 / 60.0) * (140.0 / 60.0) * 1.1 + 1e-4;
        assert!(beat > last && (beat - last) as f64 <= most, "frame {frame}: the beat jumped {last} → {beat}");
        last = beat;
    }
    let at_beat = tempo.beat(100.1);
    assert!((at_beat - at_beat.round()).abs() < 0.01, "on the heard beat: {at_beat}");
    // a tempo outside the range is said and leaves the tempo alone
    levels.beat.lock().unwrap().found = Some(Found { bpm: 70.0, at: start + std::time::Duration::from_secs_f64(102.0) });
    tempo.follow(&levels, start, 102.0);
    assert_eq!((tempo.bpm, tempo.outside), (140.0, Some(70.0)));
    // in Auto a tap marks the bar's first beat: the nearest beat becomes a multiple of four, the beats stay put
    let (bpm, before) = (tempo.bpm, tempo.beat(101.0));
    tempo.tap(101.0);
    let after = tempo.beat(101.0);
    assert!(tempo.auto && tempo.bpm == bpm, "Auto keeps going");
    assert!(after.round() % 4.0 == 0.0 && after.round().abs() <= before.round().abs(), "{before} → {after}");
    assert!(((after - after.round()) - (before - before.round())).abs() < 1e-3, "the beats stay where they were");
    tempo.auto = false;
    tempo.tap(103.0);
    assert_eq!(tempo.beat(103.0), 0.0, "without Auto a tap is a tap");
}

/// White noise for the tests, -1..1.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

#[test]
fn bands_follow_the_pitch_of_the_input() {
    let tone = |hz: f32| {
        let levels = Levels::default();
        let samples: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * hz * std::f32::consts::TAU / 48000.0).sin()).collect();
        Analyzer::new(48000.0, levels.clone()).process(&samples, 1, Instant::now());
        levels.bands()
    };
    // the bands come from the FFT: a tone lights its own band and next to nothing of the others
    let [bass, mid, high] = tone(60.0);
    assert!(bass > 0.3 && mid < 0.05 && high < 0.05, "{bass} {mid} {high}");
    let [bass, mid, high] = tone(800.0);
    assert!(mid > 0.3 && bass < 0.05 && high < 0.05, "{bass} {mid} {high}");
    let [bass, mid, high] = tone(10000.0);
    assert!(high > 0.3 && bass < 0.05 && mid < 0.05, "{bass} {mid} {high}");
    let silent = Levels::default();
    Analyzer::new(48000.0, silent.clone()).process(&[0.0; 4800], 2, Instant::now());
    assert_eq!(silent.bands(), [0.0; 3]);
    assert_eq!(silent.spectrum(), [0.0; SPECTRUM_BINS]);
}

/// Moving the band split moves a tone between bands, and a split that would close the mid band is kept open.
#[test]
fn the_band_split_moves_where_bass_ends() {
    let tone = |hz: f32, split: [f32; 2]| {
        let levels = Levels::default();
        levels.set_crossovers(split);
        let samples: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * hz * std::f32::consts::TAU / 48000.0).sin()).collect();
        Analyzer::new(48000.0, levels.clone()).process(&samples, 1, Instant::now());
        levels.bands()
    };
    let [bass, mid, _] = tone(400.0, CROSSOVERS);
    assert!(mid > bass, "400 Hz is mid at the usual split: {bass} {mid}");
    let [bass, mid, _] = tone(400.0, [1200.0, 5000.0]);
    assert!(bass > mid, "and bass with the bass edge at 1.2 kHz: {bass} {mid}");
    let levels = Levels::default();
    levels.set_crossovers([3000.0, 2000.0]);
    assert_eq!(levels.crossovers(), [1000.0, 2000.0]);
    levels.set_crossovers([f32::NAN, 1.0]);
    assert_eq!(levels.crossovers(), CROSSOVERS);
}

/// In Auto a tap makes its beat a bar's first, by the bars' length: bars of 4 or of 3.
#[test]
fn a_tap_in_auto_starts_a_bar_of_its_beats() {
    for bar in [4.0, 3.0] {
        let mut tempo = Tempo { auto: true, beats_per_bar: bar, ..Tempo::default() };
        tempo.tap(2.5); // beat 5 at 120 BPM
        assert_eq!(tempo.bpm, 120.0, "Auto keeps its tempo");
        assert_eq!(tempo.beat(2.5).rem_euclid(bar as f32), 0.0, "bars of {bar}");
    }
}

/// A shorter tap window forgets a tempo change's old taps sooner.
#[test]
fn the_tap_window_is_how_much_tapping_counts() {
    let tapped = |window: f64| {
        let mut tempo = Tempo { tap_window: window, auto: false, ..Tempo::default() };
        // 150 BPM for six seconds, then 120 for three
        let mut at = 0.0;
        for _ in 0..15 {
            tempo.tap(at);
            at += 0.4;
        }
        for _ in 0..6 {
            at += 0.1;
            tempo.tap(at);
            at += 0.4;
        }
        tempo.bpm
    };
    assert!((tapped(2.0) - 120.0).abs() < 1.0, "{}", tapped(2.0));
    assert!(tapped(16.0) > 125.0, "{}", tapped(16.0));
}

/// Auto lifts a quiet input until its band sits at the target, and pulls a loud one down, as loud
/// as the first show's room microphone too (bass 4 to 9 before gain); a shorter Release lets a level
/// fall further in the same silence.
#[test]
fn auto_gain_and_release() {
    let tone = |amplitude: f32| -> Vec<f32> {
        (0..48000).map(|i| amplitude * (i as f32 * 60.0 * std::f32::consts::TAU / 48000.0).sin()).collect()
    };
    // 20: the floor before (0.1) left this at full, which the 0.1 of slack below would let 9 pass
    for amplitude in [0.1, 0.9, 20.0] {
        let levels = Levels::default();
        levels.set_auto_gain(true);
        let mut analyzer = Analyzer::new(48000.0, levels.clone());
        for chunk in tone(amplitude).chunks(480) {
            analyzer.process(chunk, 1, Instant::now());
        }
        let bass = levels.bands()[0];
        assert!((bass - AUTO_TARGET).abs() < 0.1, "{amplitude}: bass at {bass}, gain {}", levels.gain());
    }
    let after_silence = |release: f32| {
        let levels = Levels::default();
        levels.set_release(release);
        let mut analyzer = Analyzer::new(48000.0, levels.clone());
        analyzer.process(&tone(0.3), 1, Instant::now());
        analyzer.process(&[0.0; 9600], 1, Instant::now());
        levels.bands()[0]
    };
    assert!(after_silence(0.05) < 0.5 * after_silence(0.5));
    let levels = Levels::default();
    levels.set_release(f32::NAN);
    assert_eq!(levels.release(), RELEASE);
}

/// What was heard follows the bands over seconds: one second of bass is only part of the way
/// there, a phrase of it is nearly all, and the high band stays low.
#[test]
fn heard_follows_the_bands_slowly() {
    let levels = Levels::default();
    levels.set_auto_gain(false);
    let mut analyzer = Analyzer::new(48000.0, levels.clone());
    let second: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * 60.0 * std::f32::consts::TAU / 48000.0).sin()).collect();
    analyzer.process(&second, 1, Instant::now());
    let (bass, early) = (levels.raw_bass(), levels.heard()[0]);
    assert!(early > 0.1 * bass && early < 0.5 * bass, "after 1 s: heard {early}, bass {bass}");
    for _ in 0..20 {
        for chunk in second.chunks(480) {
            analyzer.process(chunk, 1, Instant::now());
        }
    }
    let heard = levels.heard();
    assert!(heard[0] > 0.8 * levels.raw_bass() && heard[2] < 0.2 * heard[0], "after 21 s: {heard:?}");
    assert!((levels.bands()[0] - 2.0 * levels.raw_bass()).abs() < 1e-4, "the bands are after the default gain of 2");
}

/// Every block counts, silence too, so only an input that sends nothing stands still (`Levels::blocks`).
#[test]
fn silence_still_counts_as_blocks() {
    let levels = Levels::default();
    let mut analyzer = Analyzer::new(48000.0, levels.clone());
    assert_eq!(levels.blocks(), 0);
    for _ in 0..3 {
        analyzer.process(&[0.0; 480], 1, Instant::now());
    }
    assert_eq!(levels.blocks(), 3);
}

/// A tone lights the bin at its pitch and leaves bins more than two octaves away dark (a Hann
/// window spreads a 50 Hz tone over about an octave of the lowest bins).
#[test]
fn the_spectrum_peaks_at_the_pitch_of_the_input() {
    let bin_of = |hz: f32| ((hz / LOWEST_HZ).log2() / OCTAVES * (SPECTRUM_BINS - 1) as f32).round() as usize;
    for hz in [50.0, 440.0, 3000.0, 12000.0] {
        let levels = Levels::default();
        let samples: Vec<f32> = (0..9600).map(|i| 0.3 * (i as f32 * hz * std::f32::consts::TAU / 48000.0).sin()).collect();
        Analyzer::new(48000.0, levels.clone()).process(&samples, 1, Instant::now());
        let spectrum = levels.spectrum();
        let peak = (0..SPECTRUM_BINS).max_by(|a, b| spectrum[*a].total_cmp(&spectrum[*b])).unwrap();
        assert!(peak.abs_diff(bin_of(hz)) <= 1, "{hz} Hz peaks in bin {peak}, not {}", bin_of(hz));
        assert!(spectrum[peak] > 0.8, "{hz} Hz: {}", spectrum[peak]);
        let two_octaves = SPECTRUM_BINS * 2 / OCTAVES as usize;
        for (bin, level) in spectrum.iter().enumerate() {
            if bin.abs_diff(peak) > two_octaves {
                assert!(*level < 0.3, "{hz} Hz lights bin {bin}: {level}");
            }
        }
    }
}

/// A1: each kick is stamped once, near when it began, and offbeat hats stamp nothing.
#[test]
fn each_kick_is_stamped_once_where_it_begins() {
    let levels = Levels::default();
    assert_eq!(levels.kick_ago(-1.0), -1.0, "no kick yet");
    let (rate, beat) = (48000.0, 60.0 / 128.0);
    let samples: Vec<f32> = (0..(rate * 4.0) as usize)
        .map(|i| {
            let t = i as f32 / rate;
            let (kick, hat) = (t % beat, (t + beat / 2.0) % beat);
            0.5 * (-kick * 30.0).exp() * (kick * 60.0 * std::f32::consts::TAU).sin()
                + 0.1 * (-hat * 200.0).exp() * (hat * 9000.0 * std::f32::consts::TAU).sin()
        })
        .collect();
    let (mut analyzer, start) = (Analyzer::new(rate, levels.clone()), Instant::now());
    let mut stamps = Vec::new();
    for (i, chunk) in samples.chunks(256).enumerate() {
        analyzer.process(chunk, 1, start + Duration::from_secs_f32(i as f32 * 256.0 / rate));
        if let Some(at) = levels.kick_at().filter(|at| stamps.last() != Some(at)) {
            stamps.push(at);
        }
    }
    let beats = (4.0 / beat).ceil() as usize;
    assert!((beats - 1..=beats).contains(&stamps.len()), "{} stamps for {beats} kicks", stamps.len());
    for at in &stamps {
        let into = at.duration_since(start).as_secs_f32() % beat;
        assert!(into < 0.06, "stamped {into} s after its kick");
    }
}
