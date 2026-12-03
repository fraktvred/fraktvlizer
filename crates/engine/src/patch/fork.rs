//! Open as patch: a generator's WGSL copied into a shader node, its values as `uniform` lines, so the
//! code can be changed by hand. The copy is the user's: later fixes to the generator never reach it.

use super::*;

/// The code of a shader node that draws generator `name` exactly as its node does: `define`'s generator code
/// with each value read by a `uniform` named after the value (no range, so the code reads 0..1 as it always
/// has). None for a generator a patch cannot play (a simulation or one stepping on its clock).
pub fn generator_as_shader(name: &str) -> Option<String> {
    let def = GENERATORS.iter().find(|def| def.name == name && !def.simulates() && !def.steps())?;
    let names = uniform_names(def.params.iter().map(|(name, _)| *name));
    let mut code = format!(
        "// {name}, opened as a patch: this copy is yours to change, and later fixes to {name} in the app don't reach it.\n\
         // Each uniform line is a slider from 0 to 1; gen(uv, t) draws the picture.\n"
    );
    for (ident, (_, default)) in names.iter().zip(def.params) {
        code += &format!("uniform {ident}: f32 = {default:?};\n");
    }
    // a read past its values names no slider; in the tables only comments mention one, left as the node's `p{index}`
    Some(code + &named_params(generator_code(def), &|index| names.get(index).cloned().unwrap_or(format!("p{index}"))))
}

/// A WGSL name for each value: its name with anything but letters and digits as `_`, once each.
fn uniform_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut idents: Vec<String> = Vec::new();
    for name in names {
        let mut ident: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        if !ident.starts_with(|c: char| c.is_ascii_alphabetic()) {
            ident.insert(0, 'v');
        }
        if idents.contains(&ident) {
            ident = format!("{ident}_{}", idents.len() + 1);
        }
        idents.push(ident);
    }
    idents
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patch of one node, `kind` or a shader node of `code`, into the output, its ports at `values`.
    fn one_node(kind: &str, code: Option<String>, values: &[f32]) -> Patch {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [0.0, 0.0])], ..Patch::default() };
        let id = patch.add(kind, [0.0, 0.0]);
        patch.connect(id, 1, 0);
        let node = patch.nodes.iter_mut().find(|node| node.id == id).expect("added");
        if let Some(code) = code {
            node.set_code(code);
        }
        for (port, value) in node.ports.iter_mut().zip(values) {
            port.param.value = *value;
        }
        patch
    }

    /// WGSL without comments or blank space, where the two ways differ and the GPU sees nothing.
    fn bare(wgsl: &str) -> String {
        wgsl.lines().map(|line| line.split_once("//").map_or(line, |(code, _)| code)).collect::<String>().split_whitespace().collect()
    }

    // the same shader both ways, so the same pixels: no GPU needed to show a fork draws as its generator
    #[test]
    fn every_generator_a_patch_plays_forks_into_the_same_shader() {
        let mut forked = 0;
        for def in GENERATORS {
            let Some(code) = generator_as_shader(def.name) else {
                assert!(def.simulates() || def.steps(), "{} could be forked", def.name);
                continue;
            };
            let values: Vec<f32> = (0..def.params.len()).map(|index| 0.13 + 0.07 * index as f32).collect();
            let shader = one_node(SHADER, Some(code), &values);
            let node = &shader.nodes[1];
            assert_eq!(node.ports.len(), def.params.len(), "{}: a slider per value", def.name);
            let as_node = one_node(def.name, None, &values).compile().unwrap_or_else(|why| panic!("{}: {why}", def.name));
            let as_shader = shader.compile().unwrap_or_else(|why| panic!("{} forked: {why}", def.name));
            assert_eq!(bare(&as_shader), bare(&as_node), "{} forked draws another shader", def.name);
            forked += 1;
        }
        assert!(forked > 50, "only {forked} forked");
    }

    // Open as patch's promise, on the GPU: the forked clip shows the original's pixels (all but knife edges), for every
    // generator a clip and a patch draw alike (a clip sums turns, draws heavy looks at half size and eases steps;
    // a patch does none of these, forked or not)
    #[test]
    fn a_forked_clip_draws_the_pixels_of_the_original() {
        let crate::Gpu { device, queue, .. } = crate::Gpu::open();
        let mut engine = crate::Engine::new(device, queue, 320, 180);
        let drawn = |engine: &mut crate::Engine, clip: crate::Clip| {
            let layer = crate::Layer { clips: vec![Some(clip)], playing: Some(0), ..crate::Layer::new("A", 1) };
            let show = crate::Show { width: 320, height: 180, layers: vec![layer], ..crate::Show::new() };
            engine.render(&show, 3.7, &Signals { beat: 5.3, seconds: 3.7, ..Signals::default() });
            engine.read_preview()
        };
        let (mut compared, mut lit) = (0, 0);
        for def in GENERATORS {
            let Some(code) = generator_as_shader(def.name) else { continue };
            let values: Vec<f32> = (0..def.params.len()).map(|index| 0.21 + 0.06 * index as f32).collect();
            let alike = !def.half_size() && def.turn_rate(&values).is_none() && !(0..def.params.len()).any(|index| def.glides(index));
            if !alike {
                continue;
            }
            let mut original = crate::Clip::new(def.name);
            for (param, value) in original.params.iter_mut().zip(&values) {
                param.value = *value;
            }
            let forked = crate::Clip { patch: Some(one_node(SHADER, Some(code), &values)), ..crate::Clip::new("Patch") };
            let pixels = drawn(&mut engine, original);
            let other = drawn(&mut engine, forked);
            // The clip's pass and the patch's call the same code from different shaders, so a driver may compile
            // the float math a hair apart (on Windows' Vulkan, 2026-11-24): invisible, except on a knife edge
            // where a rounding step flips a whole pixel, as Warp's star sectors (`floor(angle × n)`) do. A time or
            // value that differed would move the whole picture; at most a thousandth of the bytes may differ.
            let differ: Vec<u8> = pixels.iter().zip(&other).filter(|(a, b)| a != b).map(|(a, b)| a.abs_diff(*b)).collect();
            assert!(
                differ.len() * 1000 <= pixels.len(),
                "{} forked draws other pixels: {} bytes of {} differ, by at most {}",
                def.name,
                differ.len(),
                pixels.len(),
                differ.iter().max().unwrap_or(&0)
            );
            lit += pixels.chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]) as usize;
            compared += 1;
        }
        // a patch not ready yet draws black, which would pass for a dark generator
        assert!(compared > 20 && lit + 2 >= compared, "{compared} compared, {lit} lit");
    }

    #[test]
    fn value_names_are_wgsl_names_once_each() {
        assert_eq!(uniform_names(["Line width", "3D", "Hue", "Hue"].into_iter()), ["Line_width", "v3D", "Hue", "Hue_4"]);
    }
}
