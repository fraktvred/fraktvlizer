//! 3D sources: one object with its children, kept once in the show (`Show::objects`) and played by
//! any number of clips (`Clip::object`), so every clip follows an edit (user, 2026-11-19). Plain data
//! like the rest of the show; meshes are the engine's, never in here.

use serde::{Deserialize, Serialize};

use crate::{Clip, Param, Reading, Show};

/// The object's own values (the 3D tab's Placement), by position: where the whole result of its
/// children sits in front of the fixed camera.
pub const PLACEMENT: [(&str, f32); 7] =
    [("Size", 0.5), ("X", 0.5), ("Y", 0.5), ("Depth", 0.5), ("Turn", 0.5), ("Tilt", 0.5), ("Roll", 0.5)];

/// The object's own value after `PLACEMENT`, by position in mappings, Show in Perform and the
/// Agent: the thickness of text or an SVG (`Body::Text`'s depth), a crazy shape's Shape
/// (`Body::Crazy`), a Generative source's Drift. A common shape or a model has none.
pub const DEPTH_VALUE: usize = PLACEMENT.len();

/// The common shapes, in the New panel's order. Stored by name: renaming one orphans saved objects.
pub const SHAPES: [&str; 8] = ["Cube", "Sphere", "Torus", "Cone", "Cylinder", "Pyramid", "Icosa", "Plane"];

/// A kind of source made by a formula: its name (stored, so renaming one orphans saved objects),
/// `about` for people (the New panel's Info text; every *Name* is one of its values) and `look`
/// for the Agent.
pub struct SourceDef {
    pub name: &'static str,
    pub about: &'static str,
    pub look: &'static str,
}

/// The crazy shapes, in the New panel's order: each made by a formula with one own value, Shape,
/// that reshapes it (`Body::Crazy`).
pub const CRAZY: [SourceDef; 8] = [
    SourceDef {
        name: "Torus knot",
        about: "A tube knotted round a ring. *Shape* picks how many times it winds: from the trefoil to a dense braid.",
        look: "a white tube knotted round a ring; Shape steps its windings from a trefoil (2, 3) to a dense (5, 6) braid",
    },
    SourceDef {
        name: "Möbius",
        about: "A band with one half twist: one side, one edge. *Shape* sets how wide the band is.",
        look: "a white Möbius band lying flat; Shape widens it from a thin ribbon to a broad band",
    },
    SourceDef {
        name: "Spike ball",
        about: "A ball covered in spikes. *Shape* sets how long the spikes are, from bumps to long needles.",
        look: "a white ball with 42 spikes; Shape grows them from bumps to long needles",
    },
    SourceDef {
        name: "3D cross",
        about: "Three bars crossing at right angles in the middle: a plus on every axis. *Shape* sets how thick the bars are.",
        look: "three white square bars crossing in the middle, a plus seen from every side; Shape thickens the bars",
    },
    SourceDef {
        name: "Blob",
        about: "A soft ball pushed out in lumps. *Shape* sets how lumpy it is, from nearly round to knobbly.",
        look: "a white lumpy ball; Shape makes the lumps more and deeper",
    },
    SourceDef {
        name: "Spring",
        about: "A coiled wire standing upright. *Shape* sets how many coils it has.",
        look: "a white coil spring standing upright; Shape adds coils, 2 to 8",
    },
    SourceDef {
        name: "Shell",
        about: "A spiral seashell growing from its tip. *Shape* sets how many turns it makes.",
        look: "a white spiral seashell, tip up; Shape adds turns to its spiral",
    },
    SourceDef {
        name: "Crystal",
        about: "A cluster of six-sided crystals with pointed tips, growing from one base. *Shape* sets how many grow.",
        look: "a white cluster of six-sided pointed crystals fanning up from one base; Shape grows it from 3 to 12",
    },
];

/// The Generative sources, in the New panel's order: sculptures grown by a formula from a Seed
/// (`Body::Generative`).
pub const GENERATIVE: [SourceDef; 4] = [
    SourceDef {
        name: "Strands",
        about: "Thousands of thin curves bursting out every way, short and long, curled by a swirling flow. Heavy on the GPU.",
        look: "a white burst of thousands of hair-thin curves shooting out every way, short and long, curling as they go",
    },
    SourceDef {
        name: "Ribbons",
        about: "A few wide bands looping along one swirling flow. Heavy on the GPU.",
        look: "a few white flat ribbons, 3 to 12, looping along one swirling flow",
    },
    SourceDef {
        name: "Coral",
        about: "A branching growth from one stem, like coral or a bare tree. Heavy on the GPU.",
        look: "a white coral or bare tree: one stem branching again and again into thin tips",
    },
    SourceDef {
        name: "Shards",
        about: "A burst of sharp splinters flying out from the middle. Heavy on the GPU.",
        look: "a white burst of sharp thin splinters flying out from the middle, frozen",
    },
];

