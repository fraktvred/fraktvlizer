---
name: delete-comment
description: Audit the plain `//` comments under a path (or the whole repo) and delete the ones that only restate the code beside them, with a review stop before anything is edited. Use when asked to clean up, audit or cut comments, or for /delete-comment.
---

# Delete comments that say nothing the code doesn't

This repo's rule is that comments explain *why* and stay in place (root `CLAUDE.md`, Code style). So the job
is narrow: find comments that only restate the code, or name something gone, and remove or fix those. Why-
comments, workarounds and decisions stay where they are; nothing moves to a decisions folder.

Scope: plain `//` comments in `.rs` and `.wgsl`. `///` and `//!` are rustdoc (the split rule needs `//!`),
`shortcut:` comments are the repo's debt marker, and a `//` inside a Rust string is shader or shown text: all
three are out of scope. A `//` on a `uniform` line in shader-node WGSL is read at run time (`patch/define.rs`
makes it the value's label): never delete one.

The test `crates/ui/tests/comment_ratchet.rs` guards what a test can see (excuse words outside `shortcut:`
form, backticked names no code has), per file against `crates/ui/tests/comment_baseline.txt`. Tautologies
can't be told by a test; this skill is how they are found.

## 1. Inventory (no edits)

1. `python3 .claude/skills/delete-comment/scan.py <repo> <scratch>/comments.json [path ...]` lists every
   comment with an id, file, line, `where` and `own` (false = trailing). Keep everything in the scratchpad.
2. Pick the candidates: comments that may only restate code, and stale ones. For a stale name, grep the code
   and `git log -S<name>`; only a name gone from the code is evidence. Everything else is a keep.
3. **Verify every delete candidate against the code.** A first pass from the comment text alone called 937 of
   4530 comments tautologies (2026-12-01); read against the code, 44 were. So for each candidate read at least
   15 lines either side and write `{"id", "verdict": "delete"|"keep", "quote", "missing"}`: delete only when
   every fact in the comment is in the code, quoting the line(s) that say it exactly; keep with the fact the
   code lacks otherwise. Any doubt is keep. Keep: section labels in long tests or functions, a unit or range, what
   a bool or tuple slot means, a reason, a user decision, a measured number, a cross-reference, a comment that
   mirrors a quoted line elsewhere (a generator's step-table line in `generators.rs`). Delegating this to
   agents works only with that output: they skipped the file reads when the prompt only asked for it.
4. `python3 .claude/skills/delete-comment/check_quotes.py <repo> <scratch>/comments.json <verdicts.jsonl>`
   keeps only deletes whose quote is real code near the comment. Read the survivors yourself.
5. **Stop for review.** Show a table (file:line, comment, verdict, quote or the fact kept) and the counts.
   Edit nothing until the user says which go.

## 2. Apply

1. See who else works here (root `CLAUDE.md` › Commits: `ListAgents`, `owners.sh`); skip files another
   session has uncommitted, and say so.
2. Delete with Edit only (never sed or scripts: the edit hook must see them), matching the comment's text,
   not its line number. A trailing comment goes with the spaces before it. A stale name is fixed (the new
   name, or the sentence without it) rather than deleted when the rest still holds.
3. Prove only comments changed: in `git diff -U0`, every removed line is a comment or reappears with its
   trailing comment cut, and every added line is a fixed comment.
4. `rustfmt --edition 2024 <your files>`, `cargo lint`, and `cargo test` (the whole suite: comments sit in
   every crate). The ratchet test lowers `comment_baseline.txt` by itself when a count drops; commit the
   lowered file with the deletes.
5. Commit only your files, as one commit ("Code: drop comments that only restate the code next to them"),
   per the root `CLAUDE.md`. Never push.
