//! Pictures to look at (the ignored `render_*` sheets) and the measures Jam's tables come from (`measure_*`).

use super::*;

/// Every column of every deck of the first-start show is a look of its own: all its generators
/// exist and it draws a picture. `FRAKTVLIZER_SHOT=dir` also writes each column as
/// `deck-D-column-N-S.png` there, at beats 0.5, 2.25 and 150 (where the slow drifts show), to look at them.
#[test]
fn every_column_of_the_welcome_show_draws_a_picture() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 1280, 720);
    let mut show = Show::welcome();
    assert!(show.layers.iter().all(|layer| layer.playing.is_none_or(|column| column == 0)));
    assert_eq!(show.deck, 0);
    // the shown deck's clips are in the layers, the others' in their decks
    let mut decks = vec![show.layers.iter().map(|layer| layer.clips.clone()).collect::<Vec<_>>()];
    decks.extend(show.decks.iter().skip(1).map(|deck| deck.clips.clone()));
    for (deck, rows) in decks.into_iter().enumerate() {
        assert_eq!(rows.len(), show.layers.len());
        for (layer, clips) in show.layers.iter_mut().zip(rows) {
            layer.clips = clips;
        }
        for clip in show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()) {
            assert!(
                clip.fx || clip.patch.is_some() || clip.text.is_some() || GENERATORS.iter().any(|def| def.name == clip.generator),
                "{}",
                clip.generator
            );
        }
        for column in 0..8 {
            for layer in &mut show.layers {
                layer.playing = layer.clips[column].as_ref().map(|_| column);
            }
            for (shot, beat) in [0.5, 2.25, 150.0].into_iter().enumerate() {
                engine.render(&show, beat * 0.5, &Signals { beat, seconds: beat * 0.5, ..Signals::default() });
                let pixels = engine.read_preview();
                assert!(
                    pixels.chunks(4).filter(|pixel| pixel[0].max(pixel[1]).max(pixel[2]) > 24).count() > pixels.len() / 4 / 50,
                    "deck {} column {} is dark at beat {beat}",
                    deck + 1,
                    column + 1
                );
                if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
                    let name = format!("deck-{}-column-{}-{shot}.png", deck + 1, column + 1);
                    save_shot(std::path::Path::new(&dir).join(name), &pixels);
                }
            }
        }
    }
}

/// For looking: `FRAKTVLIZER_SHOT=dir` writes the mixing transitions a quarter, half and three
/// quarters of the way from a Tunnel to Rings as `<kind>-<step>.png`.
#[test]
#[ignore]
fn render_the_transitions() {
    let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") else { return };
    let mut engine = engine();
    let kinds = [
        TransitionKind::Fade,
        TransitionKind::Merge,
        TransitionKind::Add,
        TransitionKind::Difference,
        TransitionKind::Darken,
        TransitionKind::Melt,
        TransitionKind::Liquid,
    ];
    for kind in kinds {
        let mut layer = Layer { clips: vec![Some(Clip::new("Rings"))], playing: Some(0), ..Layer::new("L", 1) };
        layer.fade = Some(Fade::new(Some(Clip::new("Tunnel")), Transition { kind, length: 4.0, beats: true }, &Signals::default()));
        let show = show(vec![layer]);
        for step in 1..4 {
            engine.render(&show, 1.0, &Signals { beat: step as f32, seconds: 1.0, ..Signals::default() });
            save_shot(std::path::Path::new(&dir).join(format!("{}-{step}.png", kind.name())), &engine.read_preview());
        }
    }
}

