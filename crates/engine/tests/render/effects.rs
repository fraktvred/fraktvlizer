//! Effects: light and contrast, HDR, the chain order, and what particular effects draw.

use super::*;

/// Brightness / contrast leaves a mid grey alone at its defaults; Brightness is a gain (0 black,
/// 1 twice the light), Contrast flattens to mid grey at 0 and spreads at 1.
#[test]
fn brightness_and_contrast() {
    let mut e = engine();
    // white at half opacity onto black: 128
    let mut grey = layer("Solid", Blend::Normal, 1.0);
    let clip = grey.clips[0].as_mut().unwrap();
    clip.effects.push(Effect::new("Invert").unwrap());
    clip.effects[0].params[0].value = 0.5;
    clip.effects.push(Effect::new("Brightness / contrast").unwrap());
    let mut at = |brightness: f32, contrast: f32| {
        let params = &mut grey.clips[0].as_mut().unwrap().effects[1].params;
        (params[0].value, params[1].value) = (brightness, contrast);
        centre(&mut e, vec![grey.clone()])
    };
    near(at(0.5, 0.5), 128);
    near(at(0.0, 0.5), 0);
    near(at(1.0, 0.5), 255);
    near(at(0.75, 0.5), 192);
    near(at(0.6, 0.0), 153);
}

/// Transform 2D changes nothing at its defaults, moves a layer's see-through parts along with it, shows the layer below
/// where the picture no longer is, and is gone at Scale 0. Over the whole composition the rest is black.
#[test]
fn transform_2d_places_the_picture() {
    let mut e = engine();
    let transform = |values: &[(usize, f32)]| {
        let mut effect = Effect::new("Transform 2D").unwrap();
        for (index, value) in values {
            effect.params[*index].value = *value;
        }
        effect
    };
    let mut frame = |layers: Vec<Layer>, master: Vec<Effect>| {
        e.render(&Show { effects: master, ..show(layers) }, 0.0, &Signals::default());
        e.read_preview()
    };
    // the red channel at a place in the frame, 0..1 each way
    let red = |pixels: &[u8], x: f32, y: f32| {
        let (w, h) = PREVIEW_SIZE;
        pixels[(((y * h as f32) as u32 * w + (x * w as f32) as u32) * 4) as usize] as i32
    };
    let with = |generator: &str, effects: Vec<Effect>| {
        let mut layer = layer(generator, Blend::Normal, 1.0);
        layer.clips[0].as_mut().unwrap().effects = effects;
        layer
    };
    let plain = frame(vec![with("Plasma", vec![])], vec![]);
    let at_rest = frame(vec![with("Plasma", vec![transform(&[])])], vec![]);
    assert!(plain.iter().zip(&at_rest).all(|(a, b)| a.abs_diff(*b) <= 1), "the defaults change the picture");

    // black over white, a quarter of the frame to the right
    let black = |values: &[(usize, f32)]| {
        let mut black = with("Solid", vec![transform(values)]);
        black.clips[0].as_mut().unwrap().params[2].value = 0.0;
        black
    };
    let white = || with("Solid", vec![]);
    let moved = frame(vec![white(), black(&[(0, 0.625)])], vec![]);
    near(red(&moved, 0.1, 0.5), 255);
    near(red(&moved, 0.5, 0.5), 0);
    near(red(&moved, 0.95, 0.5), 0);
    // half the size about the top left corner
    let small = frame(vec![white(), black(&[(2, 0.125), (6, 0.0), (7, 0.0)])], vec![]);
    near(red(&small, 0.25, 0.25), 0);
    near(red(&small, 0.75, 0.25), 255);
    near(red(&small, 0.25, 0.75), 255);
    let gone = frame(vec![white(), black(&[(2, 0.0)])], vec![]);
    near(red(&gone, 0.5, 0.5), 255);
    // a bar along the top, then a second one turning it a clockwise quarter: it stands at the right, and what the
    // first left see-through turned along
    let mut bar = black(&[(5, 0.1), (7, 0.0)]);
    near(red(&frame(vec![white(), bar.clone()], vec![]), 0.5, 0.1), 0);
    bar.clips[0].as_mut().unwrap().effects.push(transform(&[(3, 0.75)]));
    let turned = frame(vec![white(), bar], vec![]);
    near(red(&turned, 0.725, 0.5), 0);
    near(red(&turned, 0.275, 0.5), 255);
    near(red(&turned, 0.5, 0.1), 255);
    let master = frame(vec![white()], vec![transform(&[(2, 0.125)])]);
    near(red(&master, 0.5, 0.5), 255);
    near(red(&master, 0.1, 0.5), 0);
}

