//! Patches: a node graph a clip can play instead of a built-in generator.
//! Plain data plus the compiler that turns the graph into one WGSL function,
//! `gen(uv, t)`, which the renderer draws like any generator.
//!
//! Every node is a WGSL function of `uv`, and a wire is a function call: a
//! node reads an input by calling it, at any `uv` and as often as it likes.
//! On the output and in pictures, a node read more than once a pixel is drawn
//! into a texture of its own first and its readers sample that (`Patch::passes`,
//! `compile_with_passes`); a graph with no such node is one shader (`compile`).
//!
//! The node convention, which shader nodes are written in and the built-in
//! generators and effects are adapted to (`define`): WGSL that defines
//! `fn node(uv: vec2f) -> vec3f`. It reads its inputs with `in_a(uv)` and
//! `in_b(uv)`, may use `u.time`, `u.beat`, `u.aspect` and `u.audio` (bass,
//! mid, high in x, y, z) and `camera(uv, fill, mirror)`, and declares each
//! parameter on a line of its own, `uniform name: f32 = 0.5;`, then uses it
//! by name. Parameters are 0..1; a comment after the line gives the range the shader sees instead,
//! `uniform rings: f32 = 6; // 2..16 step 1` (the default is then in that range too).
use crate::{EFFECTS, GENERATORS, Memory, Param, Reading, Signals, Steps};
use serde::{Deserialize, Serialize};

mod compile;
mod define;
mod fork;
mod kit;
mod ramp;
mod templates;

use define::*;

use compile::colours_through_vivid;
pub(crate) use compile::{Drawn, LOOP, PassWay, Remembering, Way};
pub use compile::{MOST_MEDIA, MOST_PASSES, MOST_PAST_RINGS};
pub(crate) use define::{replace, words};
pub use fork::generator_as_shader;
pub use kit::kit_examples;
pub use ramp::{MOST_STOPS, RAMP_BLEND, RAMP_BLENDS, RAMP_STOPS, RampStop, STOP_VALUES, ramp_colour, ramp_port, ramp_stops};
pub use templates::templates;

/// Kind of the node whose input is the patch's picture. Every patch has one.
pub const OUTPUT: &str = "Output";
/// Kind of the node whose WGSL the user writes (`Node::code`).
pub const SHADER: &str = "Shader";
/// Kind of the node that draws the camera (`camera::Feed::Camera`); its WGSL is in `OPERATORS`.
pub const CAMERA_NODE: &str = "Camera";
/// Kind of the node that draws words (`Node::text`) as a Text clip does, into its layer of the patch's media as a
/// Texture node is (user, 2026-12-28: one system for both); listed in `OPERATORS`.
pub const TEXT_NODE: &str = "Text";
/// Kind of the node that shows a picture file or a folder of them (`Node::path`, P3, 2026-11-22); listed in
/// `OPERATORS`. The engine draws it into its layer of the patch's media first (`Engine::patch_media_steps`).
pub const TEXTURE_NODE: &str = "Texture";
/// Kind of the node that plays a video file (`Node::path`, G5a, 2026-11-22) as its clip plays it: started by the
/// clip's launch, held with it, restarted by a retrigger; its own player. Listed in `OPERATORS`, drawn into its
/// layer of the patch's media as a Texture node is.
pub const VIDEO_NODE: &str = "Video";
/// Kind of the node that draws a 3D source (`Node::object`, G5b, 2026-11-23) with its presets, as a 3D clip of it
/// would on the patch's layer, into its layer of the patch's media, so 3D goes through patch effects.
pub const OBJECT_NODE: &str = "3D object";
/// Kind of the node that colours a picture by its brightness (G2, 2026-11-22); listed in `OPERATORS`. Unwired,
/// it draws its colours across the frame (`emit`).
pub const RAMP_NODE: &str = "Ramp";
/// Kind of the node that shows what was wired into it one frame ago (user, 2026-12-28), so wires may run in a loop
/// through it; listed in `OPERATORS`. The one node drawn before its input (`Patch::drawn`, `Patch::remembering`).
pub const LAST_FRAME_NODE: &str = "Last frame";
/// The field kit's Bands: with nothing wired in, its input reads a grey across the frame as a Ramp's does (`emit`).
pub(crate) const BANDS_NODE: &str = "Bands";
/// The field kit (G3) among `OPERATORS`: the editor's library keeps them in a folder of their own.
pub const FIELD_KIT: [&str; 10] = ["Noise", "Shape", "Linear", "Distance", "Angle", BANDS_NODE, "Remap", "Value", "Beat", "Audio"];
/// Parameters a patch can have over all its nodes: the size of `u.q` in the pass uniform. 32 ran out
/// at five generators (about seven values each); 128 costs 384 bytes more per pass.
pub const PATCH_PARAMS: usize = 128;