/// For looking: a 3D Jam pick on a Cube that only moves values (a glide: Twist from 0.2 to 0.9) and
/// one that swaps the Surface (Chrome to Hologram, the layer's Melt over 4 beats), each a quarter, half
/// and three quarters through, as `glide-<n>.png` and `swap-<n>.png` in `FRAKTVLIZER_SHOT`.
#[test]
#[ignore]
fn render_the_3d_transitions() {
    let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") else { return };
    let mut engine = engine();
    let mut before = engine::Object::shape("Cube");
    (before.placement[4].value, before.placement[5].value) = (0.6, 0.4);
    before.children = ["Twist", "Chrome"].iter().filter_map(|name| engine::Child::new(name)).collect();
    before.children[0].params[0].value = 0.2;
    let mut glide = before.clone();
    glide.children[0].params[0].value = 0.9;
    let mut swap = before.clone();
    swap.children[1] = engine::Child::new("Hologram").unwrap();
    let transition = Transition { kind: TransitionKind::Melt, length: 4.0, beats: true };
    for (name, after) in [("glide", &glide), ("swap", &swap)] {
        let clip = Clip::of_object(after);
        let fade = Fade::of_object(None, &clip, None, transition, (&before, after), &Signals::default());
        println!("{name}: glides {}", fade.glides);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), fade: Some(fade), ..Layer::new("3D", 1) };
        let show = Show { objects: vec![after.clone()], ..show(vec![layer]) };
        for step in 1..4 {
            let signals = Signals { beat: step as f32, seconds: 1.0, ..Signals::default() };
            // the meshes are made on a thread: draw until the frame is lit
            for _ in 0..400 {
                engine.render(&show, 1.0, &signals);
                if engine.read_preview().chunks(4).any(|pixel| pixel[0] > 60) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            save_shot(std::path::Path::new(&dir).join(format!("{name}-{step}.png")), &engine.read_preview());
        }
    }
}

/// For looking (people and agents): `FRAKTVLIZER_SHOT=dir FRAKTVLIZER_GEN=<name>` renders that generator at its
/// defaults at four moments (times and beats) and writes them as one 2×2 sheet `<name>.png`, plus each moment as
/// `<name>-<n>.png`. `FRAKTVLIZER_VALUES=0.9,0.1` sets its first params. `FRAKTVLIZER_EFFECT=<name>` puts that
/// effect on it (the generator defaults to Plasma then), `FRAKTVLIZER_EFFECT_VALUES` sets the effect's first
/// params; the files are then named after the effect. Several effects are joined by `+`, their values too. `FRAKTVLIZER_PLAY=1` plays a second of frames before each
/// moment (120 BPM), so trails, simulations and Scope trace's pen show as they do when played.
/// `FRAKTVLIZER_NODE=<name>` draws a patch instead: one of `kit_examples` or `templates` by its name, or that operator alone into
/// the Output, after the generator (Plasma unless named) when it takes a picture; the files are named after it.
/// `FRAKTVLIZER_NODE=<path>.json` draws a patch saved as JSON, named after the file.
/// `FRAKTVLIZER_BLEND=1` moves a patch's snapshot fader there first (B of a template), and says so in the file name.
#[test]
#[ignore]
fn render_a_generator() {
    let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") else { return };
    let node = std::env::var("FRAKTVLIZER_NODE").ok();
    let effect = std::env::var("FRAKTVLIZER_EFFECT").ok();
    let Some(generator) = std::env::var("FRAKTVLIZER_GEN").ok().or(effect.as_ref().or(node.as_ref()).map(|_| "Plasma".to_string())) else {
        return;
    };
    let values = |name: &str| -> Vec<f32> {
        std::env::var(name).unwrap_or_default().split(',').filter_map(|value| value.trim().parse().ok()).collect()
    };
    let set = |params: &mut [Param], values: Vec<f32>| {
        for (param, value) in params.iter_mut().zip(values) {
            param.value = value;
        }
    };
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 1280, 720);
    let mut layer = layer(&generator, Blend::Normal, 1.0);
    let clip = layer.clips[0].as_mut().unwrap();
    set(&mut clip.params, values("FRAKTVLIZER_VALUES"));
    // a chain is joined by `+`, its values too ("Blur+Zoom rotate", "1+1"): a Zoom rotate at 1 after the
    // effect shows its pixels at the sheet's size, 1:1
    if let Some(effect) = &effect {
        let chain_values = std::env::var("FRAKTVLIZER_EFFECT_VALUES").unwrap_or_default();
        let mut chain_values = chain_values.split('+');
        for effect in effect.split('+') {
            let mut added = Effect::new(effect).unwrap_or_else(|| panic!("no effect named {effect}"));
            let given = chain_values.next().unwrap_or_default();
            set(&mut added.params, given.split(',').filter_map(|value| value.trim().parse().ok()).collect());
            clip.effects.push(added);
        }
    }
    if let Some(node) = &node {
        // a patch saved as JSON (a clip's `patch` from a show file) draws as it is, its nodes' ports mended
        let from_file = node.ends_with(".json").then(|| {
            let mut patch: Patch = serde_json::from_str(&std::fs::read_to_string(node).expect("the patch file")).expect("a patch");
            patch.nodes.iter_mut().for_each(Node::sync);
            patch
        });
        let example = engine::kit_examples()
            .into_iter()
            .chain(engine::templates().iter().cloned())
            .find(|(name, _, _)| name == node)
            .map(|(_, _, patch)| patch);
        let mut patch = from_file.or(example).unwrap_or_else(|| {
            let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [400.0, 60.0])], ..Patch::default() };
            let id = patch.add(node, [200.0, 60.0]);
            assert!(patch.node(id).unwrap().known(), "no operator or example named {node}");
            if patch.node(id).unwrap().inputs() > 0 {
                let source = patch.add(&generator, [0.0, 60.0]);
                patch.connect(source, id, 0);
            }
            patch.connect(id, 1, 0);
            patch
        });
        if let Some(blend) = values("FRAKTVLIZER_BLEND").first() {
            patch.go_to(*blend);
        }
        *clip = Clip { patch: Some(patch), ..Clip::new(node) };
    }
    let blended = std::env::var("FRAKTVLIZER_BLEND").map_or(String::new(), |blend| format!("-blend{blend}"));
    let node = node.map(|node| node.strip_suffix(".json").map_or(node.clone(), |path| path.rsplit('/').next().unwrap_or(path).to_string()));
    let name = node.or(effect).unwrap_or(generator).replace([' ', '/'], "_") + &blended;
    let show = Show { width: 1280, height: 720, ..show(vec![layer]) };
    let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
    let mut sheet = vec![0u8; width * height * 4 * 4];
    for (n, (seconds, beat)) in [(1.0, 0.1), (7.0, 0.35), (19.0, 4.6), (40.0, 9.9)].into_iter().enumerate() {
        if std::env::var_os("FRAKTVLIZER_PLAY").is_some() {
            for frame in (1..=60).rev() {
                let (seconds, beat) = (seconds - frame as f32 / 60.0, beat - frame as f32 / 30.0);
                engine.render(&show, seconds, &Signals { beat, seconds, ..Signals::default() });
                // read back for the submit, which a Scope trace's read waits for
                engine.read_preview();
            }
        }
        let start = std::time::Instant::now();
        engine.render(&show, seconds, &Signals { beat, seconds, ..Signals::default() });
        let pixels = engine.read_preview();
        println!("{name}-{n}: {:.1} ms at 1280×720 (the first builds the pipeline)", start.elapsed().as_secs_f32() * 1000.0);
        save_shot(std::path::Path::new(&dir).join(format!("{name}-{n}.png")), &pixels);
        let (left, top) = ((n % 2) * width, (n / 2) * height);
        for row in 0..height {
            let to = ((top + row) * width * 2 + left) * 4;
            sheet[to..to + width * 4].copy_from_slice(&pixels[row * width * 4..(row + 1) * width * 4]);
        }
    }
    let path = std::path::Path::new(&dir).join(format!("{name}.png"));
    engine::save_picture(&path, (PREVIEW_SIZE.0 * 2, PREVIEW_SIZE.1 * 2), &sheet).unwrap();
    println!("wrote {}", path.display());
}