/// The master chain new shows start with, and old ones get once (`Effect::correction`), leaves the
/// picture as it was: a colourful generator to within a step, and a boosted white stays past white
/// (half the master opacity leaves it white, where a clipped white would go grey).
#[test]
fn the_master_correction_at_rest_changes_nothing() {
    let mut e = engine();
    let drawn = |e: &mut Engine, show: &Show| {
        e.render(show, 1.3, &Signals::default());
        e.read_preview()
    };
    let bare = show(vec![layer("Plasma", Blend::Normal, 1.0)]);
    let corrected = Show { effects: Effect::correction(), ..bare.clone() };
    let (before, after) = (drawn(&mut e, &bare), drawn(&mut e, &corrected));
    let most = before.iter().zip(&after).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(most <= 1, "the picture moved by {most}");
    let mut white = layer("Solid", Blend::Normal, 1.0);
    let mut hdr = Effect::new("HDR boost").unwrap();
    (hdr.params[0].value, hdr.params[1].value) = (1.0, 0.5);
    white.clips[0].as_mut().unwrap().effects.push(hdr);
    let mut boosted = show(vec![white]);
    boosted.master.opacity = 0.5;
    near(centre_of(&mut e, &boosted, &Signals::default()), 255);
    boosted.effects = Effect::correction();
    near(centre_of(&mut e, &boosted, &Signals::default()), 255);
}

/// HDR boost makes white brighter than white in the float composition: darkened by a later
/// effect it is still white, where a plain white goes grey. The 8-bit preview shows it as white.
#[test]
fn hdr_boost_goes_past_white_and_survives_later_effects() {
    let mut e = engine();
    let darkened = |boost: f32, saturation: f32| {
        let mut white = layer("Solid", Blend::Normal, 1.0);
        let clip = white.clips[0].as_mut().unwrap();
        clip.params[1].value = saturation;
        let mut hdr = Effect::new("HDR boost").unwrap();
        (hdr.params[0].value, hdr.params[1].value) = (boost, 0.5);
        clip.effects.push(hdr);
        let mut darker = Effect::new("Brightness / contrast").unwrap();
        // half the light: plain white goes grey, boosted white stays past white
        darker.params[0].value = 0.25;
        clip.effects.push(darker);
        white
    };
    near(centre(&mut e, vec![darkened(0.0, 0.0)]), 128);
    near(centre(&mut e, vec![darkened(1.0, 0.0)]), 255);
    // a full colour (red channel 1, luma about 0.4) is boosted too: the threshold reads the brightest channel
    near(centre(&mut e, vec![darkened(0.0, 1.0)]), 128);
    near(centre(&mut e, vec![darkened(1.0, 1.0)]), 255);
}

/// Exposure lifts a dark grey a lot, leaves white and black where they are, and keeps a colour's hue.
#[test]
fn exposure_lifts_without_clipping() {
    let mut e = engine();
    let exposed = |level: f32, amount: f32| {
        let mut grey = layer("Solid", Blend::Normal, 1.0);
        let clip = grey.clips[0].as_mut().unwrap();
        clip.params[2].value = level;
        let mut exposure = Effect::new("Exposure").unwrap();
        exposure.params[0].value = amount;
        clip.effects.push(exposure);
        grey
    };
    near(centre(&mut e, vec![exposed(0.25, 0.0)]), 64);
    // 1 - 0.75^5 = 0.76
    near(centre(&mut e, vec![exposed(0.25, 1.0)]), 194);
    near(centre(&mut e, vec![exposed(1.0, 1.0)]), 255);
    near(centre(&mut e, vec![exposed(0.0, 1.0)]), 0);
    // near-black barely moves (the toe), so a dark room stays dark: 0.05 to 0.078
    near(centre(&mut e, vec![exposed(0.05, 1.0)]), 20);
}

/// Add and Subtract clip at white and black as the 8-bit composition did, though it is float now:
/// white + white under a half grey Multiply is half grey, not white; black - white under an Add of
/// half grey is half grey, not black.
#[test]
fn add_and_subtract_clip_as_eight_bits_did() {
    let mut e = engine();
    let grey = |blend: Blend| {
        let mut grey = layer("Solid", blend, 1.0);
        let clip = grey.clips[0].as_mut().unwrap();
        clip.effects.push(Effect::new("Invert").unwrap());
        clip.effects[0].params[0].value = 0.5;
        grey
    };
    let white = |blend: Blend| layer("Solid", blend, 1.0);
    near(centre(&mut e, vec![white(Blend::Normal), white(Blend::Add), grey(Blend::Multiply)]), 128);
    let mut black = white(Blend::Normal);
    black.opacity = Param::new(0.0);
    near(centre(&mut e, vec![black, white(Blend::Subtract), grey(Blend::Add)]), 128);
}

