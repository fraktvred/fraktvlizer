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
from diffusers import (AutoencoderTiny, ControlNetModel, StableDiffusionControlNetImg2ImgPipeline,
                       StableDiffusionControlNetPipeline)
from PIL import Image, ImageDraw, ImageFilter

SIZE = 512
FPS = 60
SECONDS = 4
SEED = 7
# The fixed list the user picked (2026-12-04); each prompt is tuned here before it goes into the app.
# Plain prompts, one creature on black: a rave scene came out different each picture and flickered.
CREATURES = {
    "penguins": "a single emperor penguin standing, front view, full body, plain black background, "
    "soft studio light, highly detailed feathers",
    "robots": "a single shiny chrome robot standing, front view, full body, plain black background, "
    "soft studio light, highly detailed metal plates",
    "skeletons": "a single human skeleton standing, front view, full body, plain black background, "
    "soft studio light, highly detailed bones",
    "aliens": "a single green alien standing, big black eyes, front view, full body, plain black background, "
    "soft studio light, highly detailed skin",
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
    pipe.img2img = StableDiffusionControlNetImg2ImgPipeline(**pipe.components)
    pipe.img2img.set_progress_bar_config(disable=True)
    return pipe


def generate(pipe, embeds, control, device, scale, start=None, strength=1.0, blend=0.0):
    """The model's picture (SIZE x SIZE x 3, 0..1) for `control`; from `start` (a picture as `generate` gives) noised
    to `strength` when there is one, else from noise alone, with `blend` of `start`'s latent mixed into that noise.
    One UNet run either way."""
    # A fixed seed for every frame: the same noise each time, so the creatures change only where the dancers do.
    generator = torch.Generator(device="cpu").manual_seed(SEED)
    common = dict(prompt_embeds=embeds, guidance_scale=0.0, generator=generator, controlnet_conditioning_scale=scale,
                  output_type="np")
    if start is None or strength >= 1.0:
        latents = None
        if start is not None and blend > 0.0:
            # still the one step from pure noise the model learnt, but the noise leans toward the last picture's
            # latent, kept at unit variance so the model sees what it expects
            noise = torch.randn((1, 4, SIZE // 8, SIZE // 8), generator=torch.Generator().manual_seed(SEED))
            pixels = pipe.image_processor.preprocess(to_image(start)).to(device, pipe.vae.dtype)
            last = pipe.vae.encode(pixels).latents.float().cpu()
            last = (last - last.mean()) / last.std()
            latents = (np.sqrt(1 - blend) * noise + np.sqrt(blend) * last).to(device, pipe.unet.dtype)
        image = pipe(image=control.convert("RGB"), width=SIZE, height=SIZE, num_inference_steps=1, latents=latents,
                     **common).images[0]
    else:
        # the trailing schedule's steps from `strength` down: of round(1 / strength) steps img2img runs the last one
        image = pipe.img2img(image=to_image(start), control_image=control.convert("RGB"), strength=strength,
                             num_inference_steps=round(1 / strength), **common).images[0]
    if device == "mps":
        torch.mps.synchronize()
    return image


def masked(image, mask):
    return image * (np.asarray(mask, dtype=np.float32)[..., None] / 255.0)


def to_image(array):
    return Image.fromarray((np.clip(array, 0, 1) * 255).astype(np.uint8))


def read_pgm(path):
    """A 16-bit PGM as people-probe writes them, centre-cropped square and scaled to SIZE, as an 'I;16' array."""
    with open(path, "rb") as f:
        data = f.read()
    words, at = [], 0
    while len(words) < 4:
        while data[at:at + 1].isspace():
            at += 1
        begin = at
        while not data[at:at + 1].isspace():
            at += 1
        words.append(data[begin:at])
    width, height = int(words[1]), int(words[2])
    pixels = np.frombuffer(data[at + 1:], dtype=">u2").reshape(height, width).astype(np.float32)
    side = min(width, height)
    left, top = (width - side) // 2, (height - side) // 2
    square = Image.fromarray(pixels[top:top + side, left:left + side])
    return np.asarray(square.resize((SIZE, SIZE), Image.NEAREST))


def recording(folder, fps):
    """The people-probe recording in `folder` (`mask_N.pgm` and `depth_N.pgm`, N the Kinect's frame at `fps`): its
    length in seconds and a function from a time to its mask and depth picture as `crowd` gives them."""
    numbers = sorted(int(name[5:-4]) for name in os.listdir(folder) if name.startswith("mask_"))
    frames = []
    for n in numbers:
        mask = read_pgm(f"{folder}/mask_{n}.pgm") > 0
        mm = read_pgm(f"{folder}/depth_{n}.pgm")
        # nearer brighter, as `crowd`'s depth: 0.5 m white down to 3.5 m dim, nothing outside the person
        near = np.clip(1.0 - (mm - 500.0) / 3000.0, 0.25, 1.0) * mask
        frames.append((n / fps, Image.fromarray((mask * 255).astype(np.uint8)),
                       Image.fromarray((near * 255).astype(np.uint8))))

    def at(t):
        latest = max((frame for frame in frames if frame[0] <= t), key=lambda frame: frame[0], default=frames[0])
        return latest[1], latest[2]

    return frames[-1][0], at


def copies(seconds, at, n):
    """A crowd of `n` from a one-person recording: copies side by side, smaller, each `seconds / n` later in it (so
    they dance differently), the later ones a little further away."""
    if n <= 1:
        return at
    size = int(SIZE * 1.6 / n)

    def crowd_at(t):
        mask, depth = Image.new("L", (SIZE, SIZE)), Image.new("L", (SIZE, SIZE))
        for i in range(n):
            m, d = at((t + i * seconds / n) % seconds)
            m, d = m.resize((size, size), Image.NEAREST), d.resize((size, size), Image.NEAREST)
            d = d.point(lambda v, far=1.0 - 0.15 * i: int(v * far))
            x = round(i * (SIZE - size) / (n - 1))
            mask.paste(m, (x, SIZE - size), m)
            depth.paste(d, (x, SIZE - size), m)
        return mask, depth

    return crowd_at


def play(pipe, embeds, at, seconds, kind, device, scale, method, path):
    """Plays `at` (time to mask and depth) for `seconds` at FPS into the video `path`: the model runs on the silhouette
    of the moment it starts, its picture lands a model's time later, and the screen crossfades from the last picture
    to it, always through the live mask. `method` "fresh" starts each picture from noise; "feedback<s>" from the last
    picture noised to strength s, so the creatures carry over. Returns the pictures a second and the flicker."""
    strength = float(method[len("feedback"):]) if method.startswith("feedback") else 1.0
    # "blend<a>" leans each picture's noise toward the last picture, "anchor<a>" toward the first one alone: a loop
    # of the model's own pictures drifted (feedback to grey mush, blend to black, 2026-12-04), a fixed one cannot
    anchored = method.startswith("anchor")
    blend = float(method[len("anchor" if anchored else "blend"):]) if method.startswith(("blend", "anchor")) else 0.0
    carries = strength < 1.0 or blend > 0.0
    m, d = at(0.0)
    first = generate(pipe, embeds, INPUTS[kind](m, d), device, scale)
    # timed over three runs after a warm-up one: a single run caught MPS compiling now and then
    generate(pipe, embeds, INPUTS[kind](m, d), device, scale, first if carries else None, strength, blend)
    t0 = time.perf_counter()
    for _ in range(3):
        generate(pipe, embeds, INPUTS[kind](m, d), device, scale, first if carries else None, strength, blend)
    every = max(1, round((time.perf_counter() - t0) / 3 * FPS))
    frames = round(seconds * FPS)
    pictures, flicker, last = {}, [], first
    for f in range(0, frames + every, every):
        m, d = at(f / FPS)
        start = (first if anchored else last) if carries else None
        last = generate(pipe, embeds, INPUTS[kind](m, d), device, scale, start, strength, blend)
        pictures[f] = last
        if f - every in pictures:
            both = (np.asarray(m) > 0) & (np.asarray(at((f - every) / FPS)[0]) > 0)
            flicker.append(float(np.abs(pictures[f] - pictures[f - every])[both].mean()))
    video = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
                              "-s", f"{SIZE}x{SIZE}", "-r", str(FPS), "-i", "-", "-pix_fmt", "yuv420p", path],
                             stdin=subprocess.PIPE)
    for f in range(frames):
        # The picture started at `landed - every` is shown from `landed` on, so it is a model's time late.
        landed = (f // every) * every
        newer = pictures[max(0, landed - every)]
        older = pictures[max(0, landed - 2 * every)]
        # FADE: the crossfade's share of the gap; shorter shows two creatures blended for less of it
        mix = min(1.0, (f - landed) / max(1e-6, every * float(os.environ.get("FADE", "1"))))
        shown = older * (1 - mix) + newer * mix
        m, _ = at(f / FPS)
        video.stdin.write((np.clip(masked(shown, m), 0, 1) * 255).astype(np.uint8).tobytes())
    video.stdin.close()
    video.wait()
    return FPS / every, float(np.mean(flicker))


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "out"
    # a people-probe recording (`--live <s> narrow 2` writes one) instead of the made-up crowd
    folder = sys.argv[2] if len(sys.argv) > 2 else None
    scale = float(os.environ.get("CONTROL_SCALE", "1.0"))
    kind = os.environ.get("VIDEO_INPUT", "outline")
    methods = os.environ.get("METHODS", "fresh").split(",")
    creatures = {k: v for k, v in CREATURES.items() if k in os.environ.get("ONLY", ",".join(CREATURES)).split(",")}
    # a prompt to try in place of the list's, for the one creature in ONLY
    if os.environ.get("PROMPT"):
        creatures = {name: os.environ["PROMPT"] for name in creatures}
    os.makedirs(out, exist_ok=True)
    device = "mps" if torch.backends.mps.is_available() else "cpu"
    pipe = load(device)
    print(f"device {device}, control scale {scale}, input {kind}")

    if folder:
        # people-probe saves every 2nd frame of the Kinect's 30 fps, which its loop reached at about 19
        seconds, at = recording(folder, float(os.environ.get("RECORDED_FPS", "19.2")))
        people = int(os.environ.get("PEOPLE", "1"))
        at = copies(seconds, at, people)
        for name, prompt in creatures.items():
            embeds, _ = pipe.encode_prompt(prompt, device, 1, False)
            for method in methods:
                rate, flicker = play(pipe, embeds, at, seconds, kind, device, scale, method,
                                     f"{out}/kinect_{name}_{kind}_{method}_{people}.mp4")
                print(f"{name:10} {method:12} {rate:.1f} pictures a second, flicker {flicker:.3f}")
        return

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

    start = time.perf_counter()
    for name, prompt in creatures.items():
        embeds, _ = pipe.encode_prompt(prompt, device, 1, False)
        for method in methods:
            rate, flicker = play(pipe, embeds, crowd, SECONDS, kind, device, scale, method,
                                 f"{out}/{name}_{kind}_{method}.mp4")
            print(f"{name:10} {method:12} {rate:.1f} pictures a second, flicker {flicker:.3f} (mean change inside the "
                  "dancers between pictures, 0..1)")
    print(f"videos took {time.perf_counter() - start:.0f} s")


if __name__ == "__main__":
    main()
