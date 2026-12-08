//! Needs a GPU (any adapter wgpu finds). Maps a white composition onto a 64×36 screen and reads it back.
use engine::{Clip, Engine, Layer, Show, Signals};
use output::{Mapper, Mask, Screen, Setup, Slice};

const SIZE: (u32, u32) = (64, 36);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    engine: Engine,
    mapper: Mapper,
    texture: wgpu::Texture,
    /// Shape effect light per slice of the screen drawn; empty leaves every slice untouched.
    lights: Vec<output::Light>,
}

fn rig() -> Rig {
    let engine::Gpu { device, queue, .. } = engine::Gpu::open();
    let mut engine = Engine::new(device.clone(), queue.clone(), SIZE.0, SIZE.1);
    let white = Layer { clips: vec![Some(Clip::new("Solid"))], playing: Some(0), ..Layer::new("White", 1) };
    engine.render(&Show { width: SIZE.0, height: SIZE.1, layers: vec![white], ..Show::new() }, 0.0, &Signals::default());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mapper = Mapper::new(device.clone(), queue.clone());
    Rig { device, queue, engine, mapper, texture, lights: Vec::new() }
}

impl Rig {
    /// Screen `index` of `setup` as RGBA rows. 64 pixels are 256 bytes a row, which is wgpu's row alignment.
    fn draw(&mut self, setup: &Setup, index: usize) -> Vec<u8> {
        self.draw_with(setup, index, &output::Editing::default())
    }

    fn draw_with(&mut self, setup: &Setup, index: usize, editing: &output::Editing) -> Vec<u8> {
        let overlay = output::overlay(setup, editing, index, SIZE);
        self.mapper.draw(
            setup,
            index,
            self.engine.composition(),
            &[],
            &self.lights,
            &self.texture.create_view(&Default::default()),
            FORMAT,
            SIZE,
            &overlay,
        );
        self.read()
    }

    /// The target as RGBA rows.
    fn read(&mut self) -> Vec<u8> {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (SIZE.0 * SIZE.1 * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 4), rows_per_image: None },
            },
            self.texture.size(),
        );
        engine::submit(&self.queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        buffer.slice(..).get_mapped_range().expect("buffer not mapped").to_vec()
    }

    /// Red, green and blue of the pixel at `(x, y)` of the only screen of a setup holding `screen`.
    fn pixels(&mut self, screen: Screen) -> impl Fn(u32, u32) -> [i32; 3] + use<> {
        let pixels = self.draw(&Setup { screens: vec![screen], ..Setup::default() }, 0);
        move |x, y| [0, 1, 2].map(|channel| pixels[((y * SIZE.0 + x) * 4) as usize + channel] as i32)
    }
}

fn screen(slice: Slice, masks: Vec<Mask>) -> Screen {
    Screen { slices: vec![slice], masks, ..Screen::new("Test") }
}

fn near(got: i32, want: i32) {
    assert!((got - want).abs() <= 3, "got {got}, want {want}");
}

#[test]
fn slices_are_placed_blended_and_coloured() {
    let mut rig = rig();
    let at = rig.pixels(Screen::new("Whole"));
    assert_eq!((at(0, 0), at(63, 35)), ([255; 3], [255; 3]));

    // the left half of the screen only
    let at = rig.pixels(screen(Slice { corners: [[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]], ..Slice::default() }, vec![]));
    assert_eq!((at(16, 18), at(48, 18)), ([255; 3], [0; 3]));

    // a blend zone over the right half: full on the left, half the light in the middle of the zone, black at the edge
    let at = rig.pixels(screen(Slice { blend: [0.0, 0.0, 0.5, 0.0], ..Slice::default() }, vec![]));
    assert_eq!(at(16, 18), [255; 3]);
    let middle = at(48, 18)[0]; // 0.5 of the light is 0.5^(1/2.2) = 0.73 of the signal, about 186; the pixel sits just past the middle
    assert!((170..=190).contains(&middle), "got {middle}");
    assert!(at(63, 18)[0] < 30);
    let linear = rig.pixels(screen(Slice { blend: [0.0, 0.0, 0.5, 0.0], gamma: 1.0, ..Slice::default() }, vec![]))(48, 18)[0];
    assert!((110..=128).contains(&linear), "got {linear}"); // without gamma the middle is half the signal

    let at = rig.pixels(screen(Slice { brightness: 0.5, gain: [1.0, 0.5, 0.0], ..Slice::default() }, vec![]));
    let [r, g, b] = at(32, 18);
    near(r, 128);
    near(g, 64);
    near(b, 0);
    near(rig.pixels(screen(Slice { contrast: 0.0, ..Slice::default() }, vec![]))(32, 18)[0], 128); // no contrast is mid grey
}