#[test]
fn effects_chain_clip_first_then_layer() {
    let mut e = engine();
    let mut grey = layer("Solid", Blend::Normal, 0.5);
    grey.clips[0].as_mut().unwrap().effects.push(Effect::new("Invert").unwrap()); // white becomes black
    near(centre(&mut e, vec![grey.clone()]), 0);
    grey.effects.push(Effect::new("Invert").unwrap()); // and back to white, at half opacity
    near(centre(&mut e, vec![grey.clone()]), 128);
    grey.effects[0].params[0].value = 0.5; // half inverted black: 0.5, at half opacity
    near(centre(&mut e, vec![grey.clone()]), 64);
    grey.effects.push(Effect { kind: "No such effect".into(), params: vec![], enabled: true, colours: vec![], device: None }); // skipped
    near(centre(&mut e, vec![grey]), 64);
    for def in EFFECTS {
        // an invalid shader panics inside wgpu; twice, so an effect that reads earlier frames reads one
        for _ in 0..2 {
            centre(&mut e, vec![Layer { effects: vec![Effect::new(def.name).unwrap()], ..layer("Plasma", Blend::Normal, 1.0) }]);
        }
    }
}

/// Noise mosh at Amount 0 is the picture as it was; on, it greys a colourful picture and keeps
/// moving frame to frame. `FRAKTVLIZER_SHOT=dir` writes Plasma through it after 1, 2 and 4
/// seconds of frames as `noise-mosh-N.png`, to look at.
#[test]
fn noise_mosh_greys_and_churns_and_at_0_leaves_the_picture() {
    let (device, queue) = gpu();
    let mut e = Engine::new(device, queue, 640, 360);
    let plasma = |amount: f32| {
        let mut layer = layer("Plasma", Blend::Normal, 1.0);
        let mut mosh = Effect::new("Noise mosh").unwrap();
        mosh.params[0].value = amount;
        layer.clips[0].as_mut().unwrap().effects.push(mosh);
        Show { layers: vec![layer], ..Show::new() }
    };
    let bare = Show { layers: vec![layer("Plasma", Blend::Normal, 1.0)], ..Show::new() };
    let at = |seconds: f32| Signals { beat: seconds * 2.0, seconds, ..Signals::default() };
    e.render(&bare, 1.0, &at(1.0));
    let want = e.read_preview();
    e.render(&plasma(0.0), 1.0, &at(1.0));
    assert!(e.read_preview().iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 2), "Amount 0 is untouched");
    let show = plasma(1.0);
    let mut frames = Vec::new();
    for frame in 0..240 {
        let seconds = frame as f32 / 60.0;
        e.render(&show, seconds, &at(seconds));
        if [59, 119, 239].contains(&frame) {
            frames.push(e.read_preview());
        }
    }
    // grey: the channels of each pixel within a few levels of each other, but the red and blue fringes
    let greyish = frames[2].chunks(4).filter(|px| px[0].abs_diff(px[1]) < 12 && px[1].abs_diff(px[2]) < 12).count();
    assert!(greyish > frames[2].len() / 4 * 8 / 10, "only {greyish} grey pixels");
    let lit = frames[2].chunks(4).filter(|px| px[1] > 24).count();
    assert!(lit > frames[2].len() / 4 / 4, "mostly dark: {lit}");
    let moved = frames[1].iter().zip(&frames[2]).filter(|(a, b)| a.abs_diff(**b) > 8).count();
    assert!(moved > frames[2].len() / 10, "it churns: {moved}");
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        for (shot, pixels) in frames.iter().enumerate() {
            save_shot(std::path::Path::new(&dir).join(format!("noise-mosh-{shot}.png")), pixels);
        }
    }
}

