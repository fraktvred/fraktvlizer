//! FFGL plugins (Resolume's FreeFrame GL 2): effects and sources other people build, run on the
//! show's frames.
//!
//! Each plugin runs in a helper process of its own (user, 2026-12-04), so a plugin that crashes
//! or hangs stops only itself and the show plays on. The helper is this same program started with
//! `HOST_FLAG` (`serve_if_asked`, first thing in `main`), so a release bundles nothing new. On
//! macOS (`host`, `helper`): the helper holds an OpenGL 4.1 context and the plugin; the frames
//! cross as IOSurfaces both Metal and OpenGL see as textures, handed to the helper as mach ports
//! (`mach`; an IOSurface's global id needs the deprecated `kIOSurfaceIsGlobal`, which any process
//! could read), and the helper's stdin and stdout carry the rest as JSON lines (`ToHost`,
//! `FromHost`). Windows and Linux are not built yet: there `serve_if_asked` refuses.
use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
mod abi;
#[cfg(target_os = "macos")]
mod gl;
#[cfg(target_os = "macos")]
mod helper;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod mach;

#[cfg(target_os = "macos")]
pub use helper::{Health, Helper};

/// The first argument that makes this program an FFGL helper; the second is the mach service the
/// helper checks in under.
pub const HOST_FLAG: &str = "--ffgl-host";

/// What a plugin says about itself once loaded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
    /// The four characters a plugin is known by (`PluginInfoStruct::PluginUniqueID`).
    pub id: String,
    pub kind: PluginKind,
    pub params: Vec<ParamInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginKind {
    Effect,
    Source,
    /// Mixes two inputs: not offered (the app's transitions are its own).
    Mixer,
}

/// One of a plugin's parameters, in its order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamInfo {
    pub name: String,
    pub kind: ParamKind,
    /// 0..1, as the show keeps every value; an option's is its choice's place (`ParamKind::to_plugin`).
    pub default: f32,
}

/// How a parameter is shown and what its 0..1 value means to the plugin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ParamKind {
    /// From `min` to `max` (FFGL 2's range; 0..1 for most, colour channels and positions).
    Number { min: f32, max: f32 },
    /// Whole numbers from `min` to `max`.
    Whole { min: f32, max: f32 },
    /// Off below a half.
    Toggle,
    /// Fires while the value is over a half (a button held).
    Event,
    /// One of named choices, each with the value the plugin takes for it.
    Choice { names: Vec<String>, values: Vec<f32> },
    /// Text, a file or a buffer: kept at the plugin's default, not shown (FFGL type number).
    Unsupported(u32),
}

impl ParamKind {
    /// The value the plugin is sent for the show's 0..1 `value`.
    pub fn to_plugin(&self, value: f32) -> f32 {
        let value = value.clamp(0.0, 1.0);
        match self {
            ParamKind::Unsupported(_) => value,
            ParamKind::Number { min, max } => min + value * (max - min),
            ParamKind::Whole { min, max } => (min + value * (max - min)).round(),
            ParamKind::Toggle | ParamKind::Event => f32::from(u8::from(value >= 0.5)),
            ParamKind::Choice { values, .. } => match values.len() {
                0 => 0.0,
                n => values[((value * (n - 1) as f32).round() as usize).min(n - 1)],
            },
        }
    }

    /// The show's 0..1 value for a value the plugin gave (its default).
    pub fn from_plugin(&self, plugin: f32) -> f32 {
        let value = match self {
            ParamKind::Toggle | ParamKind::Event | ParamKind::Unsupported(_) => plugin,
            ParamKind::Number { min, max } | ParamKind::Whole { min, max } if max > min => (plugin - min) / (max - min),
            ParamKind::Number { .. } | ParamKind::Whole { .. } => 0.0,
            ParamKind::Choice { values, .. } => {
                let nearest = values.iter().enumerate().min_by(|a, b| (a.1 - plugin).abs().total_cmp(&(b.1 - plugin).abs()));
                match (nearest, values.len()) {
                    (Some((at, _)), n) if n > 1 => at as f32 / (n - 1) as f32,
                    _ => 0.0,
                }
            }
        };
        if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// What the app tells a helper, one JSON line each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ToHost {
    /// Load the plugin at `path` (a `.bundle`); answered by `Loaded` or `Failed`.
    Load { path: String },
    /// `SLOTS` input then `SLOTS` output surfaces of this size follow as one mach message; answered
    /// by `Ready`. Sent again when the size changes.
    Surfaces { width: u32, height: u32 },
    /// Draw input surface `slot` through the plugin into output surface `slot`; answered by `Done`.
    Frame { number: u64, slot: usize, values: Vec<f32>, time: f64, bpm: f32, bar_phase: f32 },
}

/// What a helper answers, one JSON line each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum FromHost {
    Loaded(PluginInfo),
    Failed(String),
    Ready,
    /// The frame is drawn and OpenGL has finished it.
    Done {
        number: u64,
    },
}

/// Input and output surfaces each; frame n uses slot n % SLOTS. Three, so the app copies frame n
/// while the helper draws n − 1 and the layer shows n − 2, each in a surface of its own
/// (`helper.rs` says why that holds).
pub(crate) const SLOTS: usize = 3;

/// Run as an FFGL helper and exit, when this program was started as one (`HOST_FLAG`); else return.
/// Called first thing in `main`, before any window or GPU.
pub fn serve_if_asked() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(HOST_FLAG) {
        return;
    }
    let service = args.next().unwrap_or_default();
    #[cfg(target_os = "macos")]
    std::process::exit(host::serve(&service));
    #[cfg(not(target_os = "macos"))]
    {
        eprintln!("FFGL plugins are not built for this system yet (service {service})");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_reach_the_plugin_in_its_own_terms() {
        let whole = ParamKind::Whole { min: 2.0, max: 10.0 };
        assert_eq!(whole.to_plugin(0.5), 6.0);
        assert_eq!(whole.from_plugin(6.0), 0.5);
        let choice = ParamKind::Choice { names: vec!["A".into(), "B".into(), "C".into()], values: vec![0.0, 0.25, 1.0] };
        assert_eq!(choice.to_plugin(0.5), 0.25);
        assert_eq!(choice.to_plugin(1.0), 1.0);
        assert_eq!(choice.from_plugin(0.25), 0.5);
        assert_eq!(ParamKind::Toggle.to_plugin(0.49), 0.0);
        assert_eq!(ParamKind::Number { min: 0.0, max: 1.0 }.from_plugin(f32::NAN), 0.0);
        assert_eq!(ParamKind::Number { min: -1.0, max: 1.0 }.to_plugin(0.25), -0.5);
        assert_eq!(ParamKind::Whole { min: 1.0, max: 1.0 }.from_plugin(1.0), 0.0);
    }

    #[test]
    fn messages_are_one_line_each() {
        let frame = ToHost::Frame { number: 7, slot: 1, values: vec![0.5], time: 1.5, bpm: 128.0, bar_phase: 0.25 };
        let line = serde_json::to_string(&frame).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<ToHost>(&line).unwrap(), frame);
    }
}
