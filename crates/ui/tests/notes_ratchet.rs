//! The notes ratchet: the project notes (every `CLAUDE.md`, `.claude/rules`, `.claude/skills`) may not gain
//! - a stale name: a name in backticks that no code has (snake case, all capitals, a CamelCase type, or any part
//!   of a `Type::item` path), or a path in backticks that no file or folder of the repo ends with
//! - a pointer into `docs/` or `design/`, the git-ignored local notes no tracked file may point into
//! - a stale "untried": a line that calls something untried with only dates before 1.0 (2026-12-03), when the
//!   user tried everything; comments in `crates/` are held to this one too
//!
//! Counts per file are in `notes_baseline.txt` beside this file and only go down, as the comment ratchet's do.
//! `measure_the_notes` (ignored) prints what each notes file costs an agent that loads it.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// 1.0's day: the user tried everything built before it.
const RELEASED: &str = "2026-12-03";

/// Names the notes cite from outside the repo's code: system and library calls, Claude Code's tools, file
/// formats' keys. A new one goes here only when the name is really someone else's.
const OUTSIDE_NAMES: &[&str] = &[
    "B8G8R8A8",
    "CGWindowListCopyWindowInfo",
    "FFMixed",
    "GpuWaitTimeout",
    "ListAgents",
    "MTLRegion",
    "NSRect",
    "NSWindowCollectionBehaviorStationary",
    "STREAM_CAPTURE_SINK",
    "SendMessage",
    "WGPU_BACKEND",
    "color_edit_button_rgb",
    "configure_surface",
    "float_roundtrip",
    "map_Kd",
    "send_video_v2",
];

/// Paths the notes cite that are not in the repo: another repo's file, the settings or show folder's, the file
/// splitting rule's placeholder `x`, a file named for what happened to it.
const OUTSIDE_PATHS: &[&str] =
    &["dmx/LightboksPersonality.kt", "media/", "models/rfdetr-seg-nano.onnx", "x/", "x/mod.rs", "x/tests.rs", "ui_tests/output.rs"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn slashed(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")
}

/// Every file and folder under `dir`, past build output, git and the ignored local notes.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if matches!(name.to_str(), Some("target" | ".git" | "docs" | "design" | "node_modules" | ".playwright-mcp")) {
            continue;
        }
        found.push(path.clone());
        if path.is_dir() {
            walk(&path, found);
        }
    }
}

fn notes(root: &Path, all: &[PathBuf]) -> Vec<PathBuf> {
    all.iter()
        .filter(|path| {
            let name = slashed(root, path);
            name.ends_with("CLAUDE.md")
                || (name.starts_with(".claude/rules/") || name.starts_with(".claude/skills/")) && name.ends_with(".md")
        })
        .cloned()
        .collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
}

/// A line's code, without its `//` comment (a `//` inside a string or after `:` of a link is code).
fn code_of(line: &str) -> &str {
    let mut from = 0;
    while let Some(at) = line[from..].find("//").map(|i| from + i) {
        let before = &line[..at];
        if before.matches('"').count().is_multiple_of(2) && !before.ends_with(':') {
            return before;
        }
        from = at + 2;
    }
    line
}

/// The words code has: Rust and WGSL code (comments left out), and the build, lint and hook files whose
/// names the notes also cite (cargo aliases, env vars, scripts' flags).
fn code_words(root: &Path, all: &[PathBuf]) -> HashSet<String> {
    let mut found = HashSet::new();
    for path in all {
        let name = slashed(root, path);
        let rust = path.extension().is_some_and(|e| e == "rs" || e == "wgsl");
        // a file is named by its name too (the repo's NOTICE)
        if let Some(file) = path.file_name().filter(|_| path.is_file()) {
            found.insert(file.to_string_lossy().into_owned());
        }
        // a skill's own files (the effect skill's playground template) hold the names its steps cite
        let skill_file = name.starts_with(".claude/skills/") && !name.ends_with(".md");
        let other = skill_file
            || name.ends_with("Cargo.toml")
            || name == ".cargo/config.toml"
            || name == "clippy.toml"
            || name.starts_with(".claude/hooks/")
            || name.starts_with(".github/")
            || name.starts_with("packaging/")
            || path.extension().is_some_and(|e| e == "py" || e == "sh");
        if !(rust || other) || !path.is_file() {
            continue;
        }
        // a module or test binary is named by its file
        if let Some(stem) = path.file_stem().filter(|_| rust) {
            found.insert(stem.to_string_lossy().into_owned());
        }
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for line in text.lines() {
            let code = if rust { code_of(line) } else { line };
            found.extend(words(code).map(str::to_string));
        }
    }
    found
}

