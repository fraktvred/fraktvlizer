//! Runs of point-wise effects (`EffectDef::fuses`) in a chain drawn as one pass: a compile step over
//! a frame's passes, as a patch is one over its graph. The show never sees it: each effect keeps its
//! own values, modulation, colours, order and bypass. Each effect's WGSL is the one source; the
//! fused shader is made from it. Its values ride in `u.chain`, so only a change of the run's
//! shape (which effects, in which order) builds a pipeline, through `Pipelines` as any other.
//! Until that is ready the run is drawn effect by effect as before.

use super::*;

/// Effects in one fused pass; a longer run is cut into passes of this many. Bounded by `u.chain`.
pub(crate) const MOST_FUSED: usize = 4;

/// `u.chain` rows per effect: its `u.p`, its `u.q[0]` and `u.q[1]`, its four own colours.
pub(crate) const FUSED_ROWS: usize = 7;

const _: () = assert!(MOST_FUSED * FUSED_ROWS <= CHAIN_ROWS);

/// The pipeline key of a run of effects (indices in `EFFECTS`), in order.
pub(crate) fn fused_key(effects: &[usize]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    effects.hash(&mut hasher);
    hasher.finish()
}

/// The shader that draws `effects` one after another on each pixel. Every effect's `fx` is its
/// own WGSL with its top-level names prefixed, `src` reading the pixel the effect before it made,
/// and `u.p`, `u.q` and `u.own` its rows of `u.chain`; each output is clipped as its own pass's
/// fragment would (`EFFECT_FRAGMENT`, or `BRIGHTEN_FRAGMENT` for one that brightens).
pub(crate) fn fused_source(effects: &[usize]) -> String {
    // the palette helpers (`own_ramp`, `vivid`...) read the own colours of the effect running now
    let uniform = UNIFORM.replace("u.own[", "u.chain[own_at + ");
    assert_ne!(uniform, UNIFORM, "the own colour helpers no longer read u.own");
    // Each effect's output is cut to half-float precision as its own pass's Rgba16Float target did: on
    // Apple GPUs that store truncates (round to nearest made it worse), and a band edge (Thermal's Steps)
    // read unrounded put a few hundred pixels a band off, more after Oil paint or Compression. With it
    // the welcome show's columns are byte for byte as unfused on the M3. shortcut: GPUs whose targets
    // round to nearest can still flip a pixel on such an edge; measure there before matching them.
    let mut wgsl = format!(
        "{VERTEX}{uniform}{SOURCE}\nvar<private> own_at: u32;\nvar<private> fused_in: vec3f;\n\
         fn fused_src(uv: vec2f) -> vec3f {{ return fused_in; }}\n\
         fn fused_half(c: vec3f) -> vec3f {{ return bitcast<vec3f>(bitcast<vec3u>(c) & vec3u(0xffffe000u)); }}\n"
    );
    let mut body = String::new();
    for (stage, effect) in effects.iter().enumerate() {
        let def = &EFFECTS[*effect];
        let row = stage * FUSED_ROWS;
        let mut code = def.wgsl.replace("u.own[", "u.chain[own_at + ");
        // each parameter is read as one component (the engine CLAUDE.md), as the patch compiler relies on too
        for (index, field) in ["x", "y", "z", "w"].iter().enumerate() {
            code = code.replace(&format!("u.p.{field}"), &format!("u.chain[{row}][{index}]"));
            for line in 0..2 {
                code = code.replace(&format!("u.q[{line}].{field}"), &format!("u.chain[{}][{index}]", row + 1 + line));
            }
        }
        let words = patch::words(&code);
        let defined: Vec<&str> = words
            .windows(2)
            .filter(|pair| ["fn", "struct", "const"].contains(&pair[0].0.as_str()))
            .map(|pair| pair[1].0.as_str())
            .collect();
        wgsl += &patch::replace(&code, &|word| {
            if word == "src" {
                return Some("fused_src".into());
            }
            defined.contains(&word).then(|| format!("f{stage}_{word}"))
        });
        wgsl.push('\n');
        let clipped = if def.brightens() {
            format!("max(f{stage}_fx(v.uv), vec3f(0.0))")
        } else {
            format!("clamp(f{stage}_fx(v.uv), vec3f(0.0), max(vec3f(1.0), c))")
        };
        body += &format!("    fused_in = c;\n    own_at = {}u;\n    c = fused_half({clipped});\n", row + 3);
    }
    wgsl + &format!(
        "@fragment fn fs(v: V) -> @location(0) vec4f {{\n    let s = src4(v.uv);\n    var c = s.rgb;\n{body}    return vec4f(c, s.a);\n}}"
    )
}

