//! The node convention read: a node's WGSL taken apart into its parameters (`uniform` lines) and its function (`define`).

use super::*;

/// A parameter as a definition declares it: identifier in its code, name shown to the user,
/// default value (0..1), how it reads.
type Declared = (String, String, f32, Reading);

/// A node's WGSL in the node convention, taken apart.
pub(super) struct Definition {
    /// Without the `uniform` lines.
    pub(super) code: String,
    pub(super) params: Vec<Declared>,
    /// A `uniform` line it cannot take: its line (from 1) and why.
    pub(super) problem: Option<(usize, String)>,
    /// Its parameters came from `uniform` lines (a shader node or an operator), so their readings
    /// are applied in the WGSL; a generator's are only how its own WGSL reads them.
    pub(super) parsed: bool,
}

/// What a memory effect's `past` and `prev` are in a patch where it keeps no frames.
pub(super) const PAST_STUB: &str = "\nfn past(uv: vec2f, age: f32) -> vec3f { return in_a(uv); }";
pub(super) const PREV_STUB: &str = "\nfn prev(uv: vec2f) -> vec3f { return in_a(uv); }\nfn every_beat(n: f32) -> bool { return true; }";

pub(super) fn define(node: &Node) -> Definition {
    // effects and generators read `u.p`; in a patch their parameters get names, and an effect's input is a node
    let effect = EFFECTS.iter().find(|def| def.name == node.kind);
    let generator = GENERATORS.iter().find(|def| def.name == node.kind);
    let built_in = match (effect, generator) {
        (Some(def), _) => {
            let mut code = replace(def.wgsl, &|word| (word == "src").then(|| "in_a".to_string()));
            // a patch keeps no frames but on the output, where `emit` swaps these for reads of its ring: an effect
            // that reads earlier ones sees only now in pictures, as one shader, and past `MOST_PAST_RINGS`
            if def.memory() != Memory::None {
                code += PAST_STUB;
                code += PREV_STUB;
            }
            if def.reads_depth() {
                code += crate::DEPTH_STUB;
            }
            // a patch draws no 3D object: an effect working about a middle takes the frame's
            if def.centres() {
                code += crate::FRAME_CENTRE;
            }
            if def.mattes() {
                code += crate::MATTE;
                code += crate::PATCH_CUT;
            }
            Some((def.params, code + "\nfn node(uv: vec2f) -> vec3f { return fx(uv); }"))
        }
        (_, Some(def)) => Some((def.params, generator_code(def))),
        _ => None,
    };
    if let Some((params, code)) = built_in {
        let code = named_params(code, &|index| format!("p{index}"));
        let reading = |index| match (effect, generator) {
            (Some(def), _) => def.reading(index),
            (_, Some(def)) => def.reading(index),
            _ => Reading::Plain,
        };
        let params = params
            .iter()
            .enumerate()
            .map(|(index, (name, default))| (format!("p{index}"), name.to_string(), *default, reading(index)))
            .collect();
        return Definition { code, params, problem: None, parsed: false };
    }
    let source = if node.kind == OUTPUT {
        "fn node(uv: vec2f) -> vec3f { return in_a(uv); }".into()
    } else if node.kind == SHADER {
        node.code.clone()
    } else {
        // a kind this build does not have draws nothing
        OPERATORS
            .iter()
            .find(|(name, _, _)| *name == node.kind)
            .map_or("fn node(uv: vec2f) -> vec3f { return vec3f(0.0); }", |(_, _, wgsl)| wgsl)
            .into()
    };
    let mut definition = Definition { code: String::new(), params: Vec::new(), problem: None, parsed: true };
    for (number, full) in source.lines().enumerate() {
        // a comment is not code: "// helper fn for the noise" once made `for` a name of the node's own
        let (line, comment) = full.split_once("//").unwrap_or((full, ""));
        match line.trim().strip_prefix("uniform ") {
            Some(declaration) => {
                let (param, problem) = uniform(declaration, comment);
                definition.params.extend(param);
                if let Some(why) = problem {
                    definition.problem.get_or_insert((number + 1, why));
                }
                definition.code.push('\n'); // keeps the line numbers of an error message right
            }
            None => {
                definition.code.push_str(line);
                definition.code.push('\n');
            }
        }
    }
    definition
}

/// A generator's WGSL as a node: what a patch cannot give it stubbed, and `node` drawing it. Its values still
/// read `u.p` / `u.q` (`named_params` names them). Open as patch copies this into a shader node (`fork.rs`).
pub(super) fn generator_code(def: &crate::GeneratorDef) -> String {
    // as for effects: no frames in a patch, so a generator that reads its last one sees black
    let prev = if def.memory() {
        "\nfn prev(uv: vec2f) -> vec3f { return vec3f(0.0); }\nfn every_second(n: f32) -> bool { return true; }\n\
         fn every_beat(n: f32) -> bool { return true; }\nfn prev_width() -> f32 { return 1920.0; }"
    } else {
        ""
    };
    // no state in a patch either: a simulation's picture reads nothing (it is left out of the library)
    let prev = if def.simulates() {
        format!(
            "{prev}\nfn state(uv: vec2f) -> vec4f {{ return vec4f(0.0); }}\nfn texel() -> vec2f {{ return vec2f(0.001); }}\n\
             fn dots(uv: vec2f) -> vec3f {{ return vec3f(0.0); }}\nstruct Dot {{ at: vec2f, size: f32, colour: vec3f }}"
        )
    } else {
        prev.to_string()
    };
    // nor a depth picture: one that reads it in its steps sees nothing measured (`DEPTH_STUB`)
    let prev = if def.reads_depth() { prev + crate::DEPTH_STUB } else { prev };
    // a patch keeps no turn: the rate times the beat, which jumps on a tap or a new rate
    let turned = "\nfn turn_so_far(rate: f32) -> f32 { return rate * u.beat; }";
    format!("{}{prev}{turned}\nfn node(uv: vec2f) -> vec3f {{ return gen(uv, u.time); }}", def.wgsl)
}