/// A crazy shape's Shape is built in this many steps (and the one at either end): each step is a
/// mesh built on the "model" thread, so a modulated Shape builds each step once, not every frame.
/// shortcut: a sweep of every step is 17 meshes against the engine's 24 kept (`ready_mesh`); the
/// pictures engine already holds 20 once New was open, so there a modulated Shape builds again on
/// every sweep, and so do two at once anywhere; keep meshes per object if that shows.
pub const SHAPE_STEPS: f32 = 16.0;

/// How placement value `index` reads: the three turns in degrees about the middle.
pub fn placement_reading(index: usize) -> Reading {
    match index {
        4..=6 => Reading::Range { min: -180.0, max: 180.0 },
        _ => Reading::Plain,
    }
}

/// A 3D source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Object {
    /// Which object this is; clips name it by this. From `Show::fresh_id`: keep it as it is, and
    /// leave it out of a new object.
    #[serde(default)]
    pub id: u32,
    pub name: String,
    /// What it draws.
    pub body: Body,
    /// `PLACEMENT`'s values, by position; missing ones use the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placement: Vec<Param>,
    /// Presets attached to it, run top to bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Child>,
    /// The placement values shown as sliders on its clips in Perform, by position.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<usize>,
    /// A common shape's Subdivision, a whole number 0 to `MOST_SUBDIVISION`: its grid is made this
    /// many times finer again each way, for deforms with more detail; its lines stay as they are.
    /// Each step is a mesh build, so a plain number, never modulated, mapped or changed by Jam (user, 2026-11-20).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub subdivision: f32,
    /// Texture: how far it goes from its Surface's look (white, or the Surface's colours) to its file's
    /// own colours under the Light, 0..1 (user, 2026-11-20). An own value (`DEPTH_VALUE`) of a body with
    /// a file's materials (`Object::textured`). 0 where a file leaves it out, so shows from before look as
    /// they did; a new model starts at 1.
    #[serde(default = "untextured", skip_serializing_if = "is_untextured")]
    pub texture: Param,
    /// The depth camera's Kinect, by serial number (`kinects`); None is the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// The depth camera's People, its own value after Colours: at 0.5 and up its cloud holds only the people the
    /// people finder found (`depth::newest_cloud`). Off where a file leaves it out.
    #[serde(default = "untextured", skip_serializing_if = "is_untextured")]
    pub people: Param,
    /// Pivot from file (user, 2026-12-12): a model (`Body::File`, `Body::Model`) keeps its file's origin as its
    /// middle, so Spin and the other turns go round the pivot it was made with; off, it is centred on its bounds.
    /// A mesh build, so a plain switch; other bodies ignore it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_pivot: bool,
}

fn untextured() -> Param {
    Param::new(0.0)
}

fn is_untextured(value: &Param) -> bool {
    *value == untextured()
}

/// The most a common shape is subdivided (`Object::subdivision`): ×4 each way, about 150k triangles on a Sphere.
pub const MOST_SUBDIVISION: f32 = 3.0;

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// The mesh an object draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Body {
    /// One of `SHAPES`, by name.
    Shape(String),
    /// A model file (`.glb`, `.gltf`, `.obj`) by its path, read on a thread (`model.rs`).
    File(String),
    /// One of `BUNDLED`, by name: a model that comes with the app, read as a file is.
    Model(String),
    /// 3D text (`extrude.rs`): fixed words (no `{time}`; user, 2026-11-19), a bundled font's name
    /// or a font file's path, and its Depth, Bevel and Spacing 0..1. Depth can be modulated (it
    /// scales the mesh); Bevel and Spacing build the mesh again, so they are plain numbers.
    Text {
        words: String,
        font: String,
        #[serde(deserialize_with = "crate::shapes::number_or_param")]
        depth: Param,
        bevel: f32,
        spacing: f32,
    },
    /// An SVG file made solid, by its path, with its Depth (modulated, as text's) and Bevel 0..1.
    Svg {
        path: String,
        #[serde(deserialize_with = "crate::shapes::number_or_param")]
        depth: Param,
        bevel: f32,
    },
    /// One of `CRAZY`, by name, and its Shape 0..1 (modulated; built in `SHAPE_STEPS`).
    Crazy { name: String, shape: Param },
    /// One of `GENERATIVE`, by name. Seed, Density and Swirl 0..1 each build the mesh again, so
    /// they are plain numbers (as Bevel is); Drift is a value (modulated, mapped, shown in Perform):
    /// how far its parts turn on a slow fixed-rate path, 0 holds it still.
    Generative { name: String, seed: f32, density: f32, swirl: f32, drift: Param },
    /// An Azure Kinect's depth as a cloud of points joined into a surface, made again each frame
    /// (`cloud.rs`).
    DepthCamera,
}

