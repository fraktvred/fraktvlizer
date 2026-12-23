---
name: split-a-file
description: How to split a Rust file of Fraktvlizer that has grown too long - the x.rs plus x/ folder shape, names a child must not take, a commit of moves only and how to check that nothing was lost. Use before splitting a source file or moving items between files in this repo.
---
# Split a file

When a file is due for it (over ~1000 lines of production code, ~1500 of tests) is in the root `CLAUDE.md`, "File size and splitting".

- **The shape:** `x.rs` plus an `x/` folder, as `three.rs` + `three/`, `jam.rs` + `jam/`, `agent.rs` + `agent/` do (not `x/mod.rs`). Each child starts with a `//!` line saying what it holds, then `use super::*;`. `x.rs` keeps the types and state, declares `mod a; mod b; #[cfg(test)] mod tests;`, takes the children in with `use a::*;` and re-exports what was public at its old path (`pub use a::Thing;`), so no caller changes. Inline tests go to `x/tests.rs` first. `impl App` / `impl Engine` may be spread over children. **A child's name must not be a crate module or a dependency's name**: `use super::*` hands the siblings the child, which then hides the crate (`ui_tests/output.rs` broke every `output::Screen` in its siblings; hence `output_tab`, `patch_tab`, `mappings`).
- **A split is a commit of moves only:** whole items cut and pasted, visibility widened only as far as needed (`pub(super)`), paths fixed only where a move breaks them (`super::super::tree`). Check it the way the 2026-11-20 splits were: the old file's lines sorted against the new files' lines sorted (whitespace and `pub(super) ` stripped), and the only differences are `mod` / `use` lines and module docs. A split into several files does not show as a rename in git. Any code change (new function boundaries, renamed items) is the next commit, with its own checks. Update the `CLAUDE.md` lines and code comments that name the old file in the same commit (grep `CLAUDE.md`, `.claude/skills`, `.github` for the file name).
