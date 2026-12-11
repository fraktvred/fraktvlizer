//! A show file as lines a person (or an agent) can read, and the difference of two.
//!
//! ```sh
//! cargo show-file dump show.json [--only <text>] [--raw]
//! cargo show-file diff before.json after.json [--only <text>] [--raw]
//! ```
//!
//! Each line is a path and a value: `layers."Bass".clips[2]."Tunnel".params.Speed = 0.35`. Parameters are stored
//! by position in the file; here each is named after what its owner declares (a generator's, an effect's, a 3D
//! preset's or a patch node's own names, `TEXT_PARAMS` for a text clip and so on). A value without modulation is
//! the bare number; one with it carries the modulation after `~`. Layers, decks, 3D sources and groups are keyed
//! by name and effects and presets by kind (`#2` for the second of one name), so a diff lines up after an insert;
//! clip slots keep their column (from 0, as in the file).
//!
//! A show file is read as the app opens it (format steps, `Show::mend`), so both sides of a diff compare as the
//! app sees them; `--raw` reads the JSON as written, and so does any file that will not load as a show (an output
//! setup, a mappings file, a broken Agent answer), named where its shape says what owns a list of values.
//! `--only` keeps the lines whose path contains the text.

use engine::{EFFECTS, Feed, GENERATORS, IMAGE_PARAMS, Node, PLACEMENT, PRESETS, Show, ShowFile, TEXT_PARAMS};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut only = None;
    let mut raw = false;
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--only" => only = words.next().cloned(),
            "--raw" => raw = true,
            _ => rest.push(word.as_str()),
        }
    }
    // paths are compared keyed by id, and shown (and filtered) with the names, the newer side's in a diff
    let keep = |walked: Walked, labels: &Labels| -> Vec<(String, String)> {
        walked.lines.into_iter().filter(|(path, _)| only.as_ref().is_none_or(|o| labels.show(path).contains(o.as_str()))).collect()
    };
    match rest.as_slice() {
        ["dump", file] => {
            let walked = lines_of(Path::new(file), raw);
            let labels = walked.labels.clone();
            for (path, value) in keep(walked, &labels) {
                println!("{} = {value}", labels.show(&path));
            }
        }
        ["diff", a, b] => {
            let (a, b) = (lines_of(Path::new(a), raw), lines_of(Path::new(b), raw));
            let mut labels = a.labels.clone();
            labels.0.extend(b.labels.0.clone());
            let changes = diff(&keep(a, &labels), &keep(b, &labels), &labels);
            if changes.is_empty() {
                println!("no difference");
            }
            for line in changes {
                println!("{line}");
            }
        }
        _ => {
            eprintln!(
                "usage: cargo show-file dump <file> [--only <text>] [--raw]\n       cargo show-file diff <a> <b> [--only <text>] [--raw]"
            );
            std::process::exit(2);
        }
    }
}

/// A file's lines, keyed by path, and the names to show for the parts keyed by id.
struct Walked {
    lines: Vec<(String, String)>,
    labels: Labels,
}

/// `layers[#3]` → `layers["Bass"]`: a layer, group or 3D source is keyed by its id, so renaming it changes one
/// line in a diff, and shown by its name. Ids are unique in a show (`Show::fresh_id`), so the list's name and
/// the id find the part wherever it sits in a path.
#[derive(Clone, Default)]
struct Labels(HashMap<String, String>);

impl Labels {
    fn show(&self, path: &str) -> String {
        let mut shown = path.to_string();
        for (key, name) in &self.0 {
            if shown.contains(key.as_str()) {
                shown = shown.replace(key.as_str(), name);
            }
        }
        shown
    }
}