fn snake_or_caps(word: &str) -> bool {
    word.len() >= 4
        && word.chars().any(|c| c.is_ascii_alphabetic())
        && (word.contains('_') || word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
}

/// A type's name: capital first, a small letter, another capital later (`GeneratorDef`, not `Room` or `HDR`).
fn camel(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && word.chars().any(|c| c.is_ascii_lowercase())
        && word.chars().skip(1).any(|c| c.is_ascii_uppercase())
        && !word.contains('_')
}

enum Cited<'a> {
    Name(&'a str),
    Path(&'a str),
}

/// What one backticked span cites. A span with a space is a command or a sentence, and is let be; so are
/// globs, placeholders, URLs, absolute and home paths, and dotted file names (`plugins.json`).
fn cited(span: &str) -> Vec<Cited<'_>> {
    if span.contains(' ') || span.contains(['<', '>', '*', '$', '~', '{', '}', '%', '@', '=']) || span.contains("://") {
        return Vec::new();
    }
    if span.contains('/') {
        let path = span.trim_end_matches(['.', ',', ':', ')']);
        // build output exists only after a run, and a host name is a link without its scheme
        let first = path.split('/').next().unwrap_or("");
        if first == "target" || first.contains('.') && first != ".claude" && first != ".cargo" {
            return Vec::new();
        }
        let plain = path.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.'));
        let starts = !path.starts_with('/') && !path.starts_with('.') || path.starts_with(".claude/") || path.starts_with(".cargo/");
        // a run of names joined by `/` with no file or folder look (`Run | Build`, `in/out`) is prose
        let looks = path.contains('.') || path.ends_with('/') || path.starts_with("crates") || path.matches('/').count() >= 2;
        return if plain && starts && looks && !path.contains("..") { vec![Cited::Path(path)] } else { Vec::new() };
    }
    let path_like = span.contains("::");
    let mut found: Vec<Cited> = words(span)
        .filter(|w| snake_or_caps(w) || camel(w) || path_like && w.len() >= 4 && !w.chars().all(|c| c.is_ascii_digit()))
        .map(Cited::Name)
        .collect();
    // a dotted span is a file name or a field path (`plugins.json`, `self.map`): only its own-looking names count
    if span.contains('.') {
        found.retain(|c| matches!(c, Cited::Name(w) if snake_or_caps(w) || camel(w)));
    }
    found
}

/// Dates in a line, as written: `2026-12-04`.
fn dates(line: &str) -> Vec<&str> {
    (0..line.len().saturating_sub(9))
        .filter(|&at| line.is_char_boundary(at) && line.is_char_boundary(at + 10))
        .map(|at| &line[at..at + 10])
        .filter(|d| {
            let b = d.as_bytes();
            d.starts_with("20")
                && b[4] == b'-'
                && b[7] == b'-'
                && d.chars().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        })
        .collect()
}

fn stale_untried(line: &str) -> bool {
    if !line.to_lowercase().contains("untried") {
        return false;
    }
    let dated = dates(line);
    !dated.is_empty() && dated.iter().all(|d| *d < RELEASED)
}

fn findings() -> BTreeMap<String, Vec<String>> {
    let root = repo();
    let mut all = Vec::new();
    walk(&root, &mut all);
    let code = code_words(&root, &all);
    let ends: Vec<String> = all.iter().map(|p| slashed(&root, p)).collect();
    let exists = |path: &str| {
        let path = path.trim_end_matches('/');
        ends.iter().any(|e| e == path || e.ends_with(&format!("/{path}")))
    };
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in notes(&root, &all) {
        let name = slashed(&root, &path);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut fenced = false;
        for (number, line) in text.lines().enumerate() {
            let at = format!("{name}:{}", number + 1);
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if stale_untried(line) {
                found.entry(name.clone()).or_default().push(format!("{at}: \"untried\" dated before 1.0"));
            }
            if fenced {
                continue;
            }
            // code a line says is gone (`… in the git history`) is named on purpose
            let history = line.contains("git history");
            for span in line.split('`').skip(1).step_by(2) {
                // the folder itself, or a page to make there (`docs/<topic>.html`), points at nothing in it
                let pointer = span.starts_with("docs/") || span.starts_with("design/");
                if pointer && !matches!(span, "docs/" | "design/") && !span.contains('<') {
                    found.entry(name.clone()).or_default().push(format!("{at}: `{span}` points into the ignored local notes"));
                    continue;
                }
                if pointer {
                    continue;
                }
                for cite in cited(span) {
                    match cite {
                        Cited::Name(w) if !code.contains(w) && !history && !OUTSIDE_NAMES.contains(&w) => {
                            found.entry(name.clone()).or_default().push(format!("{at}: `{w}` is in no code"))
                        }
                        Cited::Path(p) if !exists(p) && !OUTSIDE_PATHS.contains(&p) => {
                            found.entry(name.clone()).or_default().push(format!("{at}: `{p}` is no file"))
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    // stale "untried" in code comments too
    for path in all.iter().filter(|p| p.extension().is_some_and(|e| e == "rs" || e == "wgsl")) {
        let name = slashed(&root, path);
        if !name.starts_with("crates/") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for (number, line) in text.lines().enumerate() {
            if line.contains("//") && stale_untried(&line[line.find("//").unwrap()..]) {
                found.entry(name.clone()).or_default().push(format!("{name}:{}: \"untried\" dated before 1.0", number + 1));
            }
        }
    }
    found
}

#[test]
fn the_notes_gain_no_stale_names_or_marks() {
    let baseline_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/notes_baseline.txt");
    let baseline: BTreeMap<String, usize> = std::fs::read_to_string(&baseline_path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(count, path)| (path.to_string(), count.parse().unwrap()))
        .collect();
    let found = findings();
    let over: Vec<&String> =
        found.iter().filter(|(path, lines)| lines.len() > baseline.get(*path).copied().unwrap_or(0)).flat_map(|(_, l)| l).collect();
    let now: BTreeMap<&String, usize> = found.iter().map(|(path, lines)| (path, lines.len())).collect();
    let lowered = baseline.iter().any(|(path, count)| now.get(path).copied().unwrap_or(0) < *count);
    if lowered && over.is_empty() {
        let text: String = now.iter().map(|(path, count)| format!("{count} {path}\n")).collect();
        std::fs::write(&baseline_path, text).unwrap();
        eprintln!("notes_baseline.txt lowered: commit it with your change");
    }
    assert!(
        over.is_empty(),
        "these notes have more stale names, paths or marks than notes_baseline.txt allows \
         (fix the name to what the code calls it now, or drop it; a name meant to be outside the repo is let in by \
         raising that file's line by hand):\n{}",
        over.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n")
    );
}

/// Every finding, baseline or not (ignored; run it by name with `--ignored --nocapture`).
#[test]
#[ignore]
fn list_the_stale_notes() {
    for line in findings().values().flatten() {
        println!("{line}");
    }
}

/// What each notes file costs (ignored, as the list above).
/// The root `CLAUDE.md` loads in every session, a crate's when an agent works in that crate, a rules file with its
/// paths, a skill when it is invoked. Tokens are estimated at four bytes each.
#[test]
#[ignore]
fn measure_the_notes() {
    let root = repo();
    let mut all = Vec::new();
    walk(&root, &mut all);
    let mut rows: Vec<(String, usize, usize, usize)> = notes(&root, &all)
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            let longest = text.split("\n\n").map(str::len).max().unwrap_or(0);
            (slashed(&root, path), text.len(), text.lines().count(), longest)
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1));
    println!("{:>8} {:>7} {:>6} {:>9}  file", "bytes", "~tokens", "lines", "longest¶");
    for (name, bytes, lines, longest) in &rows {
        println!("{bytes:>8} {:>7} {lines:>6} {longest:>9}  {name}", bytes / 4);
    }
    let always = rows.iter().find(|r| r.0 == "CLAUDE.md").map_or(0, |r| r.1);
    println!("\nLoaded in every session: CLAUDE.md, ~{} tokens.", always / 4);
    // the root file's sections, biggest first: what to move into a crate file or a rules file
    let text = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    let mut sections: Vec<(usize, &str)> = Vec::new();
    let mut start = 0;
    let heads: Vec<usize> = text.match_indices("\n#").map(|(i, _)| i + 1).chain([text.len()]).collect();
    for end in heads {
        let part = &text[start..end];
        if let Some(head) = part.lines().next() {
            sections.push((part.len(), head));
        }
        start = end;
    }
    sections.sort_by_key(|s| std::cmp::Reverse(s.0));
    println!("\nCLAUDE.md by section:");
    for (bytes, head) in sections {
        println!("{:>7} ~tokens  {head}", bytes / 4);
    }
    // the longest single bullets or paragraphs: where one feature's history has grown in place
    let mut paragraphs: Vec<&str> = text.split('\n').filter(|l| !l.trim().is_empty()).collect();
    paragraphs.sort_by_key(|p| std::cmp::Reverse(p.len()));
    println!("\nCLAUDE.md's longest lines:");
    for line in paragraphs.iter().take(8) {
        let head: String = line.chars().take(90).collect();
        println!("{:>7} ~tokens  {head}…", line.len() / 4);
    }
}

#[test]
fn the_rules_see_what_they_should() {
    let names = |span| {
        cited(span)
            .into_iter()
            .map(|c| match c {
                Cited::Name(n) => format!("name {n}"),
                Cited::Path(p) => format!("path {p}"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(names("Room::sources"), ["name Room", "name sources"]);
    assert_eq!(names("MOST_PER_READ"), ["name MOST_PER_READ"]);
    assert_eq!(names("GeneratorDef"), ["name GeneratorDef"]);
    assert_eq!(names("plugins.json"), Vec::<String>::new());
    assert_eq!(names("engine/src/depth.rs"), ["path engine/src/depth.rs"]);
    assert_eq!(names("cargo test -p engine"), Vec::<String>::new());
    assert_eq!(names("Run/Build"), Vec::<String>::new());
    assert_eq!(names("<file>.png"), Vec::<String>::new());
    assert!(stale_untried("built 2026-11-20, untried"));
    assert!(!stale_untried("built 2026-12-04, untried"));
    assert!(!stale_untried("untried, no date"));
    assert!(!stale_untried("the patch 2026-11-22, untried until 2026-12-05"));
}
