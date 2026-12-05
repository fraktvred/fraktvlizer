//! The fixture library: the built-in generic lights, and the import of one Open Fixture Library
//! (OFL) fixture file. A definition taken from here is copied whole into the rig
//! (`Rig::definitions`), so a venue file never needs the library to open.
//!
//! A shutter that can strobe is a `Feature::Strobe` channel, here and in imports: the sender caps
//! and homes only Strobe channels (`dmx/live.rs`), and a shutter's strobe range must be capped too.
use crate::{Channel, Feature, FixtureDef, Grid, LightKind, Mode, Slot, UNIVERSE};
use serde_json::Value;
use std::collections::HashMap;

/// Pixels a bar may have: n × RGB inside one universe.
const MOST_PIXELS: u16 = UNIVERSE / 3;

/// The built-in generic lights, maker "Generic".
pub fn library() -> Vec<FixtureDef> {
    use Feature::*;
    let mut definitions = vec![
        generic("dimmer", "Dimmer", LightKind::Par, plain(&[Dimmer])),
        generic("rgb", "RGB", LightKind::Par, plain(&[Red, Green, Blue])),
        generic("rgbw", "RGBW", LightKind::Par, plain(&[Red, Green, Blue, White])),
        generic("rgba", "RGBA", LightKind::Par, plain(&[Red, Green, Blue, Amber])),
        generic("rgb-dimmer", "RGB + Dimmer", LightKind::Par, plain(&[Dimmer, Red, Green, Blue])),
        // its still range is "Steady", not "No strobe": the sender holds any slot named "strobe" at home
        generic("strobe", "Strobe", LightKind::Strobe, vec![channel(Dimmer), strobe(0, &[(0, 9, "Steady")], (10, 255), [1.0, 25.0])]),
        moving_head(),
        // a fogger fires its output alone; a hazer runs a fan beside its haze (Decided 14)
        generic("fogger", "Fogger", LightKind::Fog, plain(&[Fog])),
        generic("hazer", "Hazer", LightKind::Fog, plain(&[Fog, Fan])),
    ];
    definitions.extend([8, 16, 32].map(pixel_bar));
    definitions.push(lightboks());
    definitions
}

/// The Lightboks as the user's Boks Remote app's DMX bridge reads it (`boks-remote`,
/// `dmx/LightboksPersonality.kt` and `docs/DMX.md` there; user, 2026-11-21): Simple 5 ch (dimmer, mode, one
/// colour for all four palette slots) or Full 15 ch (dimmer, mode, four palette colours, FX). Full's four
/// colours are four cells, the quarters of the light's spot (`dmx/cells.rs`; user, 2026-12-04).
pub(crate) fn lightboks() -> FixtureDef {
    use Feature::*;
    // Chill blends the light through its four colours; Uplight, a static colour, shows only one
    // (user, 2026-12-04)
    let mode = Channel {
        slots: vec![slot(0, 63, "Chill"), slot(64, 127, "Dance"), slot(128, 191, "Rave"), slot(192, 255, "Uplight")],
        ..channel(Other("Mode".into()))
    };
    // the bridge's FX run while held. Its strobe is the light's own, at a speed the light sets: named
    // "Flash" so the cap, which holds an unknown-speed "strobe" at Off, lets it play (user, 2026-12-04);
    // Strobes off and Blackout still stop it
    let fx = Channel {
        slots: vec![
            slot(0, 31, "Off"),
            slot(32, 87, "Flash"),
            slot(88, 143, "Blackout"),
            slot(144, 199, "Chase"),
            slot(200, 255, "Sparkle"),
        ],
        ..channel(Strobe)
    };
    let rgb = |cell| [Red, Green, Blue].map(|f| Channel { cell, ..channel(f) }).to_vec();
    let simple = [plain(&[Dimmer]), vec![mode.clone()], rgb(0)].concat();
    let full = [plain(&[Dimmer]), vec![mode], rgb(0), rgb(1), rgb(2), rgb(3), vec![fx]].concat();
    FixtureDef {
        key: "boks-remote/lightboks".into(),
        maker: "Boks Remote".into(),
        name: "Lightboks".into(),
        kind: LightKind::Par,
        modes: vec![Mode { name: "Simple · 5 ch".into(), channels: simple }, Mode { name: "Full · 15 ch".into(), channels: full }],
        // each colour change may be a flash write on the light, and the bridge sends the newest at most every
        // 250 ms: a short hold with its hue step keeps a drifting picture from writing all night, without the
        // 0.3 s lag the bridge's old 150 ms-still rule needed (user, 2026-12-04)
        colour_hold: Some(0.05),
        ..FixtureDef::default()
    }
}

/// A bar of `cells` RGB pixels (1 to 170, so it fits a universe), key "generic/pixel-bar-<n>".
pub fn pixel_bar(cells: u16) -> FixtureDef {
    let cells = cells.clamp(1, MOST_PIXELS);
    let channels =
        (0..cells).flat_map(|cell| [Feature::Red, Feature::Green, Feature::Blue].map(|f| Channel { cell, ..channel(f) })).collect();
    generic(&format!("pixel-bar-{cells}"), &format!("Pixel bar {cells}"), LightKind::PixelBar, channels)
}

/// One mode named by its channel count, as "3 ch".
fn generic(key: &str, name: &str, kind: LightKind, channels: Vec<Channel>) -> FixtureDef {
    FixtureDef {
        key: format!("generic/{key}"),
        maker: "Generic".into(),
        name: name.into(),
        kind,
        modes: vec![Mode { name: format!("{} ch", channels.len()), channels }],
        ..FixtureDef::default()
    }
}

fn channel(feature: Feature) -> Channel {
    Channel { feature, cell: 0, fine: false, home: 0, slots: Vec::new() }
}

fn plain(features: &[Feature]) -> Vec<Channel> {
    features.iter().cloned().map(channel).collect()
}

fn slot(from: u8, to: u8, name: &str) -> Slot {
    Slot { from, to, name: name.into(), colour: None, hz: None }
}

/// A strobe or shutter channel: `still` ranges that do not flash, then one that flashes at `hz`
/// from its first value to its last, resting at `home`.
fn strobe(home: u8, still: &[(u8, u8, &str)], flashing: (u8, u8), hz: [f32; 2]) -> Channel {
    let mut slots: Vec<Slot> = still.iter().map(|&(from, to, name)| slot(from, to, name)).collect();
    slots.push(Slot { hz: Some(hz), ..slot(flashing.0, flashing.1, "Strobe") });
    Channel { home, slots, ..channel(Feature::Strobe) }
}

