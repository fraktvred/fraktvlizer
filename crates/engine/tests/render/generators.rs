//! Every generator: compiling, parameters, audio, memory, simulations, particles, fluid, own colours.

use super::*;

#[test]
fn every_generator_compiles_and_draws() {
    let mut e = engine();
    for def in GENERATORS {
        centre(&mut e, vec![layer(def.name, Blend::Normal, 1.0)]); // an invalid shader panics inside wgpu
    }
}

/// Every pass gets the audio bands as `u.audio`, without a modulation set up.
#[test]
fn audio_bands_reach_every_shader() {
    let mut e = engine();
    let mut patch = Patch::starter();
    patch.nodes.retain(|node| node.kind == OUTPUT);
    let node = patch.add(SHADER, [0.0, 0.0]);
    patch.nodes.iter_mut().find(|n| n.id == node).unwrap().set_code("fn node(uv: vec2f) -> vec3f { return vec3f(u.audio.y); }".into());
    patch.connect(node, patch.nodes[0].id, 0);
    near(centre_of(&mut e, &show(vec![patched(&patch)]), &Signals { bands: [0.0, 0.5, 1.0], ..Signals::default() }), 128);
}

/// A generator that reads its own last frame (Life) keeps it as a picture too, from batch to batch:
/// within one step it shows the same board again. (`a_simulation_steps_on_the_beat_not_per_frame`
/// checks the same on the output.)
#[test]
fn a_generator_with_memory_keeps_its_last_frame() {
    assert!(GENERATORS.iter().find(|def| def.name == "Life").unwrap().memory());
    let mut e = engine();
    let (device, queue) = gpu();
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let mut clip = Clip::new("Life");
    clip.params[0].value = 0.0;
    let mut lit = Vec::new();
    for beat in [0.1, 0.12, 0.15] {
        let signals = Signals { beat, ..Signals::default() };
        assert_eq!(e.render_pictures(&[(&clip, (0, 0), 0)], beat, &signals, &view, 1, (64, 36)), [true]);
        lit.push(texture_lit(&device, &queue, &atlas));
    }
    assert!(lit[0] > 0 && lit.iter().all(|count| *count == lit[0]), "{lit:?}");
}

/// Life steps on its clock, not per frame: between steps it shows its last frame unchanged, and a
/// new quarter of a beat (its default Rate) steps it.
#[test]
fn a_simulation_steps_on_the_beat_not_per_frame() {
    let mut e = engine();
    let mut life = layer("Life", Blend::Normal, 1.0);
    life.clips[0].as_mut().unwrap().params[0].value = 0.0; // 12 rows, so a cell is 3 pixels here
    let life = show(vec![life]);
    let mut at = |beat: f32| {
        e.render(&life, beat, &Signals { beat, ..Signals::default() });
        e.read_preview()
    };
    let seed = at(0.1);
    assert!(seed.chunks(4).any(|pixel| pixel[0] > 128));
    assert_eq!(at(0.15), seed, "stepped within a quarter beat");
    assert_ne!(at(0.3), seed, "did not step at the next quarter beat");
}

