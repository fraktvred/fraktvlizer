use super::*;

/// Every `*_AT` is where WGSL lays out `struct M`, and `spectrum(x)` reads `m.spec`.
#[test]
fn mesh_offsets_match_the_wgsl_struct() {
    let source = format!("{MESH_UNIFORM}\n{}\n@fragment fn fs() -> @location(0) vec4f {{ return vec4f(spectrum(0.5)); }}", spectrum_wgsl());
    let module = wgpu::naga::front::wgsl::parse_str(&source).unwrap();
    let (span, members) = module
        .types
        .iter()
        .find_map(|(_, ty)| match &ty.inner {
            wgpu::naga::TypeInner::Struct { members, span } if ty.name.as_deref() == Some("M") => Some((*span, members.clone())),
            _ => None,
        })
        .expect("no struct M");
    let offset = |name: &str| members.iter().find(|member| member.name.as_deref() == Some(name)).expect(name).offset as usize;
    assert_eq!(offset("clip"), 4 * CLIP_AT);
    assert_eq!(offset("model"), 4 * MODEL_AT);
    assert_eq!(offset("frame"), 4 * FRAME_AT);
    assert_eq!(offset("look"), 4 * LOOK_AT);
    assert_eq!(offset("surface"), 4 * SURFACE_AT);
    assert_eq!(offset("light"), 4 * LIGHT_AT);
    assert_eq!(offset("more"), 4 * MORE_AT);
    assert_eq!(offset("rows"), 4 * ROWS_AT);
    assert_eq!(offset("nodes"), 4 * NODES_AT);
    assert_eq!(offset("spec"), 4 * SPEC_AT);
    assert_eq!(span as usize, 4 * MESH_FLOATS);
}

/// The op, surface and light lists and the shaders agree: ids unique per list, each named after a
/// preset of its kind, every op has its branch in `run`, and no shader tests a bare number.
#[test]
fn every_op_surface_and_light_is_named_once() {
    let shaders = [MESH_CHAIN, MESH_SHADER, WIRE_SHADER, DOTS_SHADER, SAMPLES_SHADER, BEADS_SHADER, VOXELS_SHADER].concat();
    for (list, kinds) in [
        (OPS, &[PresetKind::Animate, PresetKind::Deform, PresetKind::Clone][..]),
        (SURFACES, &[PresetKind::Surface]),
        (LIGHTS, &[PresetKind::Light]),
    ] {
        for (at, (id, name, number)) in list.iter().enumerate() {
            assert!(list[..at].iter().all(|(_, _, other)| other != number), "{id} shares its number");
            assert!(preset(name).is_some_and(|def| kinds.contains(&def.kind)), "{name} is no preset of its kind");
            if kinds[0] == PresetKind::Animate {
                assert!(MESH_CHAIN.contains(&format!("op == OP_{id} ")), "{id} has no branch in run");
            }
        }
    }
    for test in ["op == ", "a.x + 0.5) == ", "surface_is(", "light_is("] {
        for (at, _) in shaders.match_indices(test) {
            let next = shaders[at + test.len()..].chars().next().unwrap();
            assert!(!next.is_ascii_digit(), "a bare number after {test}");
        }
    }
}

/// `BY_FACE` is exactly the presets whose branch in `run` reads the face's centre: the faces of any
/// other draw from shared corners, which keep one centre for every triangle round them.
#[test]
fn the_rows_moving_faces_whole_are_named() {
    let body = &MESH_CHAIN[MESH_CHAIN.find("fn run(").unwrap()..];
    let body = &body[..body.find("\n}").unwrap()];
    let branches: Vec<&str> = body.split("op == OP_").skip(1).collect();
    for (id, name, _) in OPS {
        let branch = branches.iter().find(|branch| branch.starts_with(&format!("{id} "))).expect(id);
        assert_eq!(branch.contains("rest_centre"), BY_FACE.contains(name), "{name}");
    }
}

