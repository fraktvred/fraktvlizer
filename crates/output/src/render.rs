//! The render thread (`render_loop`) and the threads beside it: pictures (thumbnails, node
//! pictures, the 3D view) and looks (Jam's measures).

use super::*;

mod main_loop;
mod read_back;
#[cfg(test)]
mod tests;

pub(crate) use main_loop::render_loop;

/// What the render loop needs of an output window's surface. A seam so the tests can play windows
/// whose configure fails, whose frames are lost, or that can't be drawn to (`render/tests.rs`),
/// which `cargo test` can't make of a real window.
trait Surface {
    /// A frame to draw into and present.
    type Frame;
    fn supported(&self, adapter: &wgpu::Adapter) -> bool;
    fn default_config(&self, adapter: &wgpu::Adapter, width: u32, height: u32) -> Option<wgpu::SurfaceConfiguration>;
    /// The formats it offers, and whether its 16-bit float one shows extended linear sRGB.
    fn formats(&self, adapter: &wgpu::Adapter) -> (Vec<wgpu::TextureFormat>, bool);
    /// Configure it; the validation or out-of-memory error that refused it, if one did.
    fn configure(&mut self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Option<wgpu::Error>;
    fn next_frame(&mut self) -> Acquired<Self::Frame>;
}

/// A window's next frame, as the render loop tells them apart.
enum Acquired<F> {
    Frame(F),
    /// Outdated, lost, or refused (`Validation`: a configure that lost the `surface_race`): configure again.
    Stale,
    /// Hidden behind another window: nothing to present.
    Covered,
    /// Nothing this turn (a timeout, a window in trouble or not configured yet).
    Skip,
}

impl Surface for wgpu::Surface<'static> {
    type Frame = wgpu::SurfaceTexture;

    fn supported(&self, adapter: &wgpu::Adapter) -> bool {
        adapter.is_surface_supported(self)
    }

    fn default_config(&self, adapter: &wgpu::Adapter, width: u32, height: u32) -> Option<wgpu::SurfaceConfiguration> {
        self.get_default_config(adapter, width, height)
    }

    fn formats(&self, adapter: &wgpu::Adapter) -> (Vec<wgpu::TextureFormat>, bool) {
        let capabilities = self.get_capabilities(adapter);
        let extended = capabilities.color_spaces(wgpu::TextureFormat::Rgba16Float).contains(wgpu::SurfaceColorSpaces::EXTENDED_SRGB_LINEAR);
        (capabilities.formats, extended)
    }

    fn configure(&mut self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Option<wgpu::Error> {
        // out of memory too: left to the device's handler, the configure would count as taken
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        wgpu::Surface::configure(self, device, config);
        let validation = pollster::block_on(scope.pop());
        validation.or(pollster::block_on(memory.pop()))
    }

    fn next_frame(&mut self) -> Acquired<wgpu::SurfaceTexture> {
        acquired(self.get_current_texture())
    }
}

/// How the render loop takes what `get_current_texture` said.
fn acquired(current: wgpu::CurrentSurfaceTexture) -> Acquired<wgpu::SurfaceTexture> {
    match current {
        wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => Acquired::Frame(texture),
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Validation => {
            Acquired::Stale
        }
        wgpu::CurrentSurfaceTexture::Occluded => Acquired::Covered,
        _ => Acquired::Skip,
    }
}

struct Target<S: Surface = wgpu::Surface<'static>> {
    surface: S,
    config: wgpu::SurfaceConfiguration,
    /// Size and format of the last configure that took, which is what the surface really is.
    /// Not `config`, and not the frame texture's size: wgpu keeps the config of a configure that
    /// lost its race and describes the next frames by it (2026-11-18 crash: samples at the new
    /// size, resolved into a frame of the old). None until one took: wgpu then panics at
    /// `get_current_texture` (the surface has no error handler yet) instead of reporting `Validation`.
    configured: Option<((u32, u32), wgpu::TextureFormat)>,
    /// Whether HDR was asked for when its format was picked (`pick_format`).
    hdr: bool,
    /// Why this window can't be drawn to (an unsupported surface, a configure that failed for
    /// another reason than the race), for the status bar, and since when: while set, the frames
    /// configure it again only once a `RETRY` (`may_configure`), since a configure can wait for the
    /// GPU to go idle. A size or format change still configures at once.
    trouble: Option<(String, Instant)>,
    /// Time spent configuring since the slow-frames log last read it (`RenderLoop::map`), so a
    /// stalled turn says whether the configure or the next frame held it.
    configuring: Duration,
}

