//! Transitions and the crossfader.

use super::*;

/// While a transition runs both clips draw: a fade mixes them by progress, a dissolve and a luma
/// change go all the way, the mixes meet at full strength in the middle; to or from nothing the
/// layer fades by opacity; the crossfader scales layers on a side.
#[test]
fn transitions_draw_both_clips_and_the_crossfader_scales_its_sides() {
    let mut e = engine();
    let changing = |kind, from: Option<Clip>, to: Option<Clip>| {
        let mut layer = Layer { clips: vec![to], playing: Some(0), ..Layer::new("L", 1) };
        let transition = Transition { kind, length: 4.0, beats: true };
        layer.fade = Some(Fade::new(from, transition, &Signals::default()));
        show(vec![layer])
    };
    let at = |beat| Signals { beat, ..Signals::default() };
    let white_to_black = |kind| changing(kind, Some(grey(1.0)), Some(grey(0.0)));
    near(red_at(&mut e, &white_to_black(TransitionKind::Fade), &at(1.0), 0.5), 191);
    near(red_at(&mut e, &white_to_black(TransitionKind::Fade), &at(9.0), 0.5), 0); // done
    near(red_at(&mut e, &white_to_black(TransitionKind::Cut), &at(0.0), 0.5), 0);
    for kind in [TransitionKind::Dissolve, TransitionKind::Zoom, TransitionKind::Luma] {
        near(red_at(&mut e, &white_to_black(kind), &at(0.0), 0.5), 255);
        near(red_at(&mut e, &white_to_black(kind), &at(4.0), 0.5), 0);
    }
    // Luma brings the bright parts of the new clip in first
    near(red_at(&mut e, &changing(TransitionKind::Luma, Some(grey(0.0)), Some(grey(1.0))), &at(2.0), 0.5), 255);
    near(red_at(&mut e, &changing(TransitionKind::Luma, Some(grey(1.0)), Some(grey(0.2))), &at(2.0), 0.5), 255);
    near(red_at(&mut e, &changing(TransitionKind::Liquid, None, Some(grey(1.0))), &at(2.0), 0.5), 128);
    near(red_at(&mut e, &changing(TransitionKind::Liquid, Some(grey(1.0)), None), &at(1.0), 0.5), 191);
    // Merge and Melt keep the old picture whole for the first half and the new one whole from the middle on, the
    // lighter showing; Liquid goes all the way
    for kind in [TransitionKind::Merge, TransitionKind::Melt] {
        near(red_at(&mut e, &white_to_black(kind), &at(2.0), 0.5), 255);
        near(red_at(&mut e, &white_to_black(kind), &at(3.0), 0.5), 128);
        near(red_at(&mut e, &changing(kind, Some(grey(0.0)), Some(grey(1.0))), &at(1.0), 0.5), 128);
        near(red_at(&mut e, &white_to_black(kind), &at(4.0), 0.5), 0);
    }
    // Add sums the two (a flash at the middle, clipped at white), Difference goes black where they agree, Darken
    // shows the darker without dipping either towards black
    let both = |kind, from, to| changing(kind, Some(grey(from)), Some(grey(to)));
    near(red_at(&mut e, &both(TransitionKind::Add, 0.5, 0.5), &at(1.0), 0.5), 191);
    near(red_at(&mut e, &both(TransitionKind::Add, 0.5, 0.5), &at(2.0), 0.5), 255);
    near(red_at(&mut e, &both(TransitionKind::Add, 0.5, 0.5), &at(4.0), 0.5), 128);
    near(red_at(&mut e, &both(TransitionKind::Difference, 1.0, 1.0), &at(1.0), 0.5), 128);
    near(red_at(&mut e, &both(TransitionKind::Difference, 1.0, 1.0), &at(2.0), 0.5), 0);
    near(red_at(&mut e, &both(TransitionKind::Difference, 1.0, 1.0), &at(4.0), 0.5), 255);
    near(red_at(&mut e, &white_to_black(TransitionKind::Darken), &at(1.0), 0.5), 128);
    near(red_at(&mut e, &white_to_black(TransitionKind::Darken), &at(2.0), 0.5), 0);
    near(red_at(&mut e, &both(TransitionKind::Darken, 0.2, 1.0), &at(1.0), 0.5), 51);
    near(red_at(&mut e, &both(TransitionKind::Darken, 0.2, 1.0), &at(4.0), 0.5), 255);
    near(red_at(&mut e, &white_to_black(TransitionKind::Liquid), &at(0.0), 0.5), 255);
    near(red_at(&mut e, &white_to_black(TransitionKind::Liquid), &at(4.0), 0.5), 0);
    // Morph glides the one clip's values (eased: a quarter of the time is 0.156 of the way) and mixes nothing;
    // clips that differ in more than values melt
    near(red_at(&mut e, &white_to_black(TransitionKind::Morph), &at(1.0), 0.5), 215);
    near(red_at(&mut e, &white_to_black(TransitionKind::Morph), &at(4.0), 0.5), 0);
    let off = engine::Effect { enabled: false, ..engine::Effect::new("Invert").unwrap() };
    let other_chain = Clip { effects: vec![off], ..grey(1.0) };
    near(red_at(&mut e, &changing(TransitionKind::Morph, Some(other_chain), Some(grey(0.0))), &at(1.0), 0.5), 255);

    let mut sided = show(vec![Layer { side: Some(Side::A), ..layer("Solid", Blend::Normal, 1.0) }]);
    sided.crossfader = Crossfader { position: 0.25, curve: Crossfade::Fade };
    near(centre_of(&mut e, &sided, &Signals::default()), 191);
    sided.layers[0].side = Some(Side::B);
    near(centre_of(&mut e, &sided, &Signals::default()), 64);
}

