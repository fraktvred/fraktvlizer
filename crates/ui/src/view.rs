//! The Perform workspace, after the Main and Panels boards: the browser on the left (sources,
//! effects, media), the deck in the middle with Audio and Composition under it, the Preview and
//! Program monitors and the inspector of the selected layer on the right.
//!
//! Clips are dragged with egui's drag and drop (`Drag`): a source, an effect or a media file from
//! the browser onto a slot or a layer, a clip onto another slot (⌥ copies), an effect card onto
//! another in its chain. What a drop does to the show is in `clips.rs`.
use crate::clips::{self, Fire, Launch, Slot};
use crate::controls::Target;
use crate::deck::{Act, GROUP_ROW, INDENT};
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::params::{param_percent, param_read};
use crate::style::*;
use crate::widgets::{
    Button, Value, meter_colour, picker, picker_sized, reachable, section, section_named, segmented, segmented_sized, strip, strip_named,
    thumbnail,
};
use crate::{App, Workspace};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};
use engine::Reading;
use engine::{Blend, Clip, EFFECTS, Effect, GENERATORS, Param, Show, Signals};
use output::Setup;

mod browser;
mod dock;
mod inspector;
mod lanes;
mod master;
mod side;
mod slots;
pub(crate) use browser::*;
pub use dock::PROGRAM_HEIGHTS;
pub use inspector::*;
use side::*;
pub(crate) use slots::*;

/// Height of a layer's row in the deck, and of its clip slots.
const LANE: f32 = 66.0;
/// Width of the layer headers.
/// Wide enough for a layer name of about 12 letters beside the transition label ("Difference 1 bar").
const HEADER: f32 = 224.0;
const GAP: f32 = 2.0;
/// The top bar's Launch picker: "Launch  Beat" fits; wider, the show's name leaves the bar at 1440.
pub const LAUNCH_WIDTH: f32 = 122.0;
/// The browser's search field, which `/` focuses in Perform.
pub const BROWSER_FIND: &str = "browser-find";

/// What is being dragged in Perform.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    /// A source of the browser, by index (`clips::source`).
    Source(usize),
    /// An FFGL source of the browser, by its kind (`engine::ffgl::kind`): the index a `Source` has
    /// would move as plugins come and go.
    PluginSource(String),
    /// An effect of the browser, by name.
    Effect(String),
    /// A media file of the browser.
    Media(String),
    /// A clip of the deck.
    Clip(Slot),
    /// An effect card: its chain and place in it.
    Card(Id, usize),
    /// A layer, by its grip.
    Layer(usize),
    /// A shape effect of the browser.
    Shape(engine::ShapeKind),
    /// A favourite of the browser, by index (`App::favourites`): the whole look.
    Favourite(usize),
    /// A look filed in one of your folders, named as it was filed (`folders::Item::Look`).
    Look(Box<Clip>),
    /// One of your folders, by id (`folders::Folder`).
    Folder(u64),
    /// A 3D source, by its id (`Show::objects`).
    Object(u32),
    /// A row of the 3D tab's tree, by the child's id.
    Child(u32),
    /// A preset tile of the 3D tab's drawer, by name.
    Preset(&'static str),
}

/// What is being renamed in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rename {
    Clip(Slot),
    Layer(usize),
    Group(usize),
    Deck(usize),
    /// A favourite's row in the browser, by index.
    Favourite(usize),
    /// One of your folders in the browser's Yours tab, by id.
    Folder(u64),
    /// A thing in one of your folders: the folder's id and its place there.
    FolderItem(u64, usize),
    /// A 3D source in the 3D tab's list, by id.
    Object(u32),
}

/// What the side column's inspector shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inspect {
    Layer,
    Group(usize),
    Composition,
}