/// Built-in nodes written in the node convention: name, what it does (the Info View and the
/// agent's brief show it), WGSL. A show file refers to them by name, like generators and effects.
pub const OPERATORS: &[(&str, &str, &str)] = &[
    (
        "Mix",
        "Crossfades from input a to input b; Amount 0 is all a, 1 all b.",
        "uniform amount: f32 = 0.5;
fn node(uv: vec2f) -> vec3f { return mix(in_a(uv), in_b(uv), amount); }",
    ),
    ("Add", "Adds b's light to a's; white lines over a picture stay white.", "fn node(uv: vec2f) -> vec3f { return in_a(uv) + in_b(uv); }"),
    (
        "Screen",
        "Lightens like two projectors on one wall: b brightens a and nothing gets darker, softer than Add.",
        "fn node(uv: vec2f) -> vec3f { return 1.0 - (1.0 - in_a(uv)) * (1.0 - in_b(uv)); }",
    ),
    ("Lighten", "The brighter of a and b at each pixel.", "fn node(uv: vec2f) -> vec3f { return max(in_a(uv), in_b(uv)); }"),
    // `last_frame` and `since_last` come from `emit`; it never names `in_a`, which would call its input now
    (
        LAST_FRAME_NODE,
        "Its input one frame ago: the only node a loop of wires may run through. Lighten it over a live picture, change \
         that (Transform, Blur, Hue) and wire the result back in here, so each frame changes the last. Fade dims it as \
         it goes round, 0 never; black in thumbnails.",
        "uniform fade: f32 = 0.3;
fn node(uv: vec2f) -> vec3f { return last_frame(uv) * exp(-30.0 * fade * fade * since_last()); }",
    ),
    (
        "Subtract",
        "Takes b's light away from a: white parts of b cut black holes in a.",
        "fn node(uv: vec2f) -> vec3f { return max(in_a(uv) - in_b(uv), vec3f(0.0)); }",
    ),
    (
        "Multiply",
        "a shows only where b is bright: b tints and masks a (white b leaves a alone, black b hides it).",
        "fn node(uv: vec2f) -> vec3f { return in_a(uv) * in_b(uv); }",
    ),
    (
        "Darken",
        "The darker of a and b at each pixel: b's black parts cut into a.",
        "fn node(uv: vec2f) -> vec3f { return min(in_a(uv), in_b(uv)); }",
    ),
    (
        "Difference",
        "How far a and b differ: the same picture twice is black, white over a picture inverts it.",
        "fn node(uv: vec2f) -> vec3f { return abs(in_a(uv) - in_b(uv)); }",
    ),
    (
        "Overlay",
        "b lays its contrast over a: b's light parts brighten a, its dark parts darken it, its mid grey leaves a alone.",
        "fn node(uv: vec2f) -> vec3f {
    let a = in_a(uv);
    let b = in_b(uv);
    return select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, a < vec3f(0.5));
}",
    ),
    (
        "Luma key",
        "b over a wherever b is brighter than Threshold, so b's black parts show a; Soft blurs the cut.",
        "uniform threshold: f32 = 0.1;
uniform soft: f32 = 0.1;
fn node(uv: vec2f) -> vec3f {
    let b = in_b(uv);
    let key = smoothstep(threshold, threshold + soft + 0.001, dot(b, vec3f(0.2126, 0.7152, 0.0722)));
    return mix(in_a(uv), b, key);
}",
    ),
    (
        "Mask",
        "a cut out by b's brightness: a shows where b is white and goes black where b is black; Amount 0 leaves a whole.",
        "uniform amount: f32 = 1.0;
fn node(uv: vec2f) -> vec3f {
    let a = in_a(uv);
    return mix(a, a * dot(in_b(uv), vec3f(0.2126, 0.7152, 0.0722)), amount);
}",
    ),
    (
        "Transform",
        "Moves, turns and zooms a; Zoom 0.5 is life size, 0 a quarter, 1 four times; X and Y move it.",
        "uniform zoom: f32 = 0.5;
uniform rotate: f32 = 0.0;
uniform x: f32 = 0.5;
uniform y: f32 = 0.5;
fn node(uv: vec2f) -> vec3f {
    // zoom 0.5 is life size, 0 a quarter, 1 four times
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0) * pow(4.0, 1.0 - 2.0 * zoom);
    let angle = rotate * 6.28318;
    let turned = vec2f(q.x * cos(angle) - q.y * sin(angle), q.x * sin(angle) + q.y * cos(angle));
    return in_a(turned / vec2f(u.aspect, 1.0) + vec2f(1.0 - x, 1.0 - y));
}",
    ),
    (
        "Displace",
        "a pushed around by b's brightness: bright parts of b move a towards Angle, dark parts away; Amount how far.",
        "uniform amount: f32 = 0.3;
uniform angle: f32 = 0; // 0..360
fn node(uv: vec2f) -> vec3f {
    let push = dot(in_b(uv), vec3f(0.2126, 0.7152, 0.0722)) - 0.5;
    let way = vec2f(cos(radians(angle)), sin(radians(angle))) / vec2f(u.aspect, 1.0);
    return in_a(uv + way * push * amount * 0.4);
}",
    ),
    (
        "Adjust",
        "Brightness (-1 to 1), Contrast and Saturation (1 leaves the picture as it is, 0 flat grey or no colour, 2 double).",
        "uniform brightness: f32 = 0; // -1..1
uniform contrast: f32 = 1; // 0..2
uniform saturation: f32 = 1; // 0..2
fn node(uv: vec2f) -> vec3f {
    let c = (in_a(uv) - 0.5) * contrast + 0.5 + brightness;
    let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    return max(mix(vec3f(grey), c, saturation), vec3f(0.0));
}",
    ),
    (
        "Levels",
        "Sets the picture's black and white points: below Black is black, above White is white, Gamma bends the middle.",
        "uniform black: f32 = 0.0;
uniform white: f32 = 1.0;
uniform gamma: f32 = 1; // 0.25..4
fn node(uv: vec2f) -> vec3f {
    let spread = clamp((in_a(uv) - black) / max(white - black, 0.001), vec3f(0.0), vec3f(1.0));
    return pow(spread, vec3f(1.0 / gamma));
}",
    ),
    (
        "Posterize",
        "Fewer shades: each colour channel in Levels flat bands, a cartoon or 8-bit look.",
        "uniform levels: f32 = 4; // 2..16 step 1
fn node(uv: vec2f) -> vec3f { return min(floor(in_a(uv) * levels) / (levels - 1.0), vec3f(1.0)); }",
    ),
    (
        "Tint",
        "Colours a white picture: each of Red, Green and Blue scales that channel (1 keeps it, 0 removes it).",
        "uniform red: f32 = 1.0;
uniform green: f32 = 1.0;
uniform blue: f32 = 1.0;
fn node(uv: vec2f) -> vec3f { return in_a(uv) * vec3f(red, green, blue); }",
    ),
    (
        "Channel",
        "One part of a's colour as a grey: Channel 0 red, 1 green, 2 blue, 3 brightness, 4 hue, 5 saturation.",
        "uniform channel: f32 = 3; // 0..5 step 1
fn node(uv: vec2f) -> vec3f {
    let c = clamp(in_a(uv), vec3f(0.0), vec3f(1.0));
    let most = max(c.r, max(c.g, c.b));
    let spread = most - min(c.r, min(c.g, c.b));
    // hue as a turn of the wheel from red, the usual hexagon split
    var hue = 0.0;
    if (spread > 0.0001) {
        if (most == c.r) {
            hue = fract((c.g - c.b) / spread / 6.0 + 1.0);
        } else if (most == c.g) {
            hue = ((c.b - c.r) / spread + 2.0) / 6.0;
        } else {
            hue = ((c.r - c.g) / spread + 4.0) / 6.0;
        }
    }
    let parts = array<f32, 6>(c.r, c.g, c.b, dot(c, vec3f(0.2126, 0.7152, 0.0722)), hue, spread / max(most, 0.0001));
    return vec3f(parts[u32(clamp(channel, 0.0, 5.0))]);
}",
    ),
    // The field kit (G3): small sources of greys and nodes that turn a grey into another, each reading its input once
    // at its own pixel so a chain of them compiles to one shader without passes (`samples`). Moving the picture
    // round (Kaleido, Polar, Tile, Displace, Transform) is left to the effects and operators that do it already.
    (
        "Noise",
        "Grey clouds: Scale is how many across, Period how large each is, Octaves adds finer detail (each Spread times finer, \
         Gain as strong), Speed how fast they change. Kind 0 soft, 1 Perlin, 2 ridges, 3 cells, 4 random squares; Seed \
         another pattern. Exponent darkens the middle, Amplitude is contrast, Offset brightness, Colour 1 a noise per \
         channel. X, Y, Rotate and Stretch place it, Z steps through it, Drift scrolls it.",
        include_str!("patch/noise.wgsl"),
    ),
    (
        "Shape",
        "A white shape on black in the middle: Size, Roundness (1 a circle, 0 a square), Outline (0 filled, more a ring \
         or frame that thick), Stretch (towards a long thin line).",
        "uniform size: f32 = 0.5;
uniform roundness: f32 = 1.0;
uniform outline: f32 = 0.0;
uniform stretch: f32 = 0.0;
fn node(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let s = 0.05 + size * 0.45;
    let half = vec2f(s * (1.0 + stretch * 5.0), s * (1.0 - stretch * 0.9));
    let r = roundness * min(half.x, half.y);
    let q = abs(p) - half + r;
    var d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
    d = select(d, abs(d) - outline * 0.1, outline > 0.0);
    return vec3f(1.0 - smoothstep(-0.002, 0.002, d));
}",
    ),
    (
        "Linear",
        "A grey from black to white across the frame, towards Angle (0 left to right). Wire it into Bands for stripes.",
        "uniform angle: f32 = 0; // 0..360
fn node(uv: vec2f) -> vec3f {
    let a = radians(angle);
    let dir = vec2f(cos(a), sin(a));
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // corner to corner along the direction is 0 to 1 at any angle
    let reach = 0.5 * (abs(dir.x) * u.aspect + abs(dir.y));
    return vec3f(dot(p, dir) / reach * 0.5 + 0.5);
}",
    ),
    (
        "Distance",
        "How far each pixel is from a centre at X and Y: black there, white at the farthest corner. Drift lets the \
         centre wander (below 0 the other way round). Wire it into Bands for rings.",
        "uniform x: f32 = 0.5;
uniform y: f32 = 0.5;
uniform drift: f32 = 0; // -1..1
fn node(uv: vec2f) -> vec3f {
    let wander = drift * 0.3 * vec2f(sin(u.time * 0.31), cos(u.time * 0.23));
    let centre = (vec2f(x, y) - 0.5) * vec2f(u.aspect, 1.0) + wander;
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    return vec3f(length(p - centre) / (0.5 * length(vec2f(u.aspect, 1.0))));
}",
    ),
    (
        "Angle",
        "The angle round the middle as a grey, black to white once round. Twist curls it into a spiral, Spin turns it \
         (turns a second). Wire it into Bands for spokes or spiral arms.",
        "uniform twist: f32 = 0; // -2..2
uniform spin: f32 = 0; // -1..1
fn node(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = max(length(p), 0.0001);
    return vec3f(fract(atan2(p.y, p.x) / 6.2831853 + 0.5 + twist * log(r) - u.time * spin));
}",
    ),
    (
        BANDS_NODE,
        "Turns a grey into repeating white bands: Count is how many from black to white, Speed moves them (bands a \
         second), Width how much of each is white, Soft how soft their edges are (1 a smooth wave). With nothing wired \
         in it makes stripes across the frame.",
        "uniform count: f32 = 8; // 1..64 step 1
uniform speed: f32 = 0; // -4..4
uniform width: f32 = 0.5;
uniform soft: f32 = 0.1;
fn node(uv: vec2f) -> vec3f {
    let grey = dot(in_a(uv), vec3f(0.2126, 0.7152, 0.0722));
    let wave = sin((grey * count - u.time * speed) * 6.2831853);
    let edge = 1.0 - 2.0 * width;
    let s = max(soft, 0.001);
    return vec3f(smoothstep(edge - s, edge + s, wave));
}",
    ),
    (
        "Remap",
        "Remaps the picture's brightness to a grey on a soft S curve: below Low is black, above High white; Invert turns \
         it round.",
        "uniform low: f32 = 0.0;
uniform high: f32 = 1.0;
uniform invert: f32 = 0; // 0..1 step 1
fn node(uv: vec2f) -> vec3f {
    let grey = dot(in_a(uv), vec3f(0.2126, 0.7152, 0.0722));
    let t = clamp((grey - low) / max(high - low, 0.001), 0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    return vec3f(mix(s, 1.0 - s, invert));
}",
    ),
    // signals as greys, so a mapped knob, the beat or the music drives anything a grey goes into (a Mask, a Mix's b)
    (
        "Value",
        "A flat grey of Level everywhere: map or modulate Level to drive what it is wired into.",
        "uniform level: f32 = 0.5;
fn node(uv: vec2f) -> vec3f { return vec3f(level); }",
    ),
    (
        "Beat",
        "A grey that moves with the beat, once every Every (a quarter beat to four bars): Shape 0 rises, 1 a hit fading \
         out, 2 a sine.",
        "uniform every: f32 = 2; // 0..6 step 1
uniform shape: f32 = 1; // 0..2 step 1
fn node(uv: vec2f) -> vec3f {
    // a quarter beat, half, 1, 2, then 1, 2 and 4 bars
    let phase = fract(u.beat / in_bars(exp2(every - 2.0)));
    let fading = (1.0 - phase) * (1.0 - phase) * (1.0 - phase);
    let wave = 0.5 - 0.5 * cos(phase * 6.2831853);
    return vec3f(select(select(wave, fading, shape < 1.5), phase, shape < 0.5));
}",
    ),
    (
        "Audio",
        "The music's level as a grey: Band 0 bass, 1 mid, 2 high; Gain scales it. Black with no sound coming in.",
        "uniform band: f32 = 0; // 0..2 step 1
uniform gain: f32 = 1; // 0..4
fn node(uv: vec2f) -> vec3f {
    let level = select(select(u.audio.z, u.audio.y, band < 1.5), u.audio.x, band < 0.5);
    return vec3f(clamp(level * gain, 0.0, 1.0));
}",
    ),
    // its values are a Text clip's (`TEXT_PARAMS`, in that order), read by the step drawing its words, as Texture's
    (
        TEXT_NODE,
        "Its words on black with a Text clip's settings (`text`: words, font, align, colour, motion, advance, flash), white \
         to start with; X and Y place them, Size is a line's height (0.5 is a quarter of the frame), Tracking spaces the \
         letters, Outline hollows them to a line, Spacing sets the lines apart (0.5 is the font's own). Wire it into other \
         nodes to colour, warp or mask it.",
        "uniform size: f32 = 0.35;
uniform tracking: f32 = 0.1;
uniform x: f32 = 0.5;
uniform y: f32 = 0.5;
uniform outline: f32 = 0.0;
uniform spacing: f32 = 0.5;
fn node(uv: vec2f) -> vec3f { return patch_media_at(uv, MEDIA_LAYER); }",
    ),
    // `camera` is in every patch's shader (`CAMERA` in lib.rs); its parameters are `CAMERA_PARAMS`
    (
        CAMERA_NODE,
        "The live camera; Fill 1 crops it to fill the frame, 0 fits it whole; Mirror flips it like a mirror.",
        "uniform fill: f32 = 1.0;
uniform mirror: f32 = 1.0;
fn node(uv: vec2f) -> vec3f { return camera(uv, fill, mirror); }",
    ),
    // its values are an Image clip's (`IMAGE_PARAMS`, in that order), read by the step drawing its picture, not
    // by its WGSL; `MEDIA_LAYER` becomes its layer of the patch's media in `emit`
    (
        TEXTURE_NODE,
        "A picture file, or a folder of them that steps on the beat: Size 0.5 fits the whole picture, X and Y place \
         its centre, Turn turns it, Every is how long each picture of a folder shows.",
        "uniform size: f32 = 0.5;
uniform x: f32 = 0.5;
uniform y: f32 = 0.5;
uniform turn: f32 = 0.0;
uniform every: f32 = 0.5;
fn node(uv: vec2f) -> vec3f { return patch_media_at(uv, MEDIA_LAYER); }",
    ),
    (
        VIDEO_NODE,
        "A video file, playing as the clip the patch is in plays: from its start when the clip is launched, held with \
         it, again from the start on a retrigger, looping at its end.",
        "fn node(uv: vec2f) -> vec3f { return patch_media_at(uv, MEDIA_LAYER); }",
    ),
    (
        OBJECT_NODE,
        "A 3D source of the show with its presets, as a 3D clip of it shows it, on black, but for its Post-Processing \
         rows: wire it into effects to put 3D through them. Pick the source in the node's inspector; one that is \
         deleted draws black.",
        "fn node(uv: vec2f) -> vec3f { return patch_media_at(uv, MEDIA_LAYER); }",
    ),
    // with nothing wired in its input reads grey from black at the left to white at the right (`emit`), so
    // alone it draws its colours across the frame: what a generator's colour input looks up
    (
        RAMP_NODE,
        "Colours the picture by its brightness, as Blender's Color Ramp: each stop is a colour at a place from black (0) \
         to white (1), and the brightness between two stops takes the colours between them (Blend: Constant, Linear or \
         Ease). 2 to 8 stops. With nothing wired in, its colours run across the frame: wire that into a generator's \
         colour input to colour the generator (where it has a Colour, turn that up).",
        ramp::RAMP_CODE,
    ),
];