/// Brian's Brain follows its rule (off turns on with exactly two neighbours on, on dims, dimmed goes out), and
/// at its default Spark a board is never black for long: the beat's clumps relight it.
/// `FRAKTVLIZER_SHOT=<file.png>` saves the picture to look at.
#[test]
fn brians_brain_follows_its_rule_and_never_dies_out() {
    // four pixels a cell: a frame under two a cell gets a coarser board
    let (device, queue) = gpu();
    let mut e = Engine::new(device.clone(), queue.clone(), 384, 216);
    let mut brain = layer("Brian's Brain", Blend::Normal, 1.0);
    let params = &mut brain.clips[0].as_mut().unwrap().params;
    // the coarsest board, 54 rows by 96 columns, 2 steps a beat, no Spark
    (params[0].value, params[1].value, params[3].value) = (0.0, 0.0, 0.0);
    let (columns, rows) = (96, 54);
    // 2 on, 1 dimmed, 0 off (a trail is at most 0.19)
    let mut at = |show: &Show, beat: f32| -> Vec<u8> {
        e.render(show, beat, &Signals { beat, ..Signals::default() });
        let pixels = e.read_preview();
        (0..columns * rows)
            .map(|index| {
                let x = ((index % columns) as f32 + 0.5) / columns as f32 * PREVIEW_SIZE.0 as f32;
                let y = ((index / columns) as f32 + 0.5) / rows as f32 * PREVIEW_SIZE.1 as f32;
                match pixels[(y as usize * PREVIEW_SIZE.0 as usize + x as usize) * 4] {
                    180.. => 2,
                    77.. => 1,
                    _ => 0,
                }
            })
            .collect()
    };
    let next = |grid: &[u8]| -> Vec<u8> {
        (0..grid.len())
            .map(|index| {
                let (x, y) = ((index % columns) as i32, (index / columns) as i32);
                let around = (-1..=1)
                    .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                    .filter(|&step| step != (0, 0))
                    .filter(|(dx, dy)| {
                        grid[(y + dy).rem_euclid(rows as i32) as usize * columns + (x + dx).rem_euclid(columns as i32) as usize] == 2
                    })
                    .count();
                match grid[index] {
                    2 => 1,
                    0 if around == 2 => 2,
                    _ => 0,
                }
            })
            .collect()
    };
    let plain = Show { width: 384, height: 216, ..show(vec![brain.clone()]) };
    let mut grid = at(&plain, 0.01);
    assert!(grid.contains(&2), "the seed lit nothing");
    for step in 1..40 {
        let now = at(&plain, step as f32 / 2.0 + 0.01);
        assert!(now == next(&grid), "step {step} is not the rule's");
        grid = now;
    }
    // a board that starts empty is lit by the first beat's sparks and still burns 60 beats on
    let params = &mut brain.clips[0].as_mut().unwrap().params;
    (params[3].value, params[4].value) = (0.3, 0.0);
    let sparked = Show { width: 384, height: 216, ..show(vec![brain]) };
    let mut e = Engine::new(device, queue, 384, 216);
    let mut lit = |beat: f32| {
        e.render(&sparked, beat, &Signals { beat, ..Signals::default() });
        e.read_preview().chunks(4).filter(|pixel| pixel[0] > 180).count()
    };
    lit(0.01);
    for step in 1..120 {
        let on = lit(step as f32 / 2.0 + 0.01);
        assert!(step < 4 || on > 0, "black at step {step}");
    }
    // `FRAKTVLIZER_SHOT=<file.png>` saves the board 60 beats in, to look at
    if let Some(path) = std::env::var_os("FRAKTVLIZER_SHOT") {
        save_shot(path, &e.read_preview());
    }
}