/// The browser's folders of sources: name, swatch, and the sources in it by name. Folder and row
/// order here is the order everywhere: the Perform browser, the patch library, Replace source.
/// Inside a folder: alphabetical, ignoring case (user, 2026-12-04; `every_folder_is_alphabetical`).
/// A new generator must be put in one (`every_source_and_effect_is_in_one_folder`).
pub(crate) const SOURCE_FOLDERS: &[(&str, Color32, &[&str])] = &[
    ("Basics", GEN, &["Bars", "Checker", "Gradient", "Grid", "Rings", "Solid"]),
    (
        "Tunnels",
        FX,
        &[
            "Corridor",
            "Crystal dive",
            "Facet tunnel",
            "Gyroid dive",
            "Helix dive",
            "Lattice dive",
            "Pipe dive",
            "Ring dive",
            "Starfield",
            "Tunnel",
            "Tunnel bend",
            "Tunnel dots",
            "Tunnel frames",
            "Tunnel lines",
            "Tunnel truchet",
            "Warp",
        ],
    ),
    ("Flow", WGSL, &["Aurora", "Caustics", "Cells", "Chrome ribbons", "Clouds", "Metaballs", "Noise flow", "Plasma", "Ridges", "Strudel"]),
    // single raymarched things in a void, or a field of them
    (
        "Objects",
        Color32::from_rgb(0xb0, 0xc4, 0xde),
        &["Blob", "Chains", "Chrome loop", "Cubes", "Glass halo", "Knot", "Louvres", "Tumblers", "Twisted bars"],
    ),
    // raymarched heightfields and fields of solids the camera flies over
    ("Landscapes", Color32::from_rgb(0x7c, 0xd8, 0x9a), &["Columns", "Mountains", "Spikes", "Waves"]),
    (
        "Fractals",
        Color32::from_rgb(0xc8, 0x8a, 0xe8),
        &["Apollonian", "Fold dive", "Fractal", "Julia", "Mandelbox", "Mandelbrot dive", "Menger dive", "Nebula"],
    ),
    (
        "Patterns",
        Color32::from_rgb(0xe0, 0xb3, 0x41),
        &[
            "Chladni",
            "Clovers",
            "Dot grid",
            "Drift",
            "Drum",
            "Gears",
            "Half moons",
            "Hex",
            "Interference",
            "LED wall",
            "Moire",
            "Phyllotaxis",
            "Pinwheel",
            "Sphere spirals",
            "Spiral",
            "Sun cells",
            "Truchet",
        ],
    ),
    (
        "Lines",
        OP,
        &[
            "Beads",
            "Chords",
            "Contours",
            "Field lines",
            "Net",
            "Panes",
            "Ribbons",
            "Rim",
            "Scope",
            "Sine waves",
            "Strings",
            "Synapse",
            "Web",
            "Wireframe",
            "Woven",
        ],
    ),
    ("Beat", Color32::from_rgb(0xe8, 0x6a, 0x8a), &["Arcs", "Block chase", "Glitch", "Laser room", "Shapes"]),
    // generators that keep a state of their own (`GeneratorDef::simulates`, Life's `prev`)
    ("Simulations", Color32::from_rgb(0x9a, 0xd8, 0xe8), &["Brian's Brain", "Flow field", "Fluid", "Life", "Reaction diffusion", "Swarm"]),
    ("Custom", OUT, &["Countdown", "Image", "Patch", "Shader", "Text"]),
    // Logo first, not by the alphabet: nothing else in the browser says a picture can wear these looks (user, 2026-12-29)
    ("Text & logos", OUT, &["Logo", "Text backdrop", "Text copies", "Text motion", "Text surface"]),
    // what comes in from outside the app
    ("Live", LIVE, &["Camera"]),
    // what an Azure Kinect sees, the feeds and the generators drawn from them (user, 2026-12-05: a folder of their own)
    (
        "Kinect",
        Color32::from_rgb(0x5c, 0xe0, 0xa8),
        &["Depth", "Depth chrome", "Depth coral", "Depth dust", "Depth streaks", "Depth trails", "Infrared"],
    ),
];
/// The browser's folders of effects and their swatches, in the order everywhere (browser, patch
/// library, Add effect menus); the shape effects are a folder of their own after these.
pub(crate) const EFFECT_FOLDERS: &[(&str, Color32, &[&str])] = &[
    (
        "Colour",
        Color32::from_rgb(0xe0, 0xc0, 0x50),
        &["Beat palette", "Brightness / contrast", "Colourise", "Exposure", "Grade", "HDR boost", "Hue", "Invert", "Threshold"],
    ),
    (
        "Stylize",
        OP,
        &[
            "ASCII",
            "Bloom",
            "Blur",
            "Chromatic aberration",
            "Compression",
            "CRT",
            "Dilate",
            "Dither",
            "Film grain",
            "FM",
            "God rays",
            "Halftone",
            "Inverted tiles",
            "LED screen",
            "Neon",
            "Oil paint",
            "Pin screen",
            "Pixel matrix",
            "Pixel sort",
            "Pixelate",
            "RGB split",
            "Ridgelines",
            "Ring scan",
            "Scanlines",
            "Scope trace",
            "Shatter",
            "Shifty",
            "Signal loss",
            "Slice glitch",
            "Star flare",
            "Tilt-shift",
            "Track Field",
            "Track Sparks",
            "Venetian",
            "VHS",
        ],
    ),
    (
        "Mirror",
        Color32::from_rgb(0xc8, 0x8a, 0xe8),
        &[
            "Bendoscope",
            "Clone",
            "Droste",
            "Fold",
            "Hex kaleido",
            "Kaleido",
            "Kaleido tunnel",
            "Mirror",
            "Nest",
            "Slices",
            "Tile",
            "Tile spin",
            "Time clone",
        ],
    ),
    (
        "Transform",
        FX,
        &[
            "Cube tiles",
            "Hall",
            "Lattice",
            "Plane",
            "Pleats",
            "Rollers",
            "Scroll",
            "Skew",
            "Sphere",
            "Terraces",
            "Transform 2D",
            "Tunnel wrap",
            "Twisted screens",
            "Zoom rotate",
        ],
    ),
    ("Distort", WGSL, &["Bulge", "Displace", "Polar", "Reeded glass", "Ring spin", "Ripple", "Swirl"]),
    // not "Beat": the sources have a Beat folder, and folders fold by name
    ("Hits", Color32::from_rgb(0xe8, 0x6a, 0x8a), &["Bump", "Iris", "Shake", "Strobe"]),
    // all but Interlace and Noise mosh read earlier frames (`engine::Memory`)
    (
        "Motion",
        GEN,
        &[
            "Datamosh",
            "Delay",
            "Feedback",
            "Hold",
            "Interlace",
            "Mosh bleed",
            "Mosh blocks",
            "Mosh melt",
            "Noise mosh",
            "RGB delay",
            "Slit-scan",
            "Spin blur",
            "Time displace",
            "Trails",
            "Zoom blur",
        ],
    ),
    // made for words on black; each on a Text clip is a source too (`text_looks`). Not "Text": that is a source
    ("Words", OUT, &["Text backdrop", "Text copies", "Text motion", "Text surface"]),
    // made for a live camera (Live › Camera), useful on any picture
    ("Camera", LIVE, &["Depth lines", "Edges", "Movement", "Thermal"]),
    // the only effects that make a layer see-through (`EffectDef::keys`)
    ("Key", Color32::from_rgb(0xa0, 0xa8, 0xb8), &["Brightness key", "Chroma key", "Depth mask"]),
];
/// How far a row inside a folder sits to the right of one outside.
pub(crate) const IN_FOLDER: f32 = 14.0;

