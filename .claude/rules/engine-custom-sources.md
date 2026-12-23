---
paths:
  - "crates/engine/src/stills.rs"
  - "crates/engine/src/mips.rs"
  - "crates/engine/src/text.rs"
  - "crates/engine/src/media.rs"
  - "crates/ui/src/clips.rs"
  - "crates/ui/src/text_clip.rs"
  - "crates/ui/src/media.rs"
---
### Custom sources (Image, Countdown, Shader)
- **Image clips are `Clip::video` clips.** An image file or a folder of images rides in the same path field, so dropping, the Media manager, relink and the missing mark need nothing of their own. `engine::is_still` tells them apart *by the path alone* (image extension, or no extension = folder), never the disk: the UI asks for every slot each frame. Params are `IMAGE_PARAMS` (Size 0.5 = fits, X, Y, Turn, Every). Decoded with the `image` crate on a thread (no ffmpeg), its mip levels made there too (`engine::mips`, 2026-11-24: a 4096 photo drawn small shimmered); a folder is re-listed every 2 s on the render thread so photos dropped in during the night join; the next picture is decoded ahead. Collect into show folder leaves folders where they are.
- **Countdown is a Text clip.** Lines may say `{time}`, `{left}` (until `Text::until`, local "HH:MM"; a passed time reads 0:00 for 12 h) and `{bpm}`, filled by `Text::shown` from `Signals::clock` / `Signals::bpm`. `local_clock()` (start.rs) uses `localtime_r` on unix and `GetLocalTime` on Windows; no tz crate.
- **Shader is a one-node patch** (`Clip::shader`, `Clip::lone_shader`), starting with a template that reads no input (the node template's `in_a` would draw black alone). Its inspector's Edit shader opens the patch editor on that node.
- `clips::CUSTOM` is the browser's order of sources after the generators: append only, an armed index must stay the source it was. `clips::source` returns None when Image's file dialog is cancelled.