/// Clone shrinks the picture into copies on black: two copies in a Line at Spread 0.5 sit a
/// quarter of the way in from each side, nothing between them; Spread 0 stacks every copy in
/// the middle. `FRAKTVLIZER_SHOT=dir` writes Spiral through each mode as `clone-N.png`, to look at.
#[test]
fn clone_puts_copies_where_its_mode_says() {
    let mut e = engine();
    let mut white = layer("Solid", Blend::Normal, 1.0);
    let mut clone = Effect::new("Clone").unwrap();
    for (at, value) in [(0, 0.5), (1, 0.0), (2, 0.5), (3, 0.2)] {
        clone.params[at].value = value;
    }
    white.clips[0].as_mut().unwrap().effects.push(clone);
    let line = show(vec![white.clone()]);
    let signals = Signals::default();
    near(red_at(&mut e, &line, &signals, 0.25), 255);
    near(red_at(&mut e, &line, &signals, 0.75), 255);
    near(red_at(&mut e, &line, &signals, 0.5), 0);
    near(red_at(&mut e, &line, &signals, 0.02), 0);
    white.clips[0].as_mut().unwrap().effects[0].params[2].value = 0.0;
    let stacked = show(vec![white]);
    near(red_at(&mut e, &stacked, &signals, 0.5), 255);
    near(red_at(&mut e, &stacked, &signals, 0.25), 0);
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        let (device, queue) = gpu();
        let mut e = Engine::new(device, queue, 1280, 720);
        for (shot, mode) in [0.0, 0.5, 1.0].into_iter().enumerate() {
            let mut spiral = layer("Spiral", Blend::Normal, 1.0);
            let mut clone = Effect::new("Clone").unwrap();
            clone.params[0].value = mode;
            spiral.clips[0].as_mut().unwrap().effects.push(clone);
            e.render(&Show { layers: vec![spiral], ..Show::new() }, 1.0, &Signals { beat: 2.0, seconds: 1.0, ..Signals::default() });
            let pixels = e.read_preview();
            save_shot(std::path::Path::new(&dir).join(format!("clone-{shot}.png")), &pixels);
        }
    }
}

