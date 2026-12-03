//! Jam's colour scheme: up to `OWN_COLOURS` colours the Colour
//! slider pulls the tiles' palettes towards, picked by hand or stolen from the picture on the
//! output. Mixed in OKLab, so halfway between two colours is no muddy grey. Not in the show:
//! kept where Heat, Colour and Light are. Autopilot never touches it.
use super::*;
use std::sync::mpsc::{Receiver, channel};

/// A colour as the show keeps it: sRGB-encoded RGB, each 0..1.
pub type Rgb = [f32; 3];

/// Stills a steal takes, over `STEAL_SECONDS`: a moving picture's colours change frame to frame.
const STILLS: u32 = 8;
const STEAL_SECONDS: f64 = 1.0;
/// Each still is shrunk to this before its colours are counted.
pub const STILL_SIZE: (u32, u32) = (64, 36);
/// Pixels darker than this are left out, or every dark show steals black.
const DARK: f32 = 0.08;
/// Clusters with fewer than this share of the pixels kept are dropped.
const SMALLEST: f32 = 0.05;
/// From this Colour up the user's colours win over Jam's taste rules (`clean`, `harsh`, the
/// Breakdown's white, effects with their own palette).
pub(crate) const SCHEME_WINS: f32 = 0.5;
/// Effects that colour the picture on their own, so a scheme can't show through them: Jam does
/// not add them while a scheme pulls (`SCHEME_WINS`).
pub(crate) const OWN_PALETTE: &[&str] = &["Thermal", "Hue", "RGB split", "RGB delay", "Chromatic aberration"];

fn linear(channel: f32) -> f32 {
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

fn encoded(channel: f32) -> f32 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.003_130_8 { channel * 12.92 } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 }
}