/// The file's lines: as the app opens it when it is a show and `raw` is off, else as written.
fn lines_of(path: &Path, raw: bool) -> Walked {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{}: {e}", path.display());
        std::process::exit(1)
    });
    let written: Value = serde_json::from_str(&text).unwrap_or_else(|e| {
        eprintln!("{}: not JSON: {e}", path.display());
        std::process::exit(1)
    });
    let value = if raw {
        written
    } else {
        match serde_json::from_value::<ShowFile>(written.clone()) {
            Ok(file) => {
                let show: Show = file.into_show();
                serde_json::to_value(ShowFile::from(&show)).expect("a show serializes")
            }
            Err(e) => {
                if written.get("layers").is_some() {
                    eprintln!("{}: does not load as a show ({e}); read as written", path.display());
                }
                written
            }
        }
    };
    let mut walked = Walked { lines: Vec::new(), labels: Labels::default() };
    walk(&value, String::new(), &mut walked);
    walked
}

/// Removed (`-`), changed (`~`, old → new) and added (`+`) lines, in the order of the files, compared by key and
/// shown with `labels`.
fn diff(a: &[(String, String)], b: &[(String, String)], labels: &Labels) -> Vec<String> {
    let after: HashMap<&str, &str> = b.iter().map(|(p, v)| (p.as_str(), v.as_str())).collect();
    let before: HashSet<&str> = a.iter().map(|(p, _)| p.as_str()).collect();
    let mut out = Vec::new();
    for (path, old) in a {
        let shown = labels.show(path);
        match after.get(path.as_str()) {
            None => out.push(format!("- {shown} = {old}")),
            Some(new) if *new != old => out.push(format!("~ {shown} = {old} → {new}")),
            _ => {}
        }
    }
    out.extend(b.iter().filter(|(p, _)| !before.contains(p.as_str())).map(|(p, v)| format!("+ {} = {v}", labels.show(p))));
    out
}

fn number(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() => {
            let s = format!("{f:.4}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" { "0".into() } else { s.into() }
        }
        _ => n.to_string(),
    }
}

/// A `Param` (`{"value", "modulation"}`) as one value: the number, and its modulation after `~` when it has one.
fn param(value: &Value) -> Option<String> {
    let map = value.as_object()?;
    if !map.keys().all(|k| k == "value" || k == "modulation") {
        return None;
    }
    let number = map.get("value")?.as_number().map(number)?;
    match map.get("modulation") {
        None | Some(Value::Null) => Some(number),
        Some(m) => Some(format!("{number} ~ {}", serde_json::to_string(m).unwrap_or_default())),
    }
}

/// Names for a list of values, from what owns it: the object holding the list.
fn value_names(owner: &Map<String, Value>, list: &str) -> Option<Vec<String>> {
    let own = |table: &[(&str, f32)]| Some(table.iter().map(|(name, _)| name.to_string()).collect());
    let kind = owner.get("kind").and_then(Value::as_str);
    match list {
        // a clip: its source says whose values these are
        "params" if owner.contains_key("generator") => {
            if owner.get("text").is_some_and(|t| !t.is_null()) {
                own(&TEXT_PARAMS)
            } else if let Some(feed) = owner.get("feed").filter(|f| !f.is_null()) {
                own(serde_json::from_value::<Feed>(feed.clone()).ok()?.params())
            } else if owner.get("video").and_then(Value::as_str).is_some_and(engine::is_still) {
                own(&IMAGE_PARAMS)
            } else {
                let generator = owner.get("generator")?.as_str()?;
                own(GENERATORS.iter().find(|def| def.name == generator)?.params)
            }
        }
        // an effect, or a 3D source's preset
        "params" => {
            let kind = kind?;
            let table = EFFECTS.iter().find(|def| def.name == kind).map(|def| def.params);
            own(table.or_else(|| PRESETS.iter().find(|def| def.name == kind).map(|def| def.params))?)
        }
        "ports" => {
            let node: Node = serde_json::from_value(Value::Object(owner.clone())).ok()?;
            Some(node.params().into_iter().map(|(name, _)| name).collect())
        }
        "placement" => {
            let mut names: Vec<String> = PLACEMENT.iter().map(|(name, _)| name.to_string()).collect();
            names.push("Own value".into());
            Some(names)
        }
        _ => None,
    }
}

