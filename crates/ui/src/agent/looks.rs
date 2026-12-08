//! The look check: the columns an answer changed, rendered and handed back to Claude as pictures.

use super::*;

/// What the look check asks after the rendered pictures.
pub(super) const LOOK_CHECK: &str = "The pictures above are the columns your answer made, rendered by the app as the output will show \
them: each column played alone, three seconds in, with a kick on every beat (bass high on the beat). Judge each one as a VJ \
would on a club projector, against the request and the TASTE rules. First the basics: is it black or nearly empty, washed out \
to white, one flat colour, muddy, so busy nothing reads, missing what was asked (a colour, text, a mood), or does one layer hide \
the others? Then taste: does the picture show its idea, or could it be any VJ app's demo? Is it one of the clichés (the centred \
mandala, rainbow neon, Bloom haze), stuck in the middle of every axis, or too like the column next to it? Would the person be \
proud to project it? Check the JSON too: a clip at its default parameters is unfinished; one without effects or without \
modulation needs its idea to ask for that; an effect or modulation the idea does not need is clutter. If every \
look is good, change nothing: answer with \"say\" (one sentence for the person: which column to fire when) and suggestions. \
Otherwise fix only what is wrong (the whole show, as always) and say in one sentence what you fixed and which column to fire when.";

/// How many columns the look check renders.
const LOOKS: usize = 4;
/// The look check's picture width; the composition's shape is kept.
pub(super) const LOOK_WIDTH: u32 = 640;

/// Columns where `after` has a clip that is new or changed against `before`, at most `LOOKS`.
pub(super) fn changed_columns(before: &Show, after: &Show) -> Vec<usize> {
    let columns = after.layers.first().map_or(0, |layer| layer.clips.len());
    (0..columns)
        .filter(|&column| {
            after.layers.iter().enumerate().any(|(index, layer)| {
                let was = before.layers.get(index).and_then(|layer| layer.clips.get(column)?.as_ref());
                layer.clips.get(column).and_then(Option::as_ref).is_some_and(|clip| was != Some(clip))
            })
        })
        .take(LOOKS)
        .collect()
}

/// Each of `columns` played alone, three seconds in with a kick on every beat, as a labelled PNG.
/// Runs on the request's thread with an engine of its own on the app's device; video clips (and
/// patches with a Video node) are left out, since they would start ffmpeg.
// shortcut: this engine builds its pipelines where first drawn, on this thread; share the render
// thread's background store if a first check ever stutters the output.
pub(super) fn render_looks(device: &wgpu::Device, queue: &wgpu::Queue, show: &Show, bpm: f64, columns: &[usize]) -> Vec<(String, Vec<u8>)> {
    const FPS: f32 = 30.0;
    let mut show = show.clone();
    let width = LOOK_WIDTH.min(show.width);
    (show.height, show.width) = ((show.height * width / show.width).max(1), width);
    show.master.blackout = false;
    let mut engine = engine::Engine::new(device.clone(), queue.clone(), show.width, show.height);
    let target = engine::preview_texture(device, (show.width, show.height));
    let view = target.create_view(&Default::default());
    let mut pictures = Vec::new();
    for &column in columns {
        let mut titles = Vec::new();
        for layer in &mut show.layers {
            let clip = layer
                .clips
                .get(column)
                .and_then(Option::as_ref)
                .filter(|clip| clip.video.is_none() && !clip.patch.as_ref().is_some_and(engine::Patch::plays_video));
            titles.extend(clip.map(|clip| format!("{} on {}", clip.title(), layer.name)));
            layer.playing = clip.map(|_| column);
            (layer.fade, layer.held, layer.clock) = (None, None, None);
        }
        // three seconds of frames, so feedback trails and simulations have built up
        for frame in 0..=(3.0 * FPS) as u32 {
            let time = frame as f32 / FPS;
            let beat = time * bpm as f32 / 60.0;
            let kick = (1.0 - beat.fract()).powi(4);
            engine.render(&show, time, &engine::Signals::with_bands(beat, time, [kick, 0.4, 0.3]));
        }
        engine.copy_to(&view);
        if let Some(png) = read_png(device, queue, &target)() {
            pictures.push((format!("Column {}: {}", column + 1, titles.join(", ")), png));
        }
    }
    pictures
}

/// Start copying `texture` off the GPU. The returned function, run on another thread, waits for
/// the copy and makes a PNG of it.
pub(super) fn read_png(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Box<dyn FnOnce() -> Option<Vec<u8>> + Send> {
    let (width, height) = (texture.width(), texture.height());
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("agent picture"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        texture.size(),
    );
    let read = engine::completion::Read::on_submit(&encoder, &buffer);
    engine::submit(queue, [encoder.finish()]);
    let device = device.clone();
    Box::new(move || {
        let bytes = read.wait(&device, Duration::from_secs(1))?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for line in bytes.chunks(row as usize) {
            // the composition's alpha is not the picture's: show it opaque
            pixels.extend(line[..(width * 4) as usize].chunks(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255]));
        }
        let image = image::RgbaImage::from_raw(width, height, pixels)?;
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some(png.into_inner())
    })
}

/// Standard base64 with padding, for the picture.
pub(super) fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, byte)| n | (*byte as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