impl Engine {
    /// Replace each run of two or more point-wise effect passes in `steps` (and their values) by
    /// fused passes of up to `MOST_FUSED`, where their pipeline is built. A run whose pipeline is
    /// not ready yet stays as it is, whole, so a long run asks for one shape at a time.
    pub(crate) fn fuse(&mut self, steps: &mut Vec<(Step, Option<usize>)>) {
        if !self.fuse_effects {
            return;
        }
        let fusable = |step: &Step| match step {
            Step::Effect(index, None, _) if EFFECTS[*index].fuses() => Some(*index),
            _ => None,
        };
        if !steps.windows(2).any(|pair| fusable(&pair[0].0).is_some() && fusable(&pair[1].0).is_some()) {
            return;
        }
        let old_steps = std::mem::take(steps);
        let old_values = std::mem::take(&mut self.values);
        let mut at = 0;
        while at < old_steps.len() {
            let effects: Vec<usize> = old_steps[at..].iter().map_while(|(step, _)| fusable(step)).take(MOST_FUSED).collect();
            if effects.len() < 2 {
                steps.push(old_steps[at].clone());
                self.values.push(old_values[at]);
                at += 1;
                continue;
            }
            let run = effects.len();
            let key = fused_key(&effects);
            if self.pipelines.want(Key::Fused(key), || Some(fused_source(&effects))) == Some(true) {
                // a run never crosses layers (each layer's steps end in its composite): the first's layer is the run's
                steps.push((Step::Fused(key, effects), old_steps[at].1));
                self.values.push(Values::fused(&old_values[at..at + run]));
            } else {
                steps.extend_from_slice(&old_steps[at..at + run]);
                self.values.extend_from_slice(&old_values[at..at + run]);
            }
            at += run;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every point-wise effect reads its values as single components and its picture as `src(uv)`
    /// alone, so the rewrite above leaves nothing reading the pass's own `u.p`, `u.q` or `u.own`.
    #[test]
    fn every_fusing_effect_rewrites_whole() {
        for (index, def) in EFFECTS.iter().enumerate().filter(|(_, def)| def.fuses()) {
            assert_eq!(def.memory(), Memory::None, "{}", def.name);
            assert!(!def.keys(), "{}", def.name);
            let source = fused_source(&[index]);
            let own = source.split_once("var<private> fused_in").expect("the fused head").1;
            let own = own.split_once("@fragment").expect("the fused fragment").0.replace("fused_src(", "");
            for read in ["u.p", "u.q", "u.own", "src4(", "src("] {
                assert!(!own.contains(read), "{} still reads {read}", def.name);
            }
            let calls: Vec<_> = def.wgsl.match_indices("src(").map(|(at, _)| &def.wgsl[at..at + 7]).collect();
            assert!(calls.iter().all(|call| *call == "src(uv)"), "{} samples elsewhere: {calls:?}", def.name);
        }
    }

    /// A chain drawn fused looks as it did drawn pass by pass, within an 8-bit step, own colours
    /// and a brightening effect included.
    #[test]
    fn a_fused_chain_draws_as_its_passes_did() {
        let Gpu { device, queue, .. } = Gpu::open();
        let chains: &[&[&str]] = &[
            &["Exposure", "Brightness / contrast", "Hue", "Colourise", "Invert", "Film grain"],
            &["Thermal", "Threshold"],
            // Thermal's Steps band edges, read from a fused Exposure (`fused_half`)
            &["Exposure", "Thermal", "Invert"],
            &["Strobe", "HDR boost", "Colourise"],
        ];
        for chain in chains {
            let mut clip = Clip::new("Plasma");
            for (place, kind) in chain.iter().enumerate() {
                let mut effect = Effect::new(kind).expect("a built-in effect");
                for (at, param) in effect.params.iter_mut().enumerate() {
                    param.value = 0.3 + 0.13 * ((place + at) % 4) as f32;
                }
                if *kind == "Colourise" {
                    effect.colours = vec![[1.0, 0.2, 0.0].into(), [0.0, 0.4, 1.0].into()];
                }
                clip.effects.push(effect);
            }
            let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Chain", 1) };
            let show = Show { width: 320, height: 180, layers: vec![layer], ..Show::new() };
            let signals = Signals { beat: 2.3, ..Signals::default() };
            let picture = |fuse: bool| {
                let mut engine = Engine::new(device.clone(), queue.clone(), 320, 180);
                engine.fuse_effects = fuse;
                engine.render(&show, 1.7, &signals);
                assert_eq!(engine.pipelines.count(|key| matches!(key, Key::Fused(_))) == 0, !fuse, "{chain:?}");
                engine.read_preview()
            };
            let (fused, apart) = (picture(true), picture(false));
            let most = fused.iter().zip(&apart).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            assert!(most <= 1, "{chain:?}: {most} steps off");
            assert!(apart.iter().any(|value| *value > 8), "{chain:?} drew a picture");
        }
    }
}
