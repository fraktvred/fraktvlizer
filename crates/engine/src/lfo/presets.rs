//! LFO presets: the built-in catalogue (the design board's, never written to disk) and the type the user's own
//! are saved as (`lfo_presets.json` in the UI's settings folder).

use super::*;

/// The built-in folders, in the catalogue's order; the user's own presets come after them, in "Yours" unless named.
pub const FOLDERS: [&str; 5] = ["Basics", "Rhythm", "Stepped", "Organic", "Build"];
/// The folder the user's presets go in unless they name another.
pub const YOURS: &str = "Yours";

/// A saved LFO: its wave, and the modulation's Every and Amount, which a preset sets too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub folder: String,
    pub lfo: Lfo,
    /// `Modulation::beats`: a cycle's beats on Rate::Beat.
    pub beats: f32,
    /// `Modulation::amount`, -1..1.
    pub amount: f32,
}

impl Default for Preset {
    fn default() -> Preset {
        Preset { name: String::new(), folder: YOURS.into(), lfo: Lfo::default(), beats: 4.0, amount: 0.5 }
    }
}

impl Preset {
    /// The modulation this preset makes, its label set to the preset's name.
    pub fn modulation(&self) -> Modulation {
        let mut lfo = self.lfo.clone();
        lfo.preset = Some(self.name.clone());
        Modulation { source: Source::Lfo, amount: self.amount, shape: Shape::Sine, beats: self.beats, gate: 0.0, lfo: Some(Box::new(lfo)) }
    }

    /// Puts this preset into `modulation` (its source becomes the LFO), keeping the gate.
    pub fn apply(&self, modulation: &mut Modulation) {
        let gate = modulation.gate;
        *modulation = Modulation { gate, ..self.modulation() };
    }

    /// A preset from a value's modulation, as Save as preset makes it.
    pub fn from(name: &str, folder: &str, modulation: &Modulation) -> Preset {
        let mut lfo = modulation.lfo.as_deref().cloned().unwrap_or_else(|| Lfo::from_shape(modulation.shape));
        lfo.preset = None;
        Preset { name: name.into(), folder: folder.into(), lfo, beats: modulation.beats, amount: modulation.amount }
    }

    /// Whether `modulation` plays exactly this preset (the label aside): else the picker says "edited".
    pub fn plays(&self, modulation: &Modulation) -> bool {
        let Some(lfo) = modulation.lfo.as_deref() else { return false };
        let same_wave = Lfo { preset: None, ..lfo.clone() } == Lfo { preset: None, ..self.lfo.clone() };
        // Every only counts on the beat
        let same_rate = lfo.hz().is_some() || (modulation.beats - self.beats).abs() < 1e-4;
        modulation.source == Source::Lfo && same_wave && same_rate && (modulation.amount - self.amount).abs() < 1e-4
    }

    /// Every number in range, as `Lfo::mend` does; a nameless preset gets a name.
    pub fn mend(&mut self) {
        self.lfo.mend();
        self.lfo.preset = None;
        self.beats = finite(self.beats, 4.0).clamp(0.01, 256.0);
        self.amount = finite(self.amount, 0.5).clamp(-1.0, 1.0);
        if self.name.trim().is_empty() {
            self.name = "Preset".into();
        }
        if self.folder.trim().is_empty() {
            self.folder = YOURS.into();
        }
    }
}

/// The built-in presets, as the design board lists them. Launch's presets (Riser, Fall) start Free while
/// Launch is not built: on an 8 or 4 bar Every they still line up with the bars.
pub fn built_in() -> &'static [Preset] {
    static PRESETS: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    PRESETS.get_or_init(|| {
        let one = |folder: &str, name: &str, beats: f32, amount: f32, lfo: Lfo| Preset {
            name: name.into(),
            folder: folder.into(),
            lfo,
            beats,
            amount,
        };
        let wave = |shape: Wave| Lfo { shape, ..Lfo::default() };
        vec![
            one("Basics", "Sine", 4.0, 0.5, wave(Wave::Sine)),
            one("Basics", "Triangle", 4.0, 0.5, wave(Wave::Triangle)),
            one("Basics", "Saw up", 4.0, 0.5, wave(Wave::Saw)),
            one("Basics", "Ramp down", 1.0, 0.5, wave(Wave::Ramp)),
            one("Basics", "Square", 2.0, 0.5, wave(Wave::Pulse)),
            one("Rhythm", "Kick pump", 1.0, -0.6, Lfo { skew: -0.6, smooth: 0.15, start: Start::Kick, ..wave(Wave::Ramp) }),
            one("Rhythm", "Offbeat gate", 1.0, 0.5, Lfo { width: 0.35, phase: 0.5, ..wave(Wave::Pulse) }),
            one("Rhythm", "Triplet bounce", 1.0, 0.5, Lfo { feel: Feel::Triplet, skew: -0.4, ..wave(Wave::Triangle) }),
            one("Rhythm", "Dotted swell", 1.0, 0.5, Lfo { feel: Feel::Dotted, skew: 0.5, ..wave(Wave::Sine) }),
            one("Rhythm", "Stutter 1/16", 0.25, 0.5, Lfo { width: 0.4, ..wave(Wave::Pulse) }),
            one("Stepped", "Staircase 4", 4.0, 0.5, Lfo { steps: 4, ..wave(Wave::Saw) }),
            one("Stepped", "Sample & hold", 4.0, 0.5, wave(Wave::Hold)),
            one("Stepped", "Eight steps", 8.0, 0.5, Lfo { steps: 8, ..wave(Wave::Triangle) }),
            one("Organic", "Drift", 16.0, 0.5, Lfo { smooth: 0.3, ..wave(Wave::Drift) }),
            one("Organic", "Breathe", 16.0, 0.5, Lfo { skew: 0.35, smooth: 0.2, ..wave(Wave::Sine) }),
            one("Organic", "Wander", 4.0, 0.5, Lfo { rate: Rate::Hz(0.08), bipolar: true, ..wave(Wave::Drift) }),
            one("Build", "Riser 8 bars", 32.0, 0.5, Lfo { skew: 0.5, ..wave(Wave::Saw) }),
            one("Build", "Fall 4 bars", 16.0, 0.5, Lfo { skew: -0.5, ..wave(Wave::Ramp) }),
        ]
    })
}
