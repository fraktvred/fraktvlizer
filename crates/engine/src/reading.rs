//! How a parameter's 0..1 value reads to a person. Every parameter is stored, modulated and mapped
//! as 0..1; a `Reading` only says what the shader makes of it, so the value box can show "6 sides"
//! instead of 0.17. A stepped reading must mirror its WGSL exactly (`floor(v * k)` or
//! `floor(v * k + 0.5)`), or the box would name another step than the picture shows.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    /// 0..1, two decimals.
    Plain,
    /// A smooth number from `min` to `max` (a shader node's `// 0..360`).
    Range {
        min: f32,
        max: f32,
    },
    Steps(Steps),
    /// A number that grows by the same factor for every step of the slider, `min * (max / min)^v` (FM's
    /// Carrier, 0.05 × 6000^v). With `off`, the top hundredth of the slider reads as that name (the WGSL
    /// switches the thing off at `v >= 0.99`), the range is spread over the rest and read as a whole number,
    /// rounded down (FM's Levels).
    Log {
        min: f32,
        max: f32,
        off: Option<&'static str>,
    },
}

/// Whole steps: step `i` of `v` is `floor(v * k)` (`round` false) or `floor(v * k + 0.5)`, at most
/// `floor(k)`. It reads as `names[i]`, or the number `from + i * by` past the names (so a first
/// step "Smooth" can come before numbered ones).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub k: f32,
    pub round: bool,
    pub from: f32,
    pub by: f32,
    pub names: &'static [&'static str],
}

impl Steps {
    /// `from + floor(v * k + 0.5) * by`.
    pub const fn round(k: f32, from: f32, by: f32) -> Steps {
        Steps { k, round: true, from, by, names: &[] }
    }
    /// `from + floor(v * k) * by`.
    pub const fn floor(k: f32, from: f32, by: f32) -> Steps {
        Steps { k, round: false, from, by, names: &[] }
    }
    /// One name per step, `floor(v * (names - 1) + 0.5)`.
    pub const fn names(names: &'static [&'static str]) -> Steps {
        Steps { k: (names.len() - 1) as f32, round: true, from: 0.0, by: 1.0, names }
    }
    /// The same steps read through `floor(v * k)` instead.
    pub const fn floored(self, k: f32) -> Steps {
        Steps { k, round: false, ..self }
    }

    pub fn count(&self) -> usize {
        self.k.floor() as usize + 1
    }

    pub fn index(&self, value: f32) -> usize {
        let at = value.clamp(0.0, 1.0) * self.k + if self.round { 0.5 } else { 0.0 };
        (at.floor() as usize).min(self.count() - 1)
    }

    /// The value that stands for step `index`: its middle, so a modulation nudge does not tip it.
    pub fn value(&self, index: usize) -> f32 {
        let index = index.min(self.count() - 1) as f32;
        if self.round { (index / self.k).min(1.0) } else { ((index + 0.5) / self.k).min(1.0) }
    }

    pub fn label(&self, index: usize) -> String {
        match self.names.get(index) {
            Some(name) => name.to_string(),
            None => number(self.from + index as f32 * self.by, self.by.fract() == 0.0),
        }
    }
}

fn number(value: f32, whole: bool) -> String {
    if whole { format!("{value:.0}") } else { format!("{value:.2}") }
}

impl Reading {
    /// What `value` (0..1) reads as.
    pub fn show(&self, value: f32) -> String {
        match self {
            Reading::Plain => format!("{value:.2}"),
            Reading::Range { min, max } => {
                let span = (max - min).abs();
                let decimals = if span >= 100.0 {
                    0
                } else if span >= 10.0 {
                    1
                } else {
                    2
                };
                format!("{:.*}", decimals, min + value.clamp(0.0, 1.0) * (max - min))
            }
            Reading::Steps(steps) => steps.label(steps.index(value)),
            Reading::Log { min, max, off } => {
                let value = value.clamp(0.0, 1.0);
                match off {
                    Some(off) if value >= 0.99 => off.to_string(),
                    Some(_) => format!("{:.0}", (min * (max / min).powf(value / 0.99)).floor()),
                    None => {
                        // as many decimals as a small number needs to show two digits
                        let number = min * (max / min).powf(value);
                        let decimals = (1 - number.abs().max(1e-6).log10().floor() as i32).clamp(1, 5) as usize;
                        format!("{number:.decimals$}")
                    }
                }
            }
        }
    }