/// sRGB to OKLab (L 0..1, a and b about ±0.4).
pub fn oklab(rgb: Rgb) -> [f32; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab back to sRGB, clamped into the gamut.
pub fn srgb([lightness, a, b]: [f32; 3]) -> Rgb {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(encoded)
}

pub fn distance(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (oklab(a), oklab(b));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `a` moved `by` (0..1) of the way to `b`, in OKLab.
pub fn mix(a: Rgb, b: Rgb, by: f32) -> Rgb {
    if by <= 0.0 {
        return a;
    }
    if by >= 1.0 {
        return b;
    }
    let (a, b) = (oklab(a), oklab(b));
    srgb([0, 1, 2].map(|at| a[at] + (b[at] - a[at]) * by))
}

/// `scheme` turned `by` (0..1) round the wheel in OKLab, each colour's lightness and chroma kept,
/// so their distances stay (`JamControl::Hue`).
pub fn turned(scheme: &[Rgb], by: f32) -> Vec<Rgb> {
    let angle = by * std::f32::consts::TAU;
    let (sin, cos) = angle.sin_cos();
    scheme
        .iter()
        .map(|colour| {
            let [l, a, b] = oklab(*colour);
            srgb([l, a * cos - b * sin, a * sin + b * cos])
        })
        .collect()
}

/// The two palettes of a tile at Colour 1 with a scheme (section 12), each `OWN_COLOURS` long and
/// made of scheme colours only: the ramp (read by brightness) dark to lit, the loop in the vibe's
/// order. Which colours, by vibe: a Drop the two furthest apart, a Build all of them rising into the
/// brightest, Chill the two nearest each other, a Breakdown one. `tile` and `seed` turn which one
/// and which way round, so the eight tiles differ. A `full` source's loop gets its darkest colour third.
pub(crate) fn scheme_palettes(scheme: &[Rgb], vibe: Vibe, tile: usize, seed: u64, full: bool) -> (Vec<Rgb>, Vec<Rgb>) {
    let n = scheme.len();
    let lightness = |colour: &Rgb| oklab(*colour)[0];
    let by_light = |mut colours: Vec<Rgb>| {
        colours.sort_by(|a, b| lightness(a).total_cmp(&lightness(b)));
        colours
    };
    let turn = (tile as u64 + seed) % 2 == 1;
    let pair = |far: bool| {
        let mut best = (0, n.min(2) - 1, if far { -1.0 } else { f32::MAX });
        for a in 0..n {
            for b in a + 1..n {
                let apart = distance(scheme[a], scheme[b]);
                if (far && apart > best.2) || (!far && apart < best.2) {
                    best = (a, b, apart);
                }
            }
        }
        let (a, b) = (scheme[best.0], scheme[best.1]);
        if turn { vec![b, a] } else { vec![a, b] }
    };
    let chosen: Vec<Rgb> = match (vibe, n) {
        (_, 1) => vec![scheme[0]],
        (Vibe::Drop, _) => pair(true),
        (Vibe::Chill, _) => pair(false),
        (Vibe::Build, _) => by_light(scheme.to_vec()),
        (Vibe::Breakdown, _) => vec![scheme[(tile + seed as usize) % n]],
    };
    // stretched to the palette's length, so a Morph never meets another size
    let stretch =
        |colours: &[Rgb]| -> Vec<Rgb> { (0..engine::OWN_COLOURS).map(|at| colours[at * colours.len() / engine::OWN_COLOURS]).collect() };
    // one colour: a ramp dark to lit around it, as a palette by brightness needs
    let ramp = if n == 1 {
        let [l, a, b] = oklab(scheme[0]);
        [0.25, 0.6, 0.85, 1.0].iter().map(|k| srgb([l * k, a * k, b * k])).collect()
    } else {
        stretch(&by_light(chosen.clone()))
    };
    let looped: Vec<Rgb> = (0..engine::OWN_COLOURS).map(|at| chosen[at % chosen.len()]).collect();
    let mut looped = if vibe == Vibe::Build { stretch(&chosen) } else { looped };
    // the darkest of the tile's own, so a Drop keeps to its pair
    if full {
        looped[2] = by_light(chosen.clone())[0];
    }
    (ramp, looped)
}

/// The scheme's colours in `stills` (RGBA of `STILL_SIZE`): the near-black left out, the rest
/// clustered into up to `OWN_COLOURS` in OKLab (k-means from a fixed seed, so a picture steals the
/// same scheme every time), clusters under `SMALLEST` dropped, largest first. Empty when nothing
/// was left: a black picture.
pub fn steal(stills: &[Vec<u8>]) -> Vec<Rgb> {
    let pixels: Vec<[f32; 3]> = stills
        .iter()
        .flat_map(|still| still.as_chunks::<4>().0)
        .map(|pixel| [pixel[0], pixel[1], pixel[2]].map(|channel| channel as f32 / 255.0))
        .filter(|[r, g, b]| 0.2126 * r + 0.7152 * g + 0.0722 * b >= DARK)
        .map(oklab)
        .collect();
    if pixels.is_empty() {
        return Vec::new();
    }
    let near = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|at| (a[at] - b[at]).powi(2)).sum::<f32>();
    // k-means++ from a fixed seed: each next centre likelier the further it is from those so far
    let mut rng = Rng(0x5eed_c010_0123_4567);
    let mut centres = vec![pixels[((rng.next() * pixels.len() as f32) as usize).min(pixels.len() - 1)]];
    while centres.len() < engine::OWN_COLOURS {
        let far: Vec<f32> = pixels.iter().map(|pixel| centres.iter().map(|centre| near(pixel, centre)).fold(f32::MAX, f32::min)).collect();
        let total: f32 = far.iter().sum();
        // every pixel sits on a centre already: there are no more colours
        if total < 1e-9 {
            break;
        }
        let mut roll = rng.next() * total;
        let at = far.iter().position(|weight| {
            roll -= weight;
            roll <= 0.0
        });
        centres.push(pixels[at.unwrap_or(pixels.len() - 1)]);
    }
    let mut members = vec![0usize; pixels.len()];
    for _ in 0..24 {
        for (pixel, member) in pixels.iter().zip(&mut members) {
            *member = (0..centres.len()).min_by(|a, b| near(pixel, &centres[*a]).total_cmp(&near(pixel, &centres[*b]))).unwrap_or(0);
        }
        let mut sums = vec![([0.0f32; 3], 0usize); centres.len()];
        for (pixel, member) in pixels.iter().zip(&members) {
            (0..3).for_each(|at| sums[*member].0[at] += pixel[at]);
            sums[*member].1 += 1;
        }
        for (centre, (sum, count)) in centres.iter_mut().zip(&sums) {
            if *count > 0 {
                *centre = sum.map(|channel| channel / *count as f32);
            }
        }
    }
    let mut counts: Vec<(usize, [f32; 3])> =
        centres.iter().enumerate().map(|(at, centre)| (members.iter().filter(|m| **m == at).count(), *centre)).collect();
    counts.retain(|(count, _)| *count as f32 >= SMALLEST * pixels.len() as f32);
    counts.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    counts.into_iter().map(|(_, centre)| srgb(centre)).collect()
}

/// A steal on its way: the stills asked for so far, then the thread clustering them.
pub struct Stealing {
    /// On egui's clock, from the first frame it runs.
    started: Option<f64>,
    asked: u32,
    /// Each still asked for, and its pixels once they came.
    stills: Vec<(Receiver<output::Grab>, Option<Vec<u8>>)>,
    done: Option<Receiver<Vec<Rgb>>>,
}

impl App {
    /// Steal: take the scheme from the live picture (the composition before output mapping), from
    /// `STILLS` stills over a second (section 12).
    pub(crate) fn jam_steal(&mut self) {
        if self.jam.stealing.is_some() {
            return;
        }
        if self.capture.wants.is_none() {
            return self.say(Err("Nothing to steal from: the output is not running".into()));
        }
        self.jam.stealing = Some(Stealing { started: None, asked: 0, stills: Vec::new(), done: None });
    }

    /// Each frame while a steal runs: ask for the next still on time, hand them to a thread once
    /// all came in, take its scheme when it is done.
    pub(crate) fn jam_stealing(&mut self, ctx: &egui::Context) {
        let Some(stealing) = &mut self.jam.stealing else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
        let now = ctx.input(|input| input.time);
        let started = *stealing.started.get_or_insert(now);
        if let Some(done) = &stealing.done {
            let Ok(scheme) = done.try_recv() else { return };
            self.jam.stealing = None;
            if scheme.is_empty() {
                return self.say(Err("Nothing to steal: the picture is black".into()));
            }
            self.jam.scheme = scheme.clone();
            self.jam_log(log::Event::Steal { scheme });
            return self.say(Ok("Stole the picture's colours: Colour pulls the tiles towards them".into()));
        }
        let due = ((now - started) / STEAL_SECONDS * STILLS as f64).floor() as u32 + 1;
        if let Some(wants) = &self.capture.wants {
            while stealing.asked < due.min(STILLS) {
                let (send, receive) = channel();
                let framing = output::Framing { size: STILL_SIZE, turn: output::Turn::None, pan: 0.5, whole: false };
                engine::lock(wants).stills.push((framing, send));
                stealing.stills.push((receive, None));
                stealing.asked += 1;
            }
        }
        if stealing.asked < STILLS {
            return;
        }
        for (still, pixels) in &mut stealing.stills {
            if pixels.is_none() {
                *pixels = still.try_recv().ok().map(|grab| grab.rgba);
            }
        }
        // the render thread answers every still on the next composition; one that never comes is waited for 2 s
        if stealing.stills.iter().any(|(_, pixels)| pixels.is_none()) && now - started < STEAL_SECONDS + 2.0 {
            return;
        }
        let stills: Vec<Vec<u8>> = stealing.stills.iter_mut().filter_map(|(_, pixels)| pixels.take()).collect();
        let (send, receive) = channel();
        let spawned = std::thread::Builder::new().name("steal".into()).spawn(move || _ = send.send(steal(&stills)));
        match spawned {
            Ok(_) => stealing.done = Some(receive),
            Err(problem) => {
                self.jam.stealing = None;
                self.say(Err(format!("Could not steal the colours: {problem}")));
            }
        }
    }

    /// The Jam bar's scheme row: the swatches (`params::colours_row_as`), Steal, and Clear while one is set.
    pub(crate) fn jam_scheme_row(&mut self, ui: &mut Ui, show: &Show) {
        use crate::controls::{JamControl, Target};
        // the scheme is no show data: its colours are plain values, never modulated or mapped. The pickers work on
        // a copy kept while it still shows the scheme, so a drag finer than an 8-bit step goes on and a grey keeps
        // its hue; a scheme set elsewhere (Steal, Clear, a mapping) starts a new copy
        let working = eframe::egui::Id::unique("jam scheme colours");
        let hexes = |rgb: &[Rgb]| -> Vec<String> { rgb.iter().map(|&rgb| crate::colour_picker::hex(rgb)).collect() };
        let kept = ui.data(|data| data.get_temp::<Vec<engine::Colour>>(working));
        let mut colours = kept
            .filter(|kept| hexes(&kept.iter().map(engine::Colour::rgb).collect::<Vec<_>>()) == hexes(&self.jam.scheme))
            .unwrap_or_else(|| self.jam.scheme.iter().map(|&rgb| rgb.into()).collect());
        crate::params::colours_row_as(
            ui,
            "jam scheme",
            &mut colours,
            &engine::Signals::default(),
            crate::colour_picker::Offers::VALUES,
            ("+ Scheme", ""),
            ["jamscheme", "jamswatch", "jamaddcolour", "jamdropcolour"],
        );
        let edited: Vec<Rgb> = colours.iter().map(engine::Colour::rgb).collect();
        // compared by what shows, so the round trip through Hue, Saturation and Brightness changes no scheme
        if hexes(&edited) != hexes(&self.jam.scheme) {
            self.jam.scheme = edited;
        }
        ui.data_mut(|data| data.insert_temp(working, colours));
        let mut clear = false;
        let stealing = self.jam.stealing.is_some();
        let steal = Button::new(if stealing { "Stealing…" } else { "Steal" }).on(stealing).show(ui).hint(ui, "jamsteal");
        if !self.map_spot(ui, steal.rect, Target::Jam(JamControl::Steal), show) && steal.clicked() {
            self.jam_steal();
        }
        if !self.jam.scheme.is_empty() {
            let button = Button::new("Clear").with_icon(Icon::Cross).quiet().show(ui).hint(ui, "jamclearscheme");
            clear |= !self.map_spot(ui, button.rect, Target::Jam(JamControl::ClearScheme), show) && button.clicked();
        }
        if clear {
            self.jam_clear_scheme();
        }
    }

    /// Clear: no scheme, so the tiles are exactly what they would be without one.
    pub(crate) fn jam_clear_scheme(&mut self) {
        self.jam.scheme.clear();
        self.jam.hue_base = None;
    }

    /// A mapped Hue fader (0..1): the whole scheme turned round the wheel from where it stood when
    /// the fader first moved; nothing without a scheme.
    pub(crate) fn jam_hue(&mut self, value: f32) {
        if self.jam.scheme.is_empty() {
            return;
        }
        let base = match &self.jam.hue_base {
            Some((base, made)) if *made == self.jam.scheme => base.clone(),
            _ => self.jam.scheme.clone(),
        };
        self.jam.scheme = turned(&base, value.clamp(0.0, 1.0));
        self.jam.hue_base = Some((base, self.jam.scheme.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(pixel: impl Fn(usize) -> [u8; 3]) -> Vec<u8> {
        (0..(STILL_SIZE.0 * STILL_SIZE.1) as usize)
            .flat_map(|at| {
                let [r, g, b] = pixel(at);
                [r, g, b, 255]
            })
            .collect()
    }

    #[test]
    fn oklab_goes_there_and_back_and_mixes_without_mud() {
        for colour in [[1.0, 0.0, 0.0], [0.2, 0.5, 0.9], [1.0, 1.0, 1.0]] {
            let back = srgb(oklab(colour));
            assert!((0..3).all(|at| (back[at] - colour[at]).abs() < 1e-3), "{colour:?} {back:?}");
        }
        let half = mix([0.0, 0.0, 1.0], [1.0, 1.0, 0.0], 0.5);
        assert!(half.iter().any(|channel| *channel > 0.5), "blue and yellow halfway is no dark grey: {half:?}");
        // inside the gamut either way round (a pure red turned to cyan would be clamped)
        let (a, b) = ([0.7, 0.45, 0.4], [0.4, 0.5, 0.7]);
        let turned = turned(&[a, b], 0.5);
        assert!((distance(turned[0], turned[1]) - distance(a, b)).abs() < 0.02, "a turn keeps the distance: {turned:?}");
    }

    #[test]
    fn a_two_colour_picture_steals_those_two_a_black_one_nothing_a_grey_one_greys() {
        let (pink, cyan) = ([255, 63, 164], [34, 224, 255]);
        let two = still(|at| if at % 3 == 0 { pink } else { cyan });
        let stolen = steal(&vec![two; 8]);
        assert_eq!(stolen.len(), 2, "{stolen:?}");
        let rgb = |c: [u8; 3]| c.map(|channel| channel as f32 / 255.0);
        assert!(distance(stolen[0], rgb(cyan)) < 0.03 && distance(stolen[1], rgb(pink)) < 0.03, "largest first: {stolen:?}");
        assert!(steal(&[still(|_| [5, 5, 5])]).is_empty(), "a black picture steals nothing");
        let greys = steal(&[still(|at| if at % 2 == 0 { [128, 128, 128] } else { [255, 255, 255] })]);
        assert!(!greys.is_empty() && greys.iter().all(|[r, g, b]| (r - g).abs() < 0.02 && (g - b).abs() < 0.02), "{greys:?}");
    }

    /// The Jam bar's scheme row: + Scheme starts one, + adds up to four, × drops one; Steal fills
    /// the swatches once its second is over; Clear empties them and goes; a mapped Hue fader turns it.
    #[test]
    fn the_scheme_row_adds_drops_steals_clears_and_a_hue_fader_turns_it() {
        use crate::controls::{JamControl, Mapping, Target};
        use crate::ui_tests::{click, whole_app};
        use egui_kittest::kittest::Queryable;
        let mut harness = whole_app(crate::Workspace::Perform);
        harness.state_mut().jam.on = true;
        harness.run_steps(4); // the Jam bar settles its wrapped rows over a few frames
        let press = |harness: &mut egui_kittest::Harness<App>, label: &str| {
            let at = harness.query_all_by_label(label).last().unwrap_or_else(|| panic!("no {label}")).rect().center();
            click(harness, at);
            harness.run_steps(2);
        };
        press(&mut harness, "+ Scheme");
        assert_eq!(harness.state().jam.scheme.len(), 2);
        // a click on a swatch opens its colour picker, and it stays open (a context menu on it closed it at once)
        let plus = harness.query_all_by_label("Add colour").last().expect("+").rect();
        let hues = harness.query_all_by_label("Hue").count();
        click(&mut harness, eframe::egui::Pos2::new(plus.left() - 10.0, plus.center().y));
        harness.ctx.set_missing_glyph_policy(eframe::epaint::text::MissingGlyphPolicy::Tofu);
        harness.run_steps(3);
        assert_eq!(harness.query_all_by_label("Hue").count(), hues + 1, "the picker stays open");
        harness.key_press(eframe::egui::Key::Escape);
        harness.run_steps(2);
        for _ in 0..2 {
            press(&mut harness, "Add colour");
        }
        assert_eq!(harness.state().jam.scheme.len(), engine::OWN_COLOURS);
        assert!(harness.query_all_by_label("Add colour").next().is_none(), "up to four");
        press(&mut harness, "Remove colour");
        assert_eq!(harness.state().jam.scheme.len(), 3);
        // Steal: the render thread's part played by the test, two colours on every still
        let wants: output::SharedCapture = Default::default();
        harness.state_mut().capture.wants = Some(wants.clone());
        press(&mut harness, "Steal");
        let (pink, cyan) = ([255u8, 63, 164], [34u8, 224, 255]);
        let picture = still(|at| if at % 2 == 0 { pink } else { cyan });
        for _ in 0..200 {
            for (_, send) in engine::lock(&wants).stills.drain(..) {
                let _ = send.send(output::Grab { at: std::time::Instant::now(), size: STILL_SIZE, rgba: picture.clone() });
            }
            harness.run_steps(1);
            if harness.state().jam.stealing.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let scheme = harness.state().jam.scheme.clone();
        assert_eq!(scheme.len(), 2, "the stolen colours: {scheme:?}");
        assert!(harness.query_all_by_label("Clear").next().is_some());
        // a mapped fader turns the scheme round the wheel, and back at 0
        let knob = control::Source::Cc { channel: 1, number: 30 };
        harness.state_mut().mappings.push(Mapping::new(Some(knob.clone()), Target::Jam(JamControl::Hue)));
        let mut show = crate::ui_tests::show(&harness);
        harness.state_mut().control(control::Event::new(knob.clone(), 0.3), &mut show);
        assert_ne!(harness.state().jam.scheme, scheme);
        harness.state_mut().control(control::Event::new(knob, 0.0), &mut show);
        assert!(harness.state().jam.scheme.iter().zip(&scheme).all(|(a, b)| distance(*a, *b) < 1e-3), "turned back");
        press(&mut harness, "Clear");
        assert!(harness.state().jam.scheme.is_empty());
        assert!(harness.query_all_by_label("Clear").next().is_none(), "Clear goes with the scheme");
    }
}