/// How often a window in trouble (`Target::trouble`) is configured again by the frames.
const RETRY: Duration = Duration::from_secs(1);

impl<S: Surface> Target<S> {
    /// HDR: 16-bit float in extended linear sRGB, where 1 is the display's white and more is
    /// brighter (EDR on macOS, scRGB on Windows), if the surface offers it. Else 8 bits, not sRGB:
    /// the composition already holds display-ready values, which an sRGB surface would encode twice.
    /// The mapper draws either (`Mapper::encode` converts for the float one).
    fn pick_format(&mut self, adapter: &wgpu::Adapter, hdr: bool) {
        self.hdr = hdr;
        let (formats, extended) = self.surface.formats(adapter);
        (self.config.format, self.config.color_space) = surface_format(&formats, extended, hdr);
    }

    /// Configure the surface in an error scope, so a configure that lost the `surface_race` is
    /// known here and tried again at the next frame; any other error is the window's `trouble`,
    /// warned once, and the other windows play on.
    fn configure(&mut self, device: &wgpu::Device) {
        let (width, height, format) = (self.config.width, self.config.height, self.config.format);
        let started = Instant::now();
        let error = self.surface.configure(device, &self.config);
        self.configuring += started.elapsed();
        match error {
            None => {
                self.configured = Some(((width, height), format));
                self.trouble = None;
                engine::trail::note(format!("output surface configured at {width}×{height} {format:?}"));
            }
            Some(error) if surface_race(&error) => {
                engine::trail::note(format!("output surface configure at {width}×{height} lost its race"))
            }
            // a trouble kept says why it began (an unsupported surface's names the GPU setting)
            Some(_) if let Some((_, since)) = &mut self.trouble => *since = Instant::now(),
            Some(error) => {
                engine::trail::warn(format!("output surface configure at {width}×{height} {format:?} failed: {error}"));
                self.trouble = Some(("its window can't be drawn to (crash.log has why)".into(), Instant::now()));
            }
        }
    }

    /// Whether the frames may configure it: always, unless it is in trouble and tried within `RETRY`.
    fn may_configure(&self) -> bool {
        self.trouble.as_ref().is_none_or(|(_, since)| since.elapsed() >= RETRY)
    }

    /// The window's next frame with the size and format to draw it at (`configured`), configuring it
    /// first if no configure took yet; a stale frame configures it again and draws nothing this turn.
    /// Never `Stale`. A window in trouble is tried again only once a `RETRY`.
    fn frame(&mut self, device: &wgpu::Device) -> Acquired<(S::Frame, (u32, u32), wgpu::TextureFormat)> {
        if self.configured.is_none() && self.may_configure() {
            self.configure(device);
        }
        let Some((size, format)) = self.configured else { return Acquired::Skip };
        match self.surface.next_frame() {
            Acquired::Frame(frame) => Acquired::Frame((frame, size, format)),
            Acquired::Stale if self.may_configure() => {
                self.configure(device);
                Acquired::Skip
            }
            Acquired::Covered => Acquired::Covered,
            _ => Acquired::Skip,
        }
    }
}

/// The format and colour space of a surface offering `formats`, `extended` when its 16-bit float
/// format can show extended linear sRGB: that one for HDR, else the first plain one (`pick_format`).
/// A lost or unsupported surface offers none: then Bgra8Unorm, whose configure fails as the window's `trouble`.
pub(super) fn surface_format(formats: &[wgpu::TextureFormat], extended: bool, hdr: bool) -> (wgpu::TextureFormat, wgpu::SurfaceColorSpace) {
    let float = wgpu::TextureFormat::Rgba16Float;
    if hdr && extended {
        return (float, wgpu::SurfaceColorSpace::ExtendedSrgbLinear);
    }
    // Linux Vulkan offers Rgba16Unorm, which needs a device feature we don't ask for
    let plain = formats.iter().copied().find(|f| !f.is_srgb() && *f != float && f.required_features().is_empty());
    let any = formats.first().copied().unwrap_or(wgpu::TextureFormat::Bgra8Unorm);
    (plain.unwrap_or(any), wgpu::SurfaceColorSpace::Auto)
}