/// Life is sown afresh only once it has settled: every step is the Game of Life's next one unless the
/// board had stopped changing (blinkers aside) for several steps, and a settled board is sown again.
#[test]
fn life_reseeds_only_a_settled_board() {
    let mut e = engine();
    let mut life = layer("Life", Blend::Normal, 1.0);
    let params = &mut life.clips[0].as_mut().unwrap().params;
    // 12 rows by 21 columns, 8 steps a beat, a settled board sown on the next bar, no Spark
    (params[0].value, params[1].value, params[2].value) = (0.0, 1.0, 0.0);
    params[5].value = 0.0;
    let life = show(vec![life]);
    let (columns, rows) = (21, 12);
    let mut at = |beat: f32| {
        e.render(&life, beat, &Signals { beat, ..Signals::default() });
        let pixels = e.read_preview();
        let mut grid = vec![false; columns * rows];
        for (index, alive) in grid.iter_mut().enumerate() {
            let x = ((index % columns) as f32 + 0.5) / columns as f32 * PREVIEW_SIZE.0 as f32;
            let y = ((index / columns) as f32 + 0.5) / rows as f32 * PREVIEW_SIZE.1 as f32;
            *alive = pixels[(y as usize * PREVIEW_SIZE.0 as usize + x as usize) * 4] > 128;
        }
        grid
    };
    let next = |grid: &[bool]| -> Vec<bool> {
        (0..grid.len())
            .map(|index| {
                let (x, y) = ((index % columns) as i32, (index / columns) as i32);
                let mut around = 0;
                for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).filter(|&step| step != (0, 0)) {
                    let (nx, ny) = ((x + dx).rem_euclid(columns as i32), (y + dy).rem_euclid(rows as i32));
                    around += grid[ny as usize * columns + nx as usize] as i32;
                }
                around == 3 || (around == 2 && grid[index])
            })
            .collect()
    };
    let mut seen = vec![at(0.01)];
    let mut sown = 0;
    for step in 1..800 {
        let grid = at(step as f32 / 8.0 + 0.01);
        if grid != next(&seen[step - 1]) {
            // the board had settled: unchanged but for blinkers for the last few steps
            assert!(step >= 6 && (step - 4..step).all(|before| seen[before] == seen[before - 2]), "sown at step {step} while it moved");
            assert_eq!(step % 32, 0, "sown off the bar at step {step}");
            sown += 1;
        }
        seen.push(grid);
    }
    assert!(sown > 0, "never sown afresh in 100 beats");
}

/// Reaction diffusion keeps a float state apart from its picture and steps it on its clock, not
/// per frame: a second at 60 frames a second looks exactly like a second at 120. It simulates as
/// a picture too, in a state of its own.
#[test]
fn a_simulation_keeps_its_own_state_and_steps_on_its_clock() {
    let def = GENERATORS.iter().find(|def| def.name == "Reaction diffusion").unwrap();
    assert!(def.simulates() && !def.memory());
    let reaction = show(vec![layer("Reaction diffusion", Blend::Normal, 1.0)]);
    let second_at = |fps: usize| {
        let mut e = engine();
        for frame in 0..=fps {
            e.render(&reaction, frame as f32 / fps as f32, &Signals::default());
        }
        e.read_preview()
    };
    let sixty = second_at(60);
    assert!(sixty.chunks(4).any(|pixel| pixel[0] > 128), "nothing grew");
    assert_eq!(sixty, second_at(120), "it steps with the frames, not the clock");

    // fading out to another clip it keeps its grown pattern, not its seed
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|pixel| pixel[0] > 128).count();
    let mut e = engine();
    let seed = {
        e.render(&reaction, 0.0, &Signals::default());
        lit(&e.read_preview())
    };
    for frame in 1..=60 {
        e.render(&reaction, frame as f32 / 60.0, &Signals::default());
    }
    let grown = lit(&e.read_preview());
    let mut fading = reaction.clone();
    let mut black = Clip::new("Solid");
    black.params = vec![Param::new(0.0), Param::new(0.0), Param::new(0.0)];
    let from = fading.layers[0].clips[0].clone();
    fading.layers[0].clips.push(Some(black));
    fading.layers[0].playing = Some(1);
    // the beat stands still, so the fade stays at its start: all outgoing clip
    let fade = Transition { kind: TransitionKind::Fade, ..Transition::default() };
    fading.layers[0].fade = Some(Fade::new(from, fade, &Signals::default()));
    e.render(&fading, 61.0 / 60.0, &Signals::default());
    let going_out = lit(&e.read_preview());
    assert!(grown > seed * 2, "the pattern did not grow: {seed} → {grown}");
    assert!(going_out > grown * 3 / 4, "it fades from its seed, not its pattern: {going_out} of {grown}");

    let (device, queue) = gpu();
    let atlas = engine::preview_texture(&device, (64, 36));
    let view = atlas.create_view(&Default::default());
    let clip = Clip::new("Reaction diffusion");
    let mut e = engine();
    for frame in 0..3 {
        assert_eq!(e.render_pictures(&[(&clip, (0, 0), 0)], frame as f32 * 0.1, &Signals::default(), &view, 1, (64, 36)), [true]);
    }
    assert!(texture_lit(&device, &queue, &atlas) > 0);
}