/// A typical 16-channel spot: its slots and speeds are a guess at the common layout, a real head's
/// come from its own file (`from_ofl`).
fn moving_head() -> FixtureDef {
    use Feature::*;
    let fine = |feature| Channel { fine: true, ..channel(feature) };
    let centred = |feature| Channel { home: 128, ..channel(feature) };
    let colours: [(&str, [u8; 3]); 8] = [
        ("White", [255, 255, 255]),
        ("Red", [255, 0, 0]),
        ("Orange", [255, 128, 0]),
        ("Yellow", [255, 255, 0]),
        ("Green", [0, 255, 0]),
        ("Cyan", [0, 255, 255]),
        ("Blue", [0, 0, 255]),
        ("Magenta", [255, 0, 255]),
    ];
    let mut wheel: Vec<Slot> = colours
        .iter()
        .enumerate()
        .map(|(i, &(name, rgb))| Slot { colour: Some(rgb), ..slot(i as u8 * 10, i as u8 * 10 + 9, name) })
        .collect();
    wheel.push(slot(80, 255, "Rotate"));
    let mut gobos = vec![slot(0, 9, "Open")];
    gobos.extend((1..=7u8).map(|n| slot(n * 10, n * 10 + 9, &format!("Gobo {n}"))));
    gobos.push(slot(80, 255, "Shake"));
    let channels = vec![
        centred(Pan),
        fine(Pan),
        centred(Tilt),
        fine(Tilt),
        channel(Speed),
        channel(Dimmer),
        strobe(8, &[(0, 7, "Closed"), (8, 15, "Open")], (16, 255), [1.0, 20.0]),
        Channel { slots: wheel, ..channel(ColourWheel) },
        Channel { slots: gobos, ..channel(Gobo) },
        channel(GoboSpin),
        channel(Focus),
        channel(Prism),
        channel(Zoom),
        channel(Frost),
        channel(Other("Macro".into())),
        channel(Other("Reset".into())),
    ];
    FixtureDef { pan_degrees: Some(540.0), tilt_degrees: Some(270.0), ..generic("moving-head", "Moving head", LightKind::Mover, channels) }
}

/// One Open Fixture Library fixture file (its JSON format, `open-fixture-library.org`) as a
/// definition by `maker` (OFL keeps the maker in the folder, not the file). Every channel becomes a
/// feature, `Other` by its name where none fits; a row of pixels (`matrix` with `$pixelKey`
/// templates) becomes cells. Errors are sentences for the user.
pub fn from_ofl(json: &str, maker: &str) -> Result<FixtureDef, String> {
    let file: Value = serde_json::from_str(json).map_err(|e| format!("This is not a fixture file: its JSON can't be read ({e})."))?;
    let name = file.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
    let name = name.ok_or("This is not an Open Fixture Library fixture: it has no \"name\".")?;
    let modes = file.get("modes").and_then(Value::as_array).filter(|m| !m.is_empty());
    let modes = modes.ok_or_else(|| format!("{name} has no modes, so it can't be patched."))?;
    let ofl = Ofl {
        channels: index(file.get("availableChannels")),
        templates: index(file.get("templateChannels")),
        wheels: file.get("wheels"),
        pixels: pixel_layout(file.get("matrix")),
    };
    let mut out: Vec<Mode> = Vec::new();
    for (n, mode) in modes.iter().enumerate() {
        let short = mode.get("shortName").and_then(Value::as_str);
        let mode_name = mode.get("name").and_then(Value::as_str).or(short).map(str::trim).filter(|m| !m.is_empty());
        let mode_name = mode_name.map_or_else(|| format!("Mode {}", n + 1), str::to_string);
        let entries = mode.get("channels").and_then(Value::as_array);
        let entries = entries.ok_or_else(|| format!("Mode \"{mode_name}\" of {name} lists no channels."))?;
        let mut channels = Vec::new();
        for entry in entries {
            match entry {
                Value::Null => channels.push(channel(Feature::Other("Unused".into()))),
                Value::String(key) => channels.push(ofl.channel(key, 0)),
                Value::Object(_) => {
                    ofl.matrix_channels(entry, &mut channels).map_err(|e| format!("Mode \"{mode_name}\" of {name}: {e}"))?
                }
                _ => return Err(format!("Mode \"{mode_name}\" of {name} lists something that is not a channel.")),
            }
        }
        if channels.is_empty() {
            return Err(format!("Mode \"{mode_name}\" of {name} has no channels."));
        }
        if channels.len() > UNIVERSE as usize {
            return Err(format!("Mode \"{mode_name}\" of {name} has {} channels, more than a universe holds.", channels.len()));
        }
        // the rig finds a mode by its name, so two alike would hide one
        let mut unique = mode_name.clone();
        for k in 2.. {
            if !out.iter().any(|m| m.name == unique) {
                break;
            }
            unique = format!("{mode_name} ({k})");
        }
        out.push(Mode { name: unique, channels });
    }
    let first_category = file.get("categories").and_then(Value::as_array).and_then(|c| c.first()).and_then(Value::as_str);
    // only a mode that repeats channels for pixels used the matrix
    let grid = ofl.pixels.as_ref().ok().and_then(|p| p.grid).filter(|_| out.iter().flat_map(|m| &m.channels).any(|c| c.cell > 0));
    let kind = match first_category {
        Some("Moving Head" | "Scanner") => LightKind::Mover,
        Some("Strobe") => LightKind::Strobe,
        _ if grid.is_some() => LightKind::Panel,
        // a "Matrix" whose pixels make one row is a bar
        Some("Pixel Bar" | "Matrix") => LightKind::PixelBar,
        _ if out.iter().flat_map(|m| &m.channels).any(|c| c.cell > 0) => LightKind::PixelBar,
        _ => LightKind::Par,
    };
    let maker = maker.trim();
    Ok(FixtureDef {
        key: format!("ofl/{}/{}", slug(maker).unwrap_or_else(|| "unknown".into()), slug(name).unwrap_or_else(|| "fixture".into())),
        maker: maker.into(),
        name: name.into(),
        kind,
        modes: out,
        pan_degrees: ofl.degrees(&file, "panMax", "Pan"),
        tilt_degrees: ofl.degrees(&file, "tiltMax", "Tilt"),
        colour_hold: None,
        // shortcut: OFL keeps a head's speed only in loose words on PanTiltSpeed capabilities, so imports
        // read the guess (`GUESSED_SECONDS`); the Own fixture editor sets it
        pan_seconds: None,
        tilt_seconds: None,
        grid,
    })
}

