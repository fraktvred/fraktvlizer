//! Textures for clips that are not shaders: text, still images, camera and video frames.

use super::*;

/// Rasterized text: what its texture depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextKey {
    /// The lines shown, joined.
    pub(crate) lines: String,
    pub(crate) font: Font,
    /// The user's font file, once it is read, drawn instead of `font`.
    pub(crate) file: Option<String>,
    pub(crate) align: Align,
    /// In 64ths.
    pub(crate) tracking: u32,
    /// Whether it holds the letters' depth for an outline, which takes a while to work out.
    pub(crate) outlined: bool,
}

/// A text's texture, bound for a pass.
pub(crate) struct TextTexture {
    pub(crate) bind: wgpu::BindGroup,
    pub(crate) size: (u32, u32),
    /// The depth its green's 1 stands for, in its pixels (`text::Raster`).
    pub(crate) deepest: f32,
}

/// A video playing: on which layer, whether it is the clip going out of a transition, its path, and for a patch's
/// Video node its node's id. Each has its own player, since each clip (and node) has its own place in the file; a
/// clip starting to go out takes over its layer's player (`video_step`).
pub(crate) type VideoKey = (usize, bool, String, Option<u32>);

/// A texture bound for a pass, and its size.
type Bound = (wgpu::BindGroup, (u32, u32));

/// An image file of an image clip: decoding on its thread, ready to draw, or unreadable.
pub(crate) enum Still {
    /// Decoded and uploaded on its thread: the texture, bound, and its size.
    Loading(std::sync::mpsc::Receiver<Result<Bound, String>>),
    Ready(wgpu::BindGroup, (u32, u32)),
    Failed,
}

/// A video file playing: its decoder and, from its first frame on, the texture its frames go
/// into (sized by the frames) bound for the video's pass.
pub(crate) struct Video {
    pub(crate) player: video::Player,
    pub(crate) picture: Option<(wgpu::Texture, wgpu::BindGroup)>,
    /// HAP Q Alpha's second texture, its alpha.
    pub(crate) alpha: Option<(wgpu::Texture, wgpu::BindGroup)>,
    /// Whether the frames are HAP's (`HAP_FRAGMENT`) rather than ffmpeg's 4:2:0 (`VIDEO_FRAGMENT`).
    pub(crate) hap: bool,
    /// The newest frame's `u.p` for the pass: its colour (`video::Colour`), or HAP's kind and size.
    pub(crate) values: [f32; 4],
}

impl Engine {
    /// The lines of a text rasterized into a texture, in `own`, the font of `key`'s file, or in its bundled one.
    pub(crate) fn text_texture(&self, key: &TextKey, own: Option<&ab_glyph::FontArc>) -> TextTexture {
        let lines: Vec<&str> = key.lines.split('\n').collect();
        let tracking = key.tracking as f32 / 64.0;
        let raster = match own {
            Some(font) => text::raster(&lines, font, key.align, tracking, key.outlined),
            None => text::raster(&lines, &key.font.face(), key.align, tracking, key.outlined),
        };
        let (bind, size) = rgba_texture(&self.device, &self.queue, &self.blit_bind_layout, &self.sampler, &raster.pixels, raster.size);
        TextTexture { bind, size, deepest: raster.deepest }
    }

    /// The pictures an image clip's path shows, listed again at most every two seconds so photos
    /// put into a slideshow's folder during the night join it.
    // shortcut: listed on the render thread; a folder on a network share that stalls would stall a frame, list it on a thread then
    pub(crate) fn pictures_in(&mut self, path: &str) -> Vec<String> {
        let now = Instant::now();
        match self.folders.get(path) {
            Some((at, pictures)) if now.duration_since(*at).as_secs_f32() < 2.0 => pictures.clone(),
            _ => {
                let pictures = images_in(path);
                self.folders.insert(path.to_string(), (now, pictures.clone()));
                pictures
            }
        }
    }

