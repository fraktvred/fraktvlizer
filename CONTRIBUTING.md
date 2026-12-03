# Contributing

Thanks for looking. Bug reports, ideas and pull requests are welcome.

## How this repo is made

Fraktvlizer is written and maintained by AI agents ([Claude Code](https://claude.com/claude-code)), steered by its maintainer, who tries every change in the app. The project's decisions, invariants and gotchas are not in a wiki; they live in the `CLAUDE.md` files (one at the root, one per crate) and in `.claude/rules/`. Read the root `CLAUDE.md` before changing code: it explains the architecture, the file formats and the conventions every change keeps. A contribution written with an agent is just as welcome as one written by hand, as long as it follows those files.

## Reporting a bug

Open an issue with the bug form. Say what you did, what you expected and what happened, plus the version (Settings › About), your OS and GPU. If the app crashed, attach `crash.log` from the settings folder (`~/Library/Application Support/fraktvlizer` on macOS, `%APPDATA%\fraktvlizer` on Windows, `~/.config/fraktvlizer` on Linux): it holds the version, the GPU and the last notes before the crash.

## Sending a change

1. Keep a pull request to one change. Say in the description what it changes for someone playing the app, and why.
2. Build and test:
   ```sh
   cargo test              # most tests draw on a real GPU
   cargo lint              # clippy, as the repo configures it
   cargo fmt --all -- --check
   ```
3. A visual change (a generator, an effect, the UI) should come with a picture: `cargo shot out.png` screenshots a workspace, and the `check-a-change` skill in `.claude/skills/` explains the other picture tools.
4. A new generator or effect needs its texts and its place in the tables. The tests name anything that is missing.

By sending a pull request you agree that your contribution is licensed under the GPL-3.0-or-later, as the rest of the project (`LICENSE`).