/// A channel of the file: its object, the key it is listed under, and which byte of it a name means
/// (0 the coarse one, 1 its first fine alias, …).
#[derive(Clone, Copy)]
struct Spec<'a> {
    value: &'a Value,
    fine: usize,
}

struct Ofl<'a> {
    /// `availableChannels` by key and by fine alias.
    channels: HashMap<&'a str, Spec<'a>>,
    /// `templateChannels` likewise, keys still holding `$pixelKey`.
    templates: HashMap<&'a str, Spec<'a>>,
    wheels: Option<&'a Value>,
    /// The matrix's pixels, or why the matrix can't be imported (asked only by a mode that repeats
    /// channels for pixels).
    pixels: Result<Pixels, String>,
}

fn index(channels: Option<&Value>) -> HashMap<&str, Spec<'_>> {
    let mut index = HashMap::new();
    for (key, value) in channels.and_then(Value::as_object).into_iter().flatten() {
        index.insert(key.as_str(), Spec { value, fine: 0 });
        let aliases = value.get("fineChannelAliases").and_then(Value::as_array).into_iter().flatten();
        for (i, alias) in aliases.filter_map(Value::as_str).enumerate() {
            index.insert(alias, Spec { value, fine: i + 1 });
        }
    }
    index
}

impl<'a> Ofl<'a> {
    /// The channel a mode names; a name the file does not define (a switching channel's alias)
    /// becomes `Other`.
    fn channel(&self, name: &str, cell: u16) -> Channel {
        match self.channels.get(name) {
            Some(&spec) => self.build(spec, name, cell),
            None => Channel { cell, ..channel(Feature::Other(name.into())) },
        }
    }

    fn build(&self, spec: Spec, name: &str, cell: u16) -> Channel {
        let caps = capabilities(spec.value);
        let feature = self.feature(name, &caps);
        let aliases = spec.value.get("fineChannelAliases").and_then(Value::as_array).map_or(0, Vec::len).min(2);
        let bits: u32 = match spec.value.get("dmxValueResolution").and_then(Value::as_str) {
            Some("8bit") => 8,
            Some("16bit") => 16,
            Some("24bit") => 24,
            _ => 8 * (1 + aliases as u32),
        };
        // values in the file are at the channel's full resolution: the coarse byte is the top one
        let shift = bits - 8;
        // OFL allows a DMX value or a percentage of the range ("50%" is a pan's centre)
        let default = match spec.value.get("defaultValue") {
            Some(Value::String(percent)) => percent
                .strip_suffix('%')
                .and_then(|p| p.trim().parse::<f64>().ok())
                .filter(|p| p.is_finite())
                .map_or(0, |p| ((p.clamp(0.0, 100.0) / 100.0) * ((1u64 << bits) - 1) as f64).round() as u64),
            value => value.and_then(Value::as_u64).unwrap_or(0),
        };
        if spec.fine > 0 {
            let home = (default >> shift.saturating_sub(8 * spec.fine as u32)) as u8;
            // the sender pairs one coarse byte with one fine byte; a third byte is just a channel
            return match spec.fine {
                1 => Channel { cell, fine: true, home, ..channel(feature) },
                _ => Channel { cell, home, ..channel(Feature::Other(name.into())) },
            };
        }
        let byte = |v: u64| (v >> shift).min(255) as u8;
        let full = (1u64 << bits) - 1;
        let lone = caps.len() == 1;
        let slots: Vec<Slot> = if !lone || feature == Feature::Strobe {
            caps.iter().filter_map(|cap| self.slot(cap, name, lone, full, byte)).collect()
        } else {
            Vec::new()
        };
        // a shutter rests open, so a new light lights at once
        let open = caps.iter().filter(|c| str_of(c, "shutterEffect") == Some("Open")).find_map(|c| range(c, lone, full));
        let home = match (&feature, open) {
            (Feature::Strobe | Feature::Shutter, Some((from, _))) => byte(from),
            _ => byte(default),
        };
        Channel { feature, cell, fine: false, home, slots }
    }

    /// What a channel does, by its first capability that does something.
    fn feature(&self, name: &str, caps: &[&Value]) -> Feature {
        let Some(cap) = caps.iter().find(|c| !matches!(str_of(c, "type"), Some("NoFunction" | "Generic" | "Maintenance") | None)) else {
            return Feature::Other(name.into());
        };
        match str_of(cap, "type").unwrap_or_default() {
            "Intensity" => Feature::Dimmer,
            "ColorIntensity" => match str_of(cap, "color") {
                Some("Red") => Feature::Red,
                Some("Green") => Feature::Green,
                Some("Blue") => Feature::Blue,
                Some("White") => Feature::White,
                Some("Amber") => Feature::Amber,
                Some("UV") => Feature::Uv,
                _ => Feature::Other(name.into()),
            },
            "Pan" => Feature::Pan,
            "Tilt" => Feature::Tilt,
            "ShutterStrobe" if caps.iter().any(|c| flashes(c)) => Feature::Strobe,
            "ShutterStrobe" => Feature::Shutter,
            "Focus" => Feature::Focus,
            "PanTiltSpeed" => Feature::Speed,
            "Zoom" => Feature::Zoom,
            "Iris" => Feature::Iris,
            "Frost" => Feature::Frost,
            "Prism" => Feature::Prism,
            "PrismRotation" => Feature::PrismSpin,
            "Fog" | "FogOutput" => Feature::Fog,
            kind @ ("WheelSlot" | "WheelShake" | "WheelRotation" | "WheelSlotRotation") => {
                let spins = matches!(kind, "WheelRotation" | "WheelSlotRotation");
                match (self.wheel_is(cap, name), spins) {
                    (Some(Wheel::Gobo), true) => Feature::GoboSpin,
                    (Some(Wheel::Gobo), false) => Feature::Gobo,
                    (Some(Wheel::Colour), false) => Feature::ColourWheel,
                    _ => Feature::Other(name.into()),
                }
            }
            _ => Feature::Other(name.into()),
        }
    }

    /// The wheel a capability turns, by its `wheel` or else the channel's name, and that name.
    fn wheel(&self, cap: &Value, channel: &str) -> (String, Option<&'a Value>) {
        let named = match cap.get("wheel") {
            Some(Value::String(w)) => Some(w.as_str()),
            Some(Value::Array(ws)) => ws.first().and_then(Value::as_str),
            _ => None,
        };
        let name = named.unwrap_or(channel);
        (name.to_string(), self.wheels.and_then(|w| w.get(name)))
    }