/// For Jam's Light and Colour tables (`jam::LIT`): every generator's mean light (0..1) and mean
/// chroma (max − min channel, 0..1) at its defaults and with its Colour or Palette at 1, averaged
/// over a few moments (the later ones let simulations grow).
/// `cargo test -p engine --test render measure_the_generators -- --ignored --nocapture`
/// `FRAKTVLIZER_ONLY="Dot grid,Neon"` measures only those generators and effects.
#[test]
#[ignore]
fn measure_the_generators() {
    let only = std::env::var("FRAKTVLIZER_ONLY").ok();
    let wanted = |name: &str| only.as_ref().is_none_or(|only| only.split(',').any(|had| had == name));
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, 320, 180);
    let mut measure = |layer: &Layer| {
        let show = Show { width: 320, height: 180, ..show(vec![layer.clone()]) };
        let (mut light, mut chroma, mut n) = (0.0, 0.0, 0.0);
        for (seconds, beat) in [(1.0, 0.1), (7.0, 0.35), (19.0, 4.6), (40.0, 9.9)] {
            // a second of frames before each, so simulations and memories grow as they do when played
            for frame in (0..60).rev() {
                let (seconds, beat) = (seconds - frame as f32 / 60.0, beat - frame as f32 / 120.0);
                engine.render(&show, seconds, &Signals { beat, seconds, ..Signals::default() });
            }
            for pixel in engine.read_preview().chunks(4) {
                let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(|c| c as f32 / 255.0);
                light += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                chroma += r.max(g).max(b) - r.min(g).min(b);
                n += 1.0;
            }
        }
        (light / n, chroma / n)
    };
    for def in engine::GENERATORS.iter().filter(|def| wanted(def.name)) {
        let mut plain = layer(def.name, Blend::Normal, 1.0);
        let (light, chroma) = measure(&plain);
        let at = |want: &str| def.params.iter().position(|(name, _)| *name == want);
        let colour = at("Colour").or(at("Palette"));
        let coloured = colour.map(|at| {
            plain.clips[0].as_mut().unwrap().params[at].value = 1.0;
            measure(&plain)
        });
        let coloured = coloured.map_or(String::new(), |(light, chroma)| format!("  coloured {light:.3} {chroma:.3}"));
        println!("{:<20} light {light:.3} chroma {chroma:.3}{coloured}", def.name);
    }
    // each effect at its defaults on a colourful source and on white line art: how far it moves each
    let effects: Vec<_> = engine::EFFECTS.iter().filter(|def| !def.keys() && wanted(def.name)).collect();
    if effects.is_empty() {
        return;
    }
    let sources = ["Plasma", "Tunnel lines"].map(|name| {
        let plain = layer(name, Blend::Normal, 1.0);
        (plain.clone(), measure(&plain))
    });
    for def in effects {
        let moved = sources.iter().map(|(plain, (light, chroma))| {
            let mut with = plain.clone();
            with.clips[0].as_mut().unwrap().effects.push(Effect::new(def.name).unwrap());
            let (l, c) = measure(&with);
            (l - light, c - chroma)
        });
        let said: Vec<String> = moved.map(|(l, c)| format!("light {l:+.3} chroma {c:+.3}")).collect();
        println!("{:<22} {}", def.name, said.join("   "));
    }
}

