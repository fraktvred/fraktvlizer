//! Picture regression in two commands: save what everything draws before a change, again after it, and compare.
//!
//! ```sh
//! cargo pictures save <dir> [--only <text>] [--show show.json]
//! cargo pictures compare <before dir> <after dir> [--out <dir>] [--tolerance N]
//! ```
//!
//! `save` draws, at four moments each, every generator at its defaults, every effect at its defaults on Plasma,
//! every 3D preset on a Cube, every New patch template and field kit example, and every transition a quarter, half
//! and three quarters through; with `--show`, every column of that show's decks too. Each is a PNG under `<dir>`
//! (`generator/Tunnel-0.png`, `effect/Kaleido-2.png`, …). The composition is `PREVIEW_SIZE`, so the PNG holds its
//! every pixel: small, so a whole save takes a minute, but exact. A second of frames is played before each moment,
//! so simulations, trails and kept frames show as they do when played. `--only` keeps names containing the text.
//!
//! `compare` lists every picture whose pixels differ (more than `--tolerance` per channel, 0 by default): the
//! largest difference and the share of pixels that moved, the worst first, and pictures only one side has. With
//! `--out`, each changed picture is written as before | after | difference (×8) side by side to look at. It
//! exits 1 when anything differs. Two saves of the same build should compare equal: a picture that differs between
//! them draws from something other than its time and beat (the clock, a thread), worth knowing on its own. One
//! does (RTX 3080, 2026-12-12): Scope trace, whose outline is read back on the CPU and taken when it arrives. Random
//! modulation, seeded anew each run in the app, is seeded the same in every save here.

use engine::{
    Blend, Child, Clip, EFFECTS, Effect, Engine, Fade, GENERATORS, Layer, Object, PRESETS, PREVIEW_SIZE, Param, Show, Signals, Transition,
    TransitionKind, kit_examples, templates,
};
use std::path::{Path, PathBuf};

/// The moments each picture is drawn at: seconds and beats, as `render_a_generator` draws its sheet.
const MOMENTS: [(f32, f32); 4] = [(1.0, 0.1), (7.0, 0.35), (19.0, 4.6), (40.0, 9.9)];
/// Frames played before each moment, at 60 a second and 120 BPM.
const PLAYED: usize = 60;

fn main() {
    // Random modulation (White rush's Corridor) is seeded once per run, new each start: one seed for every save
    engine::fix_random_seed(1);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut flags = std::collections::HashMap::new();
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if let Some(flag) = word.strip_prefix("--") {
            flags.insert(flag.to_string(), words.next().cloned().unwrap_or_default());
        } else {
            rest.push(word.clone());
        }
    }
    match rest.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["save", dir] => save(Path::new(dir), flags.get("only").map(String::as_str), flags.get("show").map(Path::new)),
        ["compare", before, after] => {
            let tolerance = flags.get("tolerance").and_then(|t| t.parse().ok()).unwrap_or(0);
            let differ = compare(Path::new(before), Path::new(after), flags.get("out").map(Path::new), tolerance);
            std::process::exit(i32::from(differ));
        }
        _ => {
            eprintln!(
                "usage: cargo pictures save <dir> [--only <text>] [--show show.json]\n       cargo pictures compare <before> <after> [--out <dir>] [--tolerance N]"
            );
            std::process::exit(2);
        }
    }
}

/// One thing to draw: where its pictures go, and the show that draws it.
struct Subject {
    folder: &'static str,
    name: String,
    show: Show,
    /// Transitions draw at their own steps, not at `MOMENTS`.
    moments: Vec<(f32, f32)>,
}

fn alone(layer: Layer) -> Show {
    Show { width: PREVIEW_SIZE.0, height: PREVIEW_SIZE.1, layers: vec![layer], ..Show::new() }
}

fn playing(clip: Clip, name: &str) -> Layer {
    Layer { blend: Blend::Normal, opacity: Param::new(1.0), clips: vec![Some(clip)], playing: Some(0), ..Layer::new(name, 1) }
}

