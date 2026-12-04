# A prototype, not part of the app: can a one-step image model turn the people mask's silhouettes into creatures
# (penguins, robots, ...) fast and steadily enough to play? SDXS-512-DreamShaper with its sketch ControlNet
# (IDKiro, openrail++), in PyTorch on the Mac's GPU (MPS): the app would run it through ONNX Runtime and CoreML,
# so the times here are a first measure, not the app's.
#   HF_HOME=$PWD/models uv run --python 3.12 --with torch --with diffusers --with transformers --with accelerate \
#     --with pillow python probe.py out/
# (README.md has what it found.)
# Writes, per creature: <creature>_sheet.png (silhouette input, the model's picture, that picture through the mask)
# for each input kind, and <creature>.mp4, four seconds of a dancing crowd at 60 fps with the model running as fast
# as it measured here, its newest picture drawn through the live mask and crossfaded into the next.
import math
import os
import subprocess
import sys
import time

import numpy as np
import torch
from diffusers import AutoencoderTiny, ControlNetModel, StableDiffusionControlNetPipeline
from PIL import Image, ImageDraw, ImageFilter

SIZE = 512
FPS = 60
SECONDS = 4
SEED = 7
# The fixed list the user picked (2026-12-04); each prompt is tuned here before it goes into the app.
CREATURES = {
    "penguins": "a crowd of cute penguins dancing at a rave, black and white feathers, orange beaks, "
    "neon club lights, highly detailed",
    "robots": "a crowd of shiny chrome robots dancing at a rave, metal plates, glowing eyes, "
    "neon club lights, highly detailed",
    "skeletons": "a crowd of glowing skeletons dancing at a rave, bones, neon club lights, highly detailed",
    "aliens": "a crowd of green aliens dancing at a rave, big black eyes, neon club lights, highly detailed",
}


def dancer(draw, x, y, scale, t, phase, fill):
    """A stick dancer with thick limbs: x, y its feet, scale its height in pixels, t seconds."""
    s = scale
    bob = math.sin(t * 2 * math.pi * 2 + phase) * 0.03 * s
    hip = (x, y - 0.48 * s + bob)
    neck = (x + math.sin(t * 3 + phase) * 0.05 * s, y - 0.82 * s + bob)
    head = (neck[0], neck[1] - 0.1 * s)
    width = max(2, int(0.09 * s))

    def limb(start, angle, length):
        end = (start[0] + math.sin(angle) * length, start[1] + math.cos(angle) * length)
        draw.line([start, end], fill=fill, width=width)
        draw.ellipse([end[0] - width / 2, end[1] - width / 2, end[0] + width / 2, end[1] + width / 2], fill=fill)
        return end

    draw.line([hip, neck], fill=fill, width=int(width * 1.8))
    swing = math.sin(t * 2 * math.pi * 2 + phase)
    for side in (-1, 1):
        knee = limb(hip, side * (0.25 + 0.2 * swing * side), 0.25 * s)
        limb(knee, side * 0.1, 0.24 * s)
        arm = side * (1.2 + 1.3 * max(0, math.sin(t * 2 * math.pi + phase + side)))
        elbow = limb(neck, math.pi - arm if arm > 0 else -math.pi - arm, 0.2 * s)
        limb(elbow, math.pi - arm * 1.3 if arm > 0 else -math.pi - arm * 1.3, 0.18 * s)
    r = 0.09 * s
    draw.ellipse([head[0] - r, head[1] - r, head[0] + r, head[1] + r], fill=fill)


def crowd(t):
    """The mask (0/255) and a depth-like picture (nearer brighter) of seven dancers at time t."""
    mask = Image.new("L", (SIZE, SIZE), 0)
    depth = Image.new("L", (SIZE, SIZE), 0)
    people = [(0.15, 0.62, 0.30, 0.0), (0.85, 0.6, 0.28, 1.3), (0.38, 0.68, 0.40, 2.1), (0.62, 0.66, 0.38, 0.7),
              (0.27, 0.95, 0.62, 3.0), (0.74, 0.98, 0.66, 4.2), (0.5, 0.58, 0.22, 5.1)]
    # Far first, so the near ones cover them in the depth picture as they would in the Kinect's.
    for x, y, scale, phase in sorted(people, key=lambda p: p[2]):
        shade = int(80 + 175 * (scale - 0.2) / 0.5)
        dancer(ImageDraw.Draw(mask), x * SIZE, y * SIZE, scale * SIZE, t, phase, 255)
        dancer(ImageDraw.Draw(depth), x * SIZE, y * SIZE, scale * SIZE, t, phase, shade)
    return mask, depth


def outline(mask):
    return Image.fromarray(np.array(mask.filter(ImageFilter.MaxFilter(5))) - np.array(mask))


# The ControlNet was trained on sketches; which picture of a silhouette holds it best is what this probe finds out.
INPUTS = {
    "outline": lambda mask, depth: outline(mask),
    "filled": lambda mask, depth: mask,
    "depth": lambda mask, depth: depth,
}