/// What a node of `kind` does, for people (the Info View); empty for the output and a shader node.
/// Operators have one text for people and the Agent.
pub fn about(kind: &str) -> &'static str {
    GENERATORS
        .iter()
        .find(|def| def.name == kind)
        .map(|def| def.about)
        .or_else(|| EFFECTS.iter().find(|def| def.name == kind).map(|def| def.about))
        .unwrap_or_else(|| look(kind))
}

/// What a node of `kind` does, as the Agent's brief describes it.
pub fn look(kind: &str) -> &'static str {
    GENERATORS
        .iter()
        .find(|def| def.name == kind)
        .map(|def| def.look)
        .or_else(|| EFFECTS.iter().find(|def| def.name == kind).map(|def| def.look))
        .or_else(|| OPERATORS.iter().find(|(name, _, _)| *name == kind).map(|(_, look, _)| *look))
        .unwrap_or_default()
}

/// What a new shader node starts with.
const SHADER_TEMPLATE: &str = "// WGSL that defines node(uv). in_a(uv) and in_b(uv) read the inputs,
// u.time, u.beat, u.aspect and u.audio (bass, mid, high) are there to use, and every
// uniform line becomes a slider from 0 to 1, or over a range: `// 2..16 step 1`.
uniform amount: f32 = 0.5;
fn node(uv: vec2f) -> vec3f {
    let wave = sin(uv.y * 40.0 + u.time * 2.0) * 0.05 * amount;
    return in_a(uv + vec2f(wave, 0.0));
}";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Patch {
    pub nodes: Vec<Node>,
    pub wires: Vec<Wire>,
    /// Two stored looks and the blend between them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<Snapshots>,
}