/// How far each generator's and effect's value changes the picture's shape, swept from low to
/// high with the rest at their defaults, printed as Jam's `STRENGTH` table (`crates/ui/src/jam/strength.rs`).
/// Colour is left out on purpose: a picture whose colours moved and whose shape did not read as the
/// same look (user's marks on the Jam sheets, 2026-11-15).
/// `cargo test -p engine --test render measure_the_values -- --ignored --nocapture`
/// `FRAKTVLIZER_ONLY="Dot grid,Neon"` measures only those (the whole table takes about 4 minutes).
#[test]
#[ignore]
fn measure_the_values() {
    let only = std::env::var("FRAKTVLIZER_ONLY").ok();
    let wanted = |name: &str| only.as_ref().is_none_or(|only| only.split(',').any(|had| had == name));
    let (device, queue) = gpu();
    let (width, height) = PREVIEW_SIZE;
    let mut engine = Engine::new(device, queue, width, height);
    // the shape of a picture: where its edges point (8 directions, by strength), how much fine
    // detail and how much coarse; moments averaged
    let mut shape = |layer: &Layer| {
        let show = Show { width, height, ..show(vec![layer.clone()]) };
        let mut sum = [0.0f32; 10];
        let moments = [(2.0, 4.0), (9.0, 18.5), (23.0, 46.25)];
        for (seconds, beat) in moments {
            for frame in (0..30).rev() {
                let (seconds, beat) = (seconds - frame as f32 / 60.0, beat - frame as f32 / 30.0);
                let kick = (1.0 - beat.fract()).powi(4);
                engine.render(&show, seconds, &Signals::with_bands(beat, seconds, [kick, 0.4, 0.3]));
            }
            let (w, h) = (width as usize, height as usize);
            let luma: Vec<f32> = (engine.read_preview().chunks(4))
                .map(|p| (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0)
                .collect();
            let mut directions = [0.0f32; 8];
            let (mut fine, mut coarse, mut n, mut m) = (0.0, 0.0, 0.0, 0.0);
            for y in 0..h - 1 {
                for x in 0..w - 1 {
                    let (gx, gy) = (luma[y * w + x + 1] - luma[y * w + x], luma[(y + 1) * w + x] - luma[y * w + x]);
                    let strength = gx.hypot(gy);
                    let angle = gy.atan2(gx).rem_euclid(std::f32::consts::PI);
                    directions[((angle / std::f32::consts::PI * 8.0) as usize).min(7)] += strength;
                    fine += strength;
                    n += 1.0;
                }
            }
            for y in (0..h - 4).step_by(4) {
                for x in (0..w - 4).step_by(4) {
                    coarse += (luma[y * w + x + 4] - luma[y * w + x]).hypot(luma[(y + 4) * w + x] - luma[y * w + x]);
                    m += 1.0;
                }
            }
            let total: f32 = directions.iter().sum::<f32>() + 1e-6;
            for (at, direction) in directions.iter().enumerate() {
                sum[at] += direction / total;
            }
            sum[8] += fine / n * 4.0;
            sum[9] += coarse / m * 2.0;
        }
        sum.map(|value| value / moments.len() as f32)
    };
    let apart = |a: [f32; 10], b: [f32; 10]| a.iter().zip(&b).map(|(a, b)| (a - b).abs()).sum::<f32>();
    let mut sweep = |plain: &Layer, set: &dyn Fn(&mut Clip, f32)| {
        let at = |value: f32| {
            let mut with = plain.clone();
            set(with.clips[0].as_mut().unwrap(), value);
            with
        };
        apart(shape(&at(0.15)), shape(&at(0.85)))
    };
    println!("pub(crate) const STRENGTH: &[(&str, &[(&str, f32)])] = &[");
    for def in engine::GENERATORS.iter().filter(|def| wanted(def.name)) {
        let plain = layer(def.name, Blend::Normal, 1.0);
        let values: Vec<String> = (def.params.iter().enumerate())
            .map(|(index, (name, _))| {
                let strength = sweep(&plain, &|clip: &mut Clip, value| {
                    for (_, default) in def.params.iter().skip(clip.params.len()) {
                        clip.params.push(Param::new(*default));
                    }
                    clip.params[index].value = value;
                });
                format!("(\"{name}\", {strength:.3})")
            })
            .collect();
        println!("    (\"{}\", &[{}]),", def.name, values.join(", "));
    }
    // an effect's on a source of soft colour fields and on one of thin lines, the larger
    let sources = ["Plasma", "Tunnel lines"].map(|name| layer(name, Blend::Normal, 1.0));
    for def in engine::EFFECTS.iter().filter(|def| !def.keys() && wanted(def.name)) {
        let values: Vec<String> = (def.params.iter().enumerate())
            .map(|(index, (name, _))| {
                let strength = (sources.iter())
                    .map(|plain| {
                        sweep(plain, &|clip: &mut Clip, value| {
                            let mut effect = Effect::new(def.name).unwrap();
                            effect.params[index].value = value;
                            clip.effects = vec![effect];
                        })
                    })
                    .fold(0.0, f32::max);
                format!("(\"{name}\", {strength:.3})")
            })
            .collect();
        println!("    (\"{}\", &[{}]),", def.name, values.join(", "));
    }
    println!("];");
}

/// For Jam's `BUSY` table: every generator's fine detail and motion at its defaults, as Jam's tiles
/// are measured (`Engine::measure`), printed as table rows. A Breakdown prefers the calm ones.
/// `cargo test -p engine --test render measure_how_busy_the_generators_are -- --ignored --nocapture`
/// `FRAKTVLIZER_ONLY="Dot grid,Gears"` measures only those.
#[test]
#[ignore]
fn measure_how_busy_the_generators_are() {
    let only = std::env::var("FRAKTVLIZER_ONLY").ok();
    let wanted = |name: &str| only.as_ref().is_none_or(|only| only.split(',').any(|had| had == name));
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    for def in engine::GENERATORS.iter().filter(|def| wanted(def.name)) {
        let look = engine.measure(&Clip::new(def.name)).unwrap_or_else(|| panic!("{} was not measured", def.name));
        println!("    ({:?}, {:.3}, {:.3}),", def.name, look.detail, look.motion);
    }
}

/// Jam measures its tiles' looks (`Engine::measure`): a simulation and a source that turns with the
/// beat are measured too. Asking their steps whether they could draw panicked once, which the looks
/// thread caught, so those tiles were never measured.
#[test]
fn a_simulation_and_a_turning_source_are_measured() {
    let (device, queue) = gpu();
    let mut engine = Engine::new(device, queue, PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    for name in ["Fluid", "Tunnel lines", "Plasma"] {
        let look = engine.measure(&Clip::new(name)).unwrap_or_else(|| panic!("{name} was not measured"));
        assert!(look.motion > 0.0, "{name}: {look:?}");
    }
}
