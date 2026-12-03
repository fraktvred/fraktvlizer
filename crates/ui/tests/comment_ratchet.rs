//! The comment ratchet: no file may gain comments of the two kinds a test can see go wrong.
//! - an excuse ("for now", "hack", TODO…) outside the repo's `shortcut: <limit>, <when to upgrade>` form
//! - a stale name: a snake case or all-capitals name in backticks that no code in `crates/` has (a span
//!   with a `.` or `/` is a path, not a name)
//!
//! Counts per file are in `comment_baseline.txt` beside this file; a file not listed may have none. A file
//! over its count fails. A file under it lowers the baseline (the file is rewritten), so the count only
//! goes down. A name that is meant to be outside the repo (a C API, an env var) is let in by raising that
//! file's line by hand, in the same commit. Tautologies can't be told by a test: the `delete-comment`
//! skill finds those.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

const EXCUSES: [&str; 10] =
    ["for now", "hack", "hacky", "todo", "fixme", "xxx", "quick fix", "not ideal", "temporary fix", "temporary workaround"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs" || e == "wgsl") {
            found.push(path);
        }
    }
}

/// A line's code and its comment; a `//` counts only outside a string (an even number of quotes before it).
fn split(line: &str) -> (&str, Option<&str>) {
    let mut from = 0;
    while let Some(at) = line[from..].find("//").map(|i| from + i) {
        let before = &line[..at];
        let quoted = before.matches('"').count() % 2 == 1;
        let url = before.ends_with(':');
        if !quoted && !url {
            return (before, Some(&line[at..]));
        }
        from = at + 2;
    }
    (line, None)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
}

fn excuse(comment: &str) -> bool {
    if comment.contains("shortcut:") {
        return false;
    }
    let lower = comment.to_lowercase();
    let padded = format!(" {} ", words(&lower).collect::<Vec<_>>().join(" "));
    EXCUSES.iter().any(|e| padded.contains(&format!(" {e} ")))
}

/// Names in backticks that look like ours: a `_` in them, or all capitals, at least four long.
fn named(comment: &str) -> Vec<&str> {
    comment
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| !span.contains(['.', '/']))
        .flat_map(words)
        .filter(|w| w.len() >= 4 && (w.contains('_') || w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')))
        .filter(|w| w.chars().any(|c| c.is_ascii_alphabetic()))
        .collect()
}

/// Every file's lines that break a rule, by path from the repo root.
fn findings() -> BTreeMap<String, Vec<String>> {
    let root = repo();
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files);
    let texts: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            let name = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    let code: HashSet<&str> = texts.iter().flat_map(|(_, text)| text.lines()).flat_map(|line| words(split(line).0)).collect();
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, text) in &texts {
        for (number, line) in text.lines().enumerate() {
            let Some(comment) = split(line).1 else { continue };
            if excuse(comment) {
                found.entry(name.clone()).or_default().push(format!("{name}:{}: excuse: {}", number + 1, comment.trim()));
            }
            for gone in named(comment).into_iter().filter(|n| !code.contains(n)) {
                found.entry(name.clone()).or_default().push(format!("{name}:{}: `{gone}` is in no code", number + 1));
            }
        }
    }
    found
}

#[test]
fn no_file_gains_excuses_or_stale_names() {
    let baseline_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/comment_baseline.txt");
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
        eprintln!("comment_baseline.txt lowered: commit it with your change");
    }
    assert!(
        over.is_empty(),
        "these files have more excuses or stale names in comments than comment_baseline.txt allows \
         (write a `shortcut: <limit>, <when to upgrade>` instead of an excuse; fix or drop a stale name):\n{}",
        over.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn the_rules_see_what_they_should() {
    assert!(excuse("// a hack until wgpu 31"));
    assert!(excuse("// TODO: the rest"));
    assert!(!excuse("// shortcut: one size, until a second one is asked for"));
    assert!(!excuse("/// written to a temporary file beside it"));
    assert!(!excuse("// asked for nowhere"));
    assert_eq!(named("// see `room_for_meshes` and `Engine::plan`, `MOST_ROWS`, `docs/PLAN.md`"), ["room_for_meshes", "MOST_ROWS"]);
    assert_eq!(split(r#"let url = "https://x.y"; // a link"#).1, Some("// a link"));
    assert_eq!(split(r#"let s = "a // b";"#).1, None);
}