    /// Ask for a picture this render: its decode starts the first time, and once it is in, its
    /// texture is made. The picture's size once it can be drawn.
    pub(crate) fn want_still(&mut self, path: &str) -> Option<(u32, u32)> {
        self.stills.mark(path);
        let (device, queue, layout, sampler) = (&self.device, &self.queue, &self.blit_bind_layout, &self.sampler);
        let still = self.stills.entry(path.to_string()).or_insert_with(|| {
            let (device, queue, layout, sampler) = (device.clone(), queue.clone(), layout.clone(), sampler.clone());
            Still::Loading(stills::decode_in_background(path, move |(pixels, size)| {
                still_texture(&device, &queue, &layout, &sampler, pixels, size)
            }))
        });
        if let Still::Loading(answer) = still {
            match answer.try_recv() {
                Ok(Ok((bind, size))) => {
                    self.stills.insert(path.to_string(), Still::Ready(bind, size));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                // a file that cannot be read is drawn as nothing, as a video ffmpeg cannot read
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.stills.insert(path.to_string(), Still::Failed);
                }
            }
        }
        match self.stills.get(path) {
            Some(Still::Ready(_, size)) => Some(*size),
            _ => None,
        }
    }

    /// Upload `feed`'s newest frame if this engine does not have it yet; black while there is none.
    /// A frame already on the GPU is bound instead, once: it is filled in place.
    /// The depth camera's feeds ask for `mode` (None: whichever runs). `which` is the camera or Kinect
    /// (None: the default).
    pub(crate) fn update_feed(&mut self, feed: crate::Feed, mode: Option<kinect::Mode>, which: Option<&str>) {
        use crate::camera::Pixels;
        let frame = feed.newest_frame(&self.device, &self.queue, mode, which);
        let (serial, size) = frame.as_ref().map_or((0, (1, 1)), |frame| (frame.serial, frame.size));
        let slot = match (which, feed) {
            (Some(which), _) => {
                let key = (feed, which.to_string());
                self.devices.mark(&key);
                self.devices.entry(key).or_insert_with(|| camera_texture(&self.device, &self.blit_bind_layout, &self.sampler, (1, 1)))
            }
            (None, crate::Feed::Camera) => &mut self.camera,
            (None, crate::Feed::Depth) => &mut self.depth,
            (None, crate::Feed::Infrared) => &mut self.infrared,
        };
        if serial == slot.0 {
            return;
        }
        let pixels = frame.map_or_else(|| Pixels::Rgba(std::sync::Arc::new(vec![0; 4])), |frame| frame.pixels);
        let rgba = match pixels {
            Pixels::Rgba(rgba) => rgba,
            Pixels::Texture(texture) => {
                if slot.1 != texture {
                    let bind = blit_bind(&self.device, &self.blit_bind_layout, &texture.create_view(&Default::default()), &self.sampler);
                    (slot.1, slot.2) = (texture, bind);
                }
                slot.0 = serial;
                return;
            }
        };
        // a picture the depth decode fills is not this engine's to upload into
        if (slot.1.width(), slot.1.height()) != size || !slot.1.usage().contains(wgpu::TextureUsages::COPY_DST) {
            *slot = camera_texture(&self.device, &self.blit_bind_layout, &self.sampler, size);
        }
        slot.0 = serial;
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: None };
        self.queue.write_texture(slot.1.as_image_copy(), &rgba, layout, slot.1.size());
    }

    /// The pipeline that draws a clip of `feed`.
    pub(crate) fn feed_pipeline(&self, feed: crate::Feed) -> &wgpu::RenderPipeline {
        match feed {
            crate::Feed::Camera => &self.camera_pipeline,
            crate::Feed::Depth => &self.depth_pipeline,
            crate::Feed::Infrared => &self.infrared_pipeline,
        }
    }

    /// `feed`'s texture of the camera or Kinect `which` (None: the default) in group 1.
    pub(crate) fn feed_bind(&self, feed: crate::Feed, which: Option<&str>) -> &wgpu::BindGroup {
        if let Some(which) = which
            && let Some(slot) = self.devices.get(&(feed, which.to_string()))
        {
            return &slot.2;
        }
        match feed {
            crate::Feed::Camera => &self.camera.2,
            crate::Feed::Depth => &self.depth.2,
            crate::Feed::Infrared => &self.infrared.2,
        }
    }

    /// Start playing the video file at `path`; its texture comes with its first frame.
    pub(crate) fn open_video(&self, path: &str) -> Option<Video> {
        let bc = self.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        Some(Video { player: video::Player::open(path, bc), picture: None, alpha: None, hap: false, values: [0.0; 4] })
    }

    /// Upload the player's newest frame, if there is one, into the video's textures, made anew
    /// when its size or kind changes.
    pub(crate) fn upload_video(&self, video: &mut Video) {
        match video.player.take() {
            Some(video::Frame::Yuv { size: (width, height), colour, planes }) => {
                let size = wgpu::Extent3d { width, height: height * 3 / 2, depth_or_array_layers: 1 };
                let texture = self.video_texture(&mut video.picture, size, wgpu::TextureFormat::R8Unorm);
                upload_frame(&self.queue, texture, (width, height), &planes);
                (video.alpha, video.hap, video.values) = (None, false, colour);
            }
            Some(video::Frame::Hap(frame)) => {
                let (width, height) = crate::hap::padded(frame.size);
                let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
                let mut textures = frame.textures.iter();
                if let Some(colour) = textures.next() {
                    let texture = self.video_texture(&mut video.picture, size, colour.format.texture_format());
                    upload_blocks(&self.queue, texture, colour);
                }
                match textures.next() {
                    Some(alpha) => {
                        upload_blocks(&self.queue, self.video_texture(&mut video.alpha, size, alpha.format.texture_format()), alpha)
                    }
                    None => video.alpha = None,
                }
                video.hap = true;
                video.values = [frame.kind(), frame.size.0 as f32, frame.size.1 as f32, 0.0];
            }
            None => {}
        }
    }

    /// The texture in `slot`, made (and bound for a pass) if there is none of this size and format.
    fn video_texture<'a>(
        &self,
        slot: &'a mut Option<(wgpu::Texture, wgpu::BindGroup)>,
        size: wgpu::Extent3d,
        format: wgpu::TextureFormat,
    ) -> &'a wgpu::Texture {
        if slot.as_ref().is_none_or(|(texture, _)| texture.size() != size || texture.format() != format) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let bind = blit_bind(&self.device, &self.blit_bind_layout, &texture.create_view(&Default::default()), &self.sampler);
            *slot = Some((texture, bind));
        }
        &slot.as_ref().expect("made above").0
    }
}

