---
name: check-a-change
description: How to check a change to Fraktvlizer before calling it done - which tests to run for which crate, how to look at a generator, effect or transition you changed, and how to screenshot a workspace of the app. Use after editing code in this repo, or when asked to run, screenshot or verify the app.
---

# Checking a change

Look at your work, don't only compile it. Every picture tool below writes PNG, which you can open with Read.
Put pictures in your scratchpad directory, never in the repo.

## 1. Tests for what you touched

| Changed | Run | Time |
|---|---|---|
| `crates/ui` | `cargo test -p fraktvlizer` | 3 s |
| `crates/engine` (no WGSL) | `cargo test -p engine --lib`, then `-p output` and `-p fraktvlizer` | 4 s + |
| a generator, effect, transition or any WGSL | `cargo test -p engine --test render` (real GPU; compiles every shader) | 20 s |
| `crates/output` | `cargo test -p output` | 8 s |
| `crates/control` | `cargo test -p control`; for `control::estimate`, the tracks test in `crates/control/CLAUDE.md` | 15 s |

While you work, run only what you touched: a name filter runs one module or test
(`cargo test -p fraktvlizer jam::`, `cargo test -p engine --lib patch::fork`), seconds once built. Leave the whole
`cargo test` for the end, once. It runs every crate's tests at the same time, so tests that wait on threads or child
processes (the recorder's ffmpeg) see a loaded machine: a timing test waits on its condition with a generous deadline,
never a fixed sleep.

Before you say it's done: format your files (`rustfmt --edition 2024 <files>`; `cargo fmt --all` only when no other
session is busy, since it rewrites their files too), `cargo lint` (clippy, warnings as errors), and the whole `cargo test`
(under a minute once built).

**Picture and measure tools run without `--release`.** The GPU does their work, so the dev profile draws the same
pixels and measures the same numbers (checked 2026-11-24), and it shares the build the tests use: after a shader change
a picture run took 7 s in dev against 27 s in release, which keeps a second build of everything. `--release` is for
the benchmarks only (§4), where the CPU's share is measured.

## 2. Look at a picture you changed

One generator, four moments, one 2×2 sheet `<name>.png` (plus each moment alone):

```sh
FRAKTVLIZER_SHOT=<dir> FRAKTVLIZER_GEN=Spikes cargo test -p engine --test render render_a_generator -- --ignored --nocapture
```

- `FRAKTVLIZER_VALUES=0.9,0.1` sets its first parameters (all 0..1, in `params` order).
- `FRAKTVLIZER_EFFECT=Kaleido` puts an effect on it (on Plasma unless `FRAKTVLIZER_GEN` names another);
  `FRAKTVLIZER_EFFECT_VALUES` sets the effect's parameters. The sheet is then named after the effect.
  Join a chain with `+` (`FRAKTVLIZER_EFFECT="Blur+Zoom rotate"`, `FRAKTVLIZER_EFFECT_VALUES="1+1,0"`): a Zoom rotate
  at 1 after an effect shows its pixels 1:1 on the sheet, where stepped copies or grain show.
- `FRAKTVLIZER_NODE=Bands` draws a patch instead: that operator into the Output (after Plasma, or the generator
  `FRAKTVLIZER_GEN` names, when it takes a picture), or one of `engine::kit_examples` by name
  (`FRAKTVLIZER_NODE="Rings from fields"`), to set beside the generator it rebuilds.
- Check what the `look` text promises: what is black, what is white, whether it moves between the four moments.