/// Every parameter value of a patch at one moment, by node id, in each node's port order.
pub type Snapshot = std::collections::BTreeMap<u32, Vec<f32>>;

/// Snapshots A and B and the blend between them (0 = A, 1 = B). The blend is a port like a node's,
/// so it can be shown in Perform, mapped and modulated like any parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Snapshots {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<Snapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Snapshot>,
    pub blend: Port,
}

impl Default for Snapshots {
    fn default() -> Snapshots {
        Snapshots { a: None, b: None, blend: Port::new(0.0) }
    }
}

/// What Perform calls the snapshot blend unless the user renamed it.
pub const BLEND_NAME: &str = "Blend A → B";

impl Snapshots {
    /// The value port `port` of node `node` has at blend `t`: where both snapshots hold it and it
    /// differs, part of the way from A to B; else None (the port's own value stands).
    pub fn value(&self, node: u32, port: usize, t: f32) -> Option<f32> {
        let a = *self.a.as_ref()?.get(&node)?.get(port)?;
        let b = *self.b.as_ref()?.get(&node)?.get(port)?;
        (a != b).then(|| a + (b - a) * t.clamp(0.0, 1.0))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Node {
    /// Unique in its patch; wires refer to it.
    pub id: u32,
    /// `OUTPUT`, `SHADER`, or the name of a generator, effect or operator.
    pub kind: String,
    /// Where it sits in the editor.
    pub pos: [f32; 2],
    /// Its parameters, in the order its definition declares them.
    #[serde(default)]
    pub ports: Vec<Port>,
    /// The WGSL of a shader node, in the node convention.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// A Text node's words, font and the rest (`TEXT_NODE`), as a Text clip's. Not in `shape_hash`, as `path`. None in
    /// files from before 2026-12-28, whose words are in `code` until `mend_text` moves them here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<crate::Text>,
    /// Passes its first input straight through (a node without inputs then draws black).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
    /// What the user named it; its parameters are called after it in Perform. None: its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The picture file or folder a Texture node shows (`TEXTURE_NODE`): media, so relink and Collect follow it.
    /// Not in `shape_hash`, since no shader reads it: a relink builds nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The 3D source (`Show::objects` by id) a 3D object node draws (`OBJECT_NODE`); one that is gone draws black,
    /// as a 3D clip's does. Not in `shape_hash`, as `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<u32>,
    /// The camera a Camera node shows (`CAMERA_NODE`), by name as `cameras` lists it; None is the one Settings
    /// chose. A patch shows one camera: its first Camera node's. Not in `shape_hash`, as `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// One parameter of a node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Port {
    pub param: Param,
    /// Shown as a slider on the clip in Perform.
    #[serde(default)]
    pub exposed: bool,
    /// The name it has in Perform, when the user renamed it there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Shown as a value box on the node in the editor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_node: bool,
}

impl Port {
    pub fn new(value: f32) -> Port {
        Port { param: Param::new(value), exposed: false, label: None, on_node: false }
    }
}

/// The picture of node `from` feeds input `input` (0 is `in_a`, 1 is `in_b`) of node `to`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Wire {
    pub from: u32,
    pub to: u32,
    pub input: usize,
}

impl Node {
    /// A node of `kind` with its parameters at their defaults.
    pub fn new(id: u32, kind: &str, pos: [f32; 2]) -> Node {
        let mut node = Node {
            id,
            kind: kind.into(),
            pos,
            ports: Vec::new(),
            code: if kind == SHADER { SHADER_TEMPLATE.into() } else { String::new() },
            text: (kind == TEXT_NODE).then(|| crate::Text::white("FRAKTVRED".into())),
            bypass: false,
            name: None,
            path: None,
            object: None,
            device: None,
        };
        node.sync();
        node
    }