fn subjects(show_file: Option<&Path>) -> Vec<Subject> {
    let moments = MOMENTS.to_vec();
    let mut all = Vec::new();
    for def in GENERATORS {
        all.push(Subject {
            folder: "generator",
            name: def.name.into(),
            show: alone(playing(Clip::new(def.name), def.name)),
            moments: moments.clone(),
        });
    }
    for def in EFFECTS {
        let mut clip = Clip::new("Plasma");
        clip.effects.extend(Effect::new(def.name));
        all.push(Subject { folder: "effect", name: def.name.into(), show: alone(playing(clip, def.name)), moments: moments.clone() });
    }
    for preset in PRESETS {
        let mut object = Object::shape("Cube");
        object.children.extend(Child::new(preset.name));
        let show = Show { objects: vec![object.clone()], ..alone(playing(Clip::of_object(&object), preset.name)) };
        all.push(Subject { folder: "preset", name: preset.name.into(), show, moments: moments.clone() });
    }
    let patches = templates().iter().map(|(name, _, patch)| (name.to_string(), patch.clone()));
    for (name, patch) in patches.chain(kit_examples().into_iter().map(|(name, _, patch)| (name.to_string(), patch))) {
        let clip = Clip { patch: Some(patch), ..Clip::new(&name) };
        all.push(Subject { folder: "patch", name: name.clone(), show: alone(playing(clip, &name)), moments: moments.clone() });
    }
    for kind in TransitionKind::TRANSITIONS.into_iter().filter(|kind| *kind != TransitionKind::Cut) {
        let mut layer = playing(Clip::new("Rings"), "Rings");
        let transition = Transition { kind, length: 4.0, beats: true };
        layer.fade = Some(Fade::new(Some(Clip::new("Tunnel")), transition, &Signals::default()));
        // a quarter, half and three quarters through its four beats
        let steps = (1..4).map(|step| (1.0, step as f32)).collect();
        all.push(Subject { folder: "transition", name: kind.name().into(), show: alone(layer), moments: steps });
    }
    if let Some(file) = show_file {
        all.extend(show_columns(file));
    }
    all
}

/// Every column of every deck of a show, each layer playing its clip there.
fn show_columns(file: &Path) -> Vec<Subject> {
    let mut show = Show::load(file).unwrap_or_else(|e| {
        eprintln!("{}: {e}", file.display());
        std::process::exit(1)
    });
    (show.width, show.height) = PREVIEW_SIZE;
    let mut decks = vec![show.layers.iter().map(|layer| layer.clips.clone()).collect::<Vec<_>>()];
    decks.extend(show.decks.iter().enumerate().filter(|(d, _)| *d != show.deck).map(|(_, deck)| deck.clips.clone()));
    let mut found = Vec::new();
    for (d, rows) in decks.into_iter().enumerate() {
        for (layer, clips) in show.layers.iter_mut().zip(rows) {
            layer.clips = clips;
        }
        let columns = show.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0);
        for column in 0..columns {
            let mut this = show.clone();
            for layer in &mut this.layers {
                layer.playing = layer.clips.get(column).and_then(|clip| clip.as_ref()).map(|_| column);
            }
            if this.layers.iter().all(|layer| layer.playing.is_none()) {
                continue;
            }
            found.push(Subject {
                folder: "show",
                name: format!("deck{}-column{}", d + 1, column + 1),
                show: this,
                moments: MOMENTS.to_vec(),
            });
        }
    }
    found
}

fn file_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

