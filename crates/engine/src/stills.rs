//! Image clips: a still picture, or a folder of them stepping on the beat (a slideshow). They are
//! clips with a `Clip::video` path like a video's, so dropping, the Media manager, relinking and
//! the missing-file mark treat them alike; the path's kind decides how the engine draws it
//! (`is_still`). Files are decoded on a thread of their own and drawn from the frame they are in.
use std::path::Path;
use std::sync::mpsc;

/// An image clip's parameters, in `Clip::params` order, with their defaults: Size (0.5 fits the
/// whole picture in the composition, 1 is twice that), X and Y (where its centre sits), Turn (a
/// whole turn over 0..1), Every (how many beats each picture of a folder shows; `EVERY`) and
/// Background (`BACKGROUND`: see-through, or black behind the picture and its bars as before 2026-12-04).
/// `image_reading` says how each reads.
pub const IMAGE_PARAMS: [(&str, f32); 6] = [("Size", 0.5), ("X", 0.5), ("Y", 0.5), ("Turn", 0.0), ("Every", 0.5), ("Background", 0.0)];

/// What an image clip is, for the inspector's Info View.
pub const IMAGE_ABOUT: &str = "A picture from a file, or a folder of them that steps on the beat. *Size* 100 fits the whole \
    picture, *X* and *Y* place its centre, *Turn* turns it, *Every* is how long each picture of a folder shows, \
    *Background* Black fills what is see-through.";

/// Background's steps: the layers below show through the picture's see-through parts and bars, or black fills them.
pub const BACKGROUND: crate::Steps = crate::Steps::names(&["See-through", "Black"]);

/// How image parameter `index` reads: Size in percent of the fitted size, Turn in degrees, Every in beats.
pub fn image_reading(index: usize) -> crate::Reading {
    match index {
        0 => crate::Reading::Range { min: 0.0, max: 200.0 },
        3 => crate::Reading::Range { min: 0.0, max: 360.0 },
        4 => crate::Reading::Steps(EVERY),
        5 => crate::Reading::Steps(BACKGROUND),
        _ => crate::Reading::Plain,
    }
}

/// Saves RGBA pixels (`width * height * 4` bytes, as `Engine::read_preview` and egui screenshots give them) as an
/// image, its format from the extension (`.png`, `.jpg`). Screenshots and renders for looking go through this, as PNG:
/// it is what people and agents can open (an agent reads PNG and JPEG, not PPM).
pub fn save_picture(path: &Path, (width, height): (u32, u32), rgba: &[u8]) -> Result<(), String> {
    let picture = image::RgbaImage::from_raw(width, height, rgba.to_vec()).ok_or("the pixels do not fill the size")?;
    // opaque, so a viewer shows what the screen does
    let rgb = image::DynamicImage::ImageRgba8(picture).to_rgb8();
    rgb.save(path).map_err(|error| format!("could not save {}: {error}", path.display()))
}

/// Every's steps: beats per picture of a folder, `floor(v * 4 + 0.5)`.
pub const EVERY: crate::Steps = crate::Steps::names(&["1 beat", "2 beats", "4 beats", "8 beats", "16 beats"]);

/// The file kinds an image clip reads (the `image` crate's features in engine/Cargo.toml).
const EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Larger pictures are scaled down to this many pixels on their longer side when decoded: a 4K
/// composition needs no more, and a camera's 6000 px photo would not fit every GPU's textures.
const MAX_SIDE: u32 = 4096;

/// Whether a clip's path is drawn as a still (an image file, or a folder of them) instead of
/// played as a video. Told by the path alone, never the disk: the UI asks for every slot each
/// frame, and a network drive gone away would hang it.
pub fn is_still(path: &str) -> bool {
    is_folder(path) || is_image_file(Path::new(path))
}

/// Whether a clip's path is a slideshow's folder: a path without an extension (a video file has one).
// shortcut: a folder whose name has a dot ("Flyers 2.0") reads as a video file; ask the disk on a thread if that turns up
pub fn is_folder(path: &str) -> bool {
    Path::new(path).extension().is_none()
}

fn is_image_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The pictures a path shows: the file itself, or a folder's image files by name.
pub fn images_in(path: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return if is_image_file(Path::new(path)) { vec![path.to_string()] } else { Vec::new() };
    };
    let mut files: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_image_file(path) && path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

/// Which of `count` pictures shows at `beat` with Every at `every` (0..1).
pub fn shown_at(beat: f32, every: f32, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let beats = (1u32 << EVERY.index(every)) as f32;
    ((beat / beats).floor() as i64).rem_euclid(count as i64) as usize
}