    fn wheel_is(&self, cap: &Value, channel: &str) -> Option<Wheel> {
        let (name, wheel) = self.wheel(cap, channel);
        let types: Vec<&str> =
            wheel.and_then(|w| w.get("slots")).and_then(Value::as_array).into_iter().flatten().filter_map(|s| str_of(s, "type")).collect();
        let name = name.to_lowercase();
        if types.iter().any(|t| matches!(*t, "Gobo" | "AnimationGoboStart")) || (types.is_empty() && name.contains("gobo")) {
            Some(Wheel::Gobo)
        } else if types.contains(&"Color") || (types.is_empty() && name.contains("colo")) {
            Some(Wheel::Colour)
        } else {
            None
        }
    }

    /// The wheel slot a capability stands on, when it names one whole slot (they count from 1).
    fn wheel_slot(&self, cap: &Value, channel: &str) -> Option<&'a Value> {
        let number = cap.get("slotNumber")?.as_f64().filter(|n| n.fract() == 0.0 && *n >= 1.0)?;
        self.wheel(cap, channel).1?.get("slots")?.get(number as usize - 1)
    }

    fn slot(&self, cap: &Value, channel: &str, lone: bool, full: u64, byte: impl Fn(u64) -> u8) -> Option<Slot> {
        let (from, to) = range(cap, lone, full)?;
        let on_wheel = matches!(str_of(cap, "type"), Some("WheelSlot" | "WheelShake")).then(|| self.wheel_slot(cap, channel)).flatten();
        let colour = on_wheel.and_then(|s| s.get("colors")).or_else(|| cap.get("colors")).or_else(|| cap.get("colorsStart"));
        let colour = colour.and_then(Value::as_array).and_then(|c| c.first()).and_then(Value::as_str).and_then(hex);
        Some(Slot { from: byte(from), to: byte(to), name: slot_name(cap, on_wheel), colour, hz: hz(cap) })
    }

    /// Degrees across the whole range: the file's `physical.focus` maximum, else the angles of the
    /// first capability of that type.
    fn degrees(&self, file: &Value, most: &str, kind: &str) -> Option<f32> {
        let physical = file.get("physical").and_then(|p| p.get("focus")).and_then(|f| f.get(most)).and_then(Value::as_f64);
        let from_caps = || {
            let caps = self.channels.values().filter(|s| s.fine == 0).flat_map(|s| capabilities(s.value));
            let cap = caps.into_iter().find(|c| str_of(c, "type") == Some(kind))?;
            let angle = |key: &str| str_of(cap, key)?.strip_suffix("deg")?.trim().parse::<f64>().ok();
            Some((angle("angleEnd")? - angle("angleStart")?).abs())
        };
        physical.or_else(from_caps).map(|d| d as f32).filter(|d| d.is_finite() && *d > 0.0 && *d < 100_000.0)
    }

    /// A mode's block of pixel channels: its templates, `$pixelKey` filled in, for each pixel.
    fn matrix_channels(&self, entry: &Value, out: &mut Vec<Channel>) -> Result<(), String> {
        if str_of(entry, "insert") != Some("matrixChannels") {
            return Err("a channel is neither a name nor a block of pixel channels.".into());
        }
        let pixels = self.pixels.as_ref().map_err(Clone::clone)?;
        let order: Vec<&String> = match entry.get("repeatFor") {
            Some(Value::String(s)) if s == "eachPixelGroup" => return Err(GROUPS.into()),
            Some(Value::String(s)) if s == "eachPixelABC" => {
                let mut keys: Vec<&String> = pixels.keys.iter().collect();
                keys.sort_by_cached_key(|k| (k.parse::<u64>().unwrap_or(u64::MAX), k.to_string()));
                keys
            }
            Some(Value::String(s)) if s.starts_with("eachPixel") => pixels.by_axes(&s["eachPixel".len()..]),
            Some(Value::Array(keys)) => keys
                .iter()
                .map(|k| k.as_str().and_then(|k| pixels.keys.iter().find(|p| *p == k)).ok_or(GROUPS))
                .collect::<Result<_, _>>()?,
            _ => return Err("a block of pixel channels doesn't say which pixels it repeats for.".into()),
        };
        let templates: Vec<Option<&str>> =
            entry.get("templateChannels").and_then(Value::as_array).into_iter().flatten().map(Value::as_str).collect();
        if templates.is_empty() {
            return Err("a block of pixel channels has no template channels.".into());
        }
        let pairs: Vec<(Option<&str>, &String)> = if str_of(entry, "channelOrder") == Some("perChannel") {
            templates.iter().flat_map(|t| order.iter().map(move |p| (*t, *p))).collect()
        } else {
            order.iter().flat_map(|p| templates.iter().map(move |t| (*t, *p))).collect()
        };
        for (template, key) in pairs {
            let cell = pixels.cell(key);
            let Some(template) = template else {
                out.push(Channel { cell, ..channel(Feature::Other("Unused".into())) });
                continue;
            };
            let name = template.replace("$pixelKey", key);
            // a channel listed by its full name overrides the template for that pixel
            out.push(match self.channels.get(name.as_str()).or_else(|| self.templates.get(template)) {
                Some(&spec) => self.build(spec, &name, cell),
                None => Channel { cell, ..channel(Feature::Other(name)) },
            });
        }
        Ok(())
    }
}

const GROUPS: &str = "it repeats channels for pixel groups, which can't be imported yet.";

enum Wheel {
    Colour,
    Gobo,
}

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn capabilities(channel: &Value) -> Vec<&Value> {
    match (channel.get("capability"), channel.get("capabilities").and_then(Value::as_array)) {
        (Some(cap), _) => vec![cap],
        (None, Some(caps)) => caps.iter().collect(),
        _ => Vec::new(),
    }
}

/// A shutter capability that flashes (strobe, pulse, ramps), not just open or closed.
fn flashes(cap: &Value) -> bool {
    str_of(cap, "type") == Some("ShutterStrobe") && !matches!(str_of(cap, "shutterEffect"), Some("Open" | "Closed"))
}

/// A capability's first and last value at full resolution; a channel's only capability covers it all.
fn range(cap: &Value, lone: bool, full: u64) -> Option<(u64, u64)> {
    match cap.get("dmxRange").and_then(Value::as_array).map(|r| r.iter().map(Value::as_u64).collect::<Vec<_>>()).as_deref() {
        Some([Some(from), Some(to)]) if from <= to && *to <= full => Some((*from, *to)),
        None if lone => Some((0, full)),
        _ => None,
    }
}