/// What one batch of pictures is drawn from: the render thread's show, what the window asked for,
/// generator time and signals of that frame, and whether the program monitor got a new picture
/// (`drew`: then the window is told even when no picture was drawn).
struct Batch {
    show: Arc<Show>,
    wanted: Wanted,
    time: f32,
    signals: Signals,
    drew: bool,
}

/// Compositions of the render thread the GPU may still be working on before it makes no new one.
/// 3, not 2: the check runs right after the vsync wait (`get_current_texture`), microseconds after
/// this thread's own last submit, which therefore always counts; with 2 the one before it had to be
/// done within a refresh, so a 12 ms frame held every other frame back at 60 Hz (2026-11-17, 30-45
/// fps). Done reports only arrive when some thread submits or polls, never sooner. Still a bound: a
/// patch dearer than a frame can queue only this much. Re-maps of an old composition don't count:
/// they would sit behind the dear ones and keep the count up until all were done (bursts of three).
const MOST_IN_FLIGHT: usize = 3;

/// The GPU work the pictures thread waits for before it takes the next batch: a hang bound, never a pace
/// (a lost done report is asked for again inside it, `completion::REARM`).
const BATCH_HANG: Duration = Duration::from_secs(10);

/// How often the pictures thread polls the device while it waits for its batch: it is in no hurry,
/// and each poll takes the device's lock the render thread's `present` needs.
const BATCH_POLL: Duration = Duration::from_millis(4);

/// Forgets every submission up to the newest one `done` says is, and says how many are left.
pub(super) fn still_in_flight<T>(submissions: &mut std::collections::VecDeque<T>, done: impl FnMut(&mut T) -> bool) -> usize {
    if let Some(newest_done) = submissions.iter_mut().rposition(done) {
        submissions.drain(..=newest_done);
    }
    submissions.len()
}

/// The render thread's numbers of the last second, rewritten once a second in the system's temp
/// folder, so an agent can read why a running app is slow without driving its window.
pub const STATUS_FILE: &str = "fraktvlizer-status.txt";
/// In the temp folder: the render loops slower than 50 ms by phase, with `FRAKTVLIZER_SLOW_FRAMES` set.
pub const SLOW_FRAMES_FILE: &str = "fraktvlizer-slow-frames.txt";

/// Measured looks kept in `Previews::looks`: a few rounds of Jam's tiles.
const LOOKS_KEPT: usize = 64;

/// The thread that measures what clips look like (`Wanted::measure`), at `engine::PREVIEW_SIZE`
/// on an engine of its own, with every generator at full size as the measures were tried. It takes a
/// list only while it waits for one, like the picture thread. A clip whose pipelines are not built
/// yet is left for a later list.
fn looks_thread(
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: engine::Pipelines,
    preview: Preview,
) -> SyncSender<(Vec<Clip>, Vec<engine::Object>)> {
    // with the show's 3D sources, which a 3D clip (a Jam tile) names
    let (sender, lists) = std::sync::mpsc::sync_channel::<(Vec<Clip>, Vec<engine::Object>)>(0);
    // started again after a panic outside a measure: until 2026-11-24 it died silently and Jam's profile got no more looks
    engine::worker::spawn("looks", engine::worker::After::Restart, move || {
        let (width, height) = engine::PREVIEW_SIZE;
        let mut engine = Engine::with_pipelines(device.clone(), queue.clone(), width, height, pipelines.clone());
        engine.heavy_at_half = false;
        for (list, objects) in &lists {
            engine.set_objects(&objects);
            for clip in list {
                // a panic here costs the profile this look, never the output
                let Some(Some(look)) = engine::worker::caught("looks", || engine.measure(&clip)) else { continue };
                let mut previews = engine::lock(&preview);
                previews.looks.retain(|(had, _)| *had != clip);
                previews.looks.push((clip, look));
                let extra = previews.looks.len().saturating_sub(LOOKS_KEPT);
                previews.looks.drain(..extra);
            }
        }
    })
    .expect("the looks thread did not start");
    sender
}

