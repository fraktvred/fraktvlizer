//! What the phones are told (`Server::publish`), built once a UI frame after its edits, as
//! `App::echo_mappings` tells controllers: where the laptop is and its accent, Jam (Heat, Colour,
//! Light, locks, vibe focus, the pick waiting for its beat, and each tile's label, kind, vibe, vote and
//! star), the picked clip's values, the masters and the tempo. Each section goes out only when its
//! JSON changed, so nothing in here may change every frame by itself: no modulated value as it is
//! this frame, no beat or wait progress, only what the page works those out from (the tempo, the
//! queued beat).
use crate::controls::{JamControl, LightsControl, Target};
use crate::jam::Kind;
use engine::{Clip, Param, Reading, Show};
use serde_json::{Value, json};

/// Jam's tile index (`jam::TILES`, the laptop's 3 × 3 reading order) at each place on the phone:
/// a row per kind (Source, Effects, Shape, Motion), the gentle tile on the left, the bold on the right
/// (the design board's "Tiles: phone place to Jam's tile index").
pub const PLACES: [usize; 8] = [0, 1, 2, 4, 5, 3, 7, 6];

/// The selection stamp a value message must carry to land: it changes whenever the values the page
/// was drawn from could name something else (another clip picked, its layer or column moved, its
/// source or effect chain changed), so a fader held through a laptop pick never lands on the new clip.
pub fn stamp(show: &Show, at: Option<crate::clips::Slot>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    at.hash(&mut hash);
    if let Some((layer, column)) = at {
        show.layers.get(layer).map(|layer| layer.id).hash(&mut hash);
        if let Some(clip) = crate::clips::clip(show, (layer, column)) {
            (&clip.generator, clip.params.len(), clip.colours.len(), clip.text.is_some()).hash(&mut hash);
            for effect in &clip.effects {
                (&effect.kind, effect.params.len(), effect.colours.len()).hash(&mut hash);
            }
        }
    }
    // the page reads it as a JS number, which holds 53 bits exactly
    hash.finish() >> 11
}

/// A colour as the page writes it.
fn hex(colour: eframe::egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b())
}

/// One value box: its target, name, value and default (0..1), the text the laptop shows for it,
/// and, modulated, the range the modulator moves it over.
fn value(target: Target, name: &str, param: &Param, default: f32, reading: Reading) -> Value {
    let band = param.modulation.as_ref().map(|modulation| [param.value, (param.value + modulation.amount).clamp(0.0, 1.0)]);
    json!({ "target": target, "name": name, "value": param.value, "default": default, "text": reading.show(param.value), "band": band })
}

/// A picked colour: its swatch and its three channels, each a value box.
fn colour(name: &str, colour: &engine::Colour, target: impl Fn(usize) -> Target) -> Value {
    let channels: Vec<Value> = ["Hue", "Saturation", "Brightness"]
        .iter()
        .zip(colour.channels())
        .enumerate()
        .map(|(channel, (name, param))| {
            let reading = if channel == 0 { Reading::Range { min: 0.0, max: 360.0 } } else { Reading::Plain };
            let mut box_ = value(target(channel), name, param, param.value, reading);
            // as the laptop's picker reads them: degrees, then percent
            box_["text"] =
                json!(if channel == 0 { format!("{:.0}°", param.value * 360.0) } else { format!("{:.0}%", param.value * 100.0) });
            box_
        })
        .collect();
    json!({ "name": name, "hex": crate::colour_picker::hex(colour.rgb()), "hsb": colour.channels().map(|param| param.value), "channels": channels })
}

/// What the FFGL plugin the kind `kind` names says of itself, where it is found on this computer.
fn plugin(kind: &str) -> Option<engine::ffgl::PluginInfo> {
    let (_, file) = engine::ffgl::parse(kind)?;
    Some(engine::ffgl::usable(file)?.1)
}

/// An FFGL plugin's values as boxes, read as the laptop's cards read them; one no slider shows (text,
/// a file) is left out, the others keeping their places in the targets.
pub(super) fn plugin_values(info: &engine::ffgl::PluginInfo, params: &[Param], target: impl Fn(usize) -> Target) -> Vec<Value> {
    (params.iter().zip(&info.params).enumerate())
        .filter_map(|(at, (content, param))| Some(value(target(at), &param.name, content, param.default, param.kind.reading()?)))
        .collect()
}