/// The key of each element of the list `list_key`: its id when it has a name too (a layer, group, 3D source:
/// shown by that name through `labels`), its name, or its kind for a chain, else its place. A name met again
/// gets `#2`, `#3`.
fn element_keys(list_key: &str, list: &[Value], names: Option<&[String]>, labels: &mut Labels) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut again = |name: String| {
        let count = seen.entry(name.clone()).or_default();
        *count += 1;
        if *count > 1 { format!("{name}#{count}") } else { name }
    };
    list.iter()
        .enumerate()
        .map(|(i, element)| {
            let o = element.as_object();
            let text = |key: &str| o.and_then(|o| o.get(key)).and_then(Value::as_str).map(str::to_string);
            let id = o.and_then(|o| o.get("id")).and_then(Value::as_u64);
            // a patch node is known by its id, which wires name
            if let Some(id) = id.filter(|_| o.is_some_and(|o| o.contains_key("ports"))) {
                return format!("[{}]", quoted(&format!("#{id} {}", text("name").or_else(|| text("kind")).unwrap_or_default())));
            }
            if let (Some(id), Some(name)) = (id, text("name")) {
                let key = format!("[#{id}]");
                labels.0.insert(format!("{list_key}{key}"), format!("{list_key}[{}]", quoted(&again(name))));
                return key;
            }
            match names.and_then(|n| n.get(i).cloned()).or_else(|| text("name")).or_else(|| text("kind")) {
                Some(name) => format!("[{}]", quoted(&again(name))),
                None => format!("[{i}]"),
            }
        })
        .collect()
}

fn quoted(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit()) {
        name.into()
    } else {
        format!("{name:?}")
    }
}

fn join(path: &str, key: &str) -> String {
    if key.starts_with('[') {
        format!("{path}{key}")
    } else if path.is_empty() {
        key.into()
    } else {
        format!("{path}.{key}")
    }
}

fn walk(value: &Value, path: String, walked: &mut Walked) {
    let out = &mut walked.lines;
    if let Some(shown) = param(value) {
        out.push((path, shown));
        return;
    }
    // a list of plain values (a colour's `[r, g, b]`, a point) is one value
    if let Value::Array(list) = value
        && !list.is_empty()
        && list.iter().all(|v| v.is_number() || v.is_boolean() || v.is_null())
    {
        let parts: Vec<String> = list.iter().map(|v| v.as_number().map_or_else(|| v.to_string(), number)).collect();
        out.push((path, format!("[{}]", parts.join(", "))));
        return;
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                // a chain element is already keyed by its kind
                if key == "kind" && child.as_str().is_some_and(|kind| path.ends_with(&format!("[{}]", quoted(kind)))) {
                    continue;
                }
                let child_path = join(&path, &quoted(key));
                match child {
                    Value::Array(list) if !list.is_empty() && !list.iter().all(|v| v.is_number() || v.is_boolean()) => {
                        let names = value_names(map, key);
                        let keys = element_keys(&quoted(key), list, names.as_deref(), &mut walked.labels);
                        for (element, k) in list.iter().zip(keys) {
                            walk(element, join(&child_path, &k), walked);
                        }
                    }
                    _ => walk(child, child_path, walked),
                }
            }
            if map.is_empty() {
                walked.lines.push((path, "{}".into()));
            }
        }
        Value::Array(list) => {
            // a list in a list (a deck's slots per layer): places only
            if list.is_empty() {
                out.push((path.clone(), "[]".into()));
            }
            for (i, element) in list.iter().enumerate() {
                walk(element, format!("{path}[{i}]"), walked);
            }
        }
        Value::Number(n) => out.push((path, number(n))),
        Value::String(s) => out.push((path, format!("{s:?}"))),
        Value::Bool(b) => out.push((path, b.to_string())),
        Value::Null => out.push((path, "null".into())),
    }
}