#[test]
fn masks_cut_out_and_overlays_draw() {
    let mut rig = rig();
    let hard = Mask { feather: 0.0, ..Mask::default() }; // the middle fifth of the screen
    let at = rig.pixels(screen(Slice::default(), vec![hard.clone()]));
    assert_eq!((at(32, 18), at(4, 4), at(20, 18)), ([0; 3], [255; 3], [255; 3]));
    let at = rig.pixels(screen(Slice::default(), vec![Mask { invert: true, ..hard }]));
    assert_eq!((at(32, 18), at(4, 4)), ([255; 3], [0; 3]));
    // a soft edge is half way on the outline: x 0.4 is between pixels 25 and 26
    let at = rig.pixels(screen(Slice::default(), vec![Mask { feather: 0.5, ..Mask::default() }]));
    let (outside, inside) = (at(24, 18)[0], at(27, 18)[0]);
    assert!(outside > inside && outside < 255 && inside > 0, "got {outside} and {inside}");

    // the test pattern and the identify number replace or cover the picture; an invalid shader panics inside wgpu
    let mut setup = Setup { test_pattern: true, ..Setup::default() };
    assert_ne!(rig.draw(&setup, 0), vec![255; (SIZE.0 * SIZE.1 * 4) as usize]);
    (setup.test_pattern, setup.identify) = (false, true);
    let identified = rig.draw(&setup, 0);
    assert_eq!(identified[0], 102); // white dimmed to 40% around the digit
    assert!(identified.chunks(4).any(|pixel| pixel[0] == 255)); // the digit itself
    assert!(rig.draw(&setup, 3).chunks(4).all(|pixel| pixel[0] == 0)); // a screen the setup does not have is black
}

/// A hidden slice is not drawn; Edit on output dims the picture under its outlines; a turned
/// input still fills the slice.
#[test]
fn hidden_slices_editing_on_output_and_a_turned_input() {
    let mut rig = rig();
    let at = |pixels: &[u8], x: u32, y: u32| pixels[((y * SIZE.0 + x) * 4) as usize] as i32;
    let plain = Setup { screens: vec![screen(Slice::default(), vec![])], ..Setup::default() };
    near(at(&rig.draw(&plain, 0), 32, 18), 255);
    let hidden = Setup { screens: vec![screen(Slice { hidden: true, ..Slice::default() }, vec![])], ..Setup::default() };
    near(at(&rig.draw(&hidden, 0), 32, 18), 0);
    let editing = output::Editing { all: true, ..Default::default() };
    let unnamed = Setup { screens: vec![screen(Slice { name: String::new(), ..Slice::default() }, vec![])], ..Setup::default() };
    let dimmed = rig.draw_with(&unnamed, 0, &editing);
    near(at(&dimmed, 32, 10), 140); // 255 under black at 45%, above the reminder chip
    let green = dimmed[((18 * SIZE.0) * 4 + 1) as usize];
    assert!((green as i32 - 0xb3).abs() < 8, "the outline in the slice's teal is drawn over the left edge: {green}");
    let turned = Setup { screens: vec![screen(Slice { rotate: 1, flip: [true, true], ..Slice::default() }, vec![])], ..Setup::default() };
    near(at(&rig.draw(&turned, 0), 32, 18), 255);
}