/// The picked clip's source values: a generator's, an FFGL source's, or a text's, camera's or image's.
fn source_values(clip: &Clip, layer: usize, column: usize) -> Vec<Value> {
    if let Some(info) = plugin(&clip.generator) {
        return plugin_values(&info, &clip.params, |param| Target::ClipParam { layer, column, param });
    }
    let image = clip.video.as_deref().is_some_and(engine::is_still);
    let generator = engine::GENERATORS.iter().find(|def| def.name == clip.generator).filter(|_| clip.object.is_none());
    let defs: &[(&str, f32)] = if clip.text.is_some() {
        &engine::TEXT_PARAMS
    } else if let Some(feed) = clip.feed {
        feed.params()
    } else if image {
        &engine::IMAGE_PARAMS
    } else if let Some(def) = generator {
        def.params
    } else {
        // a patch's or a 3D source's values are not on the phone (plan: not in v1)
        return Vec::new();
    };
    let reading = |index| match generator.filter(|_| clip.text.is_none() && clip.feed.is_none() && !image) {
        Some(def) => def.reading(index),
        None if image => engine::image_reading(index),
        None => Reading::Plain,
    };
    (clip.params.iter().zip(defs).enumerate())
        .map(|(param, (content, (name, default)))| {
            value(Target::ClipParam { layer, column, param }, name, content, *default, reading(param))
        })
        .collect()
}

impl crate::App {
    /// Tell the phones the state, once a frame after its edits; the server sends only what changed.
    pub(crate) fn companion_publish(&self, show: &Show) {
        // with no phone the tiles and the clip aren't worked out; a phone coming in gets them a frame later
        let Some(server) = self.companion.server.as_ref().filter(|server| server.phones() > 0) else { return };
        let perform = self.workspace == crate::Workspace::Perform;
        let tab = match self.workspace {
            crate::Workspace::Perform => "Perform",
            crate::Workspace::Patch => "Patch",
            crate::Workspace::ThreeD => "3D",
            crate::Workspace::Output => "Output",
            crate::Workspace::Lights => "Lights",
            crate::Workspace::Capture => "Capture",
            crate::Workspace::Control => "Control",
        };
        let laptop = json!({ "on": hex(crate::style::on()), "focus": hex(crate::style::focus()), "tab": tab, "jam": self.jam.on });
        server.publish("laptop", laptop.to_string());
        // the tiles are worked out only while Jam shows, as the laptop's own view does; the page keeps the last
        if perform && self.jam.on {
            server.publish("jam", self.companion_jam(show).to_string());
            // the tiles' pictures are those the laptop's Jam view asked for this frame (`jam_tile`)
            self.wanted.borrow_mut().read_back = server.read_back();
        }
        server.publish("clip", self.companion_clip(show).to_string());
        let masters = json!({
            "master": show.master.opacity,
            "lights": show.master.lights,
            "blackout": show.master.blackout,
            // Classic's, then Jam's
            "autopilot": self.autopilot.on,
            "targets": { "master": Target::MasterOpacity, "lights": Target::Lights(LightsControl::Master) },
        });
        server.publish("masters", masters.to_string());
        let tempo = {
            let tempo = engine::lock(&self.tempo);
            json!({ "bpm": tempo.bpm, "origin": tempo.origin(), "auto": tempo.auto, "per_bar": tempo.beats_per_bar })
        };
        server.publish("tempo", tempo.to_string());
        server.publish("problems", self.phone_problems().to_string());
    }

    /// The red problems of the output, for a phone held away from the laptop: a stopped output, a missing display,
    /// the memory warning. Never one with a number that changes each second (a screen's fps), which would go out again
    /// and again.
    pub(crate) fn phone_problems(&self) -> Value {
        let setup = &self.edits.published.1;
        let shown: Vec<String> = (self.output_problems(setup, self.edits.published.0.fps).into_iter())
            .filter(|problem| problem.steady && problem.colour == crate::style::RED)
            .map(|problem| problem.text)
            .collect();
        json!(shown)
    }