def load(device):
    dtype = torch.float16
    controlnet = ControlNetModel.from_pretrained("IDKiro/sdxs-512-dreamshaper-sketch", torch_dtype=dtype)
    pipe = StableDiffusionControlNetPipeline.from_pretrained(
        "IDKiro/sdxs-512-dreamshaper", controlnet=controlnet, torch_dtype=dtype, safety_checker=None,
        requires_safety_checker=False)
    pipe.vae = AutoencoderTiny.from_pretrained("IDKiro/sdxs-512-dreamshaper", subfolder="vae", torch_dtype=dtype)
    pipe.to(device)
    pipe.set_progress_bar_config(disable=True)
    return pipe


def generate(pipe, embeds, control, device, scale):
    # A fixed seed for every frame: the same noise each time, so the creatures change only where the dancers do.
    generator = torch.Generator(device="cpu").manual_seed(SEED)
    image = pipe(prompt_embeds=embeds, image=control.convert("RGB"), width=SIZE, height=SIZE, guidance_scale=0.0,
                 num_inference_steps=1, generator=generator, controlnet_conditioning_scale=scale,
                 output_type="np").images[0]
    if device == "mps":
        torch.mps.synchronize()
    return image  # SIZE x SIZE x 3, 0..1


def masked(image, mask):
    return image * (np.asarray(mask, dtype=np.float32)[..., None] / 255.0)


def to_image(array):
    return Image.fromarray((np.clip(array, 0, 1) * 255).astype(np.uint8))


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "out"
    scale = float(os.environ.get("CONTROL_SCALE", "1.0"))
    os.makedirs(out, exist_ok=True)
    device = "mps" if torch.backends.mps.is_available() else "cpu"
    pipe = load(device)
    print(f"device {device}, control scale {scale}")

    mask, depth = crowd(1.0)
    report = []
    for name, prompt in CREATURES.items():
        embeds, _ = pipe.encode_prompt(prompt, device, 1, False)
        rows = []
        for kind, make in INPUTS.items():
            control = make(mask, depth)
            generate(pipe, embeds, control, device, scale)  # warm-up: MPS compiles its kernels on the first run
            start = time.perf_counter()
            image = generate(pipe, embeds, control, device, scale)
            ms = (time.perf_counter() - start) * 1000
            report.append(f"{name:10} {kind:8} {ms:6.0f} ms")
            rows.append(np.concatenate([np.asarray(control.convert("RGB"), dtype=np.float32) / 255, image,
                                        masked(image, mask)], axis=1))
        to_image(np.concatenate(rows, axis=0)).save(f"{out}/{name}_sheet.png")
    print("\n".join(report))

    # The playback: the model runs on the silhouette of the moment it starts, its picture lands `every` frames
    # later, and the screen crossfades from the last picture to it over the next `every` frames, always through
    # the live mask.
    kind = os.environ.get("VIDEO_INPUT", "outline")
    start = time.perf_counter()
    for name, prompt in CREATURES.items():
        embeds, _ = pipe.encode_prompt(prompt, device, 1, False)
        generate(pipe, embeds, INPUTS[kind](mask, depth), device, scale)
        t0 = time.perf_counter()
        generate(pipe, embeds, INPUTS[kind](mask, depth), device, scale)
        every = max(1, round((time.perf_counter() - t0) * FPS))
        frames = FPS * SECONDS
        pictures, flicker = {}, []
        for f in range(0, frames + every, every):
            m, d = crowd(f / FPS)
            pictures[f] = generate(pipe, embeds, INPUTS[kind](m, d), device, scale)
            if f - every in pictures:
                both = (np.asarray(m) > 0) & (np.asarray(crowd((f - every) / FPS)[0]) > 0)
                flicker.append(float(np.abs(pictures[f] - pictures[f - every])[both].mean()))
        video = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
                                  "-s", f"{SIZE}x{SIZE}", "-r", str(FPS), "-i", "-", "-pix_fmt", "yuv420p",
                                  f"{out}/{name}_{kind}.mp4"], stdin=subprocess.PIPE)
        for f in range(frames):
            # The picture started at `landed - every` is shown from `landed` on, so it is a model's time late.
            landed = (f // every) * every
            newer = pictures[max(0, landed - every)]
            older = pictures[max(0, landed - 2 * every)]
            mix = (f - landed) / every
            shown = older * (1 - mix) + newer * mix
            m, _ = crowd(f / FPS)
            video.stdin.write((np.clip(masked(shown, m), 0, 1) * 255).astype(np.uint8).tobytes())
        video.stdin.close()
        video.wait()
        print(f"{name:10} video: a picture every {every} frames ({FPS / every:.1f} a second), "
              f"flicker {np.mean(flicker):.3f} (mean change inside the dancers between pictures, 0..1)")
    print(f"videos took {time.perf_counter() - start:.0f} s")


if __name__ == "__main__":
    main()
