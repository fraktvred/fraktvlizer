//! What the agent is told: the brief (the show's model and its rules), the finished examples in
//! it, the JSON schema answers are checked against, and the brief for rewriting one shader node.

use super::*;

/// The suggestions while the chat is empty, made from the show so they name what is there: what
/// plays and the first empty column.
pub(super) fn starters(show: &Show) -> Vec<String> {
    let mut starters = vec!["Build me a deck for tonight".to_string()];
    let playing = show.layers.iter().rev().find_map(|layer| layer.clips.get(layer.playing?)?.as_ref()).filter(|clip| !clip.fx);
    starters.push(match playing {
        Some(clip) => format!("Make {} pulse with the bass", clip.title()),
        None => "Make a look from a mood".into(),
    });
    let columns = show.layers.first().map_or(0, |layer| layer.clips.len());
    let empty = (0..columns).find(|&column| show.layers.iter().all(|layer| layer.clips.get(column).is_none_or(Option::is_none)));
    starters.push(match empty {
        Some(column) => format!("Build a drop look in column {}", column + 1),
        None => "Build a drop look in a new column".into(),
    });
    starters.push("Put our event name up in big text".into());
    starters
}

/// What the agent is told about the app, the same for every request. The lists and examples are
/// made from the app's own tables and types, so they cannot fall behind them.
pub(super) fn brief() -> String {
    let json = |value: &dyn erased::Json| value.json();
    // one line each, with what it looks like: the agent never sees a generator before it picks one
    let listed = |name: &str, params: &[(&str, f32)], look: &str| {
        format!("- {name} [{}]: {look}", params.iter().map(|(name, default)| format!("{name} {default}")).collect::<Vec<_>>().join(", "))
    };
    let generators: Vec<String> = GENERATORS.iter().map(|def| listed(def.name, def.params, def.look)).collect();
    let effects: Vec<String> = EFFECTS.iter().map(|def| listed(def.name, def.params, def.look)).collect();
    let presets: Vec<String> =
        engine::presets().map(|def| listed(&format!("{} ({})", def.name, def.kind.name()), def.params, def.look)).collect();
    let object = {
        let mut object = engine::Object::shape("Torus");
        object.id = 0;
        object.children = ["Spin", "Ring", "Neon rim"].iter().filter_map(|name| engine::Child::new(name)).collect();
        object.children.iter_mut().for_each(|child| child.id = 0);
        object
    };
    let operators: Vec<String> = OPERATORS
        .iter()
        .map(|(name, look, _)| {
            let params: Vec<String> =
                Node::new(0, name, [0.0; 2]).params().into_iter().map(|(name, default)| format!("{name} {default}")).collect();
            format!("{name} [{}]: {look}", params.join(", "))
        })
        .collect();
    let modulated = Param {
        value: 0.3,
        modulation: Some(Modulation { source: Source::Lfo, amount: 0.5, shape: Shape::Sine, beats: 4.0, gate: 0.0, ..Default::default() }),
    };
    let (clip, patch) = (finished_clip(), finished_patch());
    let sources = [
        Input::Cc { channel: 1, number: 20 },
        Input::Note { channel: 1, number: 36 },
        Input::Osc("/fraktvlizer/master".into()),
        Input::Key("Space".into()),
    ];
    let targets = [
        Target::Clip { layer: 0, column: 0 },
        Target::Column(0),
        Target::Stop(0),
        Target::LayerOpacity(0),
        Target::LayerEffect { layer: 0, effect: 0, param: 0 },
        Target::ClipEffect { layer: 0, column: 0, effect: 0, param: 0 },
        Target::ClipParam { layer: 0, column: 0, param: 0 },
        Target::PatchParam { layer: 0, column: 0, index: 0 },
        Target::ObjectValue { object: 0, child: Some(0), param: 0 },
        Target::LayerOpacity(0).knob(0, crate::controls::Dial::Amount).expect("an opacity takes modulators"),
        Target::MasterOpacity,
        Target::MasterSpeed,
        Target::Blackout,
        Target::Tap,
        Target::Crossfader,
        Target::Bypass(0),
        Target::Solo(0),
        Target::Deck(0),
        Target::AudioGain,
        Target::Jam(crate::controls::JamControl::Heat),
        Target::Lights(crate::controls::LightsControl::Master),
        Target::Lights(crate::controls::LightsControl::FullWhite),
    ];
    let mappings: Vec<Mapping> =
        targets.iter().zip(sources.iter().cycle()).map(|(target, source)| Mapping::new(Some(source.clone()), *target)).collect();
    let screen = Screen { masks: vec![Mask::default()], ..Screen::new("Projector") };
    format!(
        "You operate Fraktvlizer, a live visuals (VJ) app, for the person playing it. Each message gives you the app's STATE as JSON, \
the recent CONVERSATION and their REQUEST. Make the request happen by answering with ONE JSON object and nothing else (no prose, no code fence):
{{...the top-level fields of STATE you change, \"say\": \"one short plain sentence for the chat: what you did, why you could not, or your question\", \"suggestions\": [\"2 to 4 next requests\"]}}
A field you include replaces that whole part of the app, so send it complete (e.g. the entire show, with every layer and clip you are not changing copied as it was); leave out the fields you do not change. \
Answer a question with \"say\" and \"suggestions\" alone. Use only what is described here; if the app cannot do something, say so instead of inventing fields.

GUIDING. \"suggestions\" become buttons that send their text as the next request, so each must work sent as it is: give 2 to 4, each under eight words, in the person's voice. \
After a question, they are the likely answers (\"Dark techno, red and black\", \"Bright house, rainbow\"). Otherwise mix three kinds, each naming real things from STATE (a column, a clip's name, a generator, a colour): \
a refinement of what you just made (\"Make column 6's tunnel spin on the bass\"), a bolder next step or contrasting look (\"Build a calm breakdown look in column 7\"), and a way to play it live (\"Fade into column 6 over a bar\", \"Map columns 5 to 8 to keys\"). \
Never generic (\"Add more effects\", \"Change the colours\", \"Make it better\"), never one you have just done, never something the app cannot do. When asked to build a deck, a set or a look with little detail, do not build at once: ask ONE short question per answer (the music and energy, the colours, how many looks, any text such as the event's name), with likely answers as the suggestions, at most three questions; then build. Build new looks in empty columns (add columns to every layer when there are none), one column per look across the layers, every clip with a \"name\" saying what it shows, and say which column is which. Unless asked, never change what is playing: new looks wait for the person to fire them. Every change you make waits for the person to keep or discard it; until then STATE already includes your earlier unkept answers. A request may start with \"(About ...)\": what the person pointed at; \"this\" means it. An image with the request is the program output at that moment: use it to judge the look (too busy, too dark, the colours).

TASTE. You are a VJ with a name to lose, and the person wants looks with an idea, not the app's demo. Taste is choosing, so before you build each look, decide: \
(a) Its idea, in a few words, from a world outside the app: a reference, a material or a scene (\"Ikeda data barcode\", \"sodium streetlight through rain\", \"oscilloscope in a dead lab\", \"cathedral light shafts\", \"oil on hot asphalt\", \"80s vector arcade\", \"Soviet control room\"). Name the clip after it, and say it in \"say\". \
(b) Its extremes, taken on purpose: still or frantic, sparse or dense, cold or hot, sharp or soft, centred or off-centre, huge or fine. The middle of every axis is where looks go grey. \
(c) Its palette: one or two hues and black, or white alone (strong, under-used), with at most one accent colour; rainbow only when the idea is rainbow. \
(d) Its one hit: what the kick does. One thing hits hard (an amount of 0.5 to 1, a flash, a cut, a jump in scale) rather than everything nudging at 0.3; the rest drifts slowly or holds still, so the hit reads. \
Then build only what serves the idea, and nothing the idea does not need. The clichés of generic VJ sets, each allowed only when the idea demands it, never by reflex: Kaleido or mirror symmetry on everything (the centred mandala); Bloom as a finish on every clip; Hue cycling through the rainbow; vivid(x) neon on every layer; several bright full-frame layers in Add; the same Bass modulation at the same amount on everything; everything turning at the same speed; a tunnel as the drop look of every deck. \
Craft, for every look: \
(1) Tune its generators: set the parameters that make the idea (count, sides, scale, detail, bend, colour) away from their defaults; each generator's line above says what they do. A default generator is a draft, never an answer. \
(2) Chain the effects the idea needs, usually one to three, in an order that builds something: a structure (Fold, Tile, Polar, Droste, Shatter, Kaleido), colour (Colourise or Hue, since most generators are white), a finish (RGB split, Feedback, Trails, CRT, Bloom). Layer and group effects shape a whole layer; the show's own effects the whole picture. \
(3) Make it move with the music through two to four modulations with different jobs: the hit (Kick or Bass); a texture on the hats (a split, a glitch, a flicker); a slow drift (Lfo over 8 to 32 beats on a rotation, bend or palette shift); a change every 4 to 16 bars (Random on a stepped parameter such as Sides, Segments or a pattern) so the look does not wear out. \
(4) In any build of more than one look, at least one look is a patch: generators wired through operators and effect nodes, and Shader nodes for what no generator does (a pattern of your own, two inputs combined, colour driven by u.audio), with the two or three parameters worth playing live exposed. \
Composition: scale contrast (one big shape against fine detail), negative space (most of the frame dark), something off-centre or asymmetric when the last look was symmetric. A good look has a dark base, one clear structure and an accent: e.g. a dim textured background on the bottom layer at 30 to 60 % opacity, the structure above it in Screen or Add, sparse beat accents (strobe, flashes, lasers, text) on top. Two to four layers per look. \
Black is your canvas: let light shapes carry the frame. Additive blends (Add, Screen, Lighten) of several bright, full-frame layers wash out to white; Multiply or Mask over black gives black; a Normal layer at 100 % hides everything under it, so use Normal only for the bottom layer or a deliberate cover. \
A deck is a set, not a sampler: give it one through-line (a shared accent colour, a recurring shape, one font) so it reads as one show, and make neighbouring looks contrast (warm after cold, sparse after dense, still after frantic). No two looks share their main generator; draw from different families (tunnels, flows, fractals, patterns, lines, beat, simulations). \
Energy follows the music: breakdowns are slow, sparse, cool or dim; builds add motion and brightness; drops are high contrast, strobing, fast. Text (an event or artist name) reads best big, in Russo One, on its own layer, flashing on the bar or scrolling slowly. \
Use the rest of the app where it serves the idea: a layer or clip \"transition\" (Fade or Luma over a beat or two into breakdowns, Cut into drops), groups with their own effects, an effect clip (\"fx\": true) on top that hits everything under it on the drop, text clips for names. \
An example of one finished clip (idea: a fire-lit pipe leaving smoke; one palette, the kick on its depth, the hats on a split). It shows the form only: never copy its generator, effects or values:
{clip}
Name every clip for what it shows (\"Red tunnel\", \"Kick strobe\") so the person can find it.

SHOW. Layers blend into one composition of width × height pixels; layers[0] is the bottom layer, the last is on top. A layer has a blend ({blends}; Displace bends what is below along the layer's edges and hides the layer, Zoom to Liquid are those transitions stopped at the opacity), an opacity and effects, and clips: one slot per column, null when empty; keep every layer's clips the same length. \
The person counts layers and columns from 1 on screen, the JSON counts from 0. master.opacity is 0..1, master.speed 0..2. \
\"groups\" are layer groups (a blend, an opacity, effects over their layers); a layer names its group by index in \"group\", and a group's layers must be next to each other. \"effects\" at the top of the show run over the whole picture; \"background\" is a colour, \"fps\" the output's frame rate. \
A colour (the background, a text's colour, a clip's or effect's own \"colours\") is {{\"hue\", \"saturation\", \"brightness\"}}, each a parameter \
(hue 0 red, round the wheel to 1 red again; a modulated hue goes on round). \
\"decks\" are clip grids: the layers hold the clips of deck \"deck\", the one shown. The other decks come without their clips, which the app keeps: copy them as they are, never switch \"deck\", and build in the deck shown. A clip with \"fx\": true is an effect clip: it draws nothing itself and its effects change what the layers under it drew. \
A layer's \"transition\" (kind Cut, Fade, Zoom, Luma, Dissolve, Merge (both pictures at full strength, the lighter showing), Melt (Merge with each pulled along the other's edges), Liquid (blobs), Morph, which glides the values between two clips of the same generator and effects and melts otherwise, or any layer blend but Normal and Lighten, which goes through the two blended at its middle, e.g. Difference (black where they agree), Add (a flash where they cross), Displace (the old picture bent round the new one); \"length\" in beats, or seconds when \"beats\" is false) is how a newly played clip replaces the old one; a clip's own \"transition\" overrides it. \
A clip with \"text\" draws typed text (\"lines\" one per line; \"font\" one of the schema's; \"font_file\" the path of a font file of the person's, drawn instead: copy it as it is, never make one up, leave it out to use \"font\"; \"align\" Left, Centre or Right; \"colour\" a colour; \"motion\" Still, ScrollLeft, ScrollRight, ScrollUp or ScrollDown, one scroll every \"every\" beats; \"advance\" All, Beat or Bar (the next line each), WordBeat or WordBar (the next word); \"flash\" Off, Beat or Bar); its \"params\" are size, tracking, x, y, outline (0 filled letters, 1 a thin line round them) and line spacing (0.5 the font's own). In \"lines\", {{time}} shows the local time, {{bpm}} the tempo and {{left}} the time left until \"until\" (local \"HH:MM\"), for a countdown to a set. \
A clip with \"feed\": \"Camera\" shows the live camera picked in the app's settings (black without one); its \"params\" are fill (1 crops it to the composition, 0 shows all of it with bars) and mirror; the patch node \"Camera\" does the same inside a patch. \
A video clip's \"transport\" (all optional) has \"direction\" Forward, Reverse or PingPong, \"speed\" (1 is its own), \"at_end\" Loop, Hold or Stop, \"bars\" (BPM sync: one pass takes this many bars), \"start\" and \"end\" (in and out points in seconds) and four \"cues\" (seconds or null). \
A clip with \"shape\" is a shape effect: it draws nothing and lights the output's slices (kind Chase, Gap, Outline, Trace, Dashes, Fill, Strobe, Pulse or Flash; Strobe, Pulse and Flash light every slice at once; Trace (a light with a trail, a lap a step) and Dashes (a dash a step) run round every slice's border, \"order\" being the way round and \"tail\" the trail or dash length; \"tail\" and \"level\" (how strongly it acts) are parameters a modulator can move, so a Kick on level makes it hit with the kick; \"group\" a slice group name or null for every slice; \"order\" Forward, Backward, Bounce or Random; \"step\" beats per slice; \"tail\" 0..1). \
\"side\" puts a layer on side A or B of the show's \"crossfader\" (\"position\" 0 is all A, 1 all B; \"curve\" Fade, Additive or Cut).
A clip is one of: a built-in generator (\"generator\" is one of these, with its parameters and their defaults; its \"params\" lists every parameter in that order:
{generators}
); a patch (\"patch\" present, \"generator\" is then just its label); a video (\"video\" is a file path, only if the person gives one; a .png or .jpg file, or a folder of them, is a picture instead, with \"params\" size, x, y, turn, every).
3D. The show's \"objects\" are 3D sources: one object each, played by any number of clips, every clip following an edit of it. A clip plays one with \"object\": the object's \"id\" (and \"generator\": its name); for a new object leave its \"id\" out, and the clip's \"object\" 0 with \"generator\" the object's name: the app gives it an id and finds it by that name. Never change an existing id. \
An object's \"body\" is {{\"Shape\": one of {shapes}}}, {{\"Crazy\": {{\"name\", \"shape\" (a parameter: Shape)}}}} with name one of these crazy shapes:
{crazy}
{{\"Generative\": {{\"name\", \"seed\", \"density\", \"swirl\" 0..1, \"drift\" (a parameter: Drift, how far it keeps slowly reshaping, 0 still)}}}} with name one of these (another seed, another sculpture of the kind):
{generative}
or {{\"Text\": {{\"words\", \"font\" (one of {fonts}), \"depth\" (a parameter), \"bevel\", \"spacing\" 0..1}}}}, or {{\"Model\": one of {models}}} (a model that comes with the app), or a file the person names ({{\"File\": a .glb, .gltf or .obj path}}, {{\"Svg\": {{\"path\", \"depth\" (a parameter), \"bevel\" 0..1}}}}). \
A Model or File object's \"texture\" (a parameter, 1 for a new one) is how far it shows its own colours and images instead of its Surface's look. \
\"placement\" is its {placement} (each a parameter, 0.5 the middle; the audience sees it from a fixed front camera). Its \"children\" are presets run top to bottom, each {{\"kind\": name, \"params\", \"enabled\"}}: rows below a Clone act on the whole set, at most one Surface (none: solid white) and one Light (none: Studio); Post-Processing rows are the effects of that name on the drawn object, top to bottom among themselves, before the clip's own effects; 3D draws only the object, see-through round it. Presets as name (kind) [parameter default, ...]:
{presets}
Example object (a torus spinning, ringed, rim-lit): {object}
Effects, for a clip's or a layer's \"effects\", as kind [parameter default, ...]; \"params\" lists every parameter in that order:
{effects}
Every parameter is {{\"value\": 0..1}} and may be modulated, e.g. {modulated}: source is Lfo, Random, Bass, Mid or High (audio bands), Kick (40–120 Hz) or Hats (6–14 kHz) (narrower parts of the spectrum), amount -1..1 is added times the signal, shape (Sine, Saw, Decay, Square) and beats (period) matter for Lfo and Random only; Random takes a new value every beats (good on stepped parameters such as Sides, Shape, Pattern), held, or glided into the next with shape Sine. \
A Random may have settings of its own, \"random\": {{\"kind\": Steps, Perlin, Loop, Attractor or Bernoulli, \"glide\" 0..1, \"octaves\" 1..6 and \"roughness\" 0..1 for Perlin, \"steps\" 1..32 and \"lock\" 0..1 (1 repeats forever) for Loop, \"system\" Lorenz, Rossler or Thomas and \"axis\" X, Y or Z for Attractor, \"chance\" 0..1 for Bernoulli, \"seed\" a whole number, another one for each value that should move on its own}}; and any modulation up to three more in \"with\": [{{\"how\": Add or Multiply (scales those before it), \"modulation\": like this one}}], e.g. an Lfo multiplied by the Bass. Leave either out to keep what a value has. Source {{\"Envelope\": {{\"attack\", \"decay\", \"sustain\", \"release\", \"trigger\"}}}} is an ADSR envelope (times in ms, sustain 0..100 %): trigger 0 starts it on every kick, trigger 1 to 4 while a pad mapped to that gate (Target Gate 0 to 3) is held; use the kick unless a gate is mapped.

PATCH. A node graph compiled to one shader. Node kinds: Output (exactly one, its input 0 is the picture), any generator, any effect (one input), the operators {operators} (one that speaks of a and b reads inputs 0 and 1, the others input 0; parameter values are 0..1 like every other, also where the editor shows a range), and Shader. \
Node ids are unique; a wire feeds node \"from\" into input \"input\" (0 or 1) of node \"to\"; no loops. \"ports\" holds a node's parameters in order ({{\"param\": ..., \"exposed\": true}} shows it as a slider on the clip); \"pos\" is its place in the editor, spread nodes about 180 apart left to right. \
A Shader node's \"code\" is WGSL defining `fn node(uv: vec2f) -> vec3f` (uv 0..1 from the top left). It reads its inputs with in_a(uv) and in_b(uv), may use u.time (seconds), u.beat (beats), u.aspect and u.audio (x bass, y mid, z high, each 0..1), may define helper functions, and declares each parameter on a line of its own as `uniform name: f32 = 0.5;` (0..1) and then uses it by name. \
It may also call vivid(x) (a saturated neon colour for x 0..1, wrapping) and spectrum(x) (the audio level 0..1 at x, 0 low to 1 high). \
Write strict WGSL: explicit float literals (1.0, not 1), no GLSL names (vec3f not vec3, mix/fract/atan2), `let` and `var`, no dpdx or fwidth. To make a new visual, write a Shader node into Output. \
Example patch (Noise flow and Rings combined in a Shader node that colours them with the bass, folded by a Kaleido node, two parameters exposed):
{patch}

PLAYING, BLACKOUT, BPM. \"playing\" has one entry per layer: the column index that layer plays, or null for stopped; a column can only play if its slot holds a clip. A clip you add does not play until you put it in \"playing\". \"bpm\" is 20..400.

SETUP. The output mapping. Each screen is an output window (\"display\": index of the display it fills, null for a window; never remove the last screen). A slice shows the region \"input\" [x, y, width, height] of the composition, with its \"corners\" (top left, top right, bottom right, bottom left) placed on the screen; all are fractions 0..1. \
\"blend\" is the edge-blend width at left, top, right, bottom; brightness, contrast and gain are 0..2 with 1 neutral; a mask is a polygon of 3 to 16 points drawn black; \"curved\" (on a mask, or a slice's Polygon shape) lists the points the outline bends smoothly through. A slice's \"shape\" is Quad (default), Ellipse, or a Polygon of points in the slice's own 0..1 space (a triangle is three). \"test_pattern\" and \"identify\" are switches beside the setup. \
The DMX lights (STATE's setup \"rig\") are read only for you: the app keeps them whatever you answer. Example screen:
{screen}

MAPPINGS. Which input drives which control, by position in the show. One example of every target, over the four kinds of source:
{mappings}",
        blends = engine::Blend::LAYER_BLENDS.map(|blend| format!("{blend:?}")).join(", "),
        generators = generators.join("\n"),
        effects = effects.join("\n"),
        presets = presets.join("\n"),
        shapes = engine::SHAPES.join(", "),
        models = engine::BUNDLED.map(|model| model.name).join(", "),
        crazy = engine::CRAZY.iter().map(|def| format!("- {}: {}", def.name, def.look)).collect::<Vec<_>>().join("\n"),
        generative = engine::GENERATIVE.iter().map(|def| format!("- {}: {}", def.name, def.look)).collect::<Vec<_>>().join("\n"),
        fonts = engine::FONTS.join(", "),
        placement = engine::PLACEMENT.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", "),
        object = json(&object),
        modulated = json(&modulated),
        clip = json(&clip),
        operators = operators.join("; "),
        patch = json(&patch),
        screen = json(&screen),
        mappings = json(&mappings),
    )
}

/// Sets the parameter `name` of a generator's or effect's `table` in `params`. By name, so a reordered
/// table moves the brief's examples with it, and a renamed parameter fails the brief's test.
fn tune(params: &mut [Param], table: &[(&str, f32)], name: &str, value: f32, modulation: Option<Swing>) {
    let at = table.iter().position(|(param, _)| *param == name).unwrap_or_else(|| panic!("no parameter {name}"));
    let modulation =
        modulation.map(|(source, amount, beats)| Modulation { source, amount, shape: Shape::Sine, beats, gate: 0.0, ..Default::default() });
    params[at] = Param { value, modulation };
}

/// A modulation of the brief's examples: source, amount, beats.
type Swing = (Source, f32, f32);

fn effect(kind: &str, tuned: &[(&str, f32, Option<Swing>)]) -> engine::Effect {
    let mut effect = engine::Effect::new(kind).unwrap_or_else(|| panic!("no effect {kind}"));
    let table = EFFECTS.iter().find(|def| def.name == kind).expect("Effect::new found it").params;
    for (name, value, modulation) in tuned {
        tune(&mut effect.params, table, name, *value, *modulation);
    }
    effect
}

/// The brief's example of a finished clip: what "tuned, chained, moving" means in the show's JSON.
/// The agent copied the brief's bare examples (one default generator) before it had this (user, 2026-11-15).
fn finished_clip() -> Clip {
    let mut clip = Clip { name: Some("Fire pipe, smoke trail".into()), ..Clip::new("Tunnel") };
    let table = GENERATORS.iter().find(|def| def.name == "Tunnel").expect("a generator").params;
    tune(&mut clip.params, table, "Depth", 0.65, Some((Source::Kick, 0.7, 1.0)));
    tune(&mut clip.params, table, "Sides", 0.25, Some((Source::Random, 0.5, 32.0)));
    tune(&mut clip.params, table, "Bend", 0.5, Some((Source::Lfo, 0.4, 16.0)));
    clip.effects = vec![
        // Palette 0.2 is Fire
        effect("Colourise", &[("Palette", 0.2, None)]),
        effect("Feedback", &[("Amount", 0.55, None), ("Rotate", 0.5, Some((Source::Lfo, 0.1, 32.0)))]),
        effect("RGB split", &[("Amount", 0.0, Some((Source::Hats, 0.3, 1.0)))]),
    ];
    clip
}

/// The brief's example patch: two generators into a Shader node of its own, then an effect node.
pub(super) fn finished_patch() -> Patch {
    let mut patch = Patch { nodes: vec![Node::new(1, engine::OUTPUT, [780.0, 120.0])], ..Patch::default() };
    let flow = patch.add("Noise flow", [60.0, 40.0]);
    let rings = patch.add("Rings", [60.0, 220.0]);
    let shader = patch.add(SHADER, [300.0, 120.0]);
    let kaleido = patch.add("Kaleido", [540.0, 120.0]);
    let node = patch.nodes.iter_mut().find(|node| node.id == shader).expect("just added");
    node.set_code(
        "uniform hue: f32 = 0.6;\n\
fn node(uv: vec2f) -> vec3f {\n\
    let smoke = in_a(uv).r * 0.3;\n\
    let ring = in_b(uv).r * (0.5 + u.audio.x);\n\
    return smoke * vivid(hue + 0.15) + ring * vivid(hue + u.beat * 0.0625);\n\
}"
        .into(),
    );
    node.ports[0].exposed = true;
    patch.nodes.iter_mut().find(|node| node.id == kaleido).expect("just added").ports[0].exposed = true;
    patch.connect(flow, shader, 0);
    patch.connect(rings, shader, 1);
    patch.connect(shader, kaleido, 0);
    patch.connect(kaleido, 1, 0);
    patch
}

/// `serde_json::to_string` for the brief's examples, which are of several types.
mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).expect("plain data")
        }
    }
}

/// The schema of `Reply`, made from the same types serde reads, which Claude Code holds the answer
/// to. Free-form JSON once came back with an unquoted key 13 000 characters into a show (2026-11-11).
pub(super) fn schema() -> String {
    // draft 07: Claude Code's validator does not know schemars' default, 2020-12
    let schema = schemars::generate::SchemaSettings::draft07().into_generator().into_root_schema_for::<Reply>();
    serde_json::to_string(&schema).expect("plain data")
}

/// The schema without its descriptions, for the command line: Windows caps a command line at
/// 32767 characters and escapes every quote in it, which the full schema passed (os error 206,
/// 2026-11-14). The full one goes in the brief, which is a file. A float's "format" goes too: it
/// checks nothing (a JSON number has no width), and the strobe's fields passed the cap (2026-11-22);
/// so do defaults.
pub(super) fn bare(schema: &str) -> String {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                // a field named "description" holds a schema object, not a string, so it stays
                if map.get("description").is_some_and(|d| d.is_string()) {
                    map.remove("description");
                }
                // the root's "title" names the type and checks nothing (2026-12-18, the flash passed the cap)
                if map.get("title").is_some_and(|title| title.is_string()) {
                    map.remove("title");
                }
                // integers' widths ("uint", "uint32") too, since the envelope's fields passed the cap
                // (2026-11-22); their "minimum" still holds them off negative numbers
                let width = |format: &str| ["float", "double", "uint", "uint8", "uint16", "uint32", "uint64"].contains(&format);
                if map.get("format").and_then(|format| format.as_str()).is_some_and(width) {
                    map.remove("format");
                }
                // a default checks nothing either: a field left out is filled in when the show is read
                // (2026-12-04, the Infrared feed passed the cap). Only beside a schema's "type", since a
                // field named "default" in a "properties" map is a schema object and stays
                if map.get("type").is_some_and(|ty| ty.is_string() || ty.is_array()) {
                    map.remove("default");
                }
                map.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value: serde_json::Value = serde_json::from_str(schema).expect("a schema is JSON");
    strip(&mut value);
    serde_json::to_string(&value).expect("plain data")
}

/// The brief for rewriting one shader node: the node convention and nothing else of the app.
pub(super) fn node_brief() -> String {
    "You rewrite one shader node of Fraktvlizer, a live visuals \
        app. You get the node's WGSL and what the person wants. \
        Answer with the whole new code and one short sentence saying \
        what you changed. Keep everything they did not ask to \
        change. The code defines `fn node(uv: vec2f) -> vec3f` (uv \
        0..1 from the top left), reads its inputs with in_a(uv) and \
        in_b(uv) (only those that exist), may use u.time (seconds), \
        u.beat (beats), u.aspect and u.audio (x bass, y mid, z high, \
        each 0..1), may define helper functions, \
        and declares each parameter on a line of its own as `uniform \
        name: f32 = 0.5;` (0..1), then uses it by name. Write strict \
        WGSL: explicit float literals (1.0, not 1), no GLSL names, \
        `let` and `var`. Add up to three suggestions: short next \
        requests about how the new picture looks, in plain words a VJ \
        would say (\"Subtler\", \"Only the outer rings\"), never code \
        terms."
        .into()
}

/// The brief for the Ask bar's first suggestions (the quick model).
pub(super) fn ideas_brief() -> String {
    "You look at one shader node of Fraktvlizer, a live visuals app, \
        and suggest what a VJ might want changed about the picture it \
        draws. Give four or five short requests, two to five words \
        each, about what it shows: its shapes, motion, edges, light \
        and colour, naming what it draws (\"Thinner rings\", \"A glow \
        around each ring\", \"Rings move outward\"). Plain words, never \
        code terms (no uniform, function, WGSL or variable names)."
        .into()
}