/// The pieces made from a Resolume set's B&W deck. Checker: the middle row's first square is
/// black and its second white, swapped on the beat by Flip. Cube tiles flat (no turn, cubes the
/// size of their tiles) is the picture; small cubes leave black gaps. Displace at 0 is untouched.
/// Clone's Fan at 0 stacks a ring's copies on one spot. `FRAKTVLIZER_SHOT=dir` writes each new
/// look as `bw-N.png`, to look at.
#[test]
fn checker_cube_tiles_displace_and_clone_fan_draw_what_they_say() {
    let mut e = engine();
    let checker = |effects: Vec<(&str, Vec<(usize, f32)>)>, flip: f32| {
        let mut layer = layer("Checker", Blend::Normal, 1.0);
        let clip = layer.clips[0].as_mut().unwrap();
        clip.params[2].value = flip;
        for (name, values) in effects {
            let mut effect = Effect::new(name).unwrap();
            for (at, value) in values {
                effect.params[at].value = value;
            }
            clip.effects.push(effect);
        }
        show(vec![layer])
    };
    let still = Signals { beat: 0.5, ..Signals::default() };
    // 8 columns, 5 rows: the middle row is row 2, so its first square is black
    let plain = checker(vec![], 0.0);
    near(red_at(&mut e, &plain, &still, 0.06), 0);
    near(red_at(&mut e, &plain, &still, 0.19), 255);
    let every_beat = checker(vec![], 1.0);
    near(red_at(&mut e, &every_beat, &Signals { beat: 1.5, ..Signals::default() }, 0.06), 255);
    e.render(&plain, 0.0, &still);
    let want = e.read_preview();
    let same = |e: &mut Engine, show: &Show| {
        e.render(show, 0.0, &still);
        e.read_preview().iter().zip(&want).filter(|(a, b)| a.abs_diff(**b) > 8).count()
    };
    let flat = checker(vec![("Cube tiles", vec![(0, 0.5), (1, 1.0), (2, 0.0), (3, 0.0), (4, 0.0)])], 0.0);
    assert!(same(&mut e, &flat) < want.len() / 100, "flat cubes are the picture");
    let small = checker(vec![("Cube tiles", vec![(1, 0.0), (2, 0.0), (3, 0.0), (4, 0.0)])], 0.0);
    // a cube a third of its tile leaves most of the frame a black gap
    e.render(&small, 0.0, &still);
    let white = e.read_preview().chunks(4).filter(|pixel| pixel[0] > 128).count();
    assert!(white > 0 && white < want.len() / 4 / 6, "{white} white pixels");
    let turned = checker(vec![("Cube tiles", vec![])], 0.0);
    assert!(same(&mut e, &turned) > want.len() / 20, "turned cubes change the picture");
    let untouched = checker(vec![("Displace", vec![(0, 0.0)])], 0.0);
    assert!(same(&mut e, &untouched) < want.len() / 100, "Displace 0 is untouched");
    assert!(same(&mut e, &checker(vec![("Displace", vec![(0, 1.0), (2, 0.0)])], 0.0)) > want.len() / 50, "Displace 1 pushes");
    // Clone round a ring with Fan 0: every copy on the top spot, nothing at the bottom
    let mut white = layer("Solid", Blend::Normal, 1.0);
    let mut clone = Effect::new("Clone").unwrap();
    for (at, value) in [(1, 0.5), (2, 0.6), (3, 0.0), (5, 0.0)] {
        clone.params[at].value = value;
    }
    white.clips[0].as_mut().unwrap().effects.push(clone);
    e.render(&show(vec![white]), 0.0, &still);
    let pixels = e.read_preview();
    let at = |x: u32, y: u32| pixels[((y * PREVIEW_SIZE.0 + x) * 4) as usize] as i32;
    let (middle, w, h) = (PREVIEW_SIZE.0 / 2, PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    let lit = |y0: u32, y1: u32| (y0..y1).any(|y| at(middle, y) > 200);
    assert!(lit(0, h / 3) != lit(h * 2 / 3, h), "the copies are all on one side, {w}x{h}");
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        let (device, queue) = gpu();
        let mut e = Engine::new(device, queue, 1280, 720);
        // a source and its chain: each effect by name with its values by position
        type Look<'a> = (&'a str, Vec<(&'a str, Vec<(usize, f32)>)>);
        let looks: Vec<Look> = vec![
            ("Checker", vec![]),
            ("Checker", vec![("Cube tiles", vec![])]),
            ("Checker", vec![("Cube tiles", vec![(0, 0.1), (1, 0.7), (2, 0.15), (3, 0.3), (5, 0.5)]), ("Edges", vec![])]),
            ("Bars", vec![("Cube tiles", vec![(0, 0.3), (2, 0.4), (3, 0.6), (5, 1.0)])]),
            ("Bars", vec![("Bendoscope", vec![])]),
            ("Bars", vec![("Bendoscope", vec![(0, 0.3), (1, 1.0), (2, 0.2)])]),
            ("Checker", vec![("Bendoscope", vec![(0, 0.2), (1, 0.0), (2, 0.8)])]),
            ("Bars", vec![("Displace", vec![])]),
            ("Rings", vec![("Displace", vec![(0, 1.0), (1, 0.0), (2, 0.0)])]),
            ("Bars", vec![("Clone", vec![(1, 0.6), (3, 0.4), (5, 0.5), (6, 0.8)])]),
        ];
        for (shot, (source, effects)) in looks.into_iter().enumerate() {
            let mut picture = layer(source, Blend::Normal, 1.0);
            let clip = picture.clips[0].as_mut().unwrap();
            for (name, values) in effects {
                let mut effect = Effect::new(name).unwrap();
                for (at, value) in values {
                    effect.params[at].value = value;
                }
                clip.effects.push(effect);
            }
            e.render(&Show { layers: vec![picture], ..Show::new() }, 1.0, &Signals { beat: 2.0, seconds: 1.0, ..Signals::default() });
            let pixels = e.read_preview();
            save_shot(std::path::Path::new(&dir).join(format!("bw-{shot}.png")), &pixels);
        }
        // Feedback with Key on spinning bars: a few crisp echoes, then black
        let mut bars = layer("Bars", Blend::Normal, 1.0);
        let mut feedback = Effect::new("Feedback").unwrap();
        for (at, value) in [(0, 1.0), (1, 0.3), (4, 0.6)] {
            feedback.params[at].value = value;
        }
        bars.clips[0].as_mut().unwrap().effects.push(feedback);
        let keyed = Show { layers: vec![bars], ..Show::new() };
        for frame in 0..90 {
            let seconds = frame as f32 / 60.0;
            e.render(&keyed, seconds, &Signals { beat: seconds * 2.0, seconds, ..Signals::default() });
        }
        let pixels = e.read_preview();
        save_shot(std::path::Path::new(&dir).join("bw-feedback.png"), &pixels);
    }
}

/// The rest of the B&W and Lines decks. Each is untouched at 0 and changes the picture above it:
/// Dilate grows white and Erode shrinks it, Shifty slides bands, RGB delay and Time clone at no
/// delay are the picture now (Time clone then is Clone). One straight Sine waves line crosses the
/// middle. `FRAKTVLIZER_SHOT=dir` writes each look as `lines-N.png`, after a second of frames.
#[test]
fn dilate_shifty_rgb_delay_time_clone_and_sine_waves_draw_what_they_say() {
    let mut e = engine();
    let look = |source: &str, effects: Vec<(&str, Vec<(usize, f32)>)>| {
        let mut layer = layer(source, Blend::Normal, 1.0);
        let clip = layer.clips[0].as_mut().unwrap();
        for (name, values) in effects {
            let mut effect = Effect::new(name).unwrap();
            for (at, value) in values {
                effect.params[at].value = value;
            }
            clip.effects.push(effect);
        }
        show(vec![layer])
    };
    let now = Signals { beat: 1.5, seconds: 1.0, ..Signals::default() };
    let mut picture = |show: &Show| {
        e.render(show, 1.0, &now);
        e.read_preview()
    };
    let white = |pixels: &[u8]| pixels.chunks(4).filter(|pixel| pixel[0] > 128).count();
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 8).count();
    let bars = picture(&look("Bars", vec![]));
    let little = bars.len() / 100;
    assert!(differ(&bars, &picture(&look("Bars", vec![("Dilate", vec![(0, 0.0)])]))) < little, "Dilate 0");
    assert!(white(&picture(&look("Bars", vec![("Dilate", vec![(0, 1.0)])]))) > white(&bars) + bars.len() / 4 / 20, "Dilate grows");
    assert!(white(&picture(&look("Bars", vec![("Dilate", vec![(0, 1.0), (1, 1.0)])]))) + bars.len() / 4 / 20 < white(&bars), "Erode");
    assert!(differ(&bars, &picture(&look("Bars", vec![("Shifty", vec![(0, 0.0)])]))) < little, "Shifty 0");
    assert!(differ(&bars, &picture(&look("Bars", vec![("Shifty", vec![(0, 1.0)])]))) > bars.len() / 20, "Shifty slides");
    assert!(differ(&bars, &picture(&look("Bars", vec![("RGB delay", vec![(0, 0.0)])]))) < little * 3, "RGB delay 0");
    let clone = picture(&look("Spiral", vec![("Clone", vec![])]));
    assert!(differ(&clone, &picture(&look("Spiral", vec![("Time clone", vec![(4, 0.0)])]))) < little * 3, "Time clone 0 is Clone");
    // one line (Lines 0), straight (Height 0, Bend 0), across the middle
    // at the preview's size: the test shows' 36 rows would miss a hairline
    let one =
        Show { width: PREVIEW_SIZE.0, height: PREVIEW_SIZE.1, ..look("Sine waves", vec![]).with_values(&[(0, 0.0), (1, 0.0), (4, 0.0)]) };
    let line = picture(&one);
    let red = |x: u32, y: u32| line[((y * PREVIEW_SIZE.0 + x) * 4) as usize];
    let (x, h) = (PREVIEW_SIZE.0 / 3, PREVIEW_SIZE.1);
    assert!((h / 2 - 2..=h / 2 + 1).any(|y| red(x, y) > 200), "a line across the middle");
    assert!(red(x, h / 4) < 20 && red(x, h * 3 / 4) < 20, "and nothing else");
    if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
        let (device, queue) = gpu();
        let mut e = Engine::new(device, queue, 1280, 720);
        let looks = vec![
            look("Sine waves", vec![]),
            look("Sine waves", vec![]).with_values(&[(0, 0.6), (1, 0.6), (2, 0.1), (3, 1.0), (4, 0.6), (5, 0.0)]),
            look("Sine waves", vec![]).with_values(&[(0, 0.15), (1, 0.15), (2, 0.6), (3, 0.3), (5, 0.6), (6, 1.0)]),
            look("Bars", vec![("Dilate", vec![(0, 0.6)])]),
            look("Sine waves", vec![("Dilate", vec![(0, 0.5)])]),
            look("Checker", vec![("Shifty", vec![(0, 0.6)])]),
            look("Sine waves", vec![("Shifty", vec![(0, 0.4), (1, 0.7), (3, 1.0)])]),
            look("Spiral", vec![("RGB delay", vec![(0, 0.2)])]),
            look("Tunnel lines", vec![("RGB delay", vec![(0, 0.4), (1, 1.0)])]),
            look("Spiral", vec![("Time clone", vec![(1, 0.5), (3, 0.3), (4, 0.6)])]),
            look("Shapes", vec![("Time clone", vec![(0, 0.5), (1, 0.3), (2, 0.9), (3, 0.35), (4, 0.5)])]),
        ];
        for (shot, show) in looks.into_iter().enumerate() {
            let show = Show { width: 1280, height: 720, ..show };
            for frame in 0..60 {
                let seconds = 1.0 + frame as f32 / 60.0;
                e.render(&show, seconds, &Signals { beat: seconds * 2.9, seconds, ..Signals::default() });
            }
            let pixels = e.read_preview();
            save_shot(std::path::Path::new(&dir).join(format!("lines-{shot}.png")), &pixels);
        }
    }
}