/// With `objects_at_half` a picture's mesh draws at half size each way; a layer's never does.
#[test]
fn pictures_draw_their_mesh_at_half_size() {
    let crate::Gpu { device, queue, .. } = crate::Gpu::open();
    let mut engine = Engine::new(device, queue, 320, 180);
    let cube = Object::shape("Cube");
    engine.set_objects(std::slice::from_ref(&cube));
    let drawn = |engine: &mut Engine, layer: Option<usize>| {
        engine.drawing_for = layer;
        let queued = (0..400).any(|_| {
            engine.object_step(cube.id, 0, &Signals::default()) || {
                std::thread::sleep(std::time::Duration::from_millis(5));
                false
            }
        });
        assert!(queued, "the mesh pipeline never got ready");
        let size = engine.three.draws.last().unwrap().drawn;
        engine.three.truncate(0);
        engine.steps.clear();
        size
    };
    assert_eq!(drawn(&mut engine, None), (320, 180));
    engine.objects_at_half = true;
    assert_eq!(drawn(&mut engine, None), (160, 90));
    assert_eq!(drawn(&mut engine, Some(0)), (320, 180), "a layer's mesh is the output's, never halved");
}

/// Engines on one pipeline store draw a model from one mesh, built and uploaded once (a scanned OBJ held
/// 1 GB in each engine); one with its own store builds its own, and the store lets go of a mesh no engine keeps.
#[test]
fn engines_on_one_store_share_a_model_s_mesh() {
    let crate::Gpu { device, queue, .. } = crate::Gpu::open();
    let store = crate::Pipelines::new(&device);
    let mut output = Engine::with_pipelines(device.clone(), queue.clone(), 320, 180, store.clone());
    let mut pictures = Engine::with_pipelines(device.clone(), queue.clone(), 128, 72, store);
    let mut apart = Engine::new(device, queue, 128, 72);
    let model = Object { body: Body::Model(crate::BUNDLED[0].name.into()), ..Object::shape("Cube") };
    let mesh = |engine: &mut Engine| {
        engine.set_objects(std::slice::from_ref(&model));
        let queued = (0..2000).any(|_| {
            let queued = engine.object_step(model.id, 0, &Signals::default());
            engine.three.truncate(0);
            engine.steps.clear();
            queued || {
                std::thread::sleep(std::time::Duration::from_millis(5));
                false
            }
        });
        assert!(queued, "the model never drew");
        let key = engine.three.shown[&model.id].clone();
        engine.three.meshes[&key].clone().expect("a mesh")
    };
    let first = mesh(&mut output);
    assert!(std::sync::Arc::ptr_eq(&first, &mesh(&mut pictures)), "the second engine built its own");
    assert!(!std::sync::Arc::ptr_eq(&first, &mesh(&mut apart)), "an engine with a store of its own shares nothing");
    let key = output.three.shown[&model.id].clone();
    let kept = std::sync::Arc::downgrade(&first);
    drop(first);
    output.three.meshes.clear();
    pictures.three.meshes.clear();
    assert!(kept.upgrade().is_none(), "the store kept a mesh no engine keeps");
    assert!(!output.pipelines.store.meshes.building(&key));
}