fn save(dir: &Path, only: Option<&str>, show_file: Option<&Path>) {
    let gpu = engine::Gpu::open();
    println!("{} ({:?})", gpu.adapter.get_info().name, gpu.adapter.get_info().backend);
    let started = std::time::Instant::now();
    let subjects: Vec<Subject> = subjects(show_file).into_iter().filter(|s| only.is_none_or(|only| s.name.contains(only))).collect();
    let mut written = 0;
    for subject in &subjects {
        // an engine per subject: nothing one keeps (frames, simulations, meshes) reaches the next
        let mut engine = Engine::new(gpu.device.clone(), gpu.queue.clone(), PREVIEW_SIZE.0, PREVIEW_SIZE.1);
        engine.set_objects(&subject.show.objects);
        let folder = dir.join(subject.folder);
        std::fs::create_dir_all(&folder).expect("the folder for the pictures");
        for (n, (seconds, beat)) in subject.moments.iter().copied().enumerate() {
            let transition = subject.folder == "transition";
            if !transition {
                for frame in (1..=PLAYED).rev() {
                    let (seconds, beat) = (seconds - frame as f32 / 60.0, beat - frame as f32 / 30.0);
                    engine.render(&subject.show, seconds, &Signals { beat, seconds, ..Signals::default() });
                }
            }
            let signals = Signals { beat, seconds, ..Signals::default() };
            engine.render(&subject.show, seconds, &signals);
            let mut pixels = engine.read_preview();
            // a 3D mesh is made on a thread: draw until it is there, at most two seconds
            if !subject.show.objects.is_empty() {
                let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
                while pixels.chunks(4).all(|p| p[0].max(p[1]).max(p[2]) < 8) && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    engine.render(&subject.show, seconds, &signals);
                    pixels = engine.read_preview();
                }
            }
            let path = folder.join(format!("{}-{n}.png", file_name(&subject.name)));
            engine::save_picture(&path, PREVIEW_SIZE, &pixels).expect("a picture written");
            written += 1;
        }
    }
    println!("{written} pictures of {} subjects in {} ({:.0} s)", subjects.len(), dir.display(), started.elapsed().as_secs_f32());
}

fn pngs(dir: &Path, under: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            pngs(&path, under, found);
        } else if path.extension().is_some_and(|e| e == "png") {
            found.push(path.strip_prefix(under).unwrap().to_path_buf());
        }
    }
}

fn read(path: &Path) -> Option<image::RgbaImage> {
    Some(image::open(path).ok()?.to_rgba8())
}

/// Whether anything differs.
fn compare(before: &Path, after: &Path, out: Option<&Path>, tolerance: u8) -> bool {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    pngs(before, before, &mut a);
    pngs(after, after, &mut b);
    a.sort();
    b.sort();
    let mut changed: Vec<(PathBuf, u8, f32)> = Vec::new();
    let mut gone = Vec::new();
    for name in &a {
        let (Some(old), Some(new)) = (read(&before.join(name)), read(&after.join(name))) else {
            gone.push(name.clone());
            continue;
        };
        if old.dimensions() != new.dimensions() {
            changed.push((name.clone(), 255, 100.0));
            continue;
        }
        let mut most = 0u8;
        let mut moved = 0usize;
        let mut difference = image::RgbaImage::new(old.width(), old.height());
        for ((p, q), d) in old.pixels().zip(new.pixels()).zip(difference.pixels_mut()) {
            let delta = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0);
            most = most.max(delta);
            if delta > tolerance {
                moved += 1;
            }
            let shown = |c: usize| p[c].abs_diff(q[c]).saturating_mul(8);
            *d = image::Rgba([shown(0), shown(1), shown(2), 255]);
        }
        if most > tolerance {
            changed.push((name.clone(), most, moved as f32 * 100.0 / (old.width() * old.height()) as f32));
            if let Some(out) = out {
                let (w, h) = old.dimensions();
                let mut sheet = image::RgbaImage::new(w * 3, h);
                for (i, picture) in [&old, &new, &difference].into_iter().enumerate() {
                    image::imageops::replace(&mut sheet, picture, (w * i as u32) as i64, 0);
                }
                let to = out.join(name);
                let _ = std::fs::create_dir_all(to.parent().unwrap());
                if let Err(e) = sheet.save(&to) {
                    eprintln!("{}: {e}", to.display());
                }
            }
        }
    }
    let added: Vec<&PathBuf> = b.iter().filter(|name| !a.contains(name)).collect();
    changed.sort_by(|x, y| y.2.total_cmp(&x.2).then(y.1.cmp(&x.1)));
    for (name, most, share) in &changed {
        println!("changed  {}  up to {most}, {share:.2} % of pixels", name.display());
    }
    for name in &gone {
        println!("only before  {}", name.display());
    }
    for name in &added {
        println!("only after   {}", name.display());
    }
    println!(
        "\n{} pictures compared: {} changed, {} only before, {} only after{}",
        a.len(),
        changed.len(),
        gone.len(),
        added.len(),
        out.filter(|_| !changed.is_empty()).map_or(String::new(), |out| format!("; before | after | difference in {}", out.display()))
    );
    !(changed.is_empty() && gone.is_empty() && added.is_empty())
}