/// A picture's RGBA rows, at most `MAX_SIDE` on a side, and their size.
pub type Decoded = (Vec<u8>, (u32, u32));

/// Decode `path` on a thread of its own and hand the picture to `then` there (the upload, so a
/// big photo never stalls the render thread); the answer comes through the receiver, an error in words.
pub fn decode_in_background<T: Send + 'static>(
    path: &str,
    then: impl FnOnce(Decoded) -> T + Send + 'static,
) -> mpsc::Receiver<Result<T, String>> {
    let (send, receive) = mpsc::channel();
    let path = path.to_string();
    // not started: the receiver hangs up, which reads as a failed file
    let _ = std::thread::Builder::new().name("image decode".into()).spawn(move || {
        let _ = send.send(decode(&path).map(then));
    });
    receive
}

pub fn decode(path: &str) -> Result<Decoded, String> {
    let mut picture = image::open(path).map_err(|e| format!("Could not read {path}: {e}"))?;
    if picture.width().max(picture.height()) > MAX_SIDE {
        picture = picture.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let rgba = picture.into_rgba8();
    let size = rgba.dimensions();
    Ok((rgba.into_raw(), size))
}

/// What a text look needs to know of a picture used as a logo (`logo`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Logo {
    /// Nothing see-through: only its brightness can tell it from its ground.
    Opaque,
    Light,
    /// Enough of it is too dark to show on black.
    Dark,
}

/// Which `Logo` the picture at `path` is, a folder by its first; Opaque when it can't be read.
// shortcut: decodes the file where it is called, once per look picked; onto a thread if big logos make the window hitch
pub fn logo(path: &str) -> Logo {
    let Some((rgba, _)) = images_in(path).first().and_then(|path| decode(path).ok()) else { return Logo::Opaque };
    let covered = rgba.as_chunks::<4>().0.iter().filter(|pixel| pixel[3] > 127);
    let (mut all, mut dark) = (0, 0);
    for pixel in covered {
        all += 1;
        // the light it sends, by the eye's weights: a pure blue is dark, too
        let light = 0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32;
        dark += usize::from(light < 70.0);
    }
    let pixels = rgba.len() / 4;
    match () {
        // a stray soft corner is no cut-out
        () if all * 100 > pixels * 98 => Logo::Opaque,
        // guess: a quarter, so dark lettering beside a coloured mark counts
        () if dark * 4 > all => Logo::Dark,
        () => Logo::Light,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logo_is_told_by_its_cut_out_and_its_ink() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-logo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a mark over the left of the picture in `ink`, the rest `ground`
        let told = |name: &str, ink: [u8; 4], ground: [u8; 4]| {
            let path = dir.join(name);
            image::RgbaImage::from_fn(40, 10, |x, _| image::Rgba(if x < 15 { ink } else { ground })).save(&path).unwrap();
            logo(&path.to_string_lossy())
        };
        assert_eq!(told("navy.png", [20, 30, 60, 255], [0; 4]), Logo::Dark);
        assert_eq!(told("white.png", [255; 4], [0; 4]), Logo::Light);
        assert_eq!(told("box.png", [20, 30, 60, 255], [255; 4]), Logo::Opaque);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(logo("/gone.png"), Logo::Opaque);
    }

    #[test]
    fn folders_list_their_pictures_and_step_on_the_beat() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-images-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.PNG", "a.jpg", "notes.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let folder = dir.to_string_lossy().into_owned();
        let listed: Vec<String> = images_in(&folder).iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into()).collect();
        assert_eq!(listed, ["a.jpg", "b.PNG"]);
        assert!(is_still(&folder) && is_still("x.JPEG") && !is_still("x.mov") && is_folder(&folder) && !is_folder("x.png"));
        assert_eq!(images_in("x.png"), ["x.png"]);
        assert!(images_in("x.mov").is_empty());
        // Every 0.5 is four beats a picture
        assert_eq!((shown_at(3.9, 0.5, 2), shown_at(4.0, 0.5, 2), shown_at(8.0, 0.5, 2), shown_at(1.0, 0.0, 3)), (0, 1, 0, 1));
        assert_eq!(EVERY.label(EVERY.index(IMAGE_PARAMS[4].1)), "4 beats");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn large_pictures_are_scaled_down_on_decode() {
        let path = std::env::temp_dir().join(format!("fraktvlizer-large-{}.png", std::process::id()));
        image::RgbaImage::new(MAX_SIDE * 2, 4).save(&path).unwrap();
        let (pixels, size) = decode(&path.to_string_lossy()).unwrap();
        assert_eq!((size, pixels.len()), ((MAX_SIDE, 2), (MAX_SIDE * 2 * 4) as usize));
        assert!(decode("/no/such.png").is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