/// The thread that draws the clip thumbnails, the patch alone and the node pictures. It takes a
/// batch only while it waits for one (a channel without a buffer), so batches never queue up.
fn picture_thread(
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: engine::Pipelines,
    preview: Preview,
    preview_ready: Arc<Mutex<PreviewReady>>,
    batch_time: Arc<Mutex<(f32, u32)>>,
) -> SyncSender<Batch> {
    let (sender, batches) = std::sync::mpsc::sync_channel::<Batch>(0);
    let ready = preview_ready.clone();
    // run once: the body takes its receiver and engines, and a stopped worker never runs it again
    let mut once = Some(move || {
        let mut pictures = Pictures::new(device, queue, pipelines, preview, preview_ready, batch_time);
        for batch in batches {
            pictures.draw(batch);
        }
    });
    engine::worker::named(PICTURES, engine::worker::After::Stop)
        // the panic hook has written it down and the status bar lists it; wake the window to say so
        .on_stop(move |_| (engine::lock(&ready))())
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .expect("the picture thread did not start");
    sender
}

/// The pictures thread's state from batch to batch (`picture_thread`).
struct Pictures {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: engine::Pipelines,
    preview: Preview,
    preview_ready: Arc<Mutex<PreviewReady>>,
    batch_time: Arc<Mutex<(f32, u32)>>,
    /// Its own engine, so a picture never disturbs the program's textures or its patches' last good versions.
    thumbnails: Engine,
    /// The 3D tab's view: an engine and texture of its own at `VIEW_SIZE`, made once it is first asked for.
    large: Option<(Engine, wgpu::Texture, wgpu::TextureView)>,
    next_thumbnail: usize,
    next_node: usize,
    next_turn: usize,
    /// The atlas the UI shows, with its cells a side, and the cell of every picture drawn into it.
    atlas: Option<(u32, wgpu::Texture, wgpu::TextureView)>,
    cells: HashMap<(usize, usize), u32>,
    /// The clip each still was drawn from, so an edit draws it again, and a 3D clip's object as it
    /// was, since an edit in the 3D tab changes the object, not the clip.
    stills: HashMap<(usize, usize), (Clip, Option<engine::Object>)>,
    epoch: u64,
    phone_reads: read_back::CellReads,
}

/// A batch's pictures as drawn into the atlas: the clip, its key (also where a patch's last good
/// version is kept, so each node has its own) and its cell.
type Placed<'a> = Vec<(&'a Clip, (usize, usize), u32)>;

/// The clip in a deck slot.
fn clip_at(show: &Show, (layer, column): (usize, usize)) -> Option<&Clip> {
    show.layers.get(layer).and_then(|l| l.clips.get(column)?.as_ref())
}

/// The object a 3D clip names, as it is now.
fn object_of(objects: &[engine::Object], clip: &Clip) -> Option<engine::Object> {
    clip.object.and_then(|id| objects.iter().find(|object| object.id == id)).cloned()
}

