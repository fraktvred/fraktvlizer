<div align="center">

<h1><img src=".github/readme/logo.png" width="112" alt="Fraktvlizer icon"><br>Fraktvlizer</h1>

**Live visuals for raves. Fast to play, deep to build, ready for any venue.**

Clips and generators on a grid, a node patch for your own looks, and the screens and the DMX lights, all from one laptop.

[![Release](https://img.shields.io/github/v/release/fraktvred/fraktvlizer?style=flat-square&color=470ff4)](https://github.com/fraktvred/fraktvlizer/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/fraktvred/fraktvlizer/total?style=flat-square&color=8a6cff)](https://github.com/fraktvred/fraktvlizer/releases)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/macOS%20%7C%20Windows%20%7C%20Linux-555?style=flat-square)](#-download)
[![Rust](https://img.shields.io/badge/rust-wgpu%20%2B%20egui-orange?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Stars](https://img.shields.io/github/stars/fraktvred/fraktvlizer?style=flat-square&color=ff9e66)](https://github.com/fraktvred/fraktvlizer/stargazers)

[**Download**](https://github.com/fraktvred/fraktvlizer/releases/latest) · [Features](#-features) · [Build](#-build-from-source) · [Contributing](CONTRIBUTING.md)

<img src=".github/readme/looks.webp" width="100%" alt="Four generators playing: Swarm, Net, Laser room, Truchet">

</div>

## ✨ Features

<table>
<tr>
<td width="50%">🎛️ <b>Perform</b><br>90 generators, 94 effects, video (native HAP), images, cameras, text, 11 blend modes, A/B crossfader, HDR</td>
<td width="50%">🎲 <b>Jam & Autopilot</b><br>Eight variations of your look to pick from; it learns your taste and plays on the music's phrases</td>
</tr>
<tr>
<td>🧊 <b>3D</b><br>Shapes, <code>.glb</code> / <code>.gltf</code> / <code>.obj</code> models, 3D text and SVG, with stackable presets and post</td>
<td>🧩 <b>Patch</b><br>Node graph compiled to shaders, live recompile, your own WGSL, feedback and memory nodes</td>
</tr>
<tr>
<td>📽️ <b>Output</b><br>Slices, perspective and mesh warp, edge blend, masks; NDI®, Syphon and Spout out</td>
<td>💡 <b>Lights</b><br>Pixel-mapped DMX over Art-Net, sACN or Enttec USB, plus a full lights desk</td>
</tr>
<tr>
<td>🎚️ <b>Control</b><br>Tap and auto tempo, audio bands, LFOs, envelopes; MIDI, OSC, DMX-in and keys with Learn</td>
<td>📱 <b>Phone remote</b><br>Pair by QR code and play Jam from your phone. No app to install</td>
</tr>
<tr>
<td>🎬 <b>Capture</b><br>Record takes or the last 60 s, framed for social formats; sharp stills at up to 2×</td>
<td>🤖 <b>Agent</b><br>Let Claude edit the show through Claude Code on your machine (no API key)</td>
</tr>
<tr>
<td>🔌 <b>FFGL plugins</b><br>Your Resolume FreeFrame GL effects and sources, each in its own process so a crash never stops the show</td>
<td>🕺 <b>Azure Kinect</b><br>Depth, infrared, depth masks, a live 3D depth camera and a people finder; generators that grow out of the dancers</td>
</tr>
</table>

## 🖼️ Tour

<table>
<tr>
<td width="50%" align="center"><a href=".github/readme/perform.jpg"><img src=".github/readme/perform.jpg" alt="Perform: a deck of layers and columns of clips"></a><br><sub>Perform</sub></td>
<td width="50%" align="center"><a href="https://github.com/user-attachments/assets/dd9d78f5-eeea-4ad0-866c-9d1642fb8094"><img src=".github/readme/jam.webp" alt="Jam offering eight variations of the look"></a><br><sub>Jam</sub></td>
</tr>
<tr>
<td width="50%" align="center"><a href=".github/readme/patch.jpg"><img src=".github/readme/patch.jpg" alt="The node patch editor"></a><br><sub>Patch</sub></td>
<td width="50%" align="center"><a href="https://github.com/user-attachments/assets/a9a5bac6-8e10-4923-815c-820e68e8a51a"><img src=".github/readme/3d.webp" alt="The 3D tab: an extruded logo with presets"></a><br><sub>3D</sub></td>
</tr>
<tr>
<td width="50%" align="center"><a href=".github/readme/lights.jpg"><img src=".github/readme/lights.jpg" alt="The lights desk"></a><br><sub>Lights</sub></td>
<td width="50%" align="center"><a href=".github/readme/phone.jpg"><img src=".github/readme/phone.jpg" alt="The phone remote: Jam and the picked clip"></a><br><sub>Phone remote</sub></td>
</tr>
</table>

## 📦 Download

Grab the build for **macOS (Apple Silicon)**, **Windows x64** or **Linux x64** from the [latest release](https://github.com/fraktvred/fraktvlizer/releases/latest). ffmpeg ships in the archive; keep it beside the program.

**macOS:** open the `.dmg` and drag Fraktvlizer to Applications. The app isn't notarised by Apple, so the first open says Apple could not verify it: click Done, then **System Settings › Privacy & Security › Open Anyway**. Only once. Or install it in one line, with no question at all:

```sh
curl -fsSL https://raw.githubusercontent.com/fraktvred/fraktvlizer/main/packaging/macos/install.sh | sh
```

Run the same line again to update.

**Needs:** a GPU with Metal, Vulkan or DirectX 12. Optional: a microphone for audio-reactive looks, an Azure Kinect on a USB 3 port for depth (no Microsoft software needed; Linux needs the udev rule in [`crates/kinect/README.md`](crates/kinect/README.md)), [Claude Code](https://claude.com/claude-code) for the Agent.

## 🚀 Quick start

```sh
fraktvlizer [show.json] [output.json] [mappings.json]
```

Show, output setup (per venue) and controller mappings (per controller). Without a show, a welcome show opens. Press <kbd>?</kbd> in the app for every shortcut. **File › Package show…** bundles a show and its media into one folder to take to another machine.

## 🛠️ Build from source

```sh
cargo run --release -p fraktvlizer   # Rust stable, edition 2024; ffmpeg on the PATH for video
cargo test                           # most tests draw on a real GPU
```

<details>
<summary>Linux packages</summary>

```sh
sudo apt-get install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
```
</details>

Built with AI agents, steered and tried by hand. See [CONTRIBUTING.md](CONTRIBUTING.md) before sending a change.

## ❓ FAQ

<details>
<summary><b>Is it free?</b></summary>

Yes. Fraktvlizer is open source under the GPL-3.0-or-later, with no paid tier, no watermark and no account.
</details>

<details>
<summary><b>What GPU do I need?</b></summary>

Any GPU with Metal, Vulkan or DirectX 12. Some generators are heavy; Settings › Benchmark measures every generator and effect on your machine, and Jam and Autopilot then leave out the ones that would drop frames.
</details>

<details>
<summary><b>Which video formats can I play?</b></summary>

Anything ffmpeg plays. HAP (including HAP Q Alpha and HAP R) is read natively and decoded on the GPU, so it's the format of choice for many clips at once.
</details>

<details>
<summary><b>How does Jam work?</b></summary>

Jam sits beside Classic at the right of Perform's deck strip. It shows eight tiles, each the look you're jamming on with one thing changed: its **source**, its **effects**, its **shape** or its **motion**, two tiles for each vibe (Drop, Build, Chill, Breakdown). Click a tile and it comes in through the layer's transition, and the next eight are built from it.

**What you jam on.** When you switch from Classic to Jam:
1. the clip you picked in Classic, if it's a generator clip;
2. if Jam can't vary the picked clip (a video, an effect clip), that clip keeps playing and Jam takes the nearest layer below it that plays a generator;
3. otherwise the generator clip the selected layer plays;
4. otherwise the deck's newest Jam clip;
5. otherwise a new Jam clip.

**On an empty layer** the tiles start from the last look you jammed on that layer, else your newest favourite, else the source armed in the browser.

**Your deck stays safe.** A pick never overwrites a clip you prepared: it lands in the layer's first empty slot as a clip named "Jam", and later picks replace that one. Press **Keep** to freeze it; the next pick starts "Jam 2".

**Steering it.** Reroll for eight new tiles, Back (⌘Z) for the last eight, right-click a tile to hold it, vote a tile up or down (down swaps it for a new one), turn up Heat for bolder changes, lock what must stay, or press a vibe to get all eight in that vibe.

**How it learns your taste.** Everything you do in Jam is remembered: what you picked, what you passed over and rerolled, your votes, your favourites and how long a pick kept playing. After about 20 choices it starts to steer: of two possible tiles for each place, it leans towards the one you're likelier to pick, while still showing some surprises. Settings › Jam lists what it has learnt in words and lets you unlearn any of it. All of it stays on your computer.
</details>

<details>
<summary><b>I built a 3D scene. How do I get it on screen?</b></summary>

A 3D source lives in the show, not on a layer, so it plays once a clip plays it. Either:
- in **Perform**, open the **3D** folder in the browser and drag the source onto a slot, then fire that clip like any other; or
- in the **3D** tab, use **Add to layer** (in the source's menu or the View strip) to put it on a layer straight away.

A model file dropped onto a slot is imported and plays there in one go. Several clips can play the same source: edit it in the 3D tab and every clip follows. **In composition** in the 3D tab shows it as the output does, and a 3D clip's inspector has **Edit in 3D** to jump back.
</details>

<details>
<summary><b>Does my MIDI controller work?</b></summary>

Any MIDI or OSC controller works: press Learn, move a knob, done. Values are sent back so motorised faders and LEDs follow. The lights desk has ready layouts for Launchpad and APC, and a lighting desk can drive it over DMX.
</details>

<details>
<summary><b>Can I send the picture to Resolume, OBS or TouchDesigner?</b></summary>

Yes: every screen can go out over NDI®, Syphon (macOS) or Spout (Windows). Taking those in as a source is not built yet.
</details>

<details>
<summary><b>Can I use my Resolume (FFGL) plugins?</b></summary>

Yes, on macOS, Windows and Linux. Fraktvlizer looks in the standard FreeFrame and Resolume folders, and you can add more in Settings › Plugins. Plugins show up in the browser as effects and sources. Each one runs in its own process: if it crashes or can't keep up, only that plugin stops. A plugin built for another system (Intel-only on Apple silicon, say) is listed with the reason it won't load.
</details>

<details>
<summary><b>Can I play three.js scenes?</b></summary>

On macOS, yes: drop a `.three.js` file (the kind ISF Browser uses) onto a slot. Its controls become values you can modulate and map. Ordinary three.js web pages, add-on imports and scenes that load textures or models don't play.
</details>

<details>
<summary><b>Does it sync to the DJ?</b></summary>

It listens: auto tempo, kick and hats detection and audio bands come from any audio input, and Autopilot changes looks on the music's phrases. Tap tempo is always there. Ableton Link is not supported yet.
</details>

<details>
<summary><b>Does the phone remote need an app or internet?</b></summary>

Neither. Scan the QR code in the app and the remote opens in your phone's browser over the local network.
</details>

<details>
<summary><b>Do I need an API key for the Agent?</b></summary>

No. The Agent goes through the Claude Code program signed in on your machine. It's optional; everything else works without it.
</details>

<details>
<summary><b>macOS won't open the app. What now?</b></summary>

The app isn't notarised by Apple. After the first try, open **System Settings › Privacy & Security** and click **Open Anyway**; macOS remembers it. The [one-line install](#-download) skips the question. With an older build (1.0.0, a `.tar.gz`), run `xattr -dr com.apple.quarantine .` in the unpacked folder instead.
</details>

<details>
<summary><b>It crashed. Where's the log?</b></summary>

`crash.log` in the settings folder: `~/Library/Application Support/fraktvlizer` (macOS), `%APPDATA%\fraktvlizer` (Windows), `~/.config/fraktvlizer` (Linux). Attach it to a [bug report](https://github.com/fraktvred/fraktvlizer/issues/new/choose).
</details>

## 📄 Licence

[GPL-3.0-or-later](LICENSE).

<details>
<summary>Third-party notices</summary>

The release builds bundle ffmpeg, a static GPL v3 build; `FFMPEG.txt` in each archive says where it and its source come from. The bundled fonts (Inter, Geist Mono, Russo One, and for text Anton, Archivo Black, Audiowide, Bebas Neue, Monoton, Orbitron, Playfair Display, Press Start 2P, Syne, Unbounded and UnifrakturCook) are under the SIL Open Font License; their licence files are in `crates/ui/fonts/`. The bundled 3D objects are CC0 or CC BY 4.0, each credited in `crates/engine/models/CREDITS.md` and in Settings › About. Sending over NDI® loads the NDI runtime you install yourself (https://ndi.video), which is proprietary; nothing of NDI ships with the app, and `NOTICE` holds the GPLv3 section 7 permission to load it. NDI® is a registered trademark of Vizrt NDI AB.
</details>

<div align="center"><sub>Made for our own nights by <a href="https://fraktvred.com">Fraktvred</a>.</sub></div>
