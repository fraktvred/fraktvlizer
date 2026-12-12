//! Checks patches without the app or a GPU: every shader each one makes, the passes' too, with each problem
//! pointed at its node.
//!
//! ```sh
//! cargo patch-check show.json                  # every patch clip in the show, every deck
//! cargo patch-check patch.json                 # a patch saved alone (crates/engine/templates/*.json)
//! cargo patch-check --templates                # every New patch template and field kit example
//! cargo patch-check show.json --wgsl <dir>     # also write each shader whole, as the renderer builds it
//! ```
//!
//! A problem is one of `engine::patch_problems`: a node's fault, a shader node's error at the line of its code,
//! a pass, media or frames past the room, or naga's error in the output's or a pass's shader, at the node whose
//! function holds the line. Exits 1 when any patch has one.

use engine::{Patch, Show, kit_examples, patch_problems, patch_shaders, templates};
use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut wgsl: Option<PathBuf> = None;
    let mut what = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--wgsl" => wgsl = words.next().map(PathBuf::from),
            _ => what.push(word.clone()),
        }
    }
    let patches: Vec<(String, Patch)> = match what.as_slice() {
        [flag] if flag == "--templates" => {
            let mut all: Vec<(String, Patch)> =
                templates().iter().map(|(name, _, patch)| (format!("template {name}"), patch.clone())).collect();
            all.extend(kit_examples().into_iter().map(|(name, _, patch)| (format!("kit {name}"), patch)));
            all
        }
        [file] => from_file(Path::new(file)),
        _ => {
            eprintln!("usage: cargo patch-check <show.json | patch.json | --templates> [--wgsl <dir>]");
            std::process::exit(2);
        }
    };
    if patches.is_empty() {
        println!("no patches");
    }
    let mut troubled = 0;
    for (label, patch) in &patches {
        let problems = patch_problems(patch);
        let passes = patch.passes().len();
        if problems.is_empty() {
            println!("ok   {label} ({} nodes, {passes} passes)", patch.nodes.len());
        } else {
            troubled += 1;
            println!("FAIL {label} ({} nodes, {passes} passes)", patch.nodes.len());
            for (node, why) in problems {
                let at = node.and_then(|id| patch.node(id)).map_or("patch".to_string(), |n| format!("node #{} {}", n.id, n.title()));
                println!("     {at}: {why}");
            }
        }
        if let Some(dir) = &wgsl {
            write_shaders(dir, label, patch);
        }
    }
    if troubled > 0 {
        println!("\n{troubled} of {} patches have problems", patches.len());
        std::process::exit(1);
    }
}

/// A show's patch clips (the deck shown and every other deck, by layer name and column), or a patch alone.
fn from_file(path: &Path) -> Vec<(String, Patch)> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{}: {e}", path.display());
        std::process::exit(1)
    });
    if let Ok(patch) = serde_json::from_str::<Patch>(&text)
        && !patch.nodes.is_empty()
    {
        return vec![(path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), patch)];
    }
    let show = Show::load(path).unwrap_or_else(|e| {
        eprintln!("{}: neither a show nor a patch: {e}", path.display());
        std::process::exit(1)
    });
    let mut found = Vec::new();
    let layer_name = |i: usize| show.layers.get(i).map_or(format!("layer {i}"), |layer| layer.name.clone());
    for (i, layer) in show.layers.iter().enumerate() {
        for (column, clip) in layer.clips.iter().enumerate() {
            if let Some(patch) = clip.as_ref().and_then(|clip| clip.patch.clone()) {
                found.push((format!("{} column {} {:?}", layer_name(i), column + 1, clip.as_ref().unwrap().title()), patch));
            }
        }
    }
    for (d, deck) in show.decks.iter().enumerate().filter(|(d, _)| *d != show.deck) {
        for (i, slots) in deck.clips.iter().enumerate() {
            for (column, clip) in slots.iter().enumerate() {
                if let Some(patch) = clip.as_ref().and_then(|clip| clip.patch.clone()) {
                    let title = clip.as_ref().unwrap().title().into_owned();
                    found.push((format!("deck {} ({d}) {} column {} {title:?}", deck.name, layer_name(i), column + 1), patch));
                }
            }
        }
    }
    found
}

fn write_shaders(dir: &Path, label: &str, patch: &Patch) {
    let base: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let Ok(shaders) = patch_shaders(patch) else { return };
    let passes = patch.passes();
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("{}: {e}", dir.display());
        return;
    }
    for (k, source) in shaders.iter().enumerate() {
        let name = match passes.get(k) {
            Some(id) => format!("{base}.pass{k}.n{id}.wgsl"),
            None => format!("{base}.output.wgsl"),
        };
        if let Err(e) = std::fs::write(dir.join(&name), source) {
            eprintln!("{name}: {e}");
        }
    }
}