/// A layer changing from `from` to `to` with `kind` over 4 beats, begun at beat 0.
fn changing(kind: TransitionKind, from: Clip, to: Clip) -> Show {
    let mut layer = Layer { clips: vec![Some(to)], playing: Some(0), ..Layer::new("L", 1) };
    layer.fade = Some(Fade::new(Some(from), Transition { kind, length: 4.0, beats: true }, &Signals::default()));
    show(vec![layer])
}

fn at(beat: f32) -> Signals {
    Signals { beat, ..Signals::default() }
}

/// Red, green and blue of the centre pixel.
fn rgb_at_centre(engine: &mut Engine, show: &Show, signals: &Signals) -> [i32; 3] {
    engine.render(show, 0.0, signals);
    let pixels = engine.read_preview();
    let at = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
    [pixels[at] as i32, pixels[at + 1] as i32, pixels[at + 2] as i32]
}

fn solid(hue: f32) -> Clip {
    Clip { params: vec![Param::new(hue), Param::new(1.0), Param::new(1.0)], ..Clip::new("Solid") }
}

/// A Morph between two clips of one look is one picture whose values glide: half way from red to
/// green is the hue between them, where any mix of the two pictures would be a dimmed red and green.
#[test]
fn morph_glides_the_values_where_only_values_differ() {
    let mut e = engine();
    let (red, green) = (solid(0.0), solid(1.0 / 3.0));
    let morph = changing(TransitionKind::Morph, red.clone(), green.clone());
    let fade = changing(TransitionKind::Fade, red, green);
    let near3 = |got: [i32; 3], want: [i32; 3]| (0..3).for_each(|c| near(got[c], want[c]));
    near3(rgb_at_centre(&mut e, &morph, &at(0.0)), [255, 64, 64]);
    near3(rgb_at_centre(&mut e, &morph, &at(4.0)), [64, 255, 64]);
    // yellow, with less blue than either end: no mix of the two pictures can make that
    near3(rgb_at_centre(&mut e, &morph, &at(2.0)), [191, 191, 0]);
    near3(rgb_at_centre(&mut e, &fade, &at(2.0)), [159, 159, 64]);
}

