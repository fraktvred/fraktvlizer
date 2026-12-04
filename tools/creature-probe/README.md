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
  a ghostly double image. This, not the speed, is the open problem.
- Open: steadiness (the last picture fed back as img2img at low strength, StreamDiffusion style; smaller ControlNet
  scale; a crossfade only where the mask moved), 256 or 384 px for speed, the time through CoreML and with a show
  drawing on the same GPU, real Kinect silhouettes (infrared people mask, crowds), and the model's licence text
  (openrail++ per the model cards; read the full text before shipping).