impl Body {
    /// The file it is read from (a model, an SVG, or text's font file); a bundled font or the
    /// bundled logo is no file.
    pub fn path(&self) -> Option<&str> {
        match self {
            Body::Svg { path, .. } if path == crate::LOGO => None,
            Body::File(path) | Body::Svg { path, .. } => Some(path),
            Body::Text { font, .. } if !crate::FONTS.contains(&font.as_str()) => Some(font),
            Body::Shape(_) | Body::Model(_) | Body::Text { .. } | Body::Crazy { .. } | Body::Generative { .. } | Body::DepthCamera => None,
        }
    }
}

/// A preset attached to an object, shaped like an `Effect`: shows store presets by name and their
/// values by position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Child {
    /// Which child this is, from `Show::fresh_id`, so a mapping set aside with it comes back on undo:
    /// keep it as it is, and leave it out of a new child.
    #[serde(default)]
    pub id: u32,
    /// The preset's name.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// Off (the eye closed): kept in the tree, not drawn, costs nothing.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub enabled: bool,
    /// Its values shown as sliders on the object's clips in Perform, by position.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<usize>,
}

fn on() -> bool {
    true
}
fn is_on(value: &bool) -> bool {
    *value
}

impl Object {
    /// A new object drawing the common shape `name`, at the default placement, with no children.
    pub fn shape(name: &str) -> Object {
        Object {
            id: Show::fresh_id(),
            name: name.into(),
            body: Body::Shape(name.into()),
            placement: PLACEMENT.iter().map(|(_, default)| Param::new(*default)).collect(),
            children: Vec::new(),
            shown: Vec::new(),
            subdivision: 0.0,
            texture: untextured(),
            device: None,
            people: untextured(),
            own_pivot: false,
        }
    }

    /// A new object drawing the model file at `path`, named after the file, at the default
    /// placement; a Clip child where the file has animations (`info`), which it plays.
    pub fn file(path: &str, info: &crate::ModelInfo) -> Object {
        let name = std::path::Path::new(path).file_stem().map_or_else(|| "Model".into(), |stem| stem.to_string_lossy().into_owned());
        let mut object = Object { body: Body::File(path.into()), texture: Param::new(1.0), ..Object::shape(&name) };
        object.name = name;
        if !info.clips.is_empty() {
            object.children.extend(crate::Child::new("Clip"));
        }
        object
    }

    /// 3D text of `words` in Russo One, at the New panel's Depth 0.4, Bevel 0.15, Spacing 0.1.
    pub fn text(words: &str) -> Object {
        let body = Body::Text { words: words.into(), font: "Russo One".into(), depth: Param::new(0.4), bevel: 0.15, spacing: 0.1 };
        Object { body, ..Object::shape(words) }
    }

    /// The crazy shape `name` (one of `CRAZY`) at Shape 0.5.
    pub fn crazy(name: &str) -> Object {
        Object { body: Body::Crazy { name: name.into(), shape: Param::new(0.5) }, ..Object::shape(name) }
    }

    /// The Generative source `name` (one of `GENERATIVE`) at Seed 0.5, Density 0.5, Swirl 0.5, Drift 0.3.
    pub fn generative(name: &str) -> Object {
        let body = Body::Generative { name: name.into(), seed: 0.5, density: 0.5, swirl: 0.5, drift: Param::new(0.3) };
        Object { body, ..Object::shape(name) }
    }

    /// An Azure Kinect's depth as a cloud of points (`Body::DepthCamera`).
    pub fn depth_camera() -> Object {
        Object { body: Body::DepthCamera, ..Object::shape("Depth camera") }
    }

    /// The bundled model `name` (one of `BUNDLED`), showing its own colours.
    pub fn model(name: &str) -> Object {
        Object { body: Body::Model(name.into()), texture: Param::new(1.0), ..Object::shape(name) }
    }

    /// The SVG file at `path` (or `LOGO`) made solid, named after the file. Depth 0.15: thicker
    /// read as a block, the drawing lost (user, 2026-11-20).
    pub fn svg(path: &str) -> Object {
        let name = std::path::Path::new(path).file_stem().map_or_else(|| "SVG".into(), |stem| stem.to_string_lossy().into_owned());
        Object { body: Body::Svg { path: path.into(), depth: Param::new(0.15), bevel: 0.1 }, ..Object::shape(&name) }
    }