/// Reaction diffusion's Decay gives lines a lifetime: at 1 (about a second) the frame after six
/// seconds is far emptier than without Decay, yet not dead, since the beat's blobs keep growing.
#[test]
fn reaction_diffusion_lines_die_of_age() {
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|pixel| pixel[0] > 128).count();
    let after_six_seconds = |decay: f32| {
        let mut reaction = show(vec![layer("Reaction diffusion", Blend::Normal, 1.0)]);
        reaction.layers[0].clips[0].as_mut().unwrap().params[4] = Param::new(decay);
        let mut e = engine();
        for frame in 0..=360 {
            let t = frame as f32 / 60.0;
            e.render(&reaction, t, &Signals { beat: t * 2.0, ..Signals::default() });
        }
        lit(&e.read_preview())
    };
    let (kept, dying) = (after_six_seconds(0.0), after_six_seconds(1.0));
    assert!(dying < kept / 2, "lines did not die: {kept} without Decay, {dying} with");
    assert!(dying > 0, "nothing lives with Decay");
}

/// Particle generators draw their particles as dots, on the output and as pictures, each kind:
/// Flow field with a trail (its dots dimmed between frames), Swarm.
#[test]
fn particle_generators_draw_their_dots() {
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|pixel| pixel[0] > 20).count();
    let (device, queue) = gpu();
    for name in ["Flow field", "Swarm"] {
        let def = GENERATORS.iter().find(|def| def.name == name).unwrap();
        assert!(def.particles() && def.simulates(), "{name}");
        let mut e = engine();
        let particles = show(vec![layer(name, Blend::Normal, 1.0)]);
        for frame in 0..30 {
            let t = frame as f32 / 60.0;
            e.render(&particles, t, &Signals { beat: 0.3 + t, seconds: t, ..Signals::default() });
        }
        assert!(lit(&e.read_preview()) > 20, "{name} drew no dots");

        let atlas = engine::preview_texture(&device, (64, 36));
        let view = atlas.create_view(&Default::default());
        let clip = Clip::new(name);
        for frame in 0..3 {
            let signals = Signals { beat: 0.3 + frame as f32 * 0.1, ..Signals::default() };
            assert_eq!(e.render_pictures(&[(&clip, (0, 0), 0)], frame as f32 * 0.1, &signals, &view, 1, (64, 36)), [true]);
        }
        assert!(texture_lit(&device, &queue, &atlas) > 0, "{name} drew no picture");
    }
}

/// Fluid's step is a cycle of 22 passes (advect, 20 pressure rounds, project): after a second its
/// jets have poured ink that has spread and faded, neither nothing nor the whole frame white.
#[test]
fn fluid_pours_ink_that_spreads_and_fades() {
    let def = GENERATORS.iter().find(|def| def.name == "Fluid").unwrap();
    assert_eq!((def.simulates(), def.sim_cycle()), (true, 22));
    let mut e = engine();
    let fluid = show(vec![layer("Fluid", Blend::Normal, 1.0)]);
    for frame in 0..=60 {
        let t = frame as f32 / 60.0;
        e.render(&fluid, t, &Signals { beat: t * 2.0, seconds: t, ..Signals::default() });
    }
    let pixels = e.read_preview();
    let inked = pixels.chunks(4).filter(|pixel| pixel[0].max(pixel[1]).max(pixel[2]) > 20).count();
    let white = pixels.chunks(4).filter(|pixel| pixel[0].min(pixel[1]).min(pixel[2]) > 250).count();
    let all = pixels.len() / 4;
    assert!(inked > all / 50 && white < all / 10, "{inked} inked and {white} white of {all}");
}