/// A 3D Jam pick that only moves values glides: one mesh pass a frame. One that swaps the Surface
/// mixes two pictures, the old object's and the new one's, and ends with one.
#[test]
fn a_glide_draws_one_mesh_pass_and_a_surface_swap_two() {
    use crate::{Clip, Fade, Layer, Show, Transition, TransitionKind};
    let crate::Gpu { device, queue, .. } = crate::Gpu::open();
    let mut engine = Engine::new(device, queue, 320, 180);
    let mut before = Object::shape("Cube");
    before.children = ["Twist", "Chrome"].iter().filter_map(|name| Child::new(name)).collect();
    let mut glide = before.clone();
    glide.children[0].params[0].value = 0.9;
    let mut swap = before.clone();
    swap.children[1] = Child::new("Hologram").unwrap();
    let transition = Transition { kind: TransitionKind::Fade, length: 4.0, beats: true };
    // the mesh passes a frame at `beat` of a transition begun at beat 0, once the meshes are made
    let mut passes = |after: &Object, beat: f32| {
        let clip = Clip::of_object(after);
        let fade = Fade::of_object(None, &clip, None, transition, (&before, after), &Signals::default());
        let signals = Signals { beat, ..Signals::default() };
        // the app drops a finished fade each frame (`clips::finish_fades` in the UI)
        let fade = Some(fade).filter(|fade| fade.progress(&signals) < 1.0);
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), fade, ..Layer::new("3D", 1) };
        let show = Show { width: 320, height: 180, objects: vec![after.clone()], layers: vec![layer], ..Show::new() };
        for _ in 0..400 {
            engine.plan(&show, 1.0, &signals);
            let queued = engine.three.queued();
            engine.three.truncate(0);
            if queued > 0 {
                return queued;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        0
    };
    assert_eq!(passes(&glide, 2.0), 1, "a glide is one picture");
    assert_eq!(passes(&swap, 2.0), 2, "a Surface swap mixes two");
    assert_eq!(passes(&swap, 5.0), 1, "and ends with one");
}

/// Pictures stay while the count wobbles (a transition) and go once fewer were needed for
/// `RELEASE_AFTER`; all go after that long with no 3D clip.
#[test]
fn pictures_go_only_after_a_while_of_needing_fewer() {
    let mut kept = Kept::default();
    let mut at = 0.0;
    let mut frame = |kept: &mut Kept, needed: usize| {
        at += 1.0 / 60.0;
        kept.keep(at, needed)
    };
    assert_eq!(frame(&mut kept, 2), 2);
    for tick in 0..60 * 30 {
        assert_eq!(frame(&mut kept, 1 + tick % 2), 2, "a wobbling count keeps both");
    }
    let kept_while: Vec<usize> = (0..60 * 12).map(|_| frame(&mut kept, 1)).collect();
    assert_eq!(kept_while[60 * 9], 2, "not yet");
    assert_eq!(*kept_while.last().unwrap(), 1, "one needed for longer than RELEASE_AFTER");
    assert_eq!(frame(&mut kept, 3), 3, "more needed: at once");
    let last = (0..60 * 11).map(|_| frame(&mut kept, 0)).last();
    assert_eq!(last, Some(0), "no 3D clip for a while: none kept");
}

/// The placement's middle puts the object at the origin at Size's scale, and the camera maps the
/// origin to the middle of the picture, depth between 0 and 1.
#[test]
fn the_middle_placement_is_the_middle_of_the_picture() {
    let object = Object::shape("Cube");
    let model = placement(&object, &Signals::default(), 16.0 / 9.0);
    assert_eq!((model[12], model[13], model[14]), (0.0, 0.0, 0.0));
    assert!((model[0] - 0.6).abs() < 1e-6);
    let clip = camera(16.0 / 9.0);
    // the origin: x and y 0, w the distance
    let point = |p: [f32; 4]| -> [f32; 4] { std::array::from_fn(|row| (0..4).map(|k| clip[k * 4 + row] * p[k]).sum()) };
    let o = point([0.0, 0.0, 0.0, 1.0]);
    assert!(o[0].abs() < 1e-6 && o[1].abs() < 1e-6 && (o[3] - DISTANCE).abs() < 1e-5);
    assert!((0.0..1.0).contains(&(o[2] / o[3])));
    // the top of what it sees at the origin's depth is the picture's top
    let top = point([0.0, DISTANCE * (FIELD * 0.5).tan(), 0.0, 1.0]);
    assert!((top[1] / top[3] - 1.0).abs() < 1e-4);
}