    /// The file it draws (a model, an SVG, or text's font file), which the show's media lists,
    /// marks missing, relinks and collects. A bundled font is no file.
    pub fn path(&self) -> Option<&str> {
        self.body.path()
    }

    /// Point it at another file of its kind (a relink, Replace file…).
    pub fn set_path(&mut self, new: &str) {
        match &mut self.body {
            Body::File(path) | Body::Svg { path, .. } => *path = new.into(),
            Body::Text { font, .. } if !crate::FONTS.contains(&font.as_str()) => *font = new.into(),
            Body::Shape(_) | Body::Model(_) | Body::Text { .. } | Body::Crazy { .. } | Body::Generative { .. } | Body::DepthCamera => {}
        }
    }

    /// Its own value `index` (`PLACEMENT`'s, then `DEPTH_VALUE`) with its name and default, where it has it.
    pub fn own_value(&mut self, index: usize) -> Option<(&'static str, f32, &mut Param)> {
        if let Some((name, default)) = PLACEMENT.get(index) {
            self.placement.resize_with(PLACEMENT.len(), || Param::new(0.5));
            return Some((name, *default, &mut self.placement[index]));
        }
        let name = self.own_name(index)?;
        match &mut self.body {
            Body::Text { depth, .. } if index == DEPTH_VALUE => Some((name, 0.4, depth)),
            Body::Svg { depth, .. } if index == DEPTH_VALUE => Some((name, 0.15, depth)),
            Body::Crazy { shape, .. } if index == DEPTH_VALUE => Some((name, 0.5, shape)),
            Body::Generative { drift, .. } if index == DEPTH_VALUE => Some((name, 0.3, drift)),
            Body::File(_) | Body::Model(_) if index == DEPTH_VALUE => Some((name, 1.0, &mut self.texture)),
            // white until asked: the colours need the Kinect's own colour camera as the Camera source
            Body::DepthCamera if index == DEPTH_VALUE => Some((name, 0.0, &mut self.texture)),
            Body::DepthCamera if index == DEPTH_VALUE + 1 => Some((name, 0.0, &mut self.people)),
            _ => None,
        }
    }

    /// Whether its body can have colours of its own (a model file's materials, the depth camera's colour
    /// camera), which Texture (the depth camera's Colours) shows.
    pub fn textured(&self) -> bool {
        matches!(self.body, Body::File(_) | Body::Model(_) | Body::DepthCamera)
    }

    /// The name of its own value `index`: Placement's, then Depth (text, an SVG), Shape (a crazy shape), Drift
    /// (Generative) or Texture (a model file).
    pub fn own_name(&self, index: usize) -> Option<&'static str> {
        if let Some((name, _)) = PLACEMENT.get(index) {
            return Some(name);
        }
        match self.body {
            Body::Text { .. } | Body::Svg { .. } if index == DEPTH_VALUE => Some("Depth"),
            Body::Crazy { .. } if index == DEPTH_VALUE => Some("Shape"),
            Body::Generative { .. } if index == DEPTH_VALUE => Some("Drift"),
            Body::File(_) | Body::Model(_) if index == DEPTH_VALUE => Some("Texture"),
            Body::DepthCamera if index == DEPTH_VALUE => Some("Colours"),
            Body::DepthCamera if index == DEPTH_VALUE + 1 => Some("People"),
            _ => None,
        }
    }

    /// How many own values it has: `PLACEMENT`'s, and Depth for text or an SVG, Shape for a crazy shape,
    /// Drift for Generative, Texture for a model file, Colours and People for the depth camera.
    pub fn own_values(&self) -> usize {
        match self.body {
            Body::DepthCamera => DEPTH_VALUE + 2,
            Body::Text { .. } | Body::Svg { .. } | Body::Crazy { .. } | Body::Generative { .. } | Body::File(_) | Body::Model(_) => {
                DEPTH_VALUE + 1
            }
            Body::Shape(_) => PLACEMENT.len(),
        }
    }

    /// Placement value `index` as stored, or its default.
    pub fn placement(&self, index: usize) -> &Param {
        static DEFAULTS: std::sync::OnceLock<Vec<Param>> = std::sync::OnceLock::new();
        let defaults = DEFAULTS.get_or_init(|| PLACEMENT.iter().map(|(_, default)| Param::new(*default)).collect());
        self.placement.get(index).unwrap_or(&defaults[index.min(PLACEMENT.len() - 1)])
    }
}

impl Clip {
    /// A clip playing `object`, labelled with its name. No params: an object named like a generator
    /// must not take that generator's.
    pub fn of_object(object: &Object) -> Clip {
        Clip { object: Some(object.id), params: Vec::new(), ..Clip::new(&object.name) }
    }
}