/// A screen's processing: antialiasing gives a slanted slice edge in-between values, where without
/// it every pixel is in or out; dither spreads a flat grey over neighbouring steps; Sharp scaling
/// still draws the picture.
#[test]
fn antialiasing_dither_and_sharp_scaling() {
    let mut rig = rig();
    let slanted = Slice { corners: [[0.2, 0.0], [0.9, 0.1], [0.8, 1.0], [0.1, 0.9]], ..Slice::default() };
    let between = |rig: &mut Rig, screen: Screen| {
        let pixels = rig.draw(&Setup { screens: vec![screen], ..Setup::default() }, 0);
        pixels.chunks(4).filter(|pixel| (8..248).contains(&pixel[0])).count()
    };
    assert_eq!(
        between(&mut rig, Screen { antialias: false, ..screen(slanted.clone(), vec![]) }),
        0,
        "without antialiasing an edge pixel is in or out"
    );
    let smoothed = between(&mut rig, Screen { antialias: true, ..screen(slanted.clone(), vec![]) });
    assert!(smoothed > 40, "antialiased edges are partly covered: {smoothed} pixels in between");
    // and once more, from the multisampled picture made for it
    assert_eq!(between(&mut rig, Screen { antialias: true, ..screen(slanted, vec![]) }), smoothed);

    let grey = Slice { contrast: 0.0, ..Slice::default() };
    let levels = |rig: &mut Rig, dither: bool| {
        let pixels = rig.draw(&Setup { screens: vec![Screen { dither, ..screen(grey.clone(), vec![]) }], ..Setup::default() }, 0);
        let mut seen: Vec<u8> = pixels.chunks(4).map(|pixel| pixel[0]).collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    };
    assert_eq!(levels(&mut rig, false).len(), 1, "a flat grey is one level");
    let dithered = levels(&mut rig, true);
    assert!(dithered.len() >= 2 && dithered.iter().all(|level| (125..=130).contains(level)), "got {dithered:?}");
    let black = Slice { gain: [0.0; 3], ..Slice::default() };
    let pixels = rig.draw(&Setup { screens: vec![Screen { dither: true, ..screen(black, vec![]) }], ..Setup::default() }, 0);
    assert!(pixels.chunks(4).all(|pixel| pixel[..3] == [0; 3]), "dither leaves black black");

    let sharp = rig.pixels(Screen { scaling: output::Scaling::Sharp, ..Screen::new("Sharp") });
    assert_eq!((sharp(0, 0), sharp(32, 18), sharp(63, 35)), ([255; 3], [255; 3], [255; 3]));
}

/// An ellipse slice is lit inside and dark in its corners; a triangle's top corners are dark; a
/// mask with a curved point bulges past the straight line its corners would draw.
#[test]
fn shaped_slices_and_curved_masks_cut_the_picture() {
    use output::Shape;
    let mut rig = rig();
    let at = rig.pixels(screen(Slice { shape: Shape::Ellipse, ..Slice::default() }, vec![]));
    near(at(32, 18)[0], 255);
    near(at(1, 1)[0], 0);
    near(at(62, 34)[0], 0);
    let at = rig.pixels(screen(Slice { shape: Shape::triangle(), ..Slice::default() }, vec![]));
    near(at(32, 30)[0], 255);
    near(at(3, 3)[0], 0);
    near(at(60, 3)[0], 0);
    near(at(32, 2)[0], 255); // its tip
    // a mask over the middle third; curving its right side's top point pushes that side outwards
    let mask = Mask { points: vec![[0.33, 0.2], [0.66, 0.2], [0.66, 0.8], [0.33, 0.8]], feather: 0.0, ..Mask::default() };
    let straight = rig.pixels(screen(Slice::default(), vec![mask.clone()]));
    near(straight(43, 18)[0], 255);
    let curved = rig.pixels(screen(Slice::default(), vec![Mask { curved: vec![1, 2], ..mask }]));
    near(curved(43, 18)[0], 0);
    near(curved(32, 18)[0], 0);
}

/// A slice showing one layer on its own: the composition is black (a black layer covers the white
/// one), the layer alone is white, and the slice takes it from the engine's part for it.
#[test]
fn a_slice_shows_one_layer_on_its_own() {
    use output::SliceSource;
    let mut rig = rig();
    let show = Show { width: SIZE.0, height: SIZE.1, layers: vec![solid("White", 1.0), solid("Black", 0.0)], ..Show::new() };
    let source = SliceSource::Layer(0);
    rig.engine.render_with_parts(&show, 0.0, &Signals::default(), &[source.part().unwrap()]);
    let left = Slice { corners: [[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]], source, ..Slice::default() };
    let right = Slice { corners: [[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]], ..Slice::default() };
    let setup = Setup { screens: vec![Screen { slices: vec![left, right], ..Screen::new("Test") }], ..Setup::default() };
    let view = rig.texture.create_view(&Default::default());
    let part = rig.engine.part(source.part().unwrap()).unwrap().clone();
    rig.mapper.draw(&setup, 0, rig.engine.composition(), &[(source, &part)], &[], &view, FORMAT, SIZE, &[]);
    let pixels = rig.read();
    near(pixels[((18 * SIZE.0 + 10) * 4) as usize] as i32, 255);
    near(pixels[((18 * SIZE.0 + 50) * 4) as usize] as i32, 0);
}

