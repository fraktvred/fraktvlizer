# creature-probe

A prototype, not part of the app: can a one-step image model draw creatures (penguins, robots, skeletons, aliens:
the fixed list the user picked, 2026-12-04) over the people mask's silhouettes, fast and steadily enough to play
at a rave? SDXS-512-DreamShaper with its sketch ControlNet (IDKiro, openrail++), in PyTorch on the Mac's GPU (MPS).
The app would run it through ONNX Runtime and CoreML, as the people finder; the times here are a first measure.

It is Python and a folder of its own, so the app's builds never see it.

## Run it

```sh
cd tools/creature-probe
HF_HOME=$PWD/models uv run --python 3.12 --with torch --with diffusers --with transformers --with accelerate \
  --with pillow python probe.py out/
```

The first run downloads 2.85 GB of models into `models/` (UNet 1.26 GB, ControlNet 0.75, text encoder 0.49, the
large VAE 0.34 that the probe does not use, TAESD 0.01; full precision, so about half that as fp16). Deleting
`models/` frees it.

It draws a made-up crowd of seven stick dancers (no Kinect needed) and writes, per creature, `<name>_sheet.png`
(rows: the silhouette as an outline, filled, and as depth; columns: the input, the model's picture, that picture
through the mask) and `<name>_outline.mp4`: four seconds at 60 fps with the model running as fast as it measured,
its newest picture drawn through the live mask and crossfaded into the next.

## Found so far (2026-12-04, M3 Pro, MPS fp16, 512²)

- 133 ms a picture whatever the input, so 7 a second; the video's crossfade then spans 9 frames at 60 fps.
- Single pictures: every creature lands on the silhouettes, one per dancer, posed as the outline is, for all three
  inputs. The depth input sets nearer dancers in front, as the Kinect's depth would.
- Between pictures it is not steady: the same seed and prompt give a new penguin each time the pose changes (mean
  change inside the dancers 0.18 aliens to 0.33 penguins, 0..1), so the crossfade shows two creatures blended,
  a ghostly double image. This, not the speed, is the open problem; see below.

## On a real Kinect recording (2026-12-04, one person in Narrow, 20 s)

`../people-probe` records one: `cargo run --release -- rfdetr-seg-nano.onnx out/seq --live 20 narrow 2` writes
every 2nd frame's `mask_N.pgm` and `depth_N.pgm` (the loop ran at 19 fps with the model). Then
`... python probe.py out/ ../people-probe/out/seq` plays it; `METHODS`, `ONLY`, `VIDEO_INPUT` and `PROMPT` pick what.

- Fresh pictures (a fixed seed, noise alone each time) follow the person well: a penguin with its arms up, waving,
  turning, every time. Flicker 0.215 with the list's rave prompts.
- Carrying the last picture over drifts, since the model is distilled for one step from pure noise only:
  `feedback` (img2img from the last picture at strength 0.5 or 0.35) washes out to grey mush within seconds
  (flicker 0.02 because nothing is left); `blend` (the last picture's latent mixed into the noise) fades to black.
- `anchor` (the noise leaning toward the first picture only, no loop): no drift, but the first picture's layout
  leaks through, and the creature turns into an abstract glowing texture in the person's shape. Not a creature.
- What works: a plain prompt. "a single emperor penguin standing, front view, full body, plain black background,
  soft studio light, highly detailed feathers": the same emperor penguin picture after picture, flicker 0.172,
  and no rave background to hide by the mask. Steadiness comes from the prompt, not from the noise.
- The user's verdict on the videos: fresh is the cleanest, feedback, blend and anchor are undesirable. Fresh it is.
- Plain prompts for the whole list (now `CREATURES`), fresh, outline: flicker penguins 0.172, robots 0.147,
  skeletons 0.113, aliens 0.057, 6–6.7 pictures a second. Each is the same creature picture after picture, posed
  as the person. Skeletons and aliens are thinner than the body, so the mask shows black around them.
- More than one person: `PEOPLE=n` makes a crowd of the recording (n copies side by side, smaller, each later in
  it). The outline sets the count, not the prompt: "a single ..." still draws one creature per person at 3 and 6
  (penguin flicker 0.162 at 3, 0.180 at 6). A count-free plural prompt ("emperor penguins standing, ...") did no
  better at 3 (0.165) and worse at 6 (0.239, paler, blotchy), so the list keeps "a single". At 3 the others hold too
  (robots 0.173, skeletons 0.140, aliens 0.077). Weak spots: copies that overlap merge into one creature, now and
  then one is left half drawn (black in its mask), and at 6 each is ~130 px of the 512, so detail goes.
- The crossfade: `FADE` is its share of the gap between pictures. Mid-gap frames (3 people): 1 and 0.5 show the
  last creature's edges as ghosts, 0.25 is as clean as a cut and still softens the jump. `out/fades.mp4`: 1 top
  left, 0.5 top right, 0.25 bottom left, cut bottom right. The app should take 0.25 as a value to play, not fixed.
- Open: img2img from the Kinect's own infrared picture (not the model's, so no loop) with a model that can start
  mid-way, SD-Turbo (another download); 384 px; the time through CoreML with a show drawing on the GPU.

## For the app (2026-12-05)

- Licence, read in full (`licence/`): SDXS is CreativeML Open RAIL++-M, distilled from DreamShaper 8 (CreativeML
  OpenRAIL-M); TAESD MIT. Both allow redistribution and changes. Conditions: hand users the licence, mark changed
  files (the ONNX conversion, fp16, baked noise), keep the notices, and include Attachment A's use restrictions as
  an enforceable term users agree to. So: a separate download (not part of the GPL app), with the licence shipped
  beside it and a dialog to agree to before downloading.
- `export.py` writes one ONNX graph, outline picture and a prompt's embeddings in, picture out (noise, timestep and
  the Euler step baked in, TAESD's decoder mapped to 0..1), plus `<creature>.embeds` (77 × 768 f32). The fp32 graph
  (2.01 GB) matches diffusers (0.0046 mean). The fp16 conversion first failed to load (a Cast typed fp16); with every
  Cast kept out it ran 50 minutes without finishing. Next try: block only the time projection's Cast, or export fp16
  straight from PyTorch.
- `../people-probe/src/bin/creatures.rs` times it through ONNX Runtime and CoreML (MLProgram, CPU and GPU), M3 Pro:
  one partition (937 of 937 nodes), 126–134 ms a picture, and the picture matches.
- CoreML compiles the model when it loads: 145–191 s. Without `COREML_CACHE_KEY` in the model's metadata (as
  `engine/src/people.rs` `with_cache_key` adds it) it compiles again every load; with it a later load takes about
  50 s. The compiled copy is 4.6 GB on disk. So the app compiles right after the download, and loads the model in
  the background when it starts, never when a clip first plays.