    /// The 0..1 value a typed reading stands for: a step's name or number, or a number in the range.
    pub fn parse(&self, typed: &str) -> Option<f32> {
        let typed = typed.trim();
        if let Reading::Steps(steps) = self
            && let Some(index) = steps.names.iter().position(|name| name.eq_ignore_ascii_case(typed))
        {
            return Some(steps.value(index));
        }
        if let Reading::Log { off: Some(off), .. } = self
            && off.eq_ignore_ascii_case(typed)
        {
            return Some(1.0);
        }
        // "nan" parses as a number and passes every clamp; saved, it is `null`, which no show loads again
        let number: f32 = typed.replace(',', ".").parse().ok().filter(|number: &f32| number.is_finite())?;
        Some(match self {
            Reading::Plain => number.clamp(0.0, 1.0),
            Reading::Range { .. } | Reading::Log { .. } => self.from_units(number)?,
            Reading::Steps(steps) => {
                let index = ((number - steps.from) / steps.by).round().max(0.0) as usize;
                steps.value(index)
            }
        })
    }

    /// The 0..1 value of a number in this reading's units (a shader node's default).
    pub fn from_units(&self, number: f32) -> Option<f32> {
        let fraction = match self {
            Reading::Plain => number,
            Reading::Range { min, max } => (number - min) / (max - min),
            Reading::Steps(steps) => ((number - steps.from) / steps.by / steps.k).clamp(0.0, 1.0),
            // the middle of a whole number's stretch, so it reads back as itself; never into the top hundredth
            Reading::Log { min, max, off: Some(_) } => (((number + 0.5) / min).ln() / (max / min).ln() * 0.99).min(0.9899),
            Reading::Log { min, max, off: None } => (number / min).ln() / (max / min).ln(),
        };
        fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))
    }

    /// The nearest value that reads as a whole step; others stay as they are.
    pub fn snap(&self, value: f32) -> f32 {
        match self {
            Reading::Steps(steps) => steps.value(steps.index(value)),
            _ => value,
        }
    }

    /// The value one step up (`by` 1) or down (-1) from `value`, or None when it is not stepped.
    pub fn step(&self, value: f32, by: i32) -> Option<f32> {
        let Reading::Steps(steps) = self else { return None };
        let index = (steps.index(value) as i32 + by).clamp(0, steps.count() as i32 - 1);
        Some(steps.value(index as usize))
    }

    /// WGSL that turns `value` (an expression of 0..1) into what this reading shows.
    pub fn wgsl(&self, value: &str) -> String {
        match self {
            Reading::Plain => value.into(),
            Reading::Range { min, max } => format!("({min:?} + {value} * {:?})", max - min),
            Reading::Log { min, max, off } => {
                let spread = if off.is_some() { " / 0.99" } else { "" };
                format!("({min:?} * pow({:?}, {value}{spread}))", max / min)
            }
            Reading::Steps(steps) => {
                let half = if steps.round { " + 0.5" } else { "" };
                format!("({:?} + min(floor({value} * {:?}{half}), {:?}) * {:?})", steps.from, steps.k, steps.k.floor(), steps.by)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_as_their_wgsl_does() {
        // Tunnel's Sides: 4 + floor(v * 12 + 0.5)
        let sides = Reading::Steps(Steps::round(12.0, 4.0, 1.0));
        assert_eq!(sides.show(0.0), "4");
        assert_eq!(sides.show(1.0), "16");
        assert_eq!(sides.show(0.17), "6");
        assert_eq!(sides.parse("6").map(|v| sides.show(v)), Some("6".into()));
        // LED wall's Pattern: floor(v * 3.99)
        let pattern = Reading::Steps(Steps::names(&["Every bar", "Sparkle", "Sweep", "Rings"]).floored(3.99));
        assert_eq!(pattern.show(0.24), "Every bar");
        assert_eq!(pattern.show(0.26), "Sparkle");
        assert_eq!(pattern.show(1.0), "Rings");
        assert_eq!(pattern.parse("sweep").map(|v| pattern.show(v)), Some("Sweep".into()));
        for index in 0..4 {
            let Reading::Steps(steps) = pattern else { unreachable!() };
            assert_eq!(steps.index(steps.value(index)), index);
        }
        assert_eq!(pattern.step(0.0, 1).map(|v| pattern.show(v)), Some("Sparkle".into()));
        assert_eq!(pattern.step(1.0, 1).map(|v| pattern.show(v)), Some("Rings".into()));
        // Thermal's Steps: n = 1 + floor(v * 15.99), smooth below 2; names only its first step
        let bands = crate::EFFECTS.iter().find(|def| def.name == "Thermal").unwrap().reading(2);
        assert_eq!(bands.show(0.0), "Smooth");
        assert_eq!(bands.show(0.07), "2");
        assert_eq!(bands.show(1.0), "16");
        assert_eq!(bands.parse("smooth").map(|v| bands.show(v)), Some("Smooth".into()));
        assert_eq!(bands.parse("5").map(|v| bands.show(v)), Some("5".into()));
    }

    /// Every named step has a name, and every stepped parameter belongs to its definition.
    #[test]
    fn the_step_tables_fit_their_definitions() {
        let generators = crate::GENERATORS.iter().map(|def| (def.name, def.params.len(), (0..8).map(|i| def.reading(i)).collect()));
        let effects = crate::EFFECTS.iter().map(|def| (def.name, def.params.len(), (0..8).map(|i| def.reading(i)).collect()));
        let mut stepped = 0;
        for (name, params, readings) in generators.chain(effects).collect::<Vec<(&str, usize, Vec<Reading>)>>() {
            for (index, reading) in readings.into_iter().enumerate() {
                let Reading::Steps(steps) = reading else { continue };
                stepped += 1;
                assert!(index < params, "{name} has no parameter {index}");
                assert!(steps.names.len() <= steps.count(), "{name} {index}: more names than steps");
                for step in 0..steps.count() {
                    assert_eq!(steps.index(steps.value(step)), step, "{name} {index}: step {step} reads as itself");
                }
            }
        }
        assert!(stepped > 40, "{stepped}");
    }

    /// Only a stepped parameter glides (a smooth one has nothing to glide between).
    #[test]
    fn every_gliding_parameter_is_stepped() {
        let generators = crate::GENERATORS.iter().map(|def| (def.name, (0..12).map(|i| (def.glides(i), def.reading(i))).collect()));
        let effects = crate::EFFECTS.iter().map(|def| (def.name, (0..12).map(|i| (def.glides(i), def.reading(i))).collect()));
        let mut gliding = 0;
        for (name, params) in generators.chain(effects).collect::<Vec<(&str, Vec<(bool, Reading)>)>>() {
            for (index, (glides, reading)) in params.into_iter().enumerate() {
                if glides {
                    gliding += 1;
                    assert!(matches!(reading, Reading::Steps(_)), "{name} {index} glides but is not stepped");
                }
            }
        }
        assert_eq!(gliding, 14);
    }

    #[test]
    fn a_log_reads_and_types_in_its_units() {
        // FM's Carrier and Levels at the site's defaults
        let carrier = Reading::Log { min: 0.05, max: 300.0, off: None };
        assert_eq!(carrier.show(0.126), "0.15");
        assert_eq!(carrier.show(0.0), "0.050");
        assert_eq!(carrier.show(1.0), "300.0");
        assert_eq!(carrier.parse("0.15").map(|v| carrier.show(v)), Some("0.15".into()));
        assert_eq!(carrier.parse("0"), None);
        let levels = Reading::Log { min: 2.0, max: 255.0, off: Some("Off") };
        assert_eq!(levels.show(0.337), "10");
        assert_eq!(levels.show(0.0), "2");
        assert_eq!(levels.show(0.989), "253");
        assert_eq!(levels.show(0.99), "Off");
        assert_eq!(levels.parse("off"), Some(1.0));
        for typed in ["2", "10", "64", "254"] {
            assert_eq!(levels.parse(typed).map(|v| levels.show(v)), Some(typed.into()));
        }
    }

    #[test]
    fn a_range_reads_and_types_in_its_units() {
        let range = Reading::Range { min: 0.0, max: 360.0 };
        assert_eq!(range.show(0.5), "180");
        assert_eq!(range.parse("90"), Some(0.25));
        assert_eq!(range.from_units(720.0), Some(1.0));
        assert_eq!(range.parse("nan"), None);
    }
}