/// A slot's name for the inspector. Every flashing shutter range says "Strobe": the sender holds a
/// slot named so at home when it has no speeds to cap by.
fn slot_name(cap: &Value, on_wheel: Option<&Value>) -> String {
    let comment = str_of(cap, "comment").map(str::trim).filter(|c| !c.is_empty());
    let kind = str_of(cap, "type").unwrap_or_default();
    if kind == "ShutterStrobe" {
        let base = match str_of(cap, "shutterEffect").unwrap_or("Strobe") {
            effect @ ("Open" | "Closed" | "Strobe") => effect.to_string(),
            effect => format!("Strobe: {}", words(effect)),
        };
        return comment.map_or_else(|| base.clone(), |c| format!("{base} ({c})"));
    }
    if let Some(slot) = on_wheel {
        let named = str_of(slot, "name").or_else(|| str_of(slot, "type"));
        if let Some(named) = named {
            return if kind == "WheelShake" { format!("{named} shaking") } else { named.into() };
        }
    }
    comment.map_or_else(|| if kind.is_empty() { "Range".into() } else { words(kind) }, str::to_string)
}

/// "WheelSlotRotation" as "Wheel slot rotation".
fn words(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Flashes a second at a capability's first and last value, where it gives them in Hz (or bpm).
fn hz(cap: &Value) -> Option<[f32; 2]> {
    let speed = |key: &str| {
        let text = str_of(cap, key)?.trim();
        let (number, per_second) = match text.strip_suffix("Hz") {
            Some(n) => (n, 1.0),
            None => (text.strip_suffix("bpm")?, 1.0 / 60.0),
        };
        Some(number.trim().parse::<f32>().ok()? * per_second).filter(|h| h.is_finite() && (0.0..=1000.0).contains(h))
    };
    match (speed("speedStart"), speed("speedEnd"), speed("speed")) {
        (Some(start), Some(end), _) => Some([start, end]),
        (_, _, Some(both)) => Some([both, both]),
        _ => None,
    }
}

/// "#rrggbb" as its three bytes.
fn hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// A matrix's pixels: their keys top left first, row by row, and the cell each is.
struct Pixels {
    keys: Vec<String>,
    /// Parallel to `keys`: a row's place along it; a grid's row × columns + column, so an empty spot
    /// in a grid keeps the pixels after it in place.
    cells: Vec<u16>,
    /// Columns × rows when the pixels form a grid; None for a row.
    grid: Option<Grid>,
    /// The grid's axes as OFL names them, across then down ('X', 'Y' for most).
    axes: [char; 2],
}

impl Pixels {
    fn cell(&self, key: &str) -> u16 {
        self.keys.iter().position(|k| k == key).map_or(0, |i| self.cells[i])
    }

    /// The keys in the order a mode names them by axes (`eachPixelXYZ`…): OFL's first axis changes
    /// fastest, so a grid runs column by column when its down axis comes before its across one.
    fn by_axes(&self, axes: &str) -> Vec<&String> {
        let mut keys: Vec<(&String, u16)> = self.keys.iter().zip(self.cells.iter().copied()).collect();
        let [across, down] = self.axes;
        if let Some(grid) = self.grid
            && axes.find(down) < axes.find(across)
        {
            let columns = grid.columns.max(1);
            keys.sort_by_key(|(_, cell)| (cell % columns, cell / columns));
        }
        keys.into_iter().map(|(k, _)| k).collect()
    }
}

/// The matrix's pixels as a row or a flat grid; a 3D block is an error. Keys a file leaves out are
/// OFL's own: "1", "2"… for a row, "(x, y)" for a grid (each from 1, the axes it has, X before Y
/// before Z).
fn pixel_layout(matrix: Option<&Value>) -> Result<Pixels, String> {
    let Some(matrix) = matrix else { return Err("it repeats channels for pixels, but the file has no \"matrix\".".into()) };
    const TOO_MANY: &str = "its matrix has more pixels than a universe can hold.";
    // each key with its x, y, z
    let mut placed: Vec<(String, [usize; 3])> = Vec::new();
    if let Some(count) = matrix.get("pixelCount").and_then(Value::as_array) {
        let sides: Vec<usize> = count.iter().map(|n| n.as_u64().unwrap_or(0) as usize).collect();
        if sides.len() != 3 || sides.contains(&0) {
            return Err("its matrix's \"pixelCount\" is not three whole numbers.".into());
        }
        if sides.iter().try_fold(1usize, |all, n| all.checked_mul(*n)).is_none_or(|all| all > UNIVERSE as usize) {
            return Err(TOO_MANY.into());
        }
        let axes: Vec<usize> = (0..3).filter(|a| sides[*a] > 1).collect();
        for z in 0..sides[2] {
            for y in 0..sides[1] {
                for x in 0..sides[0] {
                    let at = [x, y, z];
                    let key = match axes.as_slice() {
                        [] => "1".to_string(),
                        [a] => (at[*a] + 1).to_string(),
                        _ => format!("({})", axes.iter().map(|a| (at[*a] + 1).to_string()).collect::<Vec<_>>().join(", ")),
                    };
                    placed.push((key, at));
                }
            }
        }
    } else if let Some(layers) = matrix.get("pixelKeys").and_then(Value::as_array) {
        // z, then y, then x; null is a spot without a pixel
        for (z, layer) in layers.iter().filter_map(Value::as_array).enumerate() {
            for (y, row) in layer.iter().filter_map(Value::as_array).enumerate() {
                for (x, key) in row.iter().enumerate() {
                    if let Some(key) = key.as_str() {
                        placed.push((key.to_string(), [x, y, z]));
                    }
                }
            }
        }
    } else {
        return Err("its matrix has neither \"pixelCount\" nor \"pixelKeys\".".into());
    }
    match placed.len() {
        0 => return Err("its matrix has no pixels.".into()),
        n if n > UNIVERSE as usize => return Err(TOO_MANY.into()),
        _ => {}
    }
    let side = |a: usize| placed.iter().map(|(_, at)| at[a]).max().unwrap_or(0) + 1;
    let axes: Vec<(usize, usize)> = (0..3).map(|a| (a, side(a))).filter(|(_, n)| *n > 1).collect();
    const NAMES: [char; 3] = ['X', 'Y', 'Z'];
    let mut named = ['X', 'Y'];
    let (keys, cells, grid) = match axes.as_slice() {
        [(across, columns), (down, rows)] => {
            if columns * rows > UNIVERSE as usize {
                return Err(TOO_MANY.into());
            }
            named = [NAMES[*across], NAMES[*down]];
            let cells = placed.iter().map(|(_, at)| (at[*down] * columns + at[*across]) as u16).collect();
            (placed.into_iter().map(|(k, _)| k).collect(), cells, Some(Grid::plain(*columns as u16, *rows as u16)))
        }
        [_, _, _] => return Err("its pixels form a 3D block; only a row or a flat grid of pixels can be imported.".into()),
        _ => {
            let cells = (0..placed.len() as u16).collect();
            (placed.into_iter().map(|(k, _)| k).collect(), cells, None)
        }
    };
    Ok(Pixels { keys, cells, grid, axes: named })
}

/// Lowercase letters and digits, every other run as one "-"; None when nothing is left.
fn slug(text: &str) -> Option<String> {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fixture, LightsLive, Rig, Sample, Stage, last_stage};

    fn sample(file: &str) -> FixtureDef {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ofl").join(file);
        from_ofl(&std::fs::read_to_string(path).unwrap(), "Test Maker").unwrap()
    }

    fn features(mode: &Mode) -> Vec<(Feature, bool)> {
        mode.channels.iter().map(|c| (c.feature.clone(), c.fine)).collect()
    }

    /// A rig with one light of `definition` in its first mode at 1.001, sending on universe 1.
    fn rig_of(definition: FixtureDef) -> Rig {
        let fixture = Fixture { definition: definition.key.clone(), mode: definition.modes[0].name.clone(), ..Fixture::default() };
        Rig { bridges: vec![crate::Bridge::default()], fixtures: vec![fixture], definitions: vec![definition], ..Rig::default() }
    }

    /// The strobe channel's value after the last stage with a 3 a second cap, from `sent`.
    fn capped(rig: &Rig, at: usize, sent: u8) -> u8 {
        let mut universes = vec![(1, [0u8; 512])];
        universes[0].1[at] = sent;
        let stage = Stage { live: LightsLive::default(), master: 1.0, blackout: false, now: 0.0, cap: 3.0, flashes: &mut Vec::new() };
        last_stage(rig, &mut universes, stage);
        universes[0].1[at]
    }

    #[test]
    fn every_built_in_is_whole_and_mend_leaves_it_alone() {
        let definitions = library();
        let mut keys: Vec<&str> = definitions.iter().map(|d| d.key.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), definitions.len(), "keys are unique");
        let mut rig = Rig { bridges: vec![crate::Bridge::default()], definitions: definitions.clone(), ..Rig::default() };
        for definition in &definitions {
            let generic = definition.maker == "Generic";
            assert_eq!(definition.key.starts_with("generic/"), generic, "{}", definition.key);
            assert!(!definition.modes.is_empty(), "{} has a mode", definition.key);
            for mode in &definition.modes {
                assert!(mode.name.ends_with(&format!("{} ch", mode.channels.len())), "{}", definition.key);
            }
            let footprint = definition.modes[0].channels.len() as u16;
            let address = rig.next_free(1, footprint).unwrap();
            rig.fixtures.push(Fixture {
                id: crate::fresh_id(),
                definition: definition.key.clone(),
                mode: definition.modes[0].name.clone(),
                address,
                ..Fixture::default()
            });
        }
        let before = rig.clone();
        rig.mend();
        // mend adds each kind's own group; the lights and their definitions stay as they were
        assert_eq!((&rig.fixtures, &rig.definitions, &rig.bridges), (&before.fixtures, &before.definitions, &before.bridges));
        assert!(rig.clashes().is_empty());
    }

    #[test]
    fn the_built_ins_have_their_kinds_and_channels() {
        let find = |key: &str| library().into_iter().find(|d| d.key == key).unwrap();
        let strobe = find("generic/strobe");
        assert_eq!(
            (strobe.kind, features(&strobe.modes[0])),
            (LightKind::Strobe, vec![(Feature::Dimmer, false), (Feature::Strobe, false)])
        );
        let head = find("generic/moving-head");
        assert_eq!((head.kind, head.pan_degrees, head.tilt_degrees), (LightKind::Mover, Some(540.0), Some(270.0)));
        assert_eq!(
            &features(&head.modes[0])[..4],
            [(Feature::Pan, false), (Feature::Pan, true), (Feature::Tilt, false), (Feature::Tilt, true)]
        );
        let shutter = head.modes[0].channels.iter().find(|c| c.feature == Feature::Strobe).unwrap();
        assert_eq!(shutter.slots.iter().find(|s| (s.from..=s.to).contains(&shutter.home)).unwrap().name, "Open", "a new head lights");
        let bar = pixel_bar(16);
        assert_eq!((bar.key.as_str(), bar.kind, bar.modes[0].name.as_str()), ("generic/pixel-bar-16", LightKind::PixelBar, "48 ch"));
        assert_eq!(crate::cells(&rig_of(bar)).len(), 16);
        assert_eq!(pixel_bar(0).key, "generic/pixel-bar-1");
        assert_eq!(pixel_bar(999).modes[0].channels.len(), 510, "fits a universe");
    }

    /// The Lightboks' two Boks Remote layouts: channel for channel, Full's four colours from the four
    /// quarters of its spot, resting in Chill with FX off, and its FX Flash passing the cap like Chase.
    #[test]
    fn the_lightboks_has_its_two_boks_remote_layouts() {
        let lightboks = library().into_iter().find(|d| d.key == "boks-remote/lightboks").unwrap();
        let mode = || (Feature::Other("Mode".into()), false);
        let rgb = [(Feature::Red, false), (Feature::Green, false), (Feature::Blue, false)];
        let simple = [vec![(Feature::Dimmer, false), mode()], rgb.to_vec()].concat();
        assert_eq!((lightboks.modes[0].name.as_str(), features(&lightboks.modes[0])), ("Simple · 5 ch", simple));
        let full = [
            vec![(Feature::Dimmer, false), mode()],
            rgb.to_vec(),
            rgb.to_vec(),
            rgb.to_vec(),
            rgb.to_vec(),
            vec![(Feature::Strobe, false)],
        ]
        .concat();
        assert_eq!((lightboks.modes[1].name.as_str(), features(&lightboks.modes[1])), ("Full · 15 ch", full));
        let cells: Vec<u16> = lightboks.modes[1].channels.iter().map(|c| c.cell).collect();
        assert_eq!(cells, [0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 0]);
        assert_eq!((lightboks.modes[1].channels[1].home, lightboks.modes[1].channels[14].home), (0, 0), "Chill, FX off");
        assert_eq!(lightboks.colour_hold, Some(0.05), "a short hold, sparing the light's flash");
        let mut rig = rig_of(lightboks.clone());
        rig.fixtures[0].mode = "Full · 15 ch".into();
        assert_eq!(capped(&rig, 14, 60), 60, "Flash plays");
        assert_eq!(capped(&rig, 14, 170), 170, "Chase stays");
        // a point's box in quarters, row by row from the top left; Simple has one cell
        rig.fixtures[0].sample = Sample::Point([0.5, 0.5]);
        rig.fixtures[0].spread = 1.0;
        let quarters: Vec<[f32; 2]> =
            crate::cells(&rig).iter().map(|c| [c.rect[0], c.rect[1]].map(|v| (v * 1000.0).round() / 1000.0)).collect();
        assert_eq!(quarters, [[0.45, 0.45], [0.5, 0.45], [0.45, 0.5], [0.5, 0.5]]);
        rig.fixtures[0].mode = "Simple · 5 ch".into();
        assert_eq!(crate::cells(&rig).len(), 1);
        // an older rig's copy (one colour, Uplight) is brought up to date
        let mut old = lightboks;
        old.modes[1].channels[1].home = 192;
        old.colour_hold = Some(0.3);
        let mut rig = rig_of(old);
        rig.mend();
        assert_eq!(rig.definitions[0], library().into_iter().find(|d| d.key == "boks-remote/lightboks").unwrap());
    }

    /// The strobe's Hz range gives the sender a way to cap it: full speed comes back at 3 a second.
    #[test]
    fn the_generic_strobe_and_heads_shutter_are_capped() {
        let rig = rig_of(library().into_iter().find(|d| d.key == "generic/strobe").unwrap());
        // 10..=255 is 1..25 Hz: 3 Hz is 10 + 2/24 of 245
        assert_eq!(capped(&rig, 1, 255), 30);
        assert_eq!(capped(&rig, 1, 5), 5, "no strobe stays");
        let rig = rig_of(library().into_iter().find(|d| d.key == "generic/moving-head").unwrap());
        assert!(capped(&rig, 6, 255) < 255);
        assert_eq!(capped(&rig, 6, 3), 3, "closed stays closed");
    }

    #[test]
    fn an_ofl_par_imports_with_its_strobe_capped() {
        let par = sample("rgb-par.json");
        assert_eq!(
            (par.key.as_str(), par.maker.as_str(), par.name.as_str(), par.kind),
            ("ofl/test-maker/test-par-rgb", "Test Maker", "Test Par RGB", LightKind::Par)
        );
        let names: Vec<&str> = par.modes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["7-channel", "3-channel"]);
        let seven = &par.modes[0];
        let other = |n: &str| (Feature::Other(n.into()), false);
        assert_eq!(
            features(seven),
            [
                (Feature::Dimmer, false),
                (Feature::Red, false),
                (Feature::Green, false),
                (Feature::Blue, false),
                (Feature::Strobe, false),
                other("Color Macros"),
                other("Unused")
            ]
        );
        let strobe = &seven.channels[4];
        assert_eq!((strobe.home, strobe.slots.len()), (0, 2));
        assert_eq!(strobe.slots[1], Slot { from: 10, to: 255, name: "Strobe".into(), colour: None, hz: Some([1.0, 20.0]) });
        let macros = &seven.channels[5];
        assert_eq!((macros.slots[1].name.as_str(), macros.slots[1].colour), ("Red", Some([255, 0, 0])));
        assert_eq!(macros.slots[3].hz, None, "\"slow\" is no speed");
        // 10..=255 is 1..20 Hz: 3 Hz is 10 + 2/19 of 245
        assert_eq!(capped(&rig_of(par), 4, 255), 35);
    }

    #[test]
    fn an_ofl_moving_head_imports_fine_pan_and_tilt_and_its_wheels() {
        let head = sample("moving-head.json");
        assert_eq!((head.kind, head.pan_degrees, head.tilt_degrees), (LightKind::Mover, Some(540.0), Some(270.0)));
        let extended = &head.modes[1];
        use Feature::*;
        assert_eq!(
            features(extended),
            [
                (Pan, false),
                (Pan, true),
                (Tilt, false),
                (Tilt, true),
                (Speed, false),
                (Dimmer, false),
                (Dimmer, true),
                (Strobe, false),
                (ColourWheel, false),
                (Gobo, false),
                (GoboSpin, false),
                (Focus, false)
            ]
        );
        assert_eq!((extended.channels[0].home, extended.channels[1].home), (128, 0), "centred from the 16-bit default");
        let shutter = &extended.channels[7];
        assert_eq!(shutter.home, 4, "rests open");
        let slots: Vec<(&str, Option<[f32; 2]>)> = shutter.slots.iter().map(|s| (s.name.as_str(), s.hz)).collect();
        assert_eq!(slots, [("Closed", None), ("Open", None), ("Strobe", Some([0.5, 15.0])), ("Strobe (Random)", None), ("Open", None)]);
        let wheel: Vec<(&str, Option<[u8; 3]>)> = extended.channels[8].slots.iter().map(|s| (s.name.as_str(), s.colour)).collect();
        assert_eq!(
            &wheel[..4],
            [("Open", None), ("Red", Some([255, 0, 0])), ("Green", Some([0, 255, 0])), ("Deep Blue", Some([0, 0, 255]))]
        );
        assert_eq!(extended.channels[9].slots[2].name, "Star");
        assert_eq!(head.modes[0].channels.len(), 9);
        // a random strobe has no speed to cap by, so it is held open
        let rig = rig_of(FixtureDef { modes: vec![extended.clone()], ..head });
        assert_eq!(capped(&rig, 7, 220), 4);
    }

    #[test]
    fn an_ofl_pixel_row_becomes_cells_in_order_along_the_bar() {
        let bar = sample("pixel-bar.json");
        assert_eq!(bar.kind, LightKind::PixelBar);
        let cells = |m: &Mode| m.channels.iter().map(|c| (c.feature.clone(), c.cell)).collect::<Vec<_>>();
        let first = &bar.modes[0];
        assert_eq!(first.channels.len(), 13);
        assert_eq!(&cells(first)[..4], [(Feature::Dimmer, 0), (Feature::Red, 0), (Feature::Green, 0), (Feature::Blue, 0)]);
        assert_eq!(cells(first)[12], (Feature::Blue, 3));
        assert_eq!(crate::cells(&rig_of(bar.clone())).len(), 4);
        // reds first, pixel 4 (the last cell) first among them
        let reds_first = cells(&bar.modes[1]);
        assert_eq!(&reds_first[..5], [(Feature::Red, 3), (Feature::Red, 2), (Feature::Red, 1), (Feature::Red, 0), (Feature::Green, 3)]);
    }

    #[test]
    fn an_ofl_grid_becomes_a_panel_sampled_in_columns_and_rows() {
        let panel = sample("panel.json");
        assert_eq!((panel.kind, panel.grid), (LightKind::Panel, Some(Grid::plain(3, 2))));
        let reds = |m: &Mode| m.channels.iter().filter(|c| c.feature == Feature::Red).map(|c| c.cell).collect::<Vec<_>>();
        // OFL's first axis changes fastest: X first runs row by row, Y first column by column
        assert_eq!(reds(&panel.modes[0]), [0, 1, 2, 3, 4, 5]);
        assert_eq!(reds(&panel.modes[1]), [0, 3, 1, 4, 2, 5]);
        let mut rig = rig_of(panel);
        rig.fixtures[0].sample = Sample::Area([0.0, 0.0, 0.6, 0.4]);
        let corners = |rig: &crate::Rig| {
            crate::cells(rig).iter().map(|c| c.rect.map(|v| (v * 1000.0).round() / 1000.0)).map(|r| [r[0], r[1]]).collect::<Vec<_>>()
        };
        assert_eq!(corners(&rig), [[0.0, 0.0], [0.2, 0.0], [0.4, 0.0], [0.0, 0.2], [0.2, 0.2], [0.4, 0.2]]);
        // a line puts the columns along it, each column's rows on one spot
        rig.fixtures[0].sample = Sample::Line { from: [0.0, 0.5], to: [0.6, 0.5] };
        rig.fixtures[0].spread = 1.0;
        let xs: Vec<f32> = crate::cells(&rig).iter().map(|c| ((c.rect[0] + c.rect[2] / 2.0) * 1000.0).round() / 1000.0).collect();
        assert_eq!(xs, [0.1, 0.3, 0.5, 0.1, 0.3, 0.5]);
        // a mode of one colour is one spot
        rig.fixtures[0].mode = "One colour".into();
        assert_eq!(crate::cells(&rig).len(), 1);
        // a spot left empty in pixelKeys keeps the pixels after it in place
        let holed = r#"{"name": "Holed", "matrix": {"pixelKeys": [[["a", null], ["c", "d"]]]}, "templateChannels": {
            "Red $pixelKey": {"capability": {"type": "ColorIntensity", "color": "Red"}}},
            "modes": [{"name": "A", "channels": [{"insert": "matrixChannels", "repeatFor": "eachPixelXYZ", "templateChannels": ["Red $pixelKey"]}]}]}"#;
        let holed = from_ofl(holed, "X").unwrap();
        assert_eq!((holed.grid, reds(&holed.modes[0])), (Some(Grid::plain(2, 2)), vec![0, 2, 3]));
    }

    #[test]
    fn a_wired_grid_places_its_pixels_from_its_start_corner() {
        let snake = Grid { start: crate::Corner::BottomRight, snake: true, ..Grid::plain(3, 2) };
        let places: Vec<(usize, usize)> = (0..6).map(|n| snake.place(n)).collect();
        assert_eq!(places, [(2, 1), (1, 1), (0, 1), (0, 0), (1, 0), (2, 0)]);
        let down = Grid { columns_first: true, ..Grid::plain(3, 2) };
        let places: Vec<(usize, usize)> = (0..6).map(|n| down.place(n)).collect();
        assert_eq!(places, [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
    }

    #[test]
    fn a_bar_on_an_area_spreads_its_pixels_along_the_longer_side_and_shares_a_point() {
        let mut rig = rig_of(pixel_bar(4));
        rig.fixtures[0].sample = Sample::Area([0.0, 0.0, 0.1, 0.8]);
        let ys: Vec<f32> = crate::cells(&rig).iter().map(|c| (c.rect[1] * 1000.0).round() / 1000.0).collect();
        assert_eq!(ys, [0.0, 0.2, 0.4, 0.6]);
        assert!(crate::cells(&rig).iter().all(|c| c.rect[0] == 0.0 && c.rect[2] == 0.1));
        rig.fixtures[0].sample = Sample::Point([0.5, 0.5]);
        let cells = crate::cells(&rig);
        assert!(cells.iter().all(|c| c.rect == cells[0].rect));
    }

    #[test]
    fn bad_files_say_why() {
        let err = |json: &str| from_ofl(json, "X").unwrap_err();
        assert!(err("{ not json").contains("not a fixture file"));
        assert!(err(r#"{"modes": []}"#).contains("no \"name\""));
        assert!(err(r#"{"name": "Par", "modes": []}"#).contains("no modes"));
        assert!(err(r#"{"name": "Par", "modes": [{"name": "A"}]}"#).contains("lists no channels"));
        assert!(err(r#"{"name": "Par", "modes": [{"name": "A", "channels": [3]}]}"#).contains("not a channel"));
        let grid = r#"{"name": "Wall", "matrix": {"pixelCount": [4, 4, 1]}, "templateChannels": {},
            "modes": [{"name": "A", "channels": [{"insert": "matrixChannels", "repeatFor": "eachPixelABC", "templateChannels": ["Red $pixelKey"]}]}]}"#;
        assert!(from_ofl(grid, "X").is_ok(), "a flat grid imports");
        assert!(err(&grid.replace("[4, 4, 1]", "[2, 2, 2]")).contains("3D block"));
        assert!(err(&grid.replace("[4, 4, 1]", "[64, 64, 1]")).contains("more pixels than a universe"));
        assert!(
            err(&grid.replace("\"pixelCount\": [4, 4, 1]", "\"pixelCount\": [4, 1, 1]").replace("eachPixelABC", "eachPixelGroup"))
                .contains("pixel groups")
        );
        // odd numbers and unknown things never panic and never give NaN
        let odd = r#"{"name": "Odd", "physical": {"focus": {"panMax": "infinity"}}, "availableChannels": {
            "X": {"defaultValue": -4, "capabilities": [{"dmxRange": [9, 2], "type": "ShutterStrobe", "speedStart": "NaNHz", "speedEnd": "1Hz"}]}},
            "modes": [{"name": "A", "channels": ["X", "Y"]}, {"name": "A", "channels": ["X"]}]}"#;
        let odd = from_ofl(odd, "").unwrap();
        assert_eq!((odd.key.as_str(), odd.pan_degrees, odd.modes[1].name.as_str()), ("ofl/unknown/odd", None, "A (2)"));
        assert_eq!(odd.modes[0].channels[1].feature, Feature::Other("Y".into()));
    }
}
