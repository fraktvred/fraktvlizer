---
name: effect
description: Turn an idea or a reference (words, a picture, a link, shader code) into live variations of a new generator or effect on a playground page, iterate on them with the user, and port the ones they pick into the app. Use for /effect, or when the user wants to sketch, prototype or try out a new look before it is built.
argument-hint: <idea or reference>
---

# /effect: from an idea to a look in the app

The idea or reference: $ARGUMENTS

A look is sketched as GLSL on a page the user plays with, and only what they pick is built in WGSL. The page is
cheap to change and shows eight ideas at once; the app is neither. Three stages, and the user decides when
each ends.

## 1. Sketch variations

1. Read the reference: open a picture, fetch a link, read pasted shader code for what makes the look, not to
   copy it. If the idea is one line, don't ask what was meant: the variations are the question.
2. Copy `template.html` (beside this file) to a new page in the git-ignored `docs/` folder,
   `docs/<topic>-playground.html` (`/bin/cp -f`). Never edit the template for one idea, and never commit a page.
3. Replace the three examples in `DEFS` with **4 to 8 variations** that really differ: another structure, motion
   or use of the beat, not one look at other defaults. Say for each whether it is a generator (`kind: "gen"`)
   or an effect (`kind: "fx"`); an idea often gives both. Fix the title, heading, lede and section text to say
   what is on the page.
4. Check the page before showing it: serve its folder on localhost and open it with the browser tools. A tile
   compiles its shader only once it is in sight, so wake them all and read what each says:
   `() => tiles.map((t) => (wake(t), [t.def.name, t.broken ? t.el.querySelector(".err").textContent : "ok"]))`.
   Then look at each picture against its `about`, a tile scrolled into sight per screenshot (a tile out of sight
   draws nothing; `readPixels` on a canvas reads 0 even when it draws, so judge by eye; the browser tools save
   only under the git-ignored `.playwright-mcp/`, and a screenshot saved over an older one read back as the
   older one, so name each anew). A black tile is a bug. Stop the server by its PID.
5. Publish the page with the Artifact tool and give the user the link and the local path. Then stop: the user
   plays with it.

### A tile

```js
{ kind: "fx", folder: "Structure", name: "Rollers",
  about: "What it shows and what each value does, for the user.",
  params: [["Rows", 0.35], ["Flip", 2 / 3, FLIP]],   // name, default, how it reads (optional)
  body: `vec3 fx(vec2 uv) { ... }` }
```

- `HEAD` holds what every body may call: `time` (seconds), `beat` (beats so far), `kick` (1 on the beat,
  falling), `bass`, `aspect`, `P[0]`..`P[7]` (the values), `vivid`, `tint`, `hash`, `rot`, `flips`, and for an
  effect `src(uv)`, `srcL(uv)` (inside a loop or branch) and `pic(uv)` (black outside the frame). `uv` is 0..1
  with y down, as in the app.
- A raymarched look defines `float map(vec3 p)`, then joins `MARCH` in (`march`, `normal`, `hard`), then its
  `gen` or `fx`: ``body: `float map(vec3 p) { … }` + MARCH + `vec3 gen(vec2 uv) { … }` ``.
- A helper several tiles share is a constant beside `MARCH`, joined into each body.
- `folder` is where the look would sit in the app's browser (the tables in `crates/ui/src/view.rs`).
- `memory: true` on a tile gives it `prev(uv)`, its own picture one frame ago (black at the start), for trails,
  feedback and simulations whose state is the picture. It is 8 bits, so a fade takes a step off as well as a
  share (`was * 0.96 - 0.004`), as in the engine. A simulation with hidden state (particles, a board with
  counts) has no place to keep it: say so to the user as a limit of the sketch, or give the runtime a state
  target first.

### Rules that keep a sketch portable

These are the engine's rules (`crates/engine/CLAUDE.md`, "Generators, effects, WGSL"). A sketch that breaks
one looks different once ported, and the user picked the sketch.

- Every value is 0..1. A count or picker is worked out from it in the shader (`floor(3.0 + P[0] * 21.0)`), and
  a picker gets a reading with `steps`, as `FLIP` has.
- A generator starts white: its last value is Colour, default 0, through `tint(x, colour)`. Colour only from
  `vivid`. An effect has no Colour unless colour is its point.
- No value scales time (`time * P[n]` jumps while it is moved). Motion is a fixed pace, a beat picker
  (`flips`, or a pace picker of the same kind), or a position the user can move. A generator may have one
  Speed or Spin, since the engine adds a generator's turn up (`turn_so_far`); an effect may not.
- A turn on the beat lands square: a whole step each time, never a share of one.
- No `dFdx` / `fwidth`.
- Heavy is fine. Say "Heavy on the GPU" in the `about` of a look that is.
- An effect at its mildest values should leave the picture nearly as it was where the idea allows.

## 2. Iterate

The user answers with what to keep, change or drop, often with pasted **Copy values** lines
(`Rollers: Rows 0.35, Round 1.00, …`). Then:

- A pasted line becomes that tile's new defaults.
- A dropped tile leaves the page; a kept one stays where it is; new variations go after the kept ones.
- Check as in stage 1 and publish again from the same file path, so the link stays the same.
- Keep a memory of the page: its path, its link, what was picked and what was turned down (never offer
  those again).

## 3. Build the picks

Only on the user's word ("add these", "build Rollers"), and only what they named, at the page's defaults.

- Each look is a WGSL file and a table entry; the full list of what a new generator or effect needs is
  `crates/engine/CLAUDE.md`, "Every generator and effect needs". Its tests name whatever is missing.
- From GLSL: `P[0]`..`P[3]` are `u.p.x`..`u.p.w`, `P[4]`.. are `u.q[0].x`.., each read as one component;
  `time` is the generator's `t`; "every bar" goes through `in_bars`; a generator's Speed becomes
  `turn_so_far` with its rate mirrored in `turn_rate`; a picker gets its `Steps`. Read a look of the same
  kind already in the app before writing one.
- Set the picture beside the sketch (`render_a_generator`, in the `check-a-change` skill) and measure it at 4K;
  then the checks and the commit that skill names.
- Tell the user what differs from the sketch (a Speed now in turns a beat, a Kick that became a picker), in
  the report and in the page's memory. The look is untried until they say otherwise.