trait WithValues {
    /// The same show with its first clip's source values set by position.
    fn with_values(self, values: &[(usize, f32)]) -> Self;
}

impl WithValues for Show {
    fn with_values(mut self, values: &[(usize, f32)]) -> Self {
        let clip = self.layers[0].clips[0].as_mut().unwrap();
        for (at, value) in values {
            clip.params[*at].value = *value;
        }
        self
    }
}

/// Tunnel wrap's Pace locks the flight to the beat: at "Every 2 bars" a picture length passes
/// every 8 beats, mirrored into the depth, so the same picture comes back every 16 beats whatever
/// the clock says. At its own pace (0) the clock moves it and the beat does not. Roll turns it.
#[test]
fn tunnel_wrap_flies_on_the_beat_at_a_pace_and_rolls() {
    let (device, queue) = gpu();
    let mut e = Engine::new(device, queue, 320, 180);
    // a still picture (every built-in generator moves with the clock): checks across and down
    let mut still = Clip::shader();
    let node = still.patch.as_mut().unwrap().nodes.iter_mut().find(|node| node.kind == SHADER).unwrap();
    node.set_code("fn node(uv: vec2f) -> vec3f { return vec3f(step(0.5, fract(uv.x * 6.0)), uv.y, step(0.5, fract(uv.y * 4.0))); }".into());
    still.effects.push(Effect::new("Tunnel wrap").unwrap());
    let tunnel = Layer { clips: vec![Some(still)], ..layer("Solid", Blend::Normal, 1.0) };
    let mut picture = |pace: f32, beat: f32, seconds: f32, roll: f32| {
        let mut tunnel = tunnel.clone();
        let wrap = &mut tunnel.clips[0].as_mut().unwrap().effects[0];
        (wrap.params[9].value, wrap.params[10].value) = (pace, roll);
        e.render(&show(vec![tunnel]), seconds, &Signals { beat, seconds, ..Signals::default() });
        e.read_preview()
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 8).count();
    let (two_bars, own) = (0.25, 0.0);
    let start = picture(two_bars, 3.0, 1.0, 0.0);
    assert!(differ(&start, &picture(two_bars, 19.0, 7.3, 0.0)) < start.len() / 200, "16 beats on, any clock: the same picture");
    assert!(differ(&start, &picture(two_bars, 7.0, 1.0, 0.0)) > start.len() / 20, "4 beats on it has flown half a length");
    let start = picture(own, 3.0, 1.0, 0.0);
    assert!(differ(&start, &picture(own, 19.0, 1.0, 0.0)) < start.len() / 200, "its own pace ignores the beat");
    assert!(differ(&start, &picture(own, 3.0, 2.0, 0.0)) > start.len() / 20, "and follows the clock");
    // Roll: a whole turn is where it started, so a Saw LFO spins it without a jump
    assert!(differ(&start, &picture(own, 3.0, 1.0, 1.0)) < start.len() / 200, "a whole turn of Roll");
    assert!(differ(&start, &picture(own, 3.0, 1.0, 0.25)) > start.len() / 20, "a quarter turn of Roll");
}

