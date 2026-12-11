//! Queueing a 3D clip's mesh pass (`object_step`) and encoding the queued ones (`encode_objects`).

use super::*;

impl Engine {
    /// The 3D sources clips may play, as the show holds them now. `render` sets them from its show;
    /// set them before `render_pictures` or a measure, which see only clips. A caller may hand in
    /// changed copies (a variant that is not in the show).
    /// Whether object `id` was last drawn with its older mesh while the one its body asks for still
    /// builds (new words, a new Bevel): a still picture of it must be drawn again.
    pub fn mesh_stale(&self, id: u32) -> bool {
        // by what its last draw asked for, not its body now: a modulated Shape's step moves with the clock
        self.three.shown.get(&id).is_some_and(|shown| self.three.asked.get(&id).is_some_and(|asked| asked != shown))
    }

    /// The triangles object `id` drew last (its mesh's times its copies), once it has drawn.
    pub fn triangles(&self, id: u32) -> Option<u32> {
        self.three.triangles.get(&id).copied()
    }

    pub fn set_objects(&mut self, objects: &[Object]) {
        if self.three.objects != objects {
            self.three.objects = objects.to_vec();
        }
    }

    /// Object `id`'s Post children that are on, as the effects they are, each with its child's id
    /// (`clip_steps` runs them after the mesh, before the clip's own effects).
    pub(crate) fn post_effects(&self, id: u32) -> Vec<(u32, crate::Effect)> {
        let Some(object) = self.three.object(id) else { return Vec::new() };
        let effect = |child: &Child| crate::Effect {
            kind: child.kind.clone(),
            params: child.params.clone(),
            enabled: true,
            colours: Vec::new(),
            device: None,
        };
        (object.children.iter())
            .filter(|child| child.enabled && kind_of(child) == Some(PresetKind::Post))
            .map(|child| (child.id, effect(child)))
            .collect()
    }

    /// Queue the mesh pass of the 3D clip playing object `id` and add its source step, or false
    /// (nothing added) when it cannot be drawn this frame: no such object, its mesh not made, its
    /// pipeline still building, or too many 3D clips this submission.
    pub(crate) fn object_step(&mut self, id: u32, layer: usize, signals: &Signals) -> bool {
        let Some((step, values)) = self.queue_object(id, layer, signals) else { return false };
        self.step(step, values);
        true
    }