impl Show {
    pub fn object(&self, id: u32) -> Option<&Object> {
        self.objects.iter().find(|object| object.id == id)
    }

    pub fn object_mut(&mut self, id: u32) -> Option<&mut Object> {
        self.objects.iter_mut().find(|object| object.id == id)
    }

    /// Every clip slot of the show, the deck shown (the layers) and every other deck.
    pub(crate) fn every_slot(&mut self) -> impl Iterator<Item = &mut Option<Clip>> {
        let shown = self.deck;
        let others = self
            .decks
            .iter_mut()
            .enumerate()
            .filter(move |(index, _)| *index != shown)
            .flat_map(|(_, deck)| deck.clips.iter_mut().flatten());
        self.layers.iter_mut().flat_map(|layer| layer.clips.iter_mut()).chain(others)
    }

    /// How many slots, on every deck, play object `id` as a 3D clip: the ones deleting it empties. A patch showing it
    /// through a 3D object node is not counted; it keeps its patch and draws black (`delete_object`).
    pub fn object_users(&self, id: u32) -> usize {
        let shown = self.deck;
        let others = self.decks.iter().enumerate().filter(|(index, _)| *index != shown).flat_map(|(_, deck)| deck.clips.iter().flatten());
        self.layers.iter().flat_map(|layer| layer.clips.iter()).chain(others).flatten().filter(|clip| clip.object == Some(id)).count()
    }

    /// Delete object `id` and empty every slot playing it, on every deck, stopping the layers that
    /// play or hold it: one edit, so one undo brings the object and its clips back. Returns how many
    /// slots it emptied. A patch's 3D object node of it keeps its patch and draws black.
    pub fn delete_object(&mut self, id: u32) -> usize {
        self.objects.retain(|object| object.id != id);
        self.forget_object_nodes(|object| object == id);
        self.empty_slots(|clip| clip.object == Some(id))
    }

    /// Let every patch's 3D object node (every deck, held clips too) whose object `gone` says goes draw nothing, so
    /// an id handed out again later (`Show::fresh_id` counts per run) never brings another object into it.
    /// shortcut: an object `mend` gives a fresh id (an Agent's new one, id 0) loses its nodes, which have no label to
    /// be found by as clips are; keep `mend`'s old and new ids and re-point them if the Agent comes to build these.
    fn forget_object_nodes(&mut self, gone: impl Fn(u32) -> bool) {
        let forget = |clip: &mut Clip| {
            let nodes = clip.patch.iter_mut().flat_map(|patch| patch.nodes.iter_mut());
            for node in nodes.filter(|node| node.object.is_some_and(&gone)) {
                node.object = None;
            }
        };
        self.every_slot().flatten().for_each(forget);
        self.layers.iter_mut().filter_map(|layer| layer.held.as_mut()).for_each(|held| forget(&mut held.clip));
    }

    /// Label every clip of object `id` (every deck, held ones too) with `name`, as a rename does:
    /// `mend` finds a clip that lost its id by that label.
    pub fn relabel_object_clips(&mut self, id: u32, name: &str) {
        for slot in self.every_slot().flatten().filter(|clip| clip.object == Some(id)) {
            slot.generator = name.into();
        }
        for held in self.layers.iter_mut().filter_map(|layer| layer.held.as_mut()).filter(|held| held.clip.object == Some(id)) {
            held.clip.generator = name.into();
        }
    }

    /// Empty every slot whose clip `gone` says goes, and stop what plays or holds one.
    fn empty_slots(&mut self, gone: impl Fn(&Clip) -> bool) -> usize {
        for layer in &mut self.layers {
            if layer.playing.and_then(|column| layer.clips.get(column)?.as_ref()).is_some_and(&gone) {
                layer.playing = None;
            }
            if layer.held.as_ref().is_some_and(|held| gone(&held.clip)) {
                layer.held = None;
            }
        }
        let mut emptied = 0;
        for slot in self.every_slot() {
            if slot.as_ref().is_some_and(&gone) {
                *slot = None;
                emptied += 1;
            }
        }
        emptied
    }

    /// A copy of object `id` that is its own: a new id for it and its children, named "… copy",
    /// placed after it. Returns the copy's id.
    pub fn duplicate_object(&mut self, id: u32) -> Option<u32> {
        let at = self.objects.iter().position(|object| object.id == id)?;
        let mut copy = self.objects[at].clone();
        copy.id = Show::fresh_id();
        copy.name = format!("{} copy", copy.name);
        for child in &mut copy.children {
            child.id = Show::fresh_id();
        }
        let new = copy.id;
        self.objects.insert(at + 1, copy);
        Some(new)
    }