/// Hold takes a still at the start of each step of Every and keeps it, on a clip and as a patch node; at Amount below
/// 1 it plays live past that share of the step. Delay at Mix 1 shows the picture from Delay back.
#[test]
fn hold_freezes_on_the_beat_and_delay_shows_the_past() {
    let mut e = engine();
    let hold = |amount: f32| {
        let mut effect = Effect::new("Hold").unwrap();
        effect.params[1].value = amount; // Every stays 1 beat
        effect
    };
    let held = |level: f32, amount: f32| {
        let mut clip = grey(level);
        clip.effects.push(hold(amount));
        show(vec![Layer { clips: vec![Some(clip)], ..layer("Solid", Blend::Normal, 1.0) }])
    };
    let at = |beat: f32| Signals { beat, ..Signals::default() };
    near(centre_of(&mut e, &held(0.2, 1.0), &at(0.1)), 51);
    near(centre_of(&mut e, &held(0.8, 1.0), &at(0.6)), 51); // held through the beat
    near(centre_of(&mut e, &held(0.8, 1.0), &at(1.1)), 204); // the next beat takes a new still
    near(centre_of(&mut e, &held(0.4, 0.25), &at(1.6)), 102); // past a quarter of the beat it plays live

    // as a node: Solid → Hold → Output, keeping its frames in the patch's passes
    let patch_at = |level: f32| {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0; 2])], ..Patch::default() };
        let solid = patch.add("Solid", [0.0; 2]);
        patch.nodes.iter_mut().find(|node| node.id == solid).unwrap().ports[2].param = Param::new(level);
        let node = patch.add("Hold", [0.0; 2]);
        patch.connect(solid, node, 0);
        patch.connect(node, 1, 0);
        show(vec![patched(&patch)])
    };
    let mut e = engine();
    centre_of(&mut e, &patch_at(0.2), &at(0.1)); // the passes build on the first frame
    near(centre_of(&mut e, &patch_at(0.2), &at(0.2)), 51);
    near(centre_of(&mut e, &patch_at(0.8), &at(0.6)), 51);
    near(centre_of(&mut e, &patch_at(0.8), &at(1.1)), 204);

    // Delay at Mix 1 reaches over the frames kept: a black frame after white ones still shows white
    let delayed = |level: f32| {
        let mut clip = grey(level);
        let mut delay = Effect::new("Delay").unwrap();
        delay.params = vec![Param::new(1.0), Param::new(1.0)];
        clip.effects.push(delay);
        show(vec![Layer { clips: vec![Some(clip)], ..layer("Solid", Blend::Normal, 1.0) }])
    };
    let mut e = engine();
    for _ in 0..10 {
        centre_of(&mut e, &delayed(1.0), &Signals::default());
    }
    assert!(centre_of(&mut e, &delayed(0.0), &Signals::default()) > 200, "Delay showed now, not the past");
}