/// A playing Solid layer at grey `level`.
fn solid(name: &str, level: f32) -> Layer {
    let mut clip = Clip::new("Solid");
    clip.params[2] = engine::Param::new(level);
    Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new(name, 1) }
}

/// What a whole-screen slice showing `source` shows of `show`: the red channel at its centre.
fn source_centre(rig: &mut Rig, show: &Show, source: output::SliceSource) -> i32 {
    rig.engine.render_with_parts(show, 0.0, &Signals::default(), &[source.part().unwrap()]);
    let part = rig.engine.part(source.part().unwrap()).unwrap().clone();
    let setup = Setup { screens: vec![screen(Slice { source, ..Slice::default() }, vec![])], ..Setup::default() };
    let view = rig.texture.create_view(&Default::default());
    rig.mapper.draw(&setup, 0, rig.engine.composition(), &[(source, &part)], &[], &view, FORMAT, SIZE, &[]);
    rig.read()[((18 * SIZE.0 + 32) * 4) as usize] as i32
}

/// What a part is, case by case: a layer on black with its blend and opacity, through its group's
/// effects, blend and opacity when it has one; a group with its layers; dimmed by the master;
/// never hidden by solo, but by bypass; an effect clip's picture is what it makes of what is
/// below it; another group in the show never covers it.
#[test]
fn a_part_is_its_layer_or_group_on_black() {
    use engine::{Blend, Effect, Group, Param};
    use output::SliceSource::{Group as G, Layer as L};
    let mut rig = rig();
    let show = |layers: Vec<Layer>| Show { width: SIZE.0, height: SIZE.1, layers, ..Show::new() };
    let white = || solid("White", 1.0);
    let half = Layer { opacity: Param::new(0.5), ..white() };
    near(source_centre(&mut rig, &show(vec![half.clone(), white()]), L(0)), 128);
    // a multiply onto black is black, a screen onto black is the layer
    near(source_centre(&mut rig, &show(vec![Layer { blend: Blend::Multiply, ..white() }]), L(0)), 0);
    near(source_centre(&mut rig, &show(vec![Layer { blend: Blend::Screen, ..white() }]), L(0)), 255);
    // in a group: the group's effects and opacity apply; the group alone is its layers
    let mut grouped = show(vec![Layer { group: Some(0), ..white() }, Layer { group: Some(0), ..solid("Dark", 0.0) }]);
    grouped.groups.push(Group { opacity: Param::new(0.5), ..Group::new("G") });
    near(source_centre(&mut rig, &grouped, L(0)), 128);
    near(source_centre(&mut rig, &grouped, G(0)), 0); // its top layer, black, covers the white one
    grouped.groups[0].effects.push(Effect::new("Invert").unwrap());
    near(source_centre(&mut rig, &grouped, L(0)), 0); // white inverted, at half
    near(source_centre(&mut rig, &grouped, L(1)), 128); // black inverted, at half
    // an unrelated group above never covers a layer shown alone, even when nothing in it draws
    let mut other = show(vec![white(), Layer { group: Some(0), ..solid("Dark", 0.0) }]);
    other.groups.push(Group { effects: vec![Effect::new("Invert").unwrap()], ..Group::new("Other") });
    near(source_centre(&mut rig, &other, L(0)), 255);
    other.layers[1].bypass = true;
    near(source_centre(&mut rig, &other, L(0)), 255);
    // solo elsewhere: the part keeps its picture; bypass hides it; master dims it
    let mut soloed = show(vec![white(), Layer { solo: true, ..solid("Dark", 0.0) }]);
    near(source_centre(&mut rig, &soloed, L(0)), 255);
    soloed.layers[0].bypass = true;
    near(source_centre(&mut rig, &soloed, L(0)), 0);
    let mut dimmed = show(vec![white()]);
    dimmed.master.opacity = 0.5;
    near(source_centre(&mut rig, &dimmed, L(0)), 128);
    // an effect clip shows its effect on what is below it
    let fx = Layer { clips: vec![Clip::effect("Invert")], ..white() };
    near(source_centre(&mut rig, &show(vec![solid("Dark", 0.0), fx]), L(1)), 255);
}