    /// `mend`'s part for objects: a clip naming no object is pointed at the one named as its label
    /// (an Agent answer that lost the id), else its slot is emptied.
    pub(crate) fn mend_objects(&mut self) {
        let objects: Vec<(u32, String)> = self.objects.iter().map(|object| (object.id, object.name.clone())).collect();
        let exists = |id: u32| objects.iter().any(|(have, _)| *have == id);
        let repoint = |clip: &mut Clip| {
            if clip.object.is_some_and(|id| !exists(id))
                && let Some((found, _)) = objects.iter().find(|(_, name)| *name == clip.generator)
            {
                clip.object = Some(*found);
            }
        };
        for slot in self.every_slot().flatten() {
            repoint(slot);
        }
        for held in self.layers.iter_mut().filter_map(|layer| layer.held.as_mut()) {
            repoint(&mut held.clip);
        }
        self.empty_slots(|clip| clip.object.is_some_and(|id| !exists(id)));
        self.forget_object_nodes(|id| !exists(id));
        for object in &mut self.objects {
            let finite = |x: &mut f32| *x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
            match &mut object.body {
                Body::Text { depth, bevel, spacing, .. } => {
                    depth.mend();
                    [bevel, spacing].into_iter().for_each(finite);
                }
                Body::Svg { depth, bevel, .. } => {
                    depth.mend();
                    finite(bevel);
                }
                Body::Crazy { shape, .. } => shape.mend(),
                Body::Generative { seed, density, swirl, drift, .. } => {
                    drift.mend();
                    [seed, density, swirl].into_iter().for_each(finite);
                }
                Body::Shape(_) | Body::File(_) | Body::Model(_) | Body::DepthCamera => {}
            }
            object.subdivision = if object.subdivision.is_finite() { object.subdivision.clamp(0.0, MOST_SUBDIVISION).round() } else { 0.0 };
            object.placement.truncate(PLACEMENT.len());
            let own = object.own_values();
            object.shown.retain(|at| *at < own);
            object.placement.iter_mut().for_each(Param::mend);
            object.texture.mend();
            // a row of a preset this build no longer has goes (Bounce, removed 2026-11-20): it would draw
            // nothing and show in the tree as a row of nothing
            object.children.retain(|child| crate::preset(&child.kind).is_some());
            // one Surface and one Light: the first of each stays (an Agent answer or a file with two)
            let mut seen = Vec::new();
            object.children.retain(|child| match crate::preset(&child.kind).map(|def| def.kind).filter(|kind| kind.one_only()) {
                Some(kind) if seen.contains(&kind) => false,
                Some(kind) => {
                    seen.push(kind);
                    true
                }
                None => true,
            });
            for child in &mut object.children {
                child.shown.retain(|at| *at < child.params.len());
                child.params.iter_mut().for_each(Param::mend);
                // Beads from before Spacing and Solid: Size set how far apart they sat, which Spacing
                // Size / 2 keeps (`three::bead_spacing`), and the solid showed. Below Size 0.11 they were
                // held to 20 000, as Spacing 0.056 holds them
                if child.kind == "Beads" && child.params.len() == 4 {
                    let spacing = (child.params[1].value / 2.0).max(0.056);
                    child.params.extend([Param::new(spacing), Param::new(1.0)]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deck, Layer};

    fn show_with_cube() -> (Show, u32) {
        let cube = Object::shape("Cube");
        let id = cube.id;
        let clip = Clip::of_object(&cube);
        let mut show = Show {
            objects: vec![cube, Object::shape("Torus")],
            layers: vec![
                Layer { clips: vec![Some(clip.clone()), Some(Clip::new("Plasma"))], ..Layer::new("A", 2) },
                Layer { clips: vec![None, Some(clip.clone())], ..Layer::new("B", 2) },
            ],
            decks: vec![
                Deck { name: "Shown".into(), clips: Vec::new(), autopilot: Vec::new() },
                Deck { name: "Other".into(), clips: vec![vec![Some(clip.clone()), None]], autopilot: Vec::new() },
            ],
            ..Show::new()
        };
        (show.layers[0].playing, show.layers[1].playing) = (Some(0), Some(1));
        show.number_columns();
        (show, id)
    }

    /// Two clips play one object; deleting it empties both and the hidden deck's, stops their layers,
    /// and the show before (what undo keeps) has all of it back.
    #[test]
    fn deleting_an_object_empties_its_clips_on_every_deck() {
        let (mut show, id) = show_with_cube();
        assert_eq!(show.object_users(id), 3);
        let before = show.clone();
        assert_eq!(show.delete_object(id), 3);
        assert!(show.object(id).is_none() && show.objects.len() == 1);
        assert_eq!(show.layers[0].clips, [None, Some(Clip::new("Plasma"))]);
        assert_eq!((show.layers[0].playing, show.layers[1].playing), (None, None));
        assert_eq!(show.decks[1].clips[0][0], None);
        assert_eq!(before.object_users(id), 3, "undo's copy still has object and clips");
    }

    /// A copy is its own object: new ids for it and its children; the clips stay on the original.
    #[test]
    fn a_duplicate_is_independent() {
        let (mut show, id) = show_with_cube();
        show.object_mut(id).unwrap().children.push(Child {
            id: Show::fresh_id(),
            kind: "Spin".into(),
            params: vec![],
            enabled: true,
            shown: vec![],
        });
        let copy = show.duplicate_object(id).unwrap();
        assert_ne!(copy, id);
        assert_eq!(show.objects[1].name, "Cube copy");
        assert_ne!(show.objects[1].children[0].id, show.objects[0].children[0].id);
        assert_eq!((show.object_users(id), show.object_users(copy)), (3, 0));
    }

    /// A show saved with a Bounce row (removed 2026-11-20) loads without it; the rows round it stay.
    #[test]
    fn mend_drops_rows_of_a_removed_preset() {
        let (mut show, _) = show_with_cube();
        let cube = &mut show.objects[0];
        let kept = cube.children.len();
        let mut bounce = Child::new("Spin").unwrap();
        bounce.kind = "Bounce".into();
        cube.children.insert(0, bounce);
        show.mend();
        assert_eq!(show.objects[0].children.len(), kept);
        assert!(show.objects[0].children.iter().all(|child| crate::preset(&child.kind).is_some()));
    }

    /// `mend` points a clip that lost its object's id at the one of its label's name, empties one
    /// naming nothing, gives repeated or missing object and child ids new ones, and keeps NaN out.
    #[test]
    fn mend_fixes_pointers_ids_and_numbers() {
        let (mut show, id) = show_with_cube();
        let mut lost = show.clone();
        lost.objects[0].id = 0; // an Agent answer that dropped it
        lost.mend();
        let new = lost.objects[0].id;
        assert!(new != 0 && new != id);
        assert_eq!(lost.object_users(new), 3, "found by name");

        show.layers[1].clips[1].as_mut().unwrap().object = Some(999_999);
        show.layers[1].clips[1].as_mut().unwrap().generator = "Nothing".into();
        show.objects[1].id = show.objects[0].id;
        show.objects[0].children.push(Child {
            id: 0,
            kind: "Spin".into(),
            params: vec![Param::new(f32::NAN)],
            enabled: true,
            shown: vec![0, 7],
        });
        show.objects[0].placement[0].value = f32::NAN;
        show.mend();
        assert_eq!((show.layers[1].clips[1].as_ref(), show.layers[1].playing), (None, None));
        assert_ne!(show.objects[0].id, show.objects[1].id);
        let child = &show.objects[0].children[0];
        assert!(child.id != 0 && child.shown == [0]);
        assert_eq!((child.params[0].value, show.objects[0].placement[0].value), (0.0, 0.0));
        assert!(serde_json::to_string(&show).unwrap().contains("\"objects\""));
    }

    /// Beads saved with four values get Spacing from their Size (as far apart as they sat, no
    /// closer than the 20 000 beads they were held to) and the solid; Beads with six keep theirs.
    #[test]
    fn old_beads_keep_their_spacing() {
        let (mut show, _) = show_with_cube();
        let mut old = Child::new("Beads").unwrap();
        old.params.truncate(4);
        old.params[1].value = 0.8;
        let mut new = Child::new("Beads").unwrap();
        new.params[4].value = 0.9;
        new.params[5].value = 0.0;
        let mut small = old.clone();
        small.params[1].value = 0.0;
        show.objects[0].children = vec![old];
        show.objects[1].children = vec![new];
        // one Surface an object: the small one on a third
        let mut third = Object::shape("Sphere");
        third.children = vec![small];
        show.objects.push(third);
        show.mend();
        let values = |object: usize| show.objects[object].children[0].params.iter().map(|param| param.value).collect::<Vec<_>>();
        assert_eq!(values(0)[4..], [0.4, 1.0]);
        assert_eq!(values(1)[4..], [0.9, 0.0]);
        assert_eq!(values(2)[4..], [0.056, 1.0]);
    }

    /// Text and an SVG have Depth as their own value after Placement (mapped, shown in Perform),
    /// a shape has none; a file saved when Depth was a bare number loads it as a value; a text's
    /// font file is its path (media), a bundled font is none.
    #[test]
    fn depth_is_an_own_value_and_old_files_load() {
        let mut text = Object::text("HI");
        assert_eq!((text.own_values(), Object::shape("Cube").own_values()), (DEPTH_VALUE + 1, PLACEMENT.len()));
        let (name, default, depth) = text.own_value(DEPTH_VALUE).unwrap();
        assert_eq!((name, default, depth.value), ("Depth", 0.4, 0.4));
        assert!(Object::shape("Cube").own_value(DEPTH_VALUE).is_none());
        let old = r#"{"name": "Logo", "body": {"Svg": {"path": "/a/logo.svg", "depth": 0.7, "bevel": 0.1}}, "shown": [7, 9]}"#;
        let mut show = Show { objects: vec![serde_json::from_str(old).unwrap()], ..Show::new() };
        show.mend();
        assert!(matches!(&show.objects[0].body, Body::Svg { depth, .. } if depth.value == 0.7));
        assert_eq!(show.objects[0].shown, [DEPTH_VALUE], "Depth stays shown, a value it lacks goes");
        assert_eq!(text.path(), None);
        if let Body::Text { font, .. } = &mut text.body {
            *font = "/show/fonts/Mine.ttf".into();
        }
        text.set_path("/elsewhere/Mine.ttf");
        assert_eq!(text.path(), Some("/elsewhere/Mine.ttf"));
    }

    /// A crazy shape has Shape as its own value (mapped, shown in Perform, NaN mended); a file saved
    /// before crazy shapes, with a common shape by name, loads as it was.
    #[test]
    fn crazy_shapes_have_shape_and_older_files_load() {
        let mut knot = Object::crazy("Torus knot");
        assert_eq!((knot.own_values(), knot.own_name(DEPTH_VALUE)), (DEPTH_VALUE + 1, Some("Shape")));
        let (name, default, shape) = knot.own_value(DEPTH_VALUE).unwrap();
        assert_eq!((name, default, shape.value), ("Shape", 0.5, 0.5));
        assert_eq!((knot.path(), Object::shape("Cube").own_name(DEPTH_VALUE)), (None, None));
        let old = r#"{"id": 4, "name": "Box", "body": {"Shape": "Cube"}, "placement": [{"value": 0.3}], "shown": [0, 7]}"#;
        let mut show = Show { objects: vec![serde_json::from_str(old).unwrap(), knot], ..Show::new() };
        if let Body::Crazy { shape, .. } = &mut show.objects[1].body {
            shape.value = f32::NAN;
        }
        show.objects[1].shown = vec![DEPTH_VALUE];
        show.mend();
        assert_eq!(show.objects[0].body, Body::Shape("Cube".into()));
        assert_eq!((show.objects[0].placement[0].value, &show.objects[0].shown), (0.3, &vec![0]));
        assert!(matches!(&show.objects[1].body, Body::Crazy { shape, .. } if shape.value == 0.0));
        assert_eq!(show.objects[1].shown, [DEPTH_VALUE]);
    }

    /// A Generative source has Drift as its own value; `mend` keeps NaN out of its numbers and
    /// holds them to 0..1; it has no file.
    #[test]
    fn generative_has_drift_and_mends() {
        let mut coral = Object::generative("Coral");
        assert_eq!((coral.own_values(), coral.own_name(DEPTH_VALUE), coral.path()), (DEPTH_VALUE + 1, Some("Drift"), None));
        assert_eq!(coral.own_value(DEPTH_VALUE).map(|(_, default, drift)| (default, drift.value)), Some((0.3, 0.3)));
        if let Body::Generative { seed, density, drift, .. } = &mut coral.body {
            (*seed, *density, drift.value) = (f32::NAN, 7.0, f32::INFINITY);
        }
        let mut show = Show { objects: vec![coral], ..Show::new() };
        show.mend();
        assert!(matches!(&show.objects[0].body,
            Body::Generative { seed, density, drift, .. } if (*seed, *density, drift.value) == (0.0, 1.0, 0.0)));
    }

    /// A show file from before 3D loads unchanged, and one with objects comes back as it was saved.
    #[test]
    fn show_files_keep_their_objects() {
        let (show, _) = show_with_cube();
        let json = serde_json::to_string(&crate::ShowFile::from(&show)).unwrap();
        assert_eq!(serde_json::from_str::<crate::ShowFile>(&json).unwrap().into_show().objects, show.objects);
        let plain = Show::demo();
        let json = serde_json::to_string(&crate::ShowFile::from(&plain)).unwrap();
        assert!(!json.contains("objects") && !json.contains("\"object\""));
    }
}