impl Pictures {
    fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipelines: engine::Pipelines,
        preview: Preview,
        preview_ready: Arc<Mutex<PreviewReady>>,
        batch_time: Arc<Mutex<(f32, u32)>>,
    ) -> Pictures {
        let mut thumbnails = Engine::with_pipelines(device.clone(), queue.clone(), THUMBNAIL_DRAWN.0, THUMBNAIL_DRAWN.1, pipelines.clone());
        thumbnails.time_passes();
        // 3D at a thumbnail's own size: multisampled, it needs no drawing at twice it
        thumbnails.objects_at_half = true;
        // Jam's tiles show what an FFGL plugin they add does (the looks and the 3D view leave plugins out)
        thumbnails.plugins_in_pictures = true;
        Pictures {
            device,
            queue,
            pipelines,
            preview,
            preview_ready,
            batch_time,
            thumbnails,
            large: None,
            next_thumbnail: 0,
            next_node: 0,
            next_turn: 0,
            atlas: None,
            cells: HashMap::new(),
            stills: HashMap::new(),
            epoch: 0,
            phone_reads: read_back::CellReads::new(),
        }
    }

    /// One batch: what to draw is chosen, drawn into the atlas and the 3D view, waited for, kept,
    /// and handed to the UI.
    fn draw(&mut self, Batch { show, wanted, time, signals, drew }: Batch) {
        self.forget_unshown(&show, &wanted);
        // a 3D clip names its object, which only the show holds
        let objects = [&show.objects[..], &wanted.objects[..]].concat();
        self.thumbnails.set_objects(&objects);
        self.thumbnails.picture_clock = wanted.video_clock;
        let mut made = Vec::new();
        let batch = self.choose(&show, &wanted, &objects, &mut made);
        let Some(pictures) = self.place(&batch) else { return };
        let Some((grid, texture, view)) = &self.atlas else { return };
        // the whole batch is one submission and a handful of passes (`Engine::render_pictures`)
        let drawn = self.thumbnails.render_pictures(&pictures, time, &signals, view, *grid, THUMBNAIL_SIZE);
        let (grid, texture) = (*grid, texture.clone());
        let (view_drawn, view_triangles) = self.draw_view(&wanted, &objects, time, &signals);
        // The GPU finishes this batch before the next is taken: taking one only while idle
        // kept batches from queueing here, not on the GPU, where a dear patch's node pictures
        // piled up behind each other (2026-11-17). The wait never holds the device's lock.
        Done::after(&self.queue).wait_polling(&self.device, BATCH_HANG, BATCH_POLL);
        self.keep_drawn(&pictures, &drawn, &wanted, &objects);
        self.phone_reads.turn(&self.device, &self.queue, (&texture, grid), &self.cells, wanted.read_back.as_ref());
        let drawn = drawn.iter().any(|drawn| *drawn) || view_drawn.is_some();
        if drawn {
            let mut timed = engine::lock(&self.batch_time);
            *timed = (self.thumbnails.gpu_time(), timed.1 + 1);
        }
        self.publish(texture, grid, view_drawn, view_triangles);
        if drew || drawn {
            (engine::lock(&self.preview_ready))();
        }
    }

    /// Settings › Heavy looks as the program's engine has it, and the pictures nothing shows any
    /// more forgotten: a cleared slot's, node pictures out of view, every one when slots were renumbered.
    fn forget_unshown(&mut self, show: &Show, wanted: &Wanted) {
        // slots were renumbered: every picture belongs to another clip now
        if wanted.epoch != self.epoch {
            (self.epoch, self.cells) = (wanted.epoch, HashMap::new());
        }
        self.thumbnails.heavy_at_half = !wanted.heavy_full;
        self.cells.retain(|key, _| match key.0 {
            NODE_SLOT => wanted.nodes.iter().any(|(id, _)| *id as usize == key.1),
            SOURCE_SLOT => wanted.source == Some(key.1),
            CLIP_SLOT => wanted.clips.iter().any(|(number, _)| *number == key.1),
            _ if *key == PREVIEW_SLOT => wanted.patch.is_some(),
            _ => clip_at(show, *key).is_some(),
        });
    }

    /// What this batch draws: the patch alone and the source first, the clips asked for (a still
    /// or one taking turns only once it changed, or on its turn), a few node pictures and
    /// thumbnails in turn, and the stills asked for that changed. Clips made here go into `made`.
    fn choose<'a>(
        &mut self,
        show: &'a Show,
        wanted: &Wanted,
        objects: &[engine::Object],
        made: &'a mut Vec<((usize, usize), Clip)>,
    ) -> Vec<((usize, usize), &'a Clip)> {
        // videos are left out: a thumbnail would start a second ffmpeg for the file, and stop it again on the next turn
        // (an image decodes without one)
        let pictured = |clip: &&Clip| clip.video.as_deref().is_none_or(engine::is_still);
        let slots: Vec<(usize, usize)> =
            wanted.slots.iter().copied().filter(|slot| clip_at(show, *slot).filter(pictured).is_some()).collect();
        // the editor's monitor asked for a patch alone: it goes first, under the slot no clip has
        let alone = |patch: &Patch| Clip { patch: Some(patch.clone()), ..Clip::new("Patch") };
        made.extend(wanted.patch.iter().map(|patch| (PREVIEW_SLOT, alone(patch))));
        if let Some(index) = wanted.source
            && let Some(def) = engine::GENERATORS.get(index)
        {
            made.push(((SOURCE_SLOT, index), Clip::new(def.name)));
        }
        // a still clip is drawn again only once it or its object changed
        let unchanged = |slot: &(usize, usize), clip: &Clip| {
            self.cells.contains_key(slot)
                && self.stills.get(slot).is_some_and(|(had, object)| had == clip && *object == object_of(objects, clip))
        };
        // this preview's turn of the clips taking turns
        let turns: Vec<usize> = wanted.clips.iter().map(|(number, _)| *number).filter(|n| wanted.turn_clips.contains(n)).collect();
        let turn: Vec<usize> = (0..TURNS_PER_PREVIEW.min(turns.len()))
            .map(|_| {
                self.next_turn = (self.next_turn + 1) % turns.len();
                turns[self.next_turn]
            })
            .collect();
        made.extend(
            wanted
                .clips
                .iter()
                .filter(|(number, clip)| {
                    let waits = wanted.still_clips.contains(number) || wanted.turn_clips.contains(number) && !turn.contains(number);
                    !waits || !unchanged(&(CLIP_SLOT, *number), clip)
                })
                .map(|(number, clip)| ((CLIP_SLOT, *number), clip.clone())),
        );
        for _ in 0..NODES_PER_PREVIEW.min(wanted.nodes.len()) {
            self.next_node = (self.next_node + 1) % wanted.nodes.len();
            let (id, patch) = &wanted.nodes[self.next_node];
            made.push(((NODE_SLOT, *id as usize), alone(patch)));
        }
        let made: &'a Vec<((usize, usize), Clip)> = made;
        let mut batch: Vec<((usize, usize), &Clip)> = made.iter().map(|(key, clip)| (*key, clip)).collect();
        for _ in 0..THUMBNAILS_PER_PREVIEW.min(slots.len()) {
            self.next_thumbnail = (self.next_thumbnail + 1) % slots.len();
            let slot = slots[self.next_thumbnail];
            batch.extend(clip_at(show, slot).map(|clip| (slot, clip)));
        }
        batch.extend(wanted.stills.iter().filter(|slot| !wanted.slots.contains(slot)).filter_map(|slot| {
            let clip = clip_at(show, *slot).filter(pictured)?;
            (!unchanged(slot, clip)).then_some((*slot, clip))
        }));
        batch
    }

    /// A cell of the atlas for each picture: the one it has, else the first free. The atlas only
    /// grows; a bigger one starts empty, so every picture is drawn again before it shows.
    fn place<'a>(&mut self, batch: &[((usize, usize), &'a Clip)]) -> Option<Placed<'a>> {
        let needed = self.cells.len() + batch.iter().filter(|(key, _)| !self.cells.contains_key(key)).count();
        let grid = ATLAS_GRIDS.into_iter().find(|grid| (grid * grid) as usize >= needed).unwrap_or(ATLAS_GRIDS[2]);
        if self.atlas.as_ref().is_none_or(|(had, ..)| *had < grid) {
            let texture = engine::preview_texture(&self.device, (THUMBNAIL_SIZE.0 * grid, THUMBNAIL_SIZE.1 * grid));
            let view = texture.create_view(&Default::default());
            (self.atlas, self.cells) = (Some((grid, texture, view)), HashMap::new());
        }
        let (grid, ..) = self.atlas.as_ref()?;
        let mut taken = vec![false; (grid * grid) as usize];
        for cell in self.cells.values() {
            taken[*cell as usize] = true;
        }
        let placed = batch
            .iter()
            .filter_map(|(key, clip)| {
                // shortcut: past 256 pictures on screen the rest get none; give the atlas a second page if a deck that big
                // shows
                let cell = self.cells.get(key).copied().or_else(|| taken.iter().position(|taken| !taken).map(|free| free as u32))?;
                taken[cell as usize] = true;
                Some((*clip, *key, cell))
            })
            .collect();
        Some(placed)
    }

    /// The 3D tab's view of `wanted.view` (its picture, when drawn) and the triangles to show beside it.
    fn draw_view(
        &mut self,
        wanted: &Wanted,
        objects: &[engine::Object],
        time: f32,
        signals: &Signals,
    ) -> (Option<wgpu::Texture>, Option<u32>) {
        let Some(clip) = &wanted.view else {
            return (None, wanted.triangles_of.and_then(|id| self.thumbnails.triangles(id)));
        };
        let (device, queue, pipelines) = (&self.device, &self.queue, &self.pipelines);
        let (engine, texture, view) = self.large.get_or_insert_with(|| {
            let mut engine = Engine::with_pipelines(device.clone(), queue.clone(), VIEW_SIZE.0, VIEW_SIZE.1, pipelines.clone());
            engine.pictures_keep_alpha = true;
            let texture = engine::preview_texture(device, VIEW_SIZE);
            let view = texture.create_view(&Default::default());
            (engine, texture, view)
        });
        engine.heavy_at_half = !wanted.heavy_full;
        let mut objects = objects.to_vec();
        // Pause holds the view's own copy, never the show's
        if let Some(phase) = wanted.view_held
            && let Some(object) = objects.iter_mut().rev().find(|object| Some(object.id) == clip.object)
        {
            object.hold_clip(phase, signals);
        }
        engine.set_objects(&objects);
        let drawn = engine.render_pictures(&[(clip, (CLIP_SLOT, usize::MAX), 0)], time, signals, view, 1, VIEW_SIZE);
        (drawn[0].then(|| texture.clone()), clip.object.and_then(|id| engine.triangles(id)))
    }

    /// The cells drawn keep their pictures, those not drawn lose them; a still drawn remembers its
    /// clip and object, so it is drawn again only once they change.
    fn keep_drawn(&mut self, pictures: &Placed, drawn: &[bool], wanted: &Wanted, objects: &[engine::Object]) {
        for ((clip, key, cell), drawn) in pictures.iter().zip(drawn) {
            if !*drawn {
                self.cells.remove(key);
                continue;
            }
            self.cells.insert(*key, *cell);
            let still = wanted.stills.contains(key)
                || key.0 == CLIP_SLOT && (wanted.still_clips.contains(&key.1) || wanted.turn_clips.contains(&key.1));
            // drawn with the last mesh while the new one builds: kept as unchanged it would never show the new one
            // and drawn with an FFGL plugin's answer of the clip before an edit, or without one (`plugins.rs`)
            let stale = clip.object.is_some_and(|id| self.thumbnails.mesh_stale(id)) || self.thumbnails.picture_behind(*key);
            if still && !stale {
                self.stills.insert(*key, ((*clip).clone(), object_of(objects, clip)));
            } else if still {
                self.stills.remove(key);
            }
        }
    }

    /// The atlas, every picture's place in it and the 3D view, for the UI.
    fn publish(&self, texture: wgpu::Texture, grid: u32, view: Option<wgpu::Texture>, view_triangles: Option<u32>) {
        // half a texel inside its cell, so egui's filter never reads a neighbour
        let (width, height) = ((grid * THUMBNAIL_SIZE.0) as f32, (grid * THUMBNAIL_SIZE.1) as f32);
        let place = |cell: u32| {
            let (x, y) = ((cell % grid * THUMBNAIL_SIZE.0) as f32, (cell / grid * THUMBNAIL_SIZE.1) as f32);
            [
                (x + 0.5) / width,
                (y + 0.5) / height,
                (x + THUMBNAIL_SIZE.0 as f32 - 0.5) / width,
                (y + THUMBNAIL_SIZE.1 as f32 - 0.5) / height,
            ]
        };
        let mut previews = engine::lock(&self.preview);
        previews.atlas = Some(texture);
        // none when it was not drawn (no object yet, a pipeline still building), so the
        // view never shows the object picked before
        previews.view = view;
        previews.view_triangles = view_triangles;
        previews.pictures = self.cells.iter().map(|(key, cell)| (*key, (place(*cell), self.epoch))).collect();
    }
}