/// Shape effect light: a slice at no picture is black, a fill is white, an edge line runs along
/// the outline and leaves the middle alone.
#[test]
fn shape_effects_dim_fill_and_outline_slices() {
    let mut rig = rig();
    let half = |x: f32| Slice { corners: [[x, 0.0], [x + 0.5, 0.0], [x + 0.5, 1.0], [x, 1.0]], ..Slice::default() };
    let solid = Screen { slices: vec![half(0.0), half(0.5)], ..Screen::new("Test") };
    let light = |picture, fill, edge| output::Light { picture, fill, edge, ..output::UNTOUCHED };
    rig.lights = vec![light(0.0, 0.0, 0.0), output::UNTOUCHED];
    let at = rig.pixels(solid.clone());
    near(at(10, 18)[0], 0);
    near(at(50, 18)[0], 255);
    // an outline over a dark picture: lit at the edge, dark inside
    rig.lights = vec![light(0.0, 0.0, 1.0), light(0.0, 1.0, 0.0)];
    let at = rig.pixels(solid.clone());
    near(at(0, 18)[0], 255);
    near(at(16, 18)[0], 0);
    near(at(50, 18)[0], 255); // filled
    // a trace whose trail covers the left side (0.75..1 round from the top-left corner) leaves the right side dark
    rig.lights = vec![output::Light { run: [0.95, 0.25, 0.0, 1.0], ..light(0.0, 0.0, 0.0) }, output::UNTOUCHED];
    let at = rig.pixels(solid.clone());
    assert!(at(0, 18)[0] > 100, "the trail on the left side");
    near(at(31, 18)[0], 0);
    // a quarter of the border in dashes of half a period: some of the left side lit, some dark
    rig.lights = vec![output::Light { run: [0.0, 0.5, 4.0, 1.0], ..light(0.0, 0.0, 0.0) }, output::UNTOUCHED];
    let at = rig.pixels(solid);
    let left: Vec<i32> = (0..36).map(|y| at(0, y)[0]).collect();
    assert!(left.iter().any(|v| *v > 200) && left.iter().any(|v| *v < 30), "dashes: {left:?}");
}

/// An HDR window (16-bit float, extended linear sRGB) gets linear light, 1 for white: a white
/// composition maps to 1, and through HDR boost at full to 16 times that.
#[test]
fn an_hdr_target_gets_linear_light_past_white() {
    let engine::Gpu { device, queue, .. } = engine::Gpu::open();
    let float = wgpu::TextureFormat::Rgba16Float;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut engine = Engine::new(device.clone(), queue.clone(), SIZE.0, SIZE.1);
    let mut mapper = Mapper::new(device.clone(), queue.clone());
    let mut centre = |boost: f32| {
        let mut clip = Clip::new("Solid");
        let mut hdr = engine::Effect::new("HDR boost").unwrap();
        hdr.params[0].value = boost;
        clip.effects.push(hdr);
        let white = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("White", 1) };
        engine.render(&Show { width: SIZE.0, height: SIZE.1, layers: vec![white], ..Show::new() }, 0.0, &Signals::default());
        let setup = Setup::default();
        let view = texture.create_view(&Default::default());
        mapper.draw(&setup, 0, engine.composition(), &[], &[], &view, float, SIZE, &[]);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (SIZE.0 * SIZE.1 * 8) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 8), rows_per_image: None },
            },
            texture.size(),
        );
        engine::submit(&queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        let bytes = buffer.slice(..).get_mapped_range().expect("buffer not mapped").to_vec();
        let at = ((SIZE.1 / 2 * SIZE.0 + SIZE.0 / 2) * 8) as usize;
        half(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
    };
    let white = centre(0.0);
    assert!((white - 1.0).abs() < 0.01, "white is {white}");
    let boosted = centre(1.0);
    assert!((boosted - 16.0).abs() < 0.2, "boosted white is {boosted}");
}

/// An IEEE half float as f32 (normal numbers and zero are all this test reads).
fn half(bits: u16) -> f32 {
    let exponent = ((bits >> 10) & 0x1f) as i32;
    let mantissa = (bits & 0x3ff) as f32 / 1024.0;
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    if exponent == 0 { sign * mantissa * 2f32.powi(-14) } else { sign * (1.0 + mantissa) * 2f32.powi(exponent - 15) }
}