/// How many pixels of a 64 × 36 texture have some red.
fn texture_lit(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> usize {
    let pixels = texture_pixels(device, queue, texture);
    (0..36).flat_map(|y| (0..64).map(move |x| y * 256 + x * 4)).filter(|at| pixels[*at] > 20).count()
}

#[test]
fn generator_parameters_reach_the_shader_alone_and_in_a_patch() {
    let mut e = engine();
    let mut dim = layer("Solid", Blend::Normal, 1.0);
    dim.clips[0].as_mut().unwrap().params[2].value = 0.5; // Level
    near(centre(&mut e, vec![dim.clone()]), 128);
    dim.clips[0].as_mut().unwrap().params.clear(); // a clip saved before generators had parameters plays the defaults
    near(centre(&mut e, vec![dim]), 255);
    let mut patch = Patch::starter();
    patch.nodes.retain(|node| node.kind == OUTPUT);
    let solid = patch.add("Solid", [0.0, 0.0]);
    patch.connect(solid, patch.nodes[0].id, 0);
    patch.nodes.iter_mut().find(|node| node.id == solid).unwrap().ports[2].param.value = 0.25;
    near(centre_of(&mut e, &show(vec![patched(&patch)]), &Signals::default()), 64);
}

/// A generator's fifth parameter (`u.q[0].x`) reaches its shader alone and as a patch node:
/// the Tunnel's Sides adds corners, each with its line, so the picture gets brighter.
#[test]
fn a_fifth_generator_parameter_reaches_the_shader_alone_and_in_a_patch() {
    let mut e = engine();
    // two seconds apart, so Sides (it glides) lands on each value at once
    let mut seconds = 0.0;
    let mut light = |show: &Show| {
        seconds += 2.0;
        e.render(show, 0.0, &Signals { beat: 0.5, seconds, ..Signals::default() });
        e.read_preview().chunks(4).map(|pixel| pixel[0] as u32).sum::<u32>()
    };
    let tunnel = |sides: f32| {
        let mut tunnel = layer("Tunnel", Blend::Normal, 1.0);
        let params = &mut tunnel.clips[0].as_mut().unwrap().params;
        (params[2].value, params[4].value) = (1.0, sides);
        show(vec![tunnel])
    };
    assert!(light(&tunnel(1.0)) > light(&tunnel(0.0)) * 11 / 10);
    let node = |sides: f32| {
        let mut patch = Patch::starter();
        patch.nodes.retain(|node| node.kind == OUTPUT);
        let tunnel = patch.add("Tunnel", [0.0, 0.0]);
        patch.connect(tunnel, patch.nodes[0].id, 0);
        let ports = &mut patch.nodes.iter_mut().find(|node| node.id == tunnel).unwrap().ports;
        (ports[2].param.value, ports[4].param.value) = (1.0, sides);
        show(vec![patched(&patch)])
    };
    assert!(light(&node(1.0)) > light(&node(0.0)) * 11 / 10);
}

/// A ninth generator parameter (`u.q[1].x`) reaches its shader alone and as a patch node: Tunnel
/// lines' Spin turns unbroken lines with the beat, and Off leaves them where they were.
#[test]
fn a_ninth_generator_parameter_reaches_the_shader_alone_and_in_a_patch() {
    let mut e = engine();
    let mut moved = |show: &Show| {
        let mut at = |beat: f32| {
            e.render(show, 0.0, &Signals { beat, ..Signals::default() });
            e.read_preview()
        };
        at(0.0) != at(0.25)
    };
    // Length 1 (unbroken), Kick 0, Step 0, then Spin
    let values = |spin: f32| [(1, 1.0), (6, 0.0), (7, 0.0), (8, spin)];
    let lines = |spin: f32| {
        let mut lines = layer("Tunnel lines", Blend::Normal, 1.0);
        let params = &mut lines.clips[0].as_mut().unwrap().params;
        for (index, value) in values(spin) {
            params[index].value = value;
        }
        show(vec![lines])
    };
    assert!(moved(&lines(1.0)));
    assert!(!moved(&lines(0.5)));
    // the engine adds the turn up: a tap (the beat starting over) carries on with the last step,
    // the same picture as a beat that went on
    let last = |beats: [f32; 3]| {
        let mut e = engine();
        beats.map(|beat| {
            e.render(&lines(1.0), 0.0, &Signals { beat, ..Signals::default() });
            e.read_preview()
        })[2]
            .clone()
    };
    assert!(last([10.0, 10.25, 0.0]) == last([0.0, 0.25, 0.5]));
    let node = |spin: f32| {
        let mut patch = Patch::starter();
        patch.nodes.retain(|node| node.kind == OUTPUT);
        let lines = patch.add("Tunnel lines", [0.0, 0.0]);
        patch.connect(lines, patch.nodes[0].id, 0);
        let ports = &mut patch.nodes.iter_mut().find(|node| node.id == lines).unwrap().ports;
        for (index, value) in values(spin) {
            ports[index].param.value = value;
        }
        show(vec![patched(&patch)])
    };
    assert!(moved(&node(1.0)));
    assert!(!moved(&node(0.5)));
}

/// A clip's own colours replace the palette its colour sliders choose from, and an effect's its own.
#[test]
fn own_colours_replace_the_built_in_palette() {
    let mut e = engine();
    let mut solid = layer("Solid", Blend::Normal, 1.0);
    let clip = solid.clips[0].as_mut().unwrap();
    clip.params[1].value = 1.0; // Saturation: all colour
    clip.colours = vec![[0.5, 0.0, 0.0].into()];
    near(centre(&mut e, vec![solid.clone()]), 128);
    // Colourise reads white as its brightest own colour
    let mut white = layer("Solid", Blend::Normal, 1.0);
    let mut colourise = Effect::new("Colourise").unwrap();
    colourise.colours = vec![[0.0, 0.0, 0.0].into(), [0.25, 0.0, 0.0].into()];
    white.clips[0].as_mut().unwrap().effects.push(colourise);
    near(centre(&mut e, vec![white]), 64);
}

/// Depth trails: a body in range is outlined, the lines it leaves when it moves away stay a while and fade over Life,
/// and a Kinect that sees nothing draws nothing.
#[test]
fn depth_trails_leave_lines_behind_a_move() {
    // a body 1 m away on the left or the right quarter of an 8 × 4 depth picture
    let body = |left: bool| {
        let quarter: Vec<u16> = (0..32).map(|at| if if left { at % 8 < 2 } else { at % 8 >= 6 } { 1000 } else { 0 }).collect();
        engine::put_test_depth((8, 4), &quarter, Some("test kinect for trails"))
    };
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing for trails"));
    // lit pixels in the left half and in all of the picture after running from `from` to `to` seconds on `e`
    let lit = |e: &mut engine::Engine, device: &str, (from, to): (f32, f32), name: &str| {
        let mut clip = Clip::new("Depth trails");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        // Mirror off
        clip.params[8] = Param::new(0.0);
        clip.device = Some(device.into());
        let trails = show(vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Trails", 1) }]);
        for frame in (from * 30.0) as usize..(to * 30.0) as usize {
            let seconds = frame as f32 / 30.0;
            e.render(&trails, seconds, &Signals { seconds, ..Signals::default() });
        }
        let pixels = e.read_preview();
        // with `FRAKTVLIZER_SHOT`, the pictures to look at
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("trails {name}.png")), &pixels);
        }
        let width = PREVIEW_SIZE.0 as usize;
        let lit = |pixel: &[u8]| pixel[0] > 60;
        let left = pixels.chunks(4).enumerate().filter(|(at, pixel)| at % width < width / 2 && lit(pixel)).count();
        (left, pixels.chunks(4).filter(|pixel| lit(pixel)).count())
    };
    body(true);
    let mut e = engine();
    let (standing, _) = lit(&mut e, "test kinect for trails", (0.0, 1.0), "standing");
    body(false);
    let (just_left, _) = lit(&mut e, "test kinect for trails", (1.0, 1.2), "just moved");
    let (long_gone, _) = lit(&mut e, "test kinect for trails", (1.2, 8.0), "long after");
    let (_, none) = lit(&mut engine(), "test kinect seeing nothing for trails", (0.0, 1.0), "seeing nothing");
    println!("trails in the left half:{standing} standing, {just_left} just after, {long_gone} long after; {none} seeing nothing");
    assert!(standing > 20, "an outline on the body: {standing}");
    assert!(just_left > 20, "lines left behind by the move: {just_left}");
    assert!(long_gone == 0 && none == 0, "faded {long_gone}, seeing nothing {none}");
}