pub(crate) fn source_name(index: usize) -> &'static str {
    GENERATORS.get(index).map_or_else(|| clips::CUSTOM[(index - GENERATORS.len()).min(clips::CUSTOM.len() - 1)], |def| def.name)
}

/// The source index of each name, in the order given (a folder's, `SOURCE_FOLDERS`).
pub(crate) fn source_indices<'a>(names: &'a [&str]) -> impl Iterator<Item = usize> + 'a {
    names.iter().filter_map(|name| (0..clips::SOURCES).find(|index| source_name(*index) == *name))
}

impl App {
    /// While something is dragged, a tag with its name rides at the pointer, on a layer above the
    /// columns (user, 2026-11-19, in 3D: the pointer anchored nothing; Perform's drags too since
    /// 2026-12-05). A layer and an effect card leave it out: the header follows the pointer
    /// itself, and a card only moves within its chain.
    pub(crate) fn drag_tag(&self, ui: &Ui, show: &Show) {
        let Some(drag) = egui::DragAndDrop::payload::<Drag>(ui.ctx()) else { return };
        let Some(pointer) = ui.ctx().pointer_latest_pos() else { return };
        let name = match &*drag {
            Drag::Source(index) => source_name(*index).to_string(),
            Drag::PluginSource(kind) | Drag::Effect(kind) => crate::plugins::shown(kind).to_string(),
            Drag::Media(path) => std::path::Path::new(path).file_name().map_or(path.clone(), |name| name.to_string_lossy().into_owned()),
            Drag::Clip(at) => match clips::clip(show, *at) {
                Some(clip) => clip.title().into_owned(),
                None => return,
            },
            Drag::Shape(kind) => kind.name().to_string(),
            Drag::Favourite(index) => match self.favourites.get(*index) {
                Some(favourite) => favourite.name.clone().unwrap_or_else(|| favourite.clip.title().into_owned()),
                None => return,
            },
            Drag::Look(clip) => clip.title().into_owned(),
            Drag::Folder(id) => match self.folders.iter().find(|folder| folder.id == *id) {
                Some(folder) => folder.name.clone(),
                None => return,
            },
            Drag::Preset(name) => name.to_string(),
            Drag::Child(id) => {
                let found = show.objects.iter().find_map(|object| Some((object, object.children.iter().find(|child| child.id == *id)?)));
                let Some((object, child)) = found else { return };
                let clips = object.path().and_then(|path| self.three.models.get(path)?.as_ref()).map_or(&[][..], |info| &info.clips[..]);
                crate::three::child_name(child, clips)
            }
            Drag::Object(id) => match show.object(*id) {
                Some(object) => object.name.clone(),
                None => return,
            },
            Drag::Layer(_) | Drag::Card(..) => return,
        };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("drag tag")));
        let galley = painter.layout_no_wrap(name, body(TYPE_TEXT), FG);
        let tag = Rect::from_min_size(pointer + Vec2::new(12.0, 10.0), galley.size() + Vec2::new(16.0, ROW - galley.size().y));
        painter.rect_filled(tag.translate(Vec2::new(0.0, 4.0)), 0.0, Color32::from_black_alpha(90));
        painter.rect_filled(tag, 0.0, RAISED);
        painter.rect_stroke(tag, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
        painter.galley(Pos2::new(tag.left() + 8.0, tag.center().y - galley.size().y / 2.0), galley, FG);
    }

    /// The modulation signals as the render thread sees them this frame, for the live ticks.
    pub fn signals(&self) -> Signals {
        let seconds = self.start.elapsed().as_secs_f64();
        let tempo = engine::lock(&self.tempo);
        Signals {
            beat: tempo.beat(seconds),
            seconds: seconds as f32,
            bands: self.levels.bands(),
            spectrum: self.levels.spectrum(),
            bpm: tempo.bpm as f32,
            clock: crate::local_clock(),
            kick_ago: self.levels.kick_ago(engine::NEVER),
            gates: crate::controls::gate_ages(&self.gates),
        }
    }

    pub(crate) fn beat_now(&self) -> f64 {
        #[cfg(test)]
        if let Some(beat) = self.autopilot.clock {
            return beat;
        }
        engine::lock(&self.tempo).beat(self.start.elapsed().as_secs_f64()) as f64
    }

    /// Fire a clip or a column: at once with Launch off or `now` (⇧), else on the next beat or bar.
    pub fn fire(&mut self, fire: Fire, show: &mut Show, now: bool) {
        // fired by hand: Autopilot's plan goes and its phrase counts from here, Jam autopilot's too
        // where the fire reaches the layer it plays on unseen
        if !self.jam.on {
            self.autopilot_hand(false, show);
            let jams = self.jam_layer(show);
            let reaches = match fire {
                Fire::Clip((layer, _)) => layer == jams,
                Fire::Column(_) => true,
                Fire::GroupColumn(group, _) => show.layers.get(jams).is_some_and(|layer| layer.group == Some(group)),
            };
            if self.jam_plays_unseen() && reaches {
                self.autopilot_hand(true, show);
            }
        }
        if now || show.launch == Launch::Off {
            return fire.apply(show);
        }
        let at = show.launch.start(self.beat_now());
        self.queued.retain(|(_, queued)| *queued != fire);
        self.queued.push((at, fire));
    }

    /// Start what was fired for a beat that has come.
    pub fn launch_queued(&mut self, show: &mut Show) {
        if self.queued.is_empty() {
            return;
        }
        let beat = self.beat_now();
        let (due, waiting): (Vec<_>, Vec<_>) = self.queued.drain(..).partition(|(at, _)| *at <= beat);
        self.queued = waiting;
        for (at, fire) in due {
            // Classic's column leaves the layers with an Autopilot of their own playing what they play
            let kept = self.autopilot_keeps(at, fire, show);
            fire.apply(show);
            for (layer, playing) in kept {
                show.layers[layer].playing = playing;
            }
            self.autopilot_fired(at, fire);
        }
    }

    /// The Launch picker of the top bar, `LAUNCH_WIDTH` wide.
    pub fn launch_picker(&mut self, ui: &mut Ui, show: &mut Show) {
        let mut picked = None;
        picker(ui, "Launch", show.launch.label(), LAUNCH_WIDTH, |ui| {
            for launch in Launch::ALL {
                if menu::choice(ui, launch.label(), "", launch == show.launch) {
                    picked = Some(launch);
                }
            }
        })
        .hint(ui, "quant");
        if let Some(launch) = picked {
            show.launch = launch;
        }
    }

    pub fn perform(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        // an undo, New show, Recover or an Agent answer can leave fewer layers than were selected
        self.selected = self.selected.min(show.layers.len().saturating_sub(1));
        self.also_selected.retain(|layer| *layer < show.layers.len());
        if self.patch_is_under() {
            self.patch_tend(show);
        }
        // Esc ends Map mode first, in either half
        let mapping = self.map_mode;
        self.perform_keys(ui, show);
        if self.pane_has_keys() && !mapping {
            self.patch_keys(ui, show);
        }
        let wide = ui.available_width() >= NARROW;
        self.find_program_room(ui.available_size(), wide);
        crate::shell::columns(
            self,
            ui,
            &mut (&mut *show, setup),
            crate::shell::Sides::new("Browser", "Inspector"),
            |app, ui, (show, _)| app.browser(ui, show),
            |app, ui, (show, _)| app.side(ui, show),
            |app, ui, (show, _)| app.middle(ui, show, wide),
        );
        self.drag_tag(ui, show);
    }

    /// Perform's context keys: ⌫ clears the picked clip, Esc ends Map mode or drops the cue and the
    /// pick, / goes to the browser's search. ⌫ and Esc are the patch's while the pane under the deck has the keys.
    fn perform_keys(&mut self, ui: &Ui, show: &mut Show) {
        if ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) || self.keyboard {
            return;
        }
        let (delete, escape, find, master) = ui.input(|input| {
            (
                input.modifiers.is_none() && (input.key_pressed(Key::Backspace) || input.key_pressed(Key::Delete)),
                input.modifiers.is_none() && input.key_pressed(Key::Escape),
                // "/" is Shift+7 on a German keyboard; Shift+/ elsewhere arrives as "?", not Slash
                (input.modifiers.is_none() || input.modifiers == egui::Modifiers::SHIFT) && input.key_pressed(Key::Slash),
                input.modifiers.is_none() && input.key_pressed(Key::M) && self.prefs.master_layer,
            )
        });
        let pane = self.pane_has_keys();
        if master {
            // the node's inspector lies over the Master panel, so there M shows it whatever was under
            let shown = self.inspect == Inspect::Composition && !pane;
            self.inspect = if shown { Inspect::Layer } else { Inspect::Composition };
            self.pane_clicked = false;
        }
        let delete = delete && !pane;
        if delete && self.clip_picked.is_some() {
            self.clear_clips(show, &self.picked_clips());
        } else if delete && let Some(at) = self.master_picked.take().filter(|at| *at < show.effects.len()) {
            let gone = show.effects.remove(at);
            self.say(Ok(format!("Removed {} from the master. ⌘Z undoes.", gone.kind)));
        }
        if escape {
            if self.map_mode {
                self.map_mode = false;
            } else if !pane {
                (self.cue, self.clip_picked, self.master_picked) = (None, None, None);
                self.also_picked.clear();
            }
        }
        if find {
            ui.memory_mut(|memory| memory.request_focus(Id::unique(BROWSER_FIND)));
        }
    }

    /// After layers, groups, columns or decks were renumbered (`before` is the layers' and groups'
    /// ids from before): what points into the deck follows. A mapping of a deleted layer, group or
    /// column is parked, and comes back with it on undo; one of a deleted deck is dropped.
    pub fn restructure(&mut self, moved: crate::structure::Moved, before: &crate::structure::Ids, show: &Show) {
        let groups = before.groups.iter().map(|id| show.groups.iter().position(|group| group.id == *id)).collect::<Vec<_>>();
        self.follow(moved, before, &groups, show);
    }

    /// What `restructure` and `replaced` do; `groups` is where each group of before went.
    fn follow(&mut self, moved: crate::structure::Moved, before: &crate::structure::Ids, groups: &[Option<usize>], show: &Show) {
        self.follow_mappings(&moved, before, groups);
        if moved == crate::structure::Moved::Nothing {
            return;
        }
        self.cut = true;
        let slot = |at: Slot| Some((moved.layer(at.0)?, moved.column(at.1)?));
        self.selected = moved.layer(self.selected).unwrap_or(0).min(show.layers.len().saturating_sub(1));
        (self.clip_picked, self.cue) = (self.clip_picked.and_then(slot), self.cue.and_then(slot));
        self.also_picked = std::mem::take(&mut self.also_picked).into_iter().filter_map(slot).collect();
        (self.patch_at, self.patch_back) = (slot(self.patch_at).unwrap_or((0, 0)), self.patch_back.and_then(slot));
        self.started_blank = std::mem::take(&mut self.started_blank).into_iter().filter_map(slot).collect();
        (self.queued, self.renaming) = (Vec::new(), None);
        self.forget_pictures();
        if let Inspect::Group(group) = self.inspect
            && group >= show.groups.len()
        {
            self.inspect = Inspect::Layer;
        }
    }

    /// Mappings follow their layers, groups and columns; those of one now gone are parked
    /// (`return_parked` brings them back), those of a deck gone are dropped.
    fn follow_mappings(&mut self, moved: &crate::structure::Moved, before: &crate::structure::Ids, groups: &[Option<usize>]) {
        use crate::controls::{Owner, Parked};
        let rows = self.mappings.len();
        let (mut parked, mut dropped) = (0, 0);
        let mut row = 0;
        let mut kept = Vec::with_capacity(rows);
        for mut mapping in std::mem::take(&mut self.mappings) {
            row += 1;
            // the built-in column keys fire columns by position, whatever is in them
            if mapping.builtin.is_some() {
                kept.push(mapping);
                continue;
            }
            let target = mapping.target;
            let gone = if let Some(group) = target.group() {
                match groups.get(group).copied().flatten() {
                    Some(at) => {
                        mapping.target = target.at(at);
                        None
                    }
                    None => before.groups.get(group).copied().map(Owner::Group),
                }
            } else {
                match target.moved(moved) {
                    Some(moved) => {
                        mapping.target = moved;
                        None
                    }
                    None => {
                        let layer = target.layer().filter(|layer| moved.layer(*layer).is_none());
                        let column = target.column().filter(|column| moved.column(*column).is_none());
                        match (layer, column) {
                            (Some(layer), _) => before.layers.get(layer).copied().map(Owner::Layer),
                            (_, Some(column)) => before.columns.get(column).copied().map(Owner::Column),
                            _ => {
                                dropped += 1; // a deck: nothing to bring it back by
                                continue;
                            }
                        }
                    }
                }
            };
            match gone {
                // an id of 0 names nothing that could come back (every show is mended)
                Some(Owner::Layer(0) | Owner::Group(0) | Owner::Column(0)) => dropped += 1,
                Some(owner) => {
                    parked += 1;
                    self.parked.push(Parked { row: row - 1, mapping, owner });
                }
                None => kept.push(mapping),
            }
        }
        self.mappings = kept;
        if self.mappings.len() != rows {
            // they are row numbers
            (self.learning, self.conflict, self.mapping_picked) = (None, None, None);
        }
        if parked + dropped > 0 {
            let undo = if parked > 0 { "; they come back with it" } else { "" };
            self.say(Ok(format!("{} mapping(s) removed with what they controlled{undo}", parked + dropped)));
        }
    }

    /// Parked mappings whose layer, group or column is in the show again go back to their rows,
    /// the lowest first, so each lands where it was.
    fn return_parked(&mut self, show: &Show) {
        use crate::controls::Owner;
        let now = crate::structure::Ids::of(show);
        self.return_parked_to(|parked| {
            let target = parked.mapping.target;
            Some(match parked.owner {
                Owner::Layer(id) => target.at(now.layers.iter().position(|now| *now == id)?),
                Owner::Group(id) => target.at(now.groups.iter().position(|now| *now == id)?),
                Owner::Column(id) => target.at_column(now.columns.iter().position(|now| *now == id)?),
                // `follow_objects` and `follow_patch_values` bring these back
                Owner::Object(_) | Owner::Child(_) | Owner::PatchValue { .. } => return None,
            })
        });
    }

    /// After the show was replaced by another version of itself (undo, the Agent's Keep and
    /// Undo): what points into the deck follows its layers as `Show::match_layers` finds them
    /// (by id, then name), its groups as `Show::match_groups` does and its columns by id.
    /// Mappings of a layer, group or column gone are parked, so redo brings them back as undo does.
    pub fn replaced(&mut self, old: &Show, show: &Show) {
        use crate::structure::{Ids, Moved};
        let identity = |map: &[Option<usize>], len: usize| map.len() == len && map.iter().enumerate().all(|(index, at)| *at == Some(index));
        let map = old.match_layers(show);
        let moved = if identity(&map, show.layers.len()) { Moved::Nothing } else { Moved::Layers(map) };
        let before = Ids::of(old);
        self.follow(moved, &before, &old.match_groups(show), show);
        // then the columns, from where the layers and groups are now
        let now = Ids::of(show);
        let columns: Vec<Option<usize>> =
            before.columns.iter().map(|id| now.columns.iter().position(|now| *id != 0 && now == id)).collect();
        if !identity(&columns, now.columns.len()) {
            let between = Ids { columns: before.columns, ..now };
            let groups: Vec<Option<usize>> = (0..show.groups.len()).map(Some).collect();
            self.follow(Moved::Columns(columns), &between, &groups, show);
        }
        self.return_parked(show);
    }

    /// After another show was loaded in (Open, New, Recover): nothing that pointed into the old
    /// one means anything, but mappings stay, since a controller layout fits any show by position.
    pub fn loaded(&mut self) {
        self.parked.clear(); // its ids name the old show's layers
        self.jam.night.loaded();
        self.three.loaded = true;
        self.three.forget_imports();
        // ids repeat across shows: another show's model must not open paused, nor Back write the old
        // show's source into this one's
        self.three.held = None;
        self.three.jam.forget();
        (self.selected, self.cue, self.clip_picked, self.queued, self.renaming, self.cut) = (0, None, None, Vec::new(), None, true);
        self.started_blank.clear();
        self.also_picked.clear();
        self.master_picked = None;
        // looks picked from the old show mean nothing in this one
        (self.jam.trail, self.jam.ahead, self.jam.held, self.jam.queued) = (Vec::new(), Vec::new(), Vec::new(), None);
        // layer ids of another show may be this one's
        self.jam.played.clear();
        // by id too, and another show's ids start again (Jam autopilot then waits for a new layer)
        self.jam.layer = None;
        self.forget_pictures();
        // the new show's pads that were on come on again (lights desk, Decided 9)
        self.rigging.restore_pads = true;
    }

    /// Put a finished rename into the show.
    pub fn apply_rename(&mut self, show: &mut Show) {
        let Some((what, text)) = self.renamed.take() else { return };
        let text = text.trim().to_string();
        match what {
            Rename::Layer(index) => {
                if let Some(layer) = show.layers.get_mut(index).filter(|_| !text.is_empty()) {
                    layer.name = text;
                }
            }
            Rename::Group(index) => {
                if let Some(group) = show.groups.get_mut(index).filter(|_| !text.is_empty()) {
                    group.name = text;
                }
            }
            Rename::Deck(index) => crate::structure::rename_deck(show, index, text),
            Rename::Favourite(index) => self.rename_favourite(index, text),
            Rename::Folder(id) => self.rename_folder(id, text),
            Rename::FolderItem(id, at) => self.rename_filed(id, at, text),
            Rename::Object(id) => {
                if let Some(object) = show.object_mut(id).filter(|_| !text.is_empty()) {
                    object.name = text.clone();
                    // its clips are called by its name, which `mend` finds a lost id by
                    show.relabel_object_clips(id, &text);
                }
            }
            Rename::Clip((layer, column)) => {
                if let Some(clip) = show.layers.get_mut(layer).and_then(|layer| layer.clips.get_mut(column)?.as_mut()) {
                    clip.name = None;
                    clip.name = (!text.is_empty() && text != clip.title()).then_some(text);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_names_letters_in_order_and_folders() {
        use crate::widgets::fuzzy;
        assert!(fuzzy("tun bd", "Tunnel bend", "Tunnels"));
        assert!(fuzzy("Mirror", "Kaleido", "Mirror"));
        assert!(fuzzy("glitch", "Slice glitch", "Stylize"));
        // letters in order must start at a word, or every long name matches everything
        assert!(!fuzzy("ndl", "Tunnel", "Tunnels"));
        assert!(!fuzzy("chase", "Chromatic aberration", "Stylize"));
    }

    #[test]
    fn every_source_and_effect_is_in_one_folder() {
        for index in 0..clips::SOURCES {
            assert_eq!(
                SOURCE_FOLDERS.iter().filter(|(_, _, names)| names.contains(&source_name(index))).count(),
                1,
                "{}",
                source_name(index)
            );
        }
        for def in EFFECTS {
            assert_eq!(EFFECT_FOLDERS.iter().filter(|(_, _, names)| names.contains(&def.name)).count(), 1, "{}", def.name);
        }
    }

    #[test]
    fn every_folder_is_alphabetical() {
        for (folder, _, names) in SOURCE_FOLDERS.iter().chain(EFFECT_FOLDERS) {
            assert!(names.is_sorted_by_key(|name| name.to_lowercase()), "{folder}: {names:?}");
        }
    }
}