    /// `Clip::mend`'s part for a Text node: words in `code`, where files from before 2026-12-28 have them, move
    /// into `text`, white in Russo One as they were drawn, and values that came since get their ports.
    pub(crate) fn mend_text(&mut self) {
        if self.kind == TEXT_NODE {
            // `sync` reads the node's code, too slow for every frame's mend
            if self.ports.len() < crate::TEXT_PARAMS.len() {
                self.sync();
            }
            let words = std::mem::take(&mut self.code);
            self.text.get_or_insert_with(|| crate::Text::white(words)).mend();
        }
    }

    /// `Clip::mend`'s part for a Noise node of before 2026-12-28, which had three values: the later ones get their
    /// ports, at rest, so it draws as it did. By count, as reading the definition is too slow for every frame's mend.
    pub(crate) fn mend_noise(&mut self) {
        if self.kind == "Noise" && self.ports.len() == 3 {
            self.sync();
        }
    }

    /// Name and default of each parameter the node's definition declares.
    pub fn params(&self) -> Vec<(String, f32)> {
        define(self).params.into_iter().map(|(_, name, default, _)| (name, default)).collect()
    }

    /// How each parameter reads, in the order of `params`.
    pub fn readings(&self) -> Vec<Reading> {
        define(self).params.into_iter().map(|(_, _, _, reading)| reading).collect()
    }