/// `code` with each read of a built-in's value (`u.p.x`, the fifth on in `u.q`) swapped for `name(index)`.
/// Up to the sixteenth: Tunnel lines reads a thirteenth (Hole, `u.q[2].x`).
pub(super) fn named_params(mut code: String, name: &dyn Fn(usize) -> String) -> String {
    for (index, field) in ["x", "y", "z", "w"].iter().enumerate() {
        code = code.replace(&format!("u.p.{field}"), &name(index));
    }
    for (row, base) in [(0, 4), (1, 8), (2, 12)] {
        for (index, field) in ["x", "y", "z", "w"].iter().enumerate() {
            code = code.replace(&format!("u.q[{row}].{field}"), &name(base + index));
        }
    }
    code
}

/// One `uniform name: f32 = default; // min..max step s` line: its parameter (None without a name
/// or of another type) and what is wrong with it. A default that is no number leaves the parameter
/// at 0.5, so its port keeps its place while the line is being typed.
pub(super) fn uniform(declaration: &str, comment: &str) -> (Option<Declared>, Option<String>) {
    let (head, value) = declaration.split_once('=').unwrap_or((declaration, ""));
    let (name, kind) = head.trim_end_matches(';').split_once(':').unwrap_or((head.trim_end_matches(';'), "f32"));
    let name = name.trim().to_string();
    if name.is_empty() {
        return (None, None);
    }
    if kind.trim() != "f32" {
        return (None, Some(format!("`{name}` is {}: a parameter is one number, `uniform {name}: f32 = 0.5;`", kind.trim())));
    }
    let reading = range(comment);
    let value = value.trim().trim_end_matches(';').trim();
    // `nan` and `inf` parse too, and save as null
    let number = value.parse::<f32>().ok().filter(|number| number.is_finite());
    let problem = (!value.is_empty() && number.is_none()).then(|| format!("The default of `{name}` must be a number, like `= 0.5`"));
    let default = match number {
        Some(number) if reading != Reading::Plain => reading.from_units(number).unwrap_or(0.0),
        Some(number) => number,
        None => 0.5,
    };
    (Some((name.clone(), name, default, reading)), problem)
}

/// The reading a `uniform` line's comment gives: `2..16`, `0..360`, `1..8 step 1`. Anything else
/// is a plain comment, and the parameter stays 0..1.
pub(super) fn range(comment: &str) -> Reading {
    let mut words = comment.split_whitespace();
    let Some((min, max)) = words.next().and_then(|first| first.split_once("..")) else { return Reading::Plain };
    let (Ok(min), Ok(max)) = (min.parse::<f32>(), max.trim_end_matches(',').parse::<f32>()) else { return Reading::Plain };
    if !min.is_finite() || !max.is_finite() || min == max {
        return Reading::Plain;
    }
    let step = match (words.next(), words.next()) {
        (Some("step"), Some(step)) => step.parse::<f32>().ok().filter(|step| step.is_finite() && *step > 0.0),
        _ => None,
    };
    match step {
        // at most 1000 steps; a step that does not divide the range ends a little short of `max`
        Some(step) if (max - min).abs() / step <= 1000.0 => {
            let by = step * (max - min).signum();
            Reading::Steps(Steps::round(((max - min) / by).floor().max(1.0), min, by))
        }
        _ => Reading::Range { min, max },
    }
}

/// The identifiers of `code`, each with whether a `.` comes before it (a field, not a name).
pub(crate) fn words(code: &str) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    replace_with(code, &mut |word, field| {
        found.push((word.to_string(), field));
        None
    });
    found
}

/// `code` with whole identifiers swapped for what `to` returns. Fields (after a `.`, or declared
/// in a `struct`'s body) are left alone.
pub(crate) fn replace(code: &str, to: &dyn Fn(&str) -> Option<String>) -> String {
    replace_with(code, &mut |word, field| if field { None } else { to(word) })
}

fn replace_with(code: &str, to: &mut dyn FnMut(&str, bool) -> Option<String>) -> String {
    let (mut out, mut word, mut before) = (String::new(), String::new(), ' ');
    // A struct's members are fields where they are declared too: `struct Wave { amount: f32 }`
    // beside `uniform amount` had its declaration rewritten and its uses (`w.amount`) not.
    // `last` is the last character that is not a space, `opens` a struct name waiting for its `{`.
    let (mut opens, mut in_struct, mut last) = (false, false, ' ');
    // the space ends a word that runs to the end of the code
    for c in code.chars().chain([' ']) {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            // a word starting with a digit is a number
            let member = in_struct && matches!(last, '{' | ',');
            let swapped = if word.starts_with(|first: char| first.is_ascii_digit()) { None } else { to(&word, before == '.' || member) };
            out.push_str(swapped.as_deref().unwrap_or(&word));
            opens |= word == "struct";
            last = 'a';
            word.clear();
        }
        match c {
            '{' if opens => (opens, in_struct) = (false, true),
            '}' => in_struct = false,
            _ => {}
        }
        if !c.is_whitespace() {
            last = c;
        }
        out.push(c);
        before = c;
    }
    out.pop();
    out
}