/// Rows past `MOST_ROWS` and a cloner whose copies would pass `MOST_COPIES` are said to be left
/// out; a row switched off takes no place.
#[test]
fn the_rows_left_out_are_named() {
    let mut object = Object::shape("Cube");
    let mut ring = Child::new("Ring").unwrap();
    ring.params[0].value = 1.0;
    object.children = vec![ring.clone(), ring.clone(), ring.clone()];
    assert!(not_drawn(&object).is_empty(), "16 × 16 × 16 is 4096 copies");
    let fourth = Child::new("Ring").unwrap();
    object.children.push(fourth.clone());
    assert_eq!(not_drawn(&object), [fourth.id]);
    // a Grid of 16 a side 4 deep is 1024 copies: a Ring of 16 more is too many, a Trail of 2 is not
    let mut grid = Child::new("Grid").unwrap();
    (grid.params[0].value, grid.params[2].value) = (1.0, 1.0);
    let trail = Child::new("Trail").unwrap();
    object.children = vec![grid, ring.clone(), trail.clone()];
    object.children[2].params[0].value = 0.0;
    assert_eq!(not_drawn(&object), [ring.id]);
    let mut off = Child::new("Spin").unwrap();
    off.enabled = false;
    object.children = vec![off];
    object.children.extend((0..MOST_ROWS + 1).map(|_| Child::new("Spin").unwrap()));
    assert_eq!(not_drawn(&object), [object.children.last().unwrap().id]);
}

/// Not a check: every Animate and Deform preset under a Ring (Offset 0.5) and a Trail of 16, each
/// Clone at full Count under a Spin, and the other ways of drawing under a Trail, at three beats, each
/// written raw (`PREVIEW_SIZE` RGBA) into the folder FRAKTVLIZER_SHOT names. For a change to the mesh
/// shaders that must keep the pictures: run it before and after and `cmp` the two folders.
#[test]
#[ignore]
fn dump_the_3d_looks() {
    use crate::{Clip, Layer, Show};
    let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") else { return };
    let crate::Gpu { device, queue, .. } = crate::Gpu::open();
    let child = |name: &str, values: &[(&str, f32)]| {
        let mut child = Child::new(name).unwrap();
        let def = crate::preset(name).unwrap();
        for &(param, value) in values {
            let at = def.params.iter().position(|(named, _)| *named == param).unwrap();
            child.params[at].value = value;
        }
        child
    };
    let mut looks: Vec<(String, Vec<Child>)> = Vec::new();
    for def in crate::presets().filter(|def| matches!(def.kind, PresetKind::Animate | PresetKind::Deform)) {
        let ring = child("Ring", &[("Offset", 0.5)]);
        looks.push((def.name.into(), vec![child(def.name, &[]), ring, child("Trail", &[("Count", 1.0)])]));
    }
    for def in crate::presets().filter(|def| def.kind == PresetKind::Clone) {
        looks.push((def.name.into(), vec![child("Spin", &[]), child(def.name, &[("Count", 1.0)])]));
    }
    for surface in ["Wireframe", "Particles", "Beads", "Voxels", "Points", "Toon", "X-ray"] {
        looks.push((surface.into(), vec![child("Spin", &[]), child("Wobble", &[]), child("Trail", &[]), child(surface, &[])]));
    }
    for (name, children) in looks {
        let mut object = Object::shape("Torus");
        object.children = children;
        let layer = Layer { clips: vec![Some(Clip::of_object(&object))], playing: Some(0), ..Layer::new("3D", 1) };
        let (width, height) = crate::PREVIEW_SIZE;
        let show = Show { width, height, layers: vec![layer], objects: vec![object], ..Show::new() };
        let mut engine = Engine::new(device.clone(), queue.clone(), width, height);
        for beat in [0.37, 1.9, 5.3] {
            let signals = Signals { beat, ..Signals::default() };
            engine.render(&show, beat / 2.0, &signals);
            engine.render(&show, beat / 2.0, &signals);
            let path = std::path::Path::new(&dir).join(format!("{name}-{beat}.rgba"));
            std::fs::write(path, engine.read_preview()).unwrap();
        }
    }
}