    /// What is wrong with a `uniform` line of a shader node's code: its line (from 1) and why.
    pub fn problem(&self) -> Option<(usize, String)> {
        define(self).problem
    }

    /// Whether parameter `index` changes nothing at these values: its generator's or effect's `idle`.
    pub fn idle(&self, index: usize, values: &[f32]) -> bool {
        EFFECTS.iter().find(|def| def.name == self.kind).is_some_and(|def| def.idle(index, values))
            || GENERATORS.iter().find(|def| def.name == self.kind).is_some_and(|def| def.idle(index, values))
    }

    /// Whether this build has its kind; a node of a kind it does not have draws black.
    pub fn known(&self) -> bool {
        [OUTPUT, SHADER].contains(&self.kind.as_str())
            || OPERATORS.iter().any(|(name, _, _)| *name == self.kind)
            || EFFECTS.iter().any(|def| def.name == self.kind)
            || GENERATORS.iter().any(|def| def.name == self.kind)
    }

    /// What it does, for the Info View: a generator's or effect's `look`, an operator's line.
    pub fn about(&self) -> &'static str {
        about(&self.kind)
    }

    /// What the editor and Perform call it: its own name, else its kind.
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.kind)
    }

    /// How many inputs the node reads: 0, 1 (`in_a`) or 2 (`in_b` as well).
    pub fn inputs(&self) -> usize {
        // a generator that colours through `vivid` takes a picture to colour it with (`emit`)
        if colours_through_vivid(&self.kind) || self.kind == LAST_FRAME_NODE {
            return 1;
        }
        let words = words(&define(self).code);
        let reads = |name: &str| words.iter().any(|(word, field)| word == name && !field);
        if reads("in_b") {
            2
        } else if reads("in_a") {
            1
        } else {
            0
        }
    }

    /// Bring `ports` in line with the parameters the definition declares,
    /// after the code of a shader node changed. Ports keep their place, so
    /// a renamed parameter keeps its value.
    pub fn sync(&mut self) {
        let params = self.params();
        self.ports.truncate(params.len());
        for (_, default) in &params[self.ports.len()..] {
            self.ports.push(Port::new(*default));
        }
    }

    /// Give a shader node new code. A parameter keeps its port (value, modulation, its place in
    /// Perform) by name, so a `uniform` line added or removed above it does not hand its settings
    /// to another parameter; one renamed in place keeps its port by position.
    pub fn set_code(&mut self, code: String) {
        let old: Vec<(String, Port)> = self.params().into_iter().map(|(name, _)| name).zip(std::mem::take(&mut self.ports)).collect();
        self.code = code;
        let new = self.params();
        self.ports = new
            .iter()
            .enumerate()
            .map(|(index, (name, default))| {
                let by_name = old.iter().find(|(had, _)| had == name);
                let renamed = old.get(index).filter(|(had, _)| !new.iter().any(|(name, _)| name == had));
                by_name.or(renamed).map_or_else(|| Port::new(*default), |(_, port)| port.clone())
            })
            .collect();
    }
}