/// Depth streaks: dots on a body that moves across the picture leave lines along its way, which fade over Trail; a
/// Kinect that sees nothing draws nothing.
#[test]
fn depth_streaks_draw_lines_along_a_move() {
    // a body 1 m away, 4 of a 32 × 16 depth picture's columns wide, its left edge at column `at`
    let body = |at: usize| {
        let block: Vec<u16> = (0..32 * 16).map(|i| if (at..at + 4).contains(&(i % 32)) { 1000 } else { 0 }).collect();
        engine::put_test_depth((32, 16), &block, Some("test kinect for streaks"))
    };
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing for streaks"));
    let streaks = |device: &str| {
        let mut clip = Clip::new("Depth streaks");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        // Mirror off
        clip.params[9] = Param::new(0.0);
        clip.device = Some(device.into());
        let layers = vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Streaks", 1) }];
        Show { width: 1280, height: 720, ..show(layers) }
    };
    // 720p: at `engine()`'s 64 × 36 the lines blur into a wash
    let engine = || {
        let (device, queue) = gpu();
        Engine::new(device, queue, 1280, 720)
    };
    // lit pixels in the middle fifth across, which the body crosses, as drawn last on `e`
    let middle = |e: &mut engine::Engine, name: &str| {
        let pixels = e.read_preview();
        // with `FRAKTVLIZER_SHOT`, the pictures to look at
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("streaks {name}.png")), &pixels);
        }
        let width = PREVIEW_SIZE.0 as usize;
        pixels.chunks(4).enumerate().filter(|(at, pixel)| (at % width) * 5 / width == 2 && pixel[0] > 60).count()
    };
    let mut e = engine();
    let shown = streaks("test kinect for streaks");
    let mut frame = 0;
    let mut run = |e: &mut engine::Engine, frames: usize| {
        for _ in 0..frames {
            let seconds = frame as f32 / 30.0;
            e.render(&shown, seconds, &Signals { seconds, ..Signals::default() });
            frame += 1;
        }
    };
    body(2);
    run(&mut e, 30);
    let before = middle(&mut e, "before");
    // one column every second frame, as a quick step across (about 1.5 screen heights a second)
    for at in 3..=26 {
        body(at);
        run(&mut e, 2);
    }
    let crossed = middle(&mut e, "just crossed");
    run(&mut e, 300);
    let faded = middle(&mut e, "long after");
    let mut empty = engine();
    let nothing = streaks("test kinect seeing nothing for streaks");
    for frame in 0..30 {
        let seconds = frame as f32 / 30.0;
        empty.render(&nothing, seconds, &Signals { seconds, ..Signals::default() });
    }
    let none = middle(&mut empty, "seeing nothing");
    println!("streaks in the middle: {before} before, {crossed} just crossed, {faded} long after; {none} seeing nothing");
    assert!(before == 0 && crossed > 50, "lines along the move: {before} before, {crossed} after");
    assert!(faded == 0 && none == 0, "faded {faded}, seeing nothing {none}");
}