    fn companion_jam(&self, show: &Show) -> Value {
        let tiles = self.jam_tiles(show);
        let queued = self.jam.queued.as_ref().map(|(at, tile, clip, ..)| {
            // Autopilot's plan waits in the same place: the page shows it, but a tap on it picks rather than calls off
            json!({ "tile": tile, "beat": at, "auto": self.autopilot_planned(*at, *tile, clip) })
        });
        let shown: Vec<Value> = PLACES
            .iter()
            .filter_map(|&tile| {
                let variant = tiles.get(tile)?;
                let vibe = self.jam.retagged(tile).unwrap_or(variant.vibe);
                Some(json!({
                    "tile": tile,
                    "label": variant.label_row(),
                    "kind": Kind::ALL.iter().position(|kind| *kind == variant.kind),
                    "vibe": crate::jam::Vibe::ALL.iter().position(|other| *other == vibe),
                    "vote": self.jam.vote(tile),
                    "star": crate::favourites::find(&self.favourites, &variant.clip).is_some(),
                }))
            })
            .collect();
        let launch = match show.launch {
            engine::Launch::Off => "off",
            engine::Launch::Beat => "beat",
            engine::Launch::Bar => "bar",
        };
        json!({
            "heat": self.jam.heat,
            "colour": self.jam.colour,
            "light": self.jam.light,
            "locks": self.jam.locks,
            "focus": self.jam.focus.and_then(|focus| crate::jam::Vibe::ALL.iter().position(|vibe| *vibe == focus)),
            "launch": launch,
            "queued": queued,
            "tiles": shown,
            "targets": {
                "heat": Target::Jam(JamControl::Heat),
                "colour": Target::Jam(JamControl::Colour),
                "light": Target::Jam(JamControl::Light),
            },
        })
    }

    /// The picked clip: its name and layer, its values, its colours and its effect chain; null when
    /// no clip is picked.
    fn companion_clip(&self, show: &Show) -> Value {
        let Some(((layer, column), clip)) = self.clip_picked.and_then(|at| Some((at, crate::clips::clip(show, at)?))) else {
            return Value::Null;
        };
        let mut colours = Vec::new();
        if let Some(text) = &clip.text {
            colours.push(colour("Colour", &text.colour, |channel| Target::Colour {
                layer: Some(layer),
                column: Some(column),
                effect: None,
                colour: None,
                channel,
            }));
        }
        for (index, own) in clip.colours.iter().enumerate() {
            let name = if clip.colours.len() > 1 { format!("Colour {}", index + 1) } else { "Colour".into() };
            colours.push(colour(&name, own, |channel| Target::Colour {
                layer: Some(layer),
                column: Some(column),
                effect: None,
                colour: Some(index),
                channel,
            }));
        }
        let effects: Vec<Value> = (clip.effects.iter().enumerate())
            .map(|(effect, content)| {
                let def = engine::EFFECTS.iter().find(|def| def.name == content.kind);
                let values: Vec<Value> = match plugin(&content.kind) {
                    Some(info) => plugin_values(&info, &content.params, |param| Target::ClipEffect { layer, column, effect, param }),
                    None => (content.params.iter().enumerate())
                        .filter_map(|(param, value_of)| {
                            let (name, default) = def?.params.get(param)?;
                            let target = Target::ClipEffect { layer, column, effect, param };
                            Some(value(target, name, value_of, *default, def?.reading(param)))
                        })
                        .collect(),
                };
                let colours: Vec<Value> = (content.colours.iter().enumerate())
                    .map(|(index, own)| {
                        colour(&format!("Colour {}", index + 1), own, |channel| Target::Colour {
                            layer: Some(layer),
                            column: Some(column),
                            effect: Some(effect),
                            colour: Some(index),
                            channel,
                        })
                    })
                    .collect();
                json!({ "name": crate::plugins::shown(&content.kind), "on": content.enabled, "values": values, "colours": colours })
            })
            .collect();
        let name = clip.name.clone().unwrap_or_else(|| crate::plugins::shown(&clip.generator).to_string());
        json!({
            "stamp": stamp(show, Some((layer, column))),
            "name": name,
            "layer": show.layers.get(layer).map(|layer| layer.name.clone()),
            "values": source_values(clip, layer, column),
            "colours": colours,
            "effects": effects,
        })
    }
}