impl Patch {
    /// What a new patch clip plays: a Plasma into the output.
    pub fn starter() -> Patch {
        let mut patch = Patch { nodes: vec![Node::new(1, OUTPUT, [420.0, 60.0])], ..Patch::default() };
        let plasma = patch.add("Plasma", [60.0, 60.0]);
        patch.connect(plasma, 1, 0);
        patch
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// Add a node of `kind`; returns its id.
    pub fn add(&mut self, kind: &str, pos: [f32; 2]) -> u32 {
        let id = self.nodes.iter().map(|node| node.id).max().unwrap_or(0) + 1;
        self.nodes.push(Node::new(id, kind, pos));
        id
    }

    /// Remove a node and its wires. The output node stays.
    pub fn remove(&mut self, id: u32) {
        if self.node(id).is_none_or(|node| node.kind == OUTPUT) {
            return;
        }
        self.nodes.retain(|node| node.id != id);
        self.wires.retain(|wire| wire.from != id && wire.to != id);
    }

    /// Wire `from` into input `input` of `to`, replacing what was wired there.
    pub fn connect(&mut self, from: u32, to: u32, input: usize) {
        self.disconnect(to, input);
        self.wires.push(Wire { from, to, input });
    }

    pub fn disconnect(&mut self, to: u32, input: usize) {
        self.wires.retain(|wire| wire.to != to || wire.input != input);
    }

    /// The node wired into input `input` of `node`.
    pub fn source(&self, node: u32, input: usize) -> Option<&Node> {
        self.wires.iter().find(|wire| wire.to == node && wire.input == input).and_then(|wire| self.node(wire.from))
    }

    /// The parameters exposed to Perform, each with a name saying whose it is; the snapshot blend
    /// comes last, so adding it never renumbers the mappings of the others.
    pub fn exposed(&mut self) -> Vec<(String, &mut Param)> {
        let mut exposed: Vec<(String, &mut Param)> = self
            .nodes
            .iter_mut()
            .flat_map(|node| {
                let names = node.params();
                let kind = node.title().to_string();
                node.ports
                    .iter_mut()
                    .zip(names)
                    .filter(|(port, _)| port.exposed)
                    .map(move |(port, (name, _))| (port.label.clone().unwrap_or_else(|| format!("{kind}: {name}")), &mut port.param))
            })
            .collect();
        if let Some(blend) = self.snapshots.as_mut().map(|snapshots| &mut snapshots.blend).filter(|blend| blend.exposed) {
            exposed.push((blend.label.clone().unwrap_or_else(|| BLEND_NAME.into()), &mut blend.param));
        }
        exposed
    }

    /// The default and the reading of each parameter `exposed` lists, in its order.
    pub fn exposed_readings(&self) -> Vec<(f32, Reading)> {
        let mut found: Vec<(f32, Reading)> = self
            .nodes
            .iter()
            .flat_map(|node| {
                let params = define(node).params;
                node.ports
                    .iter()
                    .zip(params)
                    .filter(|(port, _)| port.exposed)
                    .map(|(_, (_, _, default, reading))| (default, reading))
                    .collect::<Vec<_>>()
            })
            .collect();
        if self.snapshots.as_ref().is_some_and(|snapshots| snapshots.blend.exposed) {
            found.push((0.0, Reading::Plain));
        }
        found
    }

    /// What is wrong at each node that a compile does not refuse: a kind this build does not have,
    /// parameters past the `PATCH_PARAMS` the shader has room for, a wire loop through it. By node id.
    pub fn faults(&self) -> Vec<(u32, String)> {
        let mut faults = Vec::new();
        let mut slot = 0;
        for node in &self.nodes {
            if !node.known() {
                faults.push((node.id, format!("This build has no {} node; it draws black", node.kind)));
            }
            let past = (slot + node.ports.len()).saturating_sub(PATCH_PARAMS.max(slot));
            if past > 0 {
                let names: Vec<String> = node.params().into_iter().rev().take(past).rev().map(|(name, _)| name).collect();
                faults.push((node.id, format!("A patch has room for {PATCH_PARAMS} parameters: {} hold their default", names.join(", "))));
            }
            slot += node.ports.len();
            if self.reaches(node.id, node.id) {
                faults.push((node.id, "The wires form a loop through this node".into()));
            }
        }
        faults
    }

    /// Whether a wire from `from` into `to` would close a loop with no Last frame node in it, which no patch compiles.
    pub fn would_loop(&self, from: u32, to: u32) -> bool {
        !self.node(to).is_some_and(|node| node.kind == LAST_FRAME_NODE) && (from == to || self.reaches(to, from))
    }

    /// Whether the picture of `from` reaches `to` along wires in the same frame, one wire at least: a wire into a
    /// Last frame node brings it only to the next.
    fn reaches(&self, from: u32, to: u32) -> bool {
        let next_frame = |id: u32| self.node(id).is_some_and(|node| node.kind == LAST_FRAME_NODE);
        let mut seen = Vec::new();
        let mut open = vec![from];
        while let Some(at) = open.pop() {
            for wire in self.wires.iter().filter(|wire| wire.from == at && !next_frame(wire.to)) {
                if wire.to == to {
                    return true;
                }
                if !seen.contains(&wire.to) {
                    seen.push(wire.to);
                    open.push(wire.to);
                }
            }
        }
        false
    }

    /// How many parameter slots the nodes take, against `PATCH_PARAMS`.
    pub fn slots(&self) -> usize {
        self.nodes.iter().map(|node| node.ports.len()).sum()
    }

    /// Every parameter value now, as a snapshot.
    pub fn snapshot(&self) -> Snapshot {
        self.nodes.iter().map(|node| (node.id, node.ports.iter().map(|port| port.param.value).collect())).collect()
    }

    /// Store the values now as snapshot A (`b` false) or B.
    pub fn store(&mut self, b: bool) {
        let now = Some(self.snapshot());
        let snapshots = self.snapshots.get_or_insert_with(Snapshots::default);
        if b { snapshots.b = now } else { snapshots.a = now }
    }

    /// Set the blend to `t` and write the values it gives into the nodes, so the editor shows the
    /// look the output plays. With only A stored, any `t` goes to A; B alone goes to B.
    pub fn go_to(&mut self, t: f32) {
        let Some(snapshots) = &mut self.snapshots else { return };
        snapshots.blend.param.value = t.clamp(0.0, 1.0);
        let (a, b) = (snapshots.a.as_ref(), snapshots.b.as_ref());
        for node in &mut self.nodes {
            for (index, port) in node.ports.iter_mut().enumerate() {
                let stored = |snapshot: Option<&Snapshot>| snapshot.and_then(|s| s.get(&node.id)?.get(index).copied());
                let (x, y) = match (stored(a), stored(b)) {
                    (Some(x), Some(y)) => (x, y),
                    (Some(x), None) => (x, x),
                    (None, Some(y)) => (y, y),
                    (None, None) => continue,
                };
                port.param.value = x + (y - x) * t.clamp(0.0, 1.0);
            }
        }
    }

    /// This frame's value of every parameter, in the order `compile` numbers them: node by node.
    pub fn values(&self, signals: &Signals) -> [f32; PATCH_PARAMS] {
        let mut values = [0.0; PATCH_PARAMS];
        let blend = self.blend_at(signals);
        let ports = self.nodes.iter().flat_map(|node| node.ports.iter().enumerate().map(move |(index, port)| (node.id, index, port)));
        for (value, (node, index, port)) in values.iter_mut().zip(ports) {
            *value = blended(blend, node, index, port, signals);
        }
        values
    }

    /// This frame's value of port `index` of `node`, as `values` has it, for a media node whose step reads its
    /// values itself. None past its ports.
    pub(crate) fn port_at(&self, node: &Node, index: usize, signals: &Signals) -> Option<f32> {
        node.ports.get(index).map(|port| blended(self.blend_at(signals), node.id, index, port, signals))
    }

    /// The snapshots and how far the blend between them is. It runs per frame, so a modulated or mapped blend
    /// moves every value at once.
    fn blend_at(&self, signals: &Signals) -> Option<(&Snapshots, f32)> {
        self.snapshots.as_ref().map(|snapshots| (snapshots, snapshots.blend.param.at(signals)))
    }
}

/// The value of `port`, port `index` of node `node`, with the snapshots' `blend` (`Patch::blend_at`) under its modulation.
fn blended(blend: Option<(&Snapshots, f32)>, node: u32, index: usize, port: &Port, signals: &Signals) -> f32 {
    match blend.and_then(|(snapshots, t)| snapshots.value(node, index, t)) {
        Some(blended) => Param { value: blended, ..port.param.clone() }.at(signals),
        None => port.param.at(signals),
    }
}

#[cfg(test)]
mod tests;
