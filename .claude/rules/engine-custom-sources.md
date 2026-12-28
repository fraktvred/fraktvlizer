---
paths:
  - "crates/engine/src/stills.rs"
  - "crates/engine/src/mips.rs"
  - "crates/engine/src/text.rs"
  - "crates/engine/src/text/**"
  - "crates/engine/src/media.rs"
  - "crates/ui/src/clips.rs"
  - "crates/ui/src/logos.rs"
  - "crates/ui/src/text_clip.rs"
  - "crates/ui/src/media.rs"
---
### Custom sources (Image, Countdown, Shader)
- **Image clips are `Clip::video` clips.** An image file or a folder of images rides in the same path field, so dropping, the Media manager, relink and the missing mark need nothing of their own. `engine::is_still` tells them apart *by the path alone* (image extension, or no extension = folder), never the disk: the UI asks for every slot each frame. Params are `IMAGE_PARAMS` (Size 0.5 = fits, X, Y, Turn, Every). Decoded with the `image` crate on a thread (no ffmpeg), its mip levels made there too (`engine::mips`, 2026-11-24: a 4096 photo drawn small shimmered); a folder is re-listed every 2 s on the render thread so photos dropped in during the night join; the next picture is decoded ahead. Collect into show folder leaves folders where they are.
- **Countdown is a Text clip.** Lines may say `{time}`, `{left}` (until `Text::until`, local "HH:MM"; a passed time reads 0:00 for 12 h) and `{bpm}`, filled by `Text::shown` from `Signals::clock` / `Signals::bpm`. `local_clock()` (start.rs) uses `localtime_r` on unix and `GetLocalTime` on Windows; no tz crate.
- **A text's letters are rasterized on the CPU once, everything that moves is the shader's** (`text::raster`, `TEXT_FRAGMENT`; user, 2026-12-28, untried): Outline reads each pixel's depth in its letter from the texture's green (`text/depth.rs`, worked out only for an Outline above 0) and Line spacing re-places the texture's rows, so modulating either rasterizes nothing. Tracking still does, in 64ths. A new look of the letters goes the same way, or a kick on it rasterizes every frame on the render thread. `TEXT_PARAMS` is append only, and the Text node's `uniform` lines follow it.
- **A text's own font file** (`Text::font_file`; `text/font_file.rs`) is read on a thread and kept for the whole app: the output draws no words until it is in (a picture waits), and `Text::font` stands in while it can't be read (red in the inspector, tried again every 2 s). It is media, walked by the UI's `clip_paths`. No variable weights: a file draws as it is.
- **Shader is a one-node patch** (`Clip::shader`, `Clip::lone_shader`), starting with a template that reads no input (the node template's `in_a` would draw black alone). Its inspector's Edit shader opens the patch editor on that node.
- **Text logos** (`crates/ui/src/logos.rs`, user 2026-12-29, untried; every value a guess): the browser's folder of ready-made animated text, so a name takes one drag and typing. Each is a plain Text clip with effects and modulation, no engine code. A source that brings effects keeps them in `clips::replace_source`, and takes over the words of a text it replaces. No 3D one: a 3D text's words are typed in the 3D tab, not in Perform.
- `clips::CUSTOM` is the browser's order of sources after the generators: append only, an armed index must stay the source it was. `clips::source` returns None when Image's file dialog is cancelled.