/// Where the clips differ in more than values (here another effect chain) a Morph cannot glide and
/// is drawn as a Melt: pixel for pixel the same all the way through.
#[test]
fn morph_melts_where_it_cannot_glide() {
    let mut e = engine();
    let off = Effect { enabled: false, ..Effect::new("Invert").unwrap() };
    let other_chain = || Clip { effects: vec![off.clone()], ..grey(1.0) };
    for (from, to) in [(other_chain(), grey(0.0)), (grey(0.0), other_chain())] {
        let morph = changing(TransitionKind::Morph, from.clone(), to.clone());
        let melt = changing(TransitionKind::Melt, from, to);
        for beat in [1.0, 2.0, 3.0] {
            let (got, want) = (red_at(&mut e, &morph, &at(beat), 0.5), red_at(&mut e, &melt, &at(beat), 0.5));
            assert_eq!(got, want, "at beat {beat}");
        }
    }
}

/// Every kind in `TransitionKind::TRANSITIONS`, white to black, half way through, and the two the picker
/// leaves out, which draw as their twins. The `match` has no catch-all on purpose: a new kind does not
/// compile here until its middle is written down, and then it is rendered.
#[test]
fn every_transition_kind_has_its_middle_checked() {
    let mut e = engine();
    for kind in TransitionKind::TRANSITIONS.into_iter().chain([TransitionKind::Normal, TransitionKind::Lighten]) {
        // None: the middle pixel is the kind's noise, which another GPU's float hash may tip,
        // so only the drawing is checked (and the kind still has to be named here)
        let middle = match kind {
            TransitionKind::Cut => Some(0),
            TransitionKind::Fade | TransitionKind::Normal => Some(128),
            TransitionKind::Lighten => Some(255),
            // the blend modes at the middle are the blend of white (going out) and black
            TransitionKind::Screen | TransitionKind::Overlay | TransitionKind::Subtract => Some(255),
            TransitionKind::Multiply | TransitionKind::Mask => Some(0),
            // black keys nothing in and pushes nothing
            TransitionKind::LumaKey | TransitionKind::Displace => Some(255),
            TransitionKind::Zoom => Some(128),
            TransitionKind::Luma => Some(255),
            TransitionKind::Dissolve => None,
            TransitionKind::Merge => Some(255),
            TransitionKind::Add => Some(255),
            TransitionKind::Difference => Some(255),
            TransitionKind::Darken => Some(0),
            TransitionKind::Melt => Some(255),
            TransitionKind::Liquid => None,
            // a glide of the one clip's Level, eased: half way is half way
            TransitionKind::Morph => Some(128),
        };
        let got = red_at(&mut e, &changing(kind, grey(1.0), grey(0.0)), &at(2.0), 0.5);
        if let Some(middle) = middle {
            assert!((got - middle).abs() <= 2, "{kind:?} half way: got {got}, want {middle}");
        }
    }
}

/// A change made while a transition runs goes on from the picture on screen: the interrupted
/// transition (`Fade::under`) is drawn as the picture going out, so nothing jumps.
#[test]
fn a_transition_interrupted_mid_way_goes_on_from_its_mix() {
    let solid = |level: f32| Clip { params: vec![Param::new(0.0), Param::new(0.0), Param::new(level)], ..Clip::new("Solid") };
    let fade = Transition { kind: TransitionKind::Fade, length: 4.0, beats: true };
    let mut show = show(vec![layer("Solid", Blend::Normal, 1.0)]);
    show.layers[0].clips = vec![Some(solid(0.0))];
    show.layers[0].playing = Some(0);
    // white to black began two beats ago (half way), then black to black began now
    let at = |beat| Signals { beat, ..Signals::default() };
    let running = Fade::new(Some(solid(1.0)), fade, &at(-2.0));
    show.layers[0].fade = Some(Fade::after(Some(running), Some(solid(0.0)), None, fade, &at(0.0)));
    let grey = |show: &Show| {
        let mut e = engine();
        // the first frames may wait for pipelines
        (0..20)
            .map(|_| {
                e.render(show, 0.0, &at(0.0));
                e.read_preview()
            })
            .find(|pixels| pixels.iter().any(|v| *v > 0))
            .map_or(0, |pixels| pixels[0])
    };
    let mid = grey(&show);
    assert!((60..200).contains(&mid), "the picture going out is the half-finished mix: {mid}");
    show.layers[0].fade.as_mut().unwrap().under = None;
    assert_eq!(grey(&show), 0, "without it the change would have jumped to black");
}