/// Depth streaks' Kick: with the beat running, a body standing still throws its dots out on every beat and they draw
/// lines off it, where at Kick 0 only the dots on it show (user, 2026-12-05: the kick barely showed).
#[test]
fn depth_streaks_kick_throws_lines_off_a_still_body() {
    let block: Vec<u16> = (0..32 * 16).map(|i| if (12..20).contains(&(i % 32)) { 1000 } else { 0 }).collect();
    engine::put_test_depth((32, 16), &block, Some("test kinect for streaks kick"));
    let lit = |kick: f32| {
        let mut clip = Clip::new("Depth streaks");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        clip.params[6] = Param::new(kick);
        // Mirror off
        clip.params[9] = Param::new(0.0);
        clip.device = Some("test kinect for streaks kick".into());
        let layers = vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Streaks", 1) }];
        let shown = Show { width: 1280, height: 720, ..show(layers) };
        let (device, queue) = gpu();
        let mut e = Engine::new(device, queue, 1280, 720);
        // 2 beats a second; read just after the fourth beat
        for frame in 0..62 {
            let seconds = frame as f32 / 30.0;
            e.render(&shown, seconds, &Signals { seconds, beat: seconds * 2.0, ..Signals::default() });
        }
        let pixels = e.read_preview();
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("streaks kick {kick}.png")), &pixels);
        }
        pixels.chunks(4).filter(|pixel| pixel[0] > 60).count()
    };
    let (still, kicked) = (lit(0.0), lit(1.0));
    println!("streaks kick: {still} lit at Kick 0, {kicked} at Kick 1");
    assert!(kicked as f32 > still as f32 * 1.5, "lines off the body on the beat: {still} then {kicked}");
}