/// Whether Freeze holds the last composition instead of making a new one. Blackout must still go
/// black (it lives in the composition), and a picture blacked out is never what is held: the first
/// frame after it is made, then held.
pub(super) fn freeze_holds(freeze: bool, blackout: bool, last_was_black: bool) -> bool {
    freeze && !blackout && !last_was_black
}

/// Whether the refresh at `now` gets a new composition under a cap of one every `period` seconds,
/// on a display refreshing every `refresh` seconds (None: nothing waits for a display, a sleep holds
/// the cap); moves `next` on when it does. The cap counts refreshes instead of sleeping: a sleep
/// drifts against a faster display (60 on a 120 Hz screen held frames for 2 or 3 refreshes
/// unevenly), so on a refresh too early the last composition is shown again. A deadline that moves
/// on by whole periods keeps the rate exact (measuring from the last frame made 50 on 60 Hz render
/// 60, and 24 on 60 Hz a random 2/3 cadence); half a refresh of slack keeps timing noise from
/// skipping one.
pub(super) fn frame_due(now: Instant, next: &mut Instant, period: f32, refresh: Option<f32>) -> bool {
    if let Some(refresh) = refresh
        && now + Duration::from_secs_f32(refresh * 0.5) < *next
    {
        return false;
    }
    *next += Duration::from_secs_f32(period);
    // more than a period behind (a stall, a lower cap than before): count on from now, no catching up
    if *next <= now {
        *next = now + Duration::from_secs_f32(period);
    }
    true
}
