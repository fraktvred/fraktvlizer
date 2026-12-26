//! A colour the user picks (own colours, the background, a text's colour): Hue, Saturation and
//! Brightness, each a `Param` a modulator or a mapping can move (colour picker B, user 2026-11-23).

use crate::{Param, Signals};
use serde::{Deserialize, Deserializer, Serialize};

/// Hue, Saturation and Brightness, each 0..1 (Hue 1 is round to red again). Kept as HSB, not RGB,
/// so a grey keeps its hue while Saturation passes 0 and back. Files before it held `[r, g, b]`,
/// which still load (`Deserialize` below), so favourites, the Jam log and old shows read as they were.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Colour {
    pub hue: Param,
    pub saturation: Param,
    pub brightness: Param,
}

impl Colour {
    /// The colour with no modulation, RGB 0..1.
    pub fn rgb(&self) -> [f32; 3] {
        rgb_of(self.hue.value, self.saturation.value, self.brightness.value)
    }

    /// The colour this frame, RGB 0..1. Hue wraps round under modulation, so an LFO circles the wheel.
    pub fn at(&self, signals: &Signals) -> [f32; 3] {
        let hue = self.hue.value + self.hue.moved(signals);
        rgb_of(if hue.is_finite() { hue.rem_euclid(1.0) } else { 0.0 }, self.saturation.at(signals), self.brightness.at(signals))
    }

    /// Hue, Saturation, Brightness in that order.
    pub fn channels_mut(&mut self) -> [&mut Param; 3] {
        [&mut self.hue, &mut self.saturation, &mut self.brightness]
    }

    pub fn channels(&self) -> [&Param; 3] {
        [&self.hue, &self.saturation, &self.brightness]
    }

    /// Within 0..1, no NaN; a Hue past either end goes round the wheel, as `at` reads it.
    pub fn mend(&mut self) {
        if self.hue.value.is_finite() && !(0.0..=1.0).contains(&self.hue.value) {
            self.hue.value = self.hue.value.rem_euclid(1.0);
        }
        self.channels_mut().into_iter().for_each(Param::mend);
    }

    pub fn modulated(&self) -> bool {
        self.channels().iter().any(|channel| channel.modulation.is_some())
    }

    /// Takes `rgb`'s values and keeps the modulations; a grey keeps the hue it had.
    pub fn set_rgb(&mut self, rgb: [f32; 3]) {
        let [h, s, b] = hsb_of(rgb);
        if s > 0.0 {
            self.hue.value = h;
        }
        (self.saturation.value, self.brightness.value) = (s, b);
    }
}

impl From<[f32; 3]> for Colour {
    fn from(rgb: [f32; 3]) -> Colour {
        let [h, s, b] = hsb_of(rgb);
        Colour { hue: Param::new(h), saturation: Param::new(s), brightness: Param::new(b) }
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Colour, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        #[allow(clippy::large_enum_variant)] // one at a time, gone once read
        enum Stored {
            Rgb([f32; 3]),
            Hsb { hue: Param, saturation: Param, brightness: Param },
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Rgb(rgb) => Colour::from(rgb),
            Stored::Hsb { hue, saturation, brightness } => Colour { hue, saturation, brightness },
        })
    }
}

/// RGB of hue, saturation and brightness, all 0..1.
pub fn rgb_of(hue: f32, saturation: f32, brightness: f32) -> [f32; 3] {
    let clean = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
    let (s, v) = (clean(saturation), clean(brightness));
    let h = clean(hue) * 6.0;
    let sector = (h.floor() as i32).rem_euclid(6);
    let f = h - h.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match sector {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Hue, saturation and brightness of RGB 0..1 (out of range and NaN clamped first); a grey's hue is 0.
pub fn hsb_of(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    if delta <= 0.0 {
        return [0.0, 0.0, max];
    }
    let hue = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    [hue / 6.0, delta / max, max]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Modulation, Shape, Source};

    #[test]
    fn rgb_goes_round_and_old_files_load() {
        for rgb in [[0.278, 0.059, 0.957], [0.0, 0.9, 1.0], [1.0, 1.0, 1.0], [0.0; 3], [0.5, 0.5, 0.5], [1.0, 0.2, 0.0]] {
            let back = Colour::from(rgb).rgb();
            assert!(rgb.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-6), "{rgb:?} came back {back:?}");
        }
        let old: Colour = serde_json::from_str("[1.0, 0.0, 0.0]").unwrap();
        assert_eq!(old.rgb(), [1.0, 0.0, 0.0]);
        let new: Colour = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(new, old);
    }

    #[test]
    fn hue_wraps_round_and_a_grey_keeps_its_hue() {
        let mut colour = Colour::from([1.0, 0.0, 0.0]);
        colour.hue.value = 0.9;
        colour.hue.modulation =
            Some(Modulation { source: Source::Lfo, amount: 0.2, shape: Shape::Saw, beats: 1.0, gate: 0.0, ..Default::default() });
        let signals = Signals { beat: 0.5, ..Signals::default() };
        // 0.9 + 0.2 × the saw at half = 1.0, round to red, not clamped at the pink of 1.0 either way
        let [r, g, b] = colour.at(&signals);
        assert!(r > 0.99 && g < 0.01 && b < 0.01, "{:?}", [r, g, b]);
        let mut grey = Colour::from([0.0, 0.9, 1.0]);
        let hue = grey.hue.value;
        grey.set_rgb([0.5; 3]);
        assert_eq!(grey.hue.value, hue);
    }
}