    /// Queue the mesh pass of object `id` drawn for `layer` and give the step that samples it (`object_step`; a
    /// patch's 3D object node draws it into its media layer, `patch_media_steps`), or None as `object_step` says.
    pub(crate) fn queue_object(&mut self, id: u32, layer: usize, signals: &Signals) -> Option<(Step, Values)> {
        // a copy: the rows sum Spin's turn into the engine while it is read
        let object = self.three.object(id).cloned()?;
        let surface = object.children.iter().filter(|child| child.enabled).find(|child| kind_of(child) == Some(PresetKind::Surface));
        // a surface's value past its first four, as the engine reads it this frame
        let later = |index: usize| surface.and_then(|child| Some(preset(&child.kind)?.value(&child.params, index, signals)));
        let mut drawn = Drawn::of(surface.map(|child| child.kind.as_str()));
        // Points at a Density draws dots sampled over the surface, at 0 its corners
        let density = later(2).filter(|_| drawn == Drawn::Corners).unwrap_or(0.0);
        if density > 0.0 {
            drawn = Drawn::Dots;
        }
        // Beads draws the solid too
        let solid = drawn != Drawn::Beads || self.pipelines.want(Key::Mesh, || None) == Some(true);
        if !solid || self.pipelines.want(drawn.key(), || None) != Some(true) || self.three.draws.len() >= MOST_DRAWS {
            return None;
        }
        let body = as_drawn(&object.body, signals);
        let mut key = mesh_key(&body, object.subdivision, object.device.as_deref());
        // the depth camera's cloud of only the people is a mesh of its own, beside the whole one another object may draw
        let people = matches!(body, Body::DepthCamera) && object.people.at(signals) >= 0.5;
        if people {
            key += ":people";
        }
        if self.three.asked.len() > 256 {
            self.three.asked.clear();
        }
        self.three.asked.insert(id, key.clone());
        // the depth camera's cloud is coloured only while its Colours (the object's Texture) is above 0
        let colours = object.texture.at(signals) > 0.0;
        if !self.ready_mesh(&key, &body, object.subdivision, ((colours, people), object.device.as_deref())) {
            // the last good mesh plays while the next builds (new words, a new Bevel); a file that failed draws nothing
            let building = matches!(self.three.loading.get(&key), Some(Loading::Reading(_)));
            key = self.three.shown.get(&id).filter(|last| building && self.three.meshes.get(*last).is_some_and(Option::is_some))?.clone();
        }
        self.three.shown.insert(id, key.clone());
        if let Some(Some(uploaded)) = self.three.meshes.get_mut(&key) {
            use wgpu::util::DeviceExt;
            let device = &self.device;
            let upload = |floats: Vec<f32>, label| {
                let bytes: Vec<u8> = floats.iter().flat_map(|f| f.to_ne_bytes()).collect();
                let usage = wgpu::BufferUsages::VERTEX;
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: &bytes, usage })
            };
            if matches!(drawn, Drawn::Dots | Drawn::Beads | Drawn::Voxels) && uploaded.dots.is_none() {
                uploaded.dots = Some(upload(uploaded.mesh.dot_floats(), "mesh dots"));
            }
            if drawn == Drawn::Corners && uploaded.corners.is_none() {
                let floats = uploaded.mesh.corner_floats();
                let count = (floats.len() / DOT_FLOATS) as u32;
                uploaded.corners = Some((upload(floats, "mesh corners"), count));
            }
        }
        let aspect = self.size.0 as f32 / self.size.1 as f32;
        let mut values = [0.0; MESH_FLOATS];
        values[CLIP_AT..CLIP_AT + 16].copy_from_slice(&camera(aspect));
        values[MODEL_AT..MODEL_AT + 16].copy_from_slice(&placement(&object, signals, aspect));
        let (rows, copies) = self.rows(&object, layer, signals, &mut values[ROWS_AT..]);
        if self.three.triangles.len() > 256 {
            self.three.triangles.clear();
        }
        let faces = self.three.meshes[&key].as_ref().map_or(0, |uploaded| uploaded.triangles.1 / 3);
        self.three.triangles.insert(id, faces * copies.max(1));
        // Texture (`m.frame.w`): only a mesh with colours of its own has one to show
        let painted = self.three.meshes[&key].as_ref().is_some_and(|uploaded| uploaded.painted);
        let texture = if painted { object.texture.at(signals).clamp(0.0, 1.0) } else { 0.0 };
        values[FRAME_AT..FRAME_AT + 4].copy_from_slice(&[signals.seconds, signals.beat, rows as f32, texture]);
        values[SPEC_AT..SPEC_AT + SPECTRUM_BINS].copy_from_slice(&signals.spectrum);
        let light = object.children.iter().filter(|child| child.enabled).find(|child| kind_of(child) == Some(PresetKind::Light));
        let surface_kind = id_of(SURFACES, surface.map(|child| child.kind.as_str()));
        let light_kind = id_of(LIGHTS, light.map(|child| child.kind.as_str()));
        let light_values = four(Some(light.map_or((preset("Studio"), &[][..]), |child| (preset(&child.kind), &child.params[..]))), signals);
        // the light's level or phase, worked out here (`MESH_UNIFORM`)
        let light_made = match (light, light_kind) {
            (Some(child), STROBE) => {
                if self.three.strobes.len() > 256 {
                    self.three.strobes.clear();
                }
                self.three.strobes.entry((layer, child.id)).or_default().level(light_values[X], light_values[Y], signals)
            }
            (Some(_), BEAM | DUO) => (signals.beat / crate::presets::every_beats(light_values[X])).rem_euclid(1.0),
            _ => 0.0,
        };
        let mut surface_values = four(surface.map(|child| (preset(&child.kind), &child.params[..])), signals);
        // what the surface's values make on the CPU (`MESH_UNIFORM`), so a step table is read in one place
        let mut made = 0.0;
        let mut more = [0.0; 4];
        let mut instances = copies;
        if surface_kind == TOON {
            made = crate::presets::BANDS.index(surface_values[X]) as f32 + 2.0;
            more[X] = surface_values[W];
            surface_values[W] = copies as f32;
            // its outline: every copy again, pushed out (none at Outline 0)
            if surface_values[Y] > 0.0 {
                instances *= 2;
            }
        } else if surface_kind == HOLOGRAM {
            // a whole number of lines over the object's height, so a cycle's move wraps seamlessly
            made = (8.0 + surface_values[X] * 72.0).round();
            more[X] = surface_values[W];
            surface_values[W] = (signals.beat / crate::presets::every_beats(surface_values[Y])).rem_euclid(1.0);
        } else if surface_kind == BEADS {
            made = bead_radius(surface_values[Y]);
            surface_values[Y] = later(5).unwrap_or(1.0).clamp(0.0, 1.0);
        } else if surface_kind == POINTS {
            // Points has no Glow: its Density is the count of dots, below
            surface_values[Z] = 0.0;
        } else if surface_kind == VOXELS {
            made = voxel_size(surface_values[X]);
            if let Some(beats) = crate::presets::build_beats(surface_values[W]) {
                more = [(signals.beat / beats).rem_euclid(1.0), 1.0, 0.0, 0.0];
            }
        } else if surface_kind == WIREFRAME || surface_kind == PARTICLES || surface_kind == DISSOLVE {
            more[X] = later(4).unwrap_or(0.0);
        }
        if surface_kind == WIREFRAME {
            // its dashes' phase of the beat over Every, so they run on without a jump
            surface_values[W] = (signals.beat / crate::presets::every_beats(surface_values[W])).rem_euclid(1.0);
        }
        values[LOOK_AT..LOOK_AT + 4].copy_from_slice(&[surface_kind, light_kind, light_made, made]);
        values[SURFACE_AT..SURFACE_AT + 4].copy_from_slice(&surface_values);
        // no Light child: Studio at its defaults
        values[LIGHT_AT..LIGHT_AT + 4].copy_from_slice(&light_values);
        // how far the mesh's shards fly (Explode, Burst, Swarm), by how fine it is: every surface's
        more[W] = self.three.meshes[&key].as_ref().map_or(1.0, |uploaded| uploaded.shards);
        values[MORE_AT..MORE_AT + 4].copy_from_slice(&more);
        // each node slot's place: a shape's is as it is; a model's at its Clip child's time, else at rest
        let matrices = match self.three.meshes[&key].as_ref().and_then(|uploaded| uploaded.model.as_ref()) {
            Some(model) => {
                let clip = object.children.iter().find(|child| child.enabled && child.kind == "Clip");
                let (which, through) = clip.map_or((None, 0.0), |child| {
                    let def = preset("Clip").expect("a built-in preset");
                    let value = |index: usize| def.value(&child.params, index, signals);
                    // stretched so one pass fills Loop, counted from the bar: it lands the same after a restart
                    let through = (signals.beat / crate::presets::every_beats(value(0)) + value(1)).rem_euclid(1.0);
                    (Some(crate::presets::WHICH.index(value(2))), through)
                });
                model.matrices(which, through)
            }
            // a Generative source's parts turned on their slow paths, as far as Drift says (no new build)
            None if let Body::Generative { drift, .. } = &object.body => self.three.meshes[&key]
                .as_ref()
                .map_or_else(|| vec![crate::model::IDENTITY], |uploaded| mesh::drifted(&uploaded.mesh, drift.at(signals), signals.seconds)),
            // text and an SVG are built a thickness of 1: Depth scales it here, with no new build
            None => {
                let mut matrix = crate::model::IDENTITY;
                if let Body::Text { depth, .. } | Body::Svg { depth, .. } = &object.body {
                    matrix[10] = depth.at(signals).clamp(0.0, 1.0);
                }
                vec![matrix]
            }
        };
        for (slot, matrix) in matrices.iter().take(MOST_NODES).enumerate() {
            values[NODES_AT + slot * 16..NODES_AT + slot * 16 + 16].copy_from_slice(matrix);
        }
        let index = self.three.draws.len();
        // Particles' Count: 500 to all of the mesh's dots
        let count = surface.and_then(|child| Some(preset(&child.kind)?.value(&child.params, 0, signals))).unwrap_or(0.0);
        let dots = match drawn {
            Drawn::Corners => {
                self.three.meshes[&key].as_ref().and_then(|uploaded| uploaded.corners.as_ref()).map_or(0, |corners| corners.1)
            }
            // as many as cover the surface (about 12 square units on a sphere) at their spacing; Voxels' smallest
            // cells would want more than the mesh carries, so a few may stay empty there
            Drawn::Beads => {
                let apart = bead_spacing(later(4).unwrap_or(0.15));
                (7.0 / (apart * apart)).clamp(300.0, MOST_SPREAD as f32) as u32
            }
            Drawn::Voxels => (100.0 / (made * made)).clamp(2000.0, MOST_SAMPLES as f32) as u32,
            // Points' Density: 1000 dots to `MOST_SPREAD`, evenly over the surface
            Drawn::Dots if surface_kind == POINTS => (1000.0 * (MOST_SPREAD as f32 / 1000.0).powf(density)).min(MOST_SPREAD as f32) as u32,
            _ => (500.0 + count * (MOST_DOTS - 500) as f32) as u32,
        };
        // under cloners, beads and cubes are held to `MOST_PIECES` in all: each copy is smaller, so needs fewer
        let dots = if matches!(drawn, Drawn::Beads | Drawn::Voxels) { dots.min(MOST_PIECES / copies.max(1)).max(300) } else { dots };
        // a layer lowered over budget draws its mesh smaller too, in the top left of the picture: the
        // mesh pass is most of a 3D layer's cost. Wireframe's thin lines stay whole (they cost little and
        // came back blurred), and pictures draw for no layer
        let lowered = self.drawing_for.filter(|_| drawn != Drawn::Lines);
        let alone = if self.objects_at_half && self.drawing_for.is_none() { 0.5 } else { 1.0 };
        let scale = lowered.map_or(alone, |layer| self.lowering.scale(layer));
        let size = crate::draw::scaled(self.size, scale);
        let share = [size.0 as f32 / self.size.0 as f32, size.1 as f32 / self.size.1 as f32];
        // the smallest dot's quad, half its side in pixels, as `DOTS_SHADER` sizes it
        let smallest = match drawn {
            Drawn::Dots | Drawn::Corners if surface_kind == POINTS => {
                let x = surface_values[X];
                1.0 + x * 8.0 + x.powi(6) * 22.0
            }
            Drawn::Dots => (1.0 + surface_values[Y] * 10.0) * 0.5 * (1.0 + surface_values[Z] * 4.0),
            _ => 0.0,
        } / 1080.0
            * size.1 as f32
            / 2.0;
        let big = smallest >= BIG_DOT && self.pipelines.want(Key::BigDots, || None) == Some(true);
        self.three.draws.push(Draw {
            mesh: key,
            layer: self.drawing_for,
            drawn: size,
            values,
            copies: instances,
            surface: drawn,
            dots,
            big,
            solid: drawn != Drawn::Beads || values[SURFACE_AT + Y] > 0.0,
            shared: surface_kind != TOON && !reads_face_centres(&object),
        });
        Some((Step::Object(index), self.frame.drawn_share(share)))
    }

    /// Whether the mesh under `key` (of `body`) is there to draw: a shape is made at once; a file,
    /// text or SVG is built on the "model" thread, false meanwhile, and a failed one is tried
    /// again after `RETRY`. The depth camera's cloud is coloured with `colours` and holds only the
    /// people with `people`, from the Kinect `which` (None: the first).
    fn ready_mesh(&mut self, key: &str, body: &Body, subdivision: f32, (cloud_of, which): ((bool, bool), Option<&str>)) -> bool {
        let key = key.to_string();
        // the depth camera's cloud: the worker's newest, in place of the last, so the one before draws on meanwhile
        if let Body::DepthCamera = body {
            if let Some((serial, cloud)) = crate::depth::newest_cloud(&self.device, &self.queue, cloud_of, which)
                && self.three.cloud_serials.get(&key) != Some(&serial)
            {
                let uploaded = self.uploaded(cloud.as_ref().clone(), None);
                self.three.meshes.insert(key.clone(), uploaded);
                self.three.cloud_serials.insert(key.clone(), serial);
            }
            return self.three.meshes.get(&key).is_some_and(Option::is_some);
        }
        if !self.three.meshes.contains_key(&key) {
            // a shape is made here; a file is read on a thread, the clip waits (draws nothing) meanwhile
            let made: Option<(mesh::Mesh, Option<crate::model::Model>)> = match body {
                // a subdivided one is up to 16 times the triangles: built on the thread as a file is
                Body::Shape(name) if subdivision == 0.0 => mesh::shape(name, 0).map(|mesh| (mesh, None)),
                // a name no build knows (an Agent's typo) draws nothing at once, never tried again
                Body::Crazy { name, .. } if !crate::CRAZY.iter().any(|def| def.name == name) => None,
                Body::Generative { name, .. } if !crate::GENERATIVE.iter().any(|def| def.name == name) => None,
                body => match self.three.loading.remove(&key) {
                    None => {
                        // builds nobody asks for any more (a Shape stepped on, a word typed on) are let go. shortcut:
                        // other objects' builds in flight go too and start again next frame; keep the wanted ones if that shows
                        if self.three.loading.len() >= 32 {
                            self.three.loading.retain(|_, loading| matches!(loading, Loading::Failed(_)));
                        }
                        let (send, receive) = std::sync::mpsc::channel();
                        let body = body.clone();
                        let started = std::thread::Builder::new().name("model".into()).spawn(move || {
                            let _ = send.send(build(&body, subdivision).map(|(mesh, model)| (mesh.flattened(), model)));
                        });
                        let loading = if started.is_ok() { Loading::Reading(receive) } else { Loading::Failed(std::time::Instant::now()) };
                        self.three.loading.insert(key, loading);
                        return false;
                    }
                    Some(Loading::Failed(when)) => {
                        // a file still gone waits on without a read or a note: one a show pointed at in
                        // Downloads was read and noted every 5 s on two threads all night (2026-11-22)
                        let gone = || body.path().is_some_and(|path| !std::path::Path::new(path).exists());
                        let when = if when.elapsed() >= RETRY && gone() { std::time::Instant::now() } else { when };
                        if when.elapsed() >= RETRY {
                            return false;
                        }
                        self.three.loading.insert(key, Loading::Failed(when));
                        return false;
                    }
                    Some(Loading::Reading(receive)) => match receive.try_recv() {
                        Ok(Ok(made)) => Some(made),
                        Ok(Err(error)) => {
                            crate::trail::note(format!("a 3D file would not load: {error}"));
                            self.three.loading.insert(key, Loading::Failed(std::time::Instant::now()));
                            return false;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            self.three.loading.insert(key, Loading::Reading(receive));
                            return false;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            self.three.loading.insert(key, Loading::Failed(std::time::Instant::now()));
                            return false;
                        }
                    },
                },
            };
            let made = made.and_then(|(mesh, model)| self.uploaded(mesh, model));
            // shortcut: past 24 meshes (a word typed, a Bevel dragged) those no object shows go; keep more if
            // shows with many 3D sources rebuild what they had
            if self.three.meshes.len() >= 24 {
                let shown: std::collections::HashSet<String> = self.three.shown.values().cloned().collect();
                self.three.meshes.retain(|kept, _| shown.contains(kept));
            }
            self.three.meshes.insert(key.clone(), made);
        }
        self.three.meshes.get(&key).is_some_and(Option::is_some)
    }

    /// A built mesh (and a model's node tree) on the GPU, or None (drawn as nothing) where a buffer of it is
    /// bigger than this GPU takes: `create_buffer_init` panics on that, which stopped the pictures thread.
    fn uploaded(&self, mut mesh: mesh::Mesh, model: Option<crate::model::Model>) -> Option<Uploaded> {
        use wgpu::util::DeviceExt;
        let upload = |bytes: Vec<u8>, label, usage| {
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: &bytes, usage })
        };
        let vertex = wgpu::BufferUsages::VERTEX;
        // flattened on the "model" thread where it was built (Strands: 30 ms and more), else here
        let bytes = mesh.take_bytes();
        let most = self.device.limits().max_buffer_size;
        let biggest = [&bytes.faces, &bytes.corners, &bytes.indices, &bytes.lines].map(|b| b.len() as u64).into_iter().max().unwrap_or(0);
        if biggest > most {
            let triangles = mesh.vertex_count() / 3;
            crate::trail::warn(format!(
                "a 3D mesh of {triangles} triangles needs a {biggest}-byte buffer, this GPU takes {most}: not drawn"
            ));
            return None;
        }
        // its images go to the GPU once, here; the mesh keeps no copy (22 MB at most, mip levels included)
        let images = std::mem::take(&mut mesh.images);
        let paint = (!images.is_empty()).then(|| paint_bind(&self.device, &self.queue, &self.three.paint_layout, &images));
        // a model measured at its fitted rest pose; a shape, text or a sculpture as it was built
        let rest = model.as_ref().map_or_else(|| vec![crate::model::IDENTITY], |model| model.matrices(None, 0.0));
        Some(Uploaded {
            paint,
            painted: mesh.painted(),
            shards: mesh.shard_reach(&rest),
            triangles: (upload(bytes.faces, "mesh", vertex), mesh.vertex_count()),
            shared: (upload(bytes.corners, "mesh corners", vertex), upload(bytes.indices, "mesh indices", wgpu::BufferUsages::INDEX)),
            lines: (upload(bytes.lines, "mesh lines", vertex), mesh.line_vertex_count()),
            dots: None,
            corners: None,
            mesh,
            model,
        })
    }

    /// Encode the queued mesh passes, each into its own resolved picture, before the passes that
    /// sample them. Their values go in one write.
    pub(crate) fn encode_objects(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let draws = &self.three.draws;
        // pictures (and, with none, the multisampled targets) no frame needed for a while go
        let keep = self.three.kept.keep(self.born.elapsed().as_secs_f32(), draws.len());
        if keep == 0 {
            self.three.targets = None;
        }
        if let Some(targets) = &mut self.three.targets {
            targets.resolved.truncate(keep);
        }
        if draws.is_empty() {
            return;
        }
        let size = self.size;
        let targets = self.three.targets.get_or_insert_with(|| {
            let make = |format, samples, label| {
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            Targets {
                size,
                colour: make(WORK_FORMAT, SAMPLES, "mesh colour"),
                depth: make(DEPTH_FORMAT, SAMPLES, "mesh depth"),
                resolved: Vec::new(),
            }
        });
        while targets.resolved.len() < draws.len() {
            let view = target(&self.device, targets.size, WORK_FORMAT, "mesh picture").1;
            let bind = blit_bind(&self.device, &self.blit_bind_layout, &view, &self.sampler);
            targets.resolved.push((view, bind));
        }
        // after the values of renders encoded before this one into the same submission
        let stride = self.three.stride as usize;
        let base = self.three.bytes.len() / stride;
        self.three.bytes.resize((base + draws.len()) * stride, 0);
        for (index, draw) in draws.iter().enumerate() {
            for (at, value) in draw.values.iter().enumerate() {
                let start = (base + index) * stride + at * 4;
                self.three.bytes[start..start + 4].copy_from_slice(&value.to_ne_bytes());
            }
        }
        for (index, draw) in draws.iter().enumerate() {
            let Some(Some(uploaded)) = self.three.meshes.get(&draw.mesh) else { continue };
            let (buffer, count) = match draw.surface {
                Drawn::Faces | Drawn::Glass => (&uploaded.triangles.0, uploaded.triangles.1),
                Drawn::Lines => (&uploaded.lines.0, uploaded.lines.1),
                Drawn::Dots | Drawn::Beads | Drawn::Voxels => match &uploaded.dots {
                    Some(dots) => (dots, draw.dots),
                    None => continue,
                },
                Drawn::Corners => match &uploaded.corners {
                    Some(corners) => (&corners.0, draw.dots),
                    None => continue,
                },
            };
            let pipeline = self.pipelines.get(if draw.big { Key::BigDots } else { draw.surface.key() });
            // counted with its layer, so Over budget sees what a 3D layer costs. shortcut: a lowered layer's mesh
            // is cleared and resolved at full size (only drawn in a corner); targets per size if that shows
            let slot = self.timing.as_mut().and_then(|timing| timing.pass_tagged(|| "3D mesh".into(), draw.layer));
            let writes = slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot)));
            // big dots straight into the picture (`BIG_DOT`)
            let alone = draw.big;
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let (view, resolve_target, store) = match alone {
                true => (&targets.resolved[index].0, None, wgpu::StoreOp::Store),
                false => (&targets.colour, Some(&targets.resolved[index].0), wgpu::StoreOp::Discard),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D mesh"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: clear, store },
                })],
                depth_stencil_attachment: (!alone).then_some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            let (width, height) = draw.drawn;
            pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, width, height);
            pass.set_bind_group(0, &self.three.uniform.1, &[((base + index) as u64 * self.three.stride) as u32]);
            pass.set_bind_group(1, uploaded.paint.as_ref().unwrap_or(&self.three.white), &[]);
            match draw.surface {
                Drawn::Beads => {
                    if draw.solid {
                        pass.set_pipeline(self.pipelines.get(Key::Mesh));
                        draw_faces(&mut pass, uploaded, draw);
                        pass.set_pipeline(pipeline);
                    }
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6 * draw.copies, 0..count);
                }
                Drawn::Voxels => {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..36 * draw.copies, 0..count);
                }
                Drawn::Faces | Drawn::Glass => draw_faces(&mut pass, uploaded, draw),
                Drawn::Dots | Drawn::Corners => {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6 * draw.copies, 0..count);
                }
                Drawn::Lines => {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..count, 0..draw.copies);
                }
            }
        }
        self.three.draws.clear();
    }
}