/// A HAP texture's blocks into a texture of its padded size: a row of blocks at a time.
fn upload_blocks(queue: &wgpu::Queue, texture: &wgpu::Texture, hap: &crate::hap::Texture) {
    let size = texture.size();
    let row = (size.width / 4) * hap.format.block_bytes() as u32;
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
    queue.write_texture(texture.as_image_copy(), &hap.blocks, layout, size);
}

/// An image clip's picture uploaded with its mip levels, made here on the decode thread, so a photo
/// drawn smaller than it is (a 4096 one in a thumbnail, or at a low Size) neither shimmers nor
/// scatters its reads. Text stays on `rgba_texture`: a Countdown changes it every second, on the render thread.
fn still_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    pixels: Vec<u8>,
    (width, height): (u32, u32),
) -> Bound {
    use wgpu::util::DeviceExt;
    let mut pixels = pixels;
    // a fully see-through texel's colour is whatever the painting program left (often white): black,
    // so filtering at an edge and the thumbnails, which drop alpha, never show it
    for texel in pixels.as_chunks_mut::<4>().0.iter_mut().filter(|texel| texel[3] == 0) {
        texel[..3].fill(0);
    }
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("still"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: mips::levels((width, height)),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PREVIEW_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &mips::with_levels(pixels, (width, height), false),
    );
    (blit_bind(device, layout, &texture.create_view(&Default::default()), sampler), (width, height))
}

/// RGBA rows uploaded into a texture, bound for a pass, with its size. Any thread: the queue sends
/// the upload with its next submission.
fn rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    pixels: &[u8],
    (width, height): (u32, u32),
) -> Bound {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: PREVIEW_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
    queue.write_texture(texture.as_image_copy(), pixels, rows, texture.size());
    (blit_bind(device, layout, &texture.create_view(&Default::default()), sampler), (width, height))
}
