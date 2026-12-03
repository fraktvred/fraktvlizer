# Fraktvlizer

A desktop VJ application for playing live visuals at raves: quick to play like a clip launcher, with a node-based patch editor for building your own effects and a full output-mapping stage for projectors and LED walls. Written in Rust on wgpu and egui.

**Status:** 1.0. Everything below is built, tried and tested: played on projectors and second displays, with MIDI controllers, cameras and DMX lights. It runs on macOS, Windows and Linux.

## What it does

- **Perform:** a deck of layers and columns of clips. 85 built-in generators (tunnels, fractals, simulations, particles, fluid), 92 effects, your own shaders, text, countdowns, images and image folders, video (HAP read natively, everything else through ffmpeg) and live camera input; effect chains per clip, layer, group and composition, 11 blend modes, transitions, an A/B crossfader, layer groups, multiple decks and optional HDR.
- **Jam and Autopilot:** Jam offers eight variations of the current look and learns your taste from what you pick; Autopilot plays Jam or the deck by itself, changing on the music's phrases.
- **3D:** shared 3D sources any clip can play: common shapes, imported `.glb`, `.gltf` and `.obj` models (with their animations), 3D text, extruded SVG and generative forms. Stack presets on a source to animate, deform, clone, surface and light it, add post-processing (glow, lens, graphic and motion looks), or let 3D Jam offer eight variations to pick from. FBX and skinned models are not supported yet.
- **Patch:** a node graph that compiles to shaders, with live recompile, your own WGSL shader nodes, colour ramps, memory nodes (feedback, trails), image, video and 3D object nodes, A/B snapshots, per-node previews and ready-made templates. Generator clips open as a patch to take apart.
- **Output:** one or more screens with slices (quad, triangle, ellipse, polygon), perspective and mesh warp, edge blend, masks, per-slice colour, test pattern and editing directly on the projector. Screens can also be sent to other programs over NDI®, Syphon (macOS) or Spout (Windows).
- **Lights:** DMX fixtures pixel-mapped from the picture and sent over Art-Net, sACN or an Enttec USB interface, with a fixture library and Open Fixture Library import, and a lights desk: groups, colour / position / beam presets, chases, moves and pads to play live, with ready layouts for Launchpad and APC controllers.
- **Control:** tap and automatic tempo, audio bands, kick and hats detection, a spectrum, LFOs and envelopes that drive any parameter; MIDI, OSC, DMX-in and keyboard mappings with Learn and a Map mode, and values sent back to the controller.
- **Phone remote:** a web page on the local network, paired by QR code, to play Jam, tweak the picked clip and tap the tempo from a phone. No app to install.
- **Capture:** record takes, the next or the last 15 / 30 / 60 seconds, and stills, framed for common social formats.
- **Agent:** a chat pane that lets Claude edit the show, through the Claude Code program on your machine (no API key).

## Download

Builds for macOS (Apple Silicon), Windows x64 and Linux x64 are attached to each [release](https://github.com/fraktvred/fraktvlizer/releases). Each archive holds the program and a copy of [ffmpeg](https://ffmpeg.org) beside it (for video clips and the camera; see `FFMPEG.txt` in the archive). Keep the two in the same folder.

On macOS the builds are not signed, so clear the download quarantine of the folder before the first start:

```sh
xattr -dr com.apple.quarantine .
```

## Requirements

- A GPU with Metal, Vulkan or DirectX 12.
- [ffmpeg](https://ffmpeg.org), for video clips and the camera: bundled with the release builds; when building from source, on the `PATH`.
- [Claude Code](https://claude.com/claude-code) signed in, for the Agent pane (optional).
- Microphone access for audio-reactive modulation; macOS asks on first start.

## Run

```sh
fraktvlizer [show.json] [output.json] [mappings.json]
```

The three files are the show, the output setup (screens and mapping, reusable across shows) and the controller mappings (reusable across shows). Each defaults to that name in the working directory. Without a show file a welcome show opens and saves to that path; without an output setup there is one windowed screen showing the whole composition. Press `?` in the app for the keyboard overview.

## Build from source

Needs Rust stable (edition 2024).

```sh
cargo run --release -p fraktvlizer
```

On Linux, install the ALSA and windowing libraries first:

```sh
sudo apt-get install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
```

Tests: `cargo test`. Most of them draw on a real GPU.

## Releases

Pushing a tag that starts with `v` builds all three platforms and publishes a GitHub Release (`.github/workflows/build.yml`):

```sh
git tag v1.0.1 && git push origin v1.0.1
```

A manual run from the Actions tab builds without releasing; the archives are in the run's artifacts.

## Licence

GPL-3.0-or-later (`LICENSE`). The release builds bundle ffmpeg, a static GPL v3 build; `FFMPEG.txt` in each archive says where it and its source come from. The bundled fonts (Inter, Geist Mono, Russo One, and for text Anton, Archivo Black, Audiowide, Bebas Neue, Monoton, Orbitron, Playfair Display, Press Start 2P, Syne, Unbounded and UnifrakturCook) are under the SIL Open Font License; their licence files are in `crates/ui/fonts/`. The bundled 3D objects are CC0 or CC BY 4.0, each credited in `crates/engine/models/CREDITS.md` and in Settings › About. Sending over NDI® loads the NDI runtime you install yourself (https://ndi.video), which is proprietary; nothing of NDI ships with the app, and `NOTICE` holds the GPLv3 section 7 permission to load it. NDI® is a registered trademark of Vizrt NDI AB.