/// The mesh's triangles, every copy: from the shared corners where nothing reads a face's centre.
fn draw_faces(pass: &mut wgpu::RenderPass, uploaded: &Uploaded, draw: &Draw) {
    let (faces, count) = &uploaded.triangles;
    if draw.shared {
        pass.set_vertex_buffer(0, uploaded.shared.0.slice(..));
        pass.set_index_buffer(uploaded.shared.1.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..*count, 0, 0..draw.copies);
    } else {
        pass.set_vertex_buffer(0, faces.slice(..));
        pass.draw(0..*count, 0..draw.copies);
    }
}

/// The mesh pass's pipeline: depth, 4× MSAA, no blending, both sides of each triangle. With
/// `wire`, Wireframe's: the lines as quads, seen through (no depth test). `Key::BigDots` is the dots'
/// without depth or multisampling (`BIG_DOT`).
pub(crate) fn mesh_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, key: Key) -> wgpu::RenderPipeline {
    let (wire, dots, glass) = (key == Key::Wire, matches!(key, Key::Dots | Key::BigDots), key == Key::Glass);
    let body = match key {
        Key::Wire => WIRE_SHADER,
        Key::Dots | Key::BigDots => DOTS_SHADER,
        Key::Beads => BEADS_SHADER,
        Key::Voxels => VOXELS_SHADER,
        _ => MESH_SHADER,
    };
    let samples = if matches!(key, Key::Dots | Key::BigDots | Key::Beads | Key::Voxels) { SAMPLES_SHADER } else { "" };
    let module =
        shader(device, &format!("{MESH_UNIFORM}{}{}{}{MESH_CHAIN}{PAINT}{samples}{body}", ids_wgsl(), vivid_wgsl(), spectrum_wgsl()));
    // then each ends in its paint (`mesh::Paint`): texture coordinates, layer, colour
    // (dots, beads and voxels leave gloss and metal unread: shortcut, read them if glossy models look flat there)
    const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32, 4 => Float32x2, 5 => Float32, 6 => Float32x3, 7 => Float32x2
    ];
    const LINE_ATTRIBUTES: [wgpu::VertexAttribute; 5] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32, 3 => Float32, 4 => Float32x2];
    // a dot (`SIn`): place, normal, seed, node, paint (gloss and metal unread)
    const DOT_ATTRIBUTES: [wgpu::VertexAttribute; 7] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32, 3 => Float32, 4 => Float32x2, 5 => Float32, 6 => Float32x3];
    let on_dots = matches!(key, Key::Dots | Key::BigDots | Key::Beads | Key::Voxels);
    let (stride, attributes): (usize, &[wgpu::VertexAttribute]) = match key {
        Key::Wire => (LINE_FLOATS, &LINE_ATTRIBUTES),
        _ if on_dots => (DOT_FLOATS, &DOT_ATTRIBUTES),
        _ => (VERTEX_FLOATS, &ATTRIBUTES),
    };
    let step_mode = if on_dots { wgpu::VertexStepMode::Instance } else { wgpu::VertexStepMode::Vertex };
    // dots add up (premultiplied): where they crowd they glow
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    // Hologram's faces too, seen through
    let blend = (dots || glass).then_some(wgpu::BlendState { color: add, alpha: add });
    let see_through = wire || dots || glass;
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if wire {
            "3D wire"
        } else if dots {
            "3D dots"
        } else if glass {
            "3D glass"
        } else if key == Key::Beads {
            "3D beads"
        } else if key == Key::Voxels {
            "3D voxels"
        } else {
            "3D mesh"
        }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: (stride * 4) as u64, step_mode, attributes })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: WORK_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        // big dots draw straight into the picture (`encode_objects`): no depth, no multisampling
        depth_stencil: (key != Key::BigDots).then(|| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!see_through),
            depth_compare: Some(if see_through { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::Less }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: if key == Key::BigDots { 1 } else { SAMPLES }, ..Default::default() },
        multiview_mask: None,
        cache: None,
    })
}
