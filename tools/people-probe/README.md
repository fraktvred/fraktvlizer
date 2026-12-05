# people-probe

A prototype, not part of the app: does RF-DETR-Seg Nano (Roboflow, Apache-2.0) find people well enough, and fast
enough, to give Depth dust a people mask in place of its Near / Far band? Above all: does it find them in the
Kinect's infrared, which sees in the dark, though the model learnt on colour photos?

It is a workspace of its own, so the app's builds and tests never fetch ONNX Runtime (`ort` downloads it on the
first build).

## Get the model

```sh
cd tools/people-probe
uv run --python 3.12 --with "rfdetr[onnx]" python export.py   # writes rfdetr-seg-nano.onnx (132 MB, not in git)
```

## Run it

```sh
cargo run --release -- rfdetr-seg-nano.onnx out/ --live 20       # the Kinect's infrared for 20 s
cargo run --release -- rfdetr-seg-nano.onnx out/ out/ir_45.pgm   # again from saved frames (depth_45.pgm beside it)
cargo run --release -- rfdetr-seg-nano.onnx out/ photo.jpg       # colour pictures
```

Each picture comes out as `<name>_people.png`: left the picture with each person the model found tinted, right
(with depth) the mask snapped to the depth, white. Live, every 15th frame is saved with its infrared and depth as
PGMs, and it prints the model's time a frame. The frames show a room: keep them out of git.

On a Mac the first run compiles the model for CoreML (about 30 to 50 s, cached in `rfdetr-seg-nano.coreml-cache`).

## Found so far (2026-12-04, M3 Pro)

- CoreML's ML Program format on CPU and GPU: 30 ms a frame (CPU alone 120 ms; the older CoreML format split the graph
  into 108 parts and took 170 ms; the Neural Engine 62 ms). Live with the CPU depth decode: 24 fps.
- Colour photos: people found and cleanly separated (COCO pictures, scores 0.95 / 0.94).
- The same photos darkened to a quarter and grey: still found (0.95; 0.87 and 0.74), so it does not lean on colour.
- Infrared, an empty room in the dark (Wide): nobody found, no false person (a chair under a blanket).
- Infrared, Narrow (`--live 4 narrow`), one person sitting close in a dark room: found at 0.96 every frame, the mask
  following head, shoulders and a raised hand; snapped to the depth a clean silhouette, but an arm nearer the camera
  than `BODY_DEPTH_MM` (400 mm) from the body's middle was cut off. 33 ms a frame, 20 fps live (the CPU decode of
  Narrow is the rest).
- Open: several people, far away, standing, at the edges of Wide's fisheye; strobes and haze; the 30 ms with the
  app drawing a show on the same GPU (measured on an idle one); how to scale the infrared's brightness (now the
  square root against the frame's 99th percentile, which a near desk takes over, so the far room comes out dark);
  the depth snap's reach.