/// Depth chrome: a body in range is drawn as metal, light and dark reflections across it (not one flat grey), the
/// background black; a Kinect that sees nothing draws nothing.
#[test]
fn depth_chrome_shades_a_body_as_metal() {
    // a round body 1 m away in the middle of a 32 × 16 depth picture, its middle a little nearer
    let round: Vec<u16> = (0..32 * 16)
        .map(|i| {
            let (x, y) = ((i % 32) as f32 - 15.5, ((i / 32) as f32 - 7.5) * 2.0);
            let r = (x * x + y * y).sqrt();
            if r < 10.0 { 1000 - (100.0 * (1.0 - r / 10.0)) as u16 } else { 0 }
        })
        .collect();
    engine::put_test_depth((32, 16), &round, Some("test kinect for chrome"));
    engine::put_test_depth((2, 1), &[0, 0], Some("test kinect seeing nothing for chrome"));
    let pixels = |device: &str, name: &str| {
        let mut clip = Clip::new("Depth chrome");
        clip.params[0] = Param::new(0.5 / engine::DEPTH_RANGE_M);
        clip.params[1] = Param::new(1.5 / engine::DEPTH_RANGE_M);
        // Mirror off
        clip.params[8] = Param::new(0.0);
        clip.device = Some(device.into());
        let layers = vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Chrome", 1) }];
        let chrome = Show { width: 1280, height: 720, ..show(layers) };
        let (device, queue) = gpu();
        let mut e = Engine::new(device, queue, 1280, 720);
        for frame in 0..20 {
            let seconds = frame as f32 / 30.0;
            e.render(&chrome, seconds, &Signals { seconds, ..Signals::default() });
        }
        let pixels = e.read_preview();
        // with `FRAKTVLIZER_SHOT`, the pictures to look at
        if let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") {
            save_shot(std::path::Path::new(&dir).join(format!("chrome {name}.png")), &pixels);
        }
        pixels
    };
    let body = pixels("test kinect for chrome", "body");
    let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
    let at = |x: usize, y: usize| body[(y * width + x) * 4] as u32;
    let corner = at(2, 2);
    // the body's grey along a row through its middle: a mirror shows bright and dark, a flat shade would not
    let row: Vec<u32> = (width * 3 / 10..width * 7 / 10).map(|x| at(x, height / 2)).collect();
    let (dark, bright) = (*row.iter().min().unwrap(), *row.iter().max().unwrap());
    let none = pixels("test kinect seeing nothing for chrome", "seeing nothing").chunks(4).filter(|p| p[0] > 10).count();
    println!("chrome: corner {corner}, across the body {dark} to {bright}; {none} lit seeing nothing");
    assert!(corner == 0, "black off the body: {corner}");
    assert!(bright > 150 && bright - dark > 60, "reflections across the body: {dark} to {bright}");
    assert_eq!(none, 0, "seeing nothing");
}