Other ignored render tests write pictures the same way (`FRAKTVLIZER_SHOT=<dir>`): `render_the_transitions`
(each mix a quarter, half, three quarters through), `every_column_of_the_welcome_show_draws_a_picture` (not ignored;
with the variable it writes every column), and the
`noise-mosh`, `clone`, `bw`, `lines` tests. `measure_the_generators` prints every generator's light and colour
(Jam's `LOOKS` table) and each effect's change of them, `measure_how_busy_the_generators_are` Jam's `BUSY` table,
`measure_the_values` Jam's `STRENGTH` table (about 4 minutes whole). For a new or changed generator or effect, measure
only those: `FRAKTVLIZER_ONLY="Clovers,LED screen"` on any of the three takes seconds, and its rows print as the
table holds them. A change to Jam's taste: `jam_sheets` in
`fraktvlizer` (`crates/ui/src/jam/sheets.rs` says how) renders every tile of a few jams onto a page for the user to mark.

**What else did a change move?** A change to shared WGSL, the frame plan, fusing, a uniform or anything every picture
goes through: `cargo pictures save <scratchpad>/before` on the commit before (or before editing), then
`cargo pictures save <scratchpad>/after` and `cargo pictures compare <scratchpad>/before <scratchpad>/after --out
<scratchpad>/diff`, and open the sheets it names. About a minute a save; `--only Tunnel` for one family.

## 3. Screenshot the app

```sh
cargo shot <dir>/perform.png                 # Perform
cargo shot <dir>/patch.png --patch           # also --3d, --output, --lights, --capture, --control, --agent, --keys, --settings, --settings-show
cargo shot <dir>/x.png show.json             # with a show (what it played when saved plays again)
```

It opens the app, saves the control window at frame 20 and quits by itself. Run it under a time limit
(`timeout 180 cargo shot …`; macOS has no `timeout`: start it in the background and wait for the PNG with a
deadline, and if it hangs stop only that run's PID, never `pkill` by name), one run per question, never in a loop (the user's rule). The user tries
changes by hand when they ask for the app to be started; a screenshot is for you to check the layout.

UI states a flag can't reach (a hover text, a playing video, a menu open): the ignored UI tests that render
with egui_kittest, e.g. `FRAKTVLIZER_SHOT=<file>.png cargo test -p fraktvlizer render_the_video_inspector -- --ignored`;
copy one of them for a new state rather than adding a flag to the app.

**Clicking through the real app** (what the egui_kittest tests can't show: the render thread, previews, real
timing): `cargo drive <script.txt> [<copy of a show>.json]` runs a script of commands in the app (`crates/ui/src/script.rs`
lists them): `wait 30`, `labels [text]` (what can be clicked, by label), `click <label> [@n]`, `rclick`, `hover`,
`drag <label> [@n] <dx> <dy>`, `key cmd+Z`, `type`, `drop <file>` (from the desktop, at the pointer), `shot <file.png>`, `show <file.json>` (then
`cargo show-file diff before.json after.json`), `quit`. Without a show it opens the welcome show, whatever Open at start
says; a show given is edited by the clicks, so give a copy. A run writes nothing to the settings folder
or the mappings file (settings, taste, Jam log, autosaves, recent shows). Start with `labels` to find names. A label not found quits with code 1 and the nearest labels; the run
quits by itself after its last line or 120 s (`timeout <s>` changes it). The same one-run-per-question rule applies.

## 4. Other checks

- What a show file holds, or what an edit, an Agent answer, a format step or `Show::mend` changed in it:
  `cargo show-file diff before.json after.json` (named lines, `-` / `~` / `+`; `--only Bass` narrows it;
  `cargo show-file dump show.json` for one file). Raw JSON diffs are unreadable, since values are stored by position.
- A change to patch compiling, a node's WGSL or a template, or a show's patch that draws black: `cargo patch-check
  --templates` (or a show / patch file) names each problem's node in seconds, no GPU; `--wgsl <dir>` writes the
  shaders the renderer would build, to read.
- A change to the lights (desk, pixel mapping, bridges, strobe cap, fog): `cargo dmx-listen --seconds 10 --watch <U.CCC>`
  started before the app (or the bridge's node set to 127.0.0.1) shows what a node receives; with `--quiet` only the
  summary (rate per universe, highest levels, a watched channel's flashes a second and longest time on).
- A change to Autopilot (when it plans, what it lands, Heat / Colour / Light, the strobe on drops):
  `cargo test -p fraktvlizer autopilot_on_a_script -- --ignored --nocapture` prints a whole set's decisions on a made-up
  clock, with the music from `FRAKTVLIZER_AUTOPILOT_SCRIPT` (lines `<beat> <section> [caught]`) and
  `FRAKTVLIZER_AUTOPILOT_MODE=classic` for Classic. Run it before and after and compare the lines.
- Agent against real Claude: `cargo test -p fraktvlizer claude_operates -- --ignored --nocapture` (slow, uses the user's login).
- A show the user calls heavy, or a change that may cost frames: `cargo show-perf show.json --seconds 10` (the show as
  saved playing; `--first` plays each layer's first clip, `--size 3840x2160` another output) names the layer and the
  passes that cost, the worst frames against the budget, and memory growth. Compare before and after a change.
- Speed of every generator and effect at 4K: `cargo test --release -p engine --test bench -- --ignored --nocapture`.
- A control-window frame's profile: `cargo run --release -p fraktvlizer --features profile -- --profile out.txt`.

## 5. Diagnose an app that is already running ("it's slow")

Don't restart it first: the state that is slow may not come back.

- `cat "$(getconf DARWIN_USER_TEMP_DIR)fraktvlizer-status.txt"` (macOS; `$TMPDIR` / `%TEMP%` elsewhere): the
  render thread rewrites it every second (`output::STATUS_FILE`) with output fps per screen, compositions made,
  render loops and how many the GPU throttle (`MOST_IN_FLIGHT`) held back, both per second, the most compositions in flight
  the throttle saw, GPU ms per frame
  and per pass. Old `written at unix` = the render thread is stuck or dead.
- Who is slow: `ps -Ao pid,%cpu,command -r | head` (other apps eating the machine), GPU load without sudo:
  `ioreg -r -c IOAccelerator -d 1 | grep -o '"Device Utilization %"=[0-9]*'`.
- Where a thread waits: `sample $(pgrep -x fraktvlizer) 3 -file <scratchpad>/sample.txt`; threads are named
  (`render`, `pictures`, `looks`, `pipelines`, ...). `render` mostly in `nextDrawable` = paced by the display.
- A screenshot of the screen (`screencapture -x`) shows the app only when it is in front.

## 6. Then commit

When the checks pass and the task is done, commit it locally as CLAUDE.md's Commits section says: `ListAgents`
and `.claude/hooks/owners.sh --mine <your session id>` first, then only your own files and hunks
(`.claude/hooks/commit-mine.sh` stages and commits them in one step and refuses what isn't yours), never push.
Report the commit and that it is not pushed.