/// A picture's motion effect keeps its frames from batch to batch, each picture its own cell of
/// the shared ring: Trails on a clip that turns from white to black still shows the white, while
/// a Trails picture beside it that stays black does not take any of it.
#[test]
fn pictures_keep_the_frames_of_their_motion_effects() {
    let mut e = engine();
    let (device, queue) = gpu();
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let clip = |effects: &[&str]| {
        let mut clip = Clip { effects: effects.iter().map(|kind| Effect::new(kind).unwrap()).collect(), ..Clip::new("Solid") };
        clip.effects.last_mut().unwrap().params[0].value = 1.0; // full Length
        clip
    };
    let (white, black) = (clip(&["Trails"]), clip(&["Invert", "Trails"]));
    let slit = clip(&["Slit-scan"]);
    let mut batch = |first: &Clip| {
        let drawn =
            e.render_pictures(&[(first, (0, 0), 0), (&black, (0, 1), 1), (&slit, (0, 2), 2)], 0.0, &Signals::default(), &view, 2, (32, 18));
        assert_eq!(drawn, [true, true, true]);
        [
            texture_at(&device, &queue, &atlas, 16, 9),
            texture_at(&device, &queue, &atlas, 48, 9),
            texture_at(&device, &queue, &atlas, 16, 27),
        ]
    };
    let [first, beside, slit] = batch(&white);
    near(first, 255);
    near(beside, 0);
    near(slit, 255);
    // the same chain, its Solid turned to black: Level is its third parameter
    let mut dark = clip(&["Trails"]);
    dark.params = vec![Param::new(0.0), Param::new(0.0), Param::new(0.0)];
    let [first, beside, _] = batch(&dark);
    near(first, 247);
    near(beside, 0);
}

/// Effects that read earlier frames keep their own: Trails holds the last frame, Slit-scan shows
/// now at one side and frames back at the other, and an effect turned off starts afresh.
#[test]
fn motion_effects_read_earlier_frames() {
    let mut e = engine();
    let with = |mut layer: Layer, kind: &str, first: f32| {
        let mut effect = Effect::new(kind).unwrap();
        effect.params[0].value = first;
        layer.effects.push(effect);
        layer
    };
    let white = layer("Solid", Blend::Normal, 1.0);
    let mut black = white.clone();
    black.clips[0].as_mut().unwrap().effects.push(Effect::new("Invert").unwrap());

    // Trails at full Length: black over a white last frame keeps 0.97 of the white
    near(centre(&mut e, vec![with(white.clone(), "Trails", 1.0)]), 255);
    near(centre(&mut e, vec![with(black.clone(), "Trails", 1.0)]), 247);
    // turned off for a frame, it starts afresh: no trail
    let mut off = with(black.clone(), "Trails", 1.0);
    off.effects[0].enabled = false;
    near(centre(&mut e, vec![off.clone()]), 0);
    off.effects[0].enabled = true;
    near(centre(&mut e, vec![with(white.clone(), "Trails", 1.0)]), 255);

    // Slit-scan from left to right over all it keeps: three white frames, then a black one
    for _ in 0..3 {
        centre(&mut e, vec![with(white.clone(), "Slit-scan", 1.0)]);
    }
    e.render(&show(vec![with(black, "Slit-scan", 1.0)]), 0.0, &Signals::default());
    let pixels = e.read_preview();
    let red_at = |x: u32| pixels[((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + x) * 4) as usize];
    assert!(red_at(1) < 30, "now at the left: {}", red_at(1));
    assert!(red_at(PREVIEW_SIZE.0 - 2) > 225, "three frames back at the right: {}", red_at(PREVIEW_SIZE.0 - 2));
}
