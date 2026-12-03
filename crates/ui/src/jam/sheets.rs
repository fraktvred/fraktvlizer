//! Contact sheets of Jam's tiles, to find out which tiles fall flat and why (user, 2026-11-15:
//! "only really visually impressive 50% of the time"). Not a check: it plays Jam from a few live
//! looks, renders every tile as a short moving strip, measures it, and writes a page to mark each
//! tile on: a verdict, how far it strayed from the live look, reasons and a note. The marks say
//! which rules to change.
//!
//! ```sh
//! FRAKTVLIZER_SHOT=<dir> cargo test --release -p fraktvlizer jam_sheets -- --ignored --nocapture
//! ```
//!
//! The live looks are scenes of the welcome show's Ground layer (user, 2026-11-15: bare generators
//! "look bad to begin with"), and with `FRAKTVLIZER_JAM_GREATS=<dir of an earlier run>` the tiles
//! marked great there (its `marks.txt`, the page's text pasted in). `FRAKTVLIZER_JAM_BASES=Plasma,Bars`
//! starts from bare generators instead. Open `<dir>/jam.html`.
use super::*;
use engine::{Engine, Layer, PREVIEW_SIZE};
use std::fmt::Write as _;
use std::path::Path;

/// How many live looks each source gives: welcome scenes, and greats of an earlier run.
const LOOKS_EACH: usize = 5;

/// Every live look gets a sheet at Jam's starting Heat; every other one a second at this Heat, to
/// see whether tiles that look like the live one are only too cool.
const HOT: f32 = 0.7;

/// The tempo the kick and the beat run at.
const BPM: f32 = 128.0;

const FPS: f32 = 30.0;

/// Seconds played before the strip, so trails and simulations have built up.
const WARM: f32 = 3.0;

/// Frames in a tile's strip, one every `EVERY` rendered frames (10 a second).
const FRAMES: usize = 16;
const EVERY: usize = 3;

/// A clip played alone as the strip's frames, each `PREVIEW_SIZE` RGB.
fn play(engine: &mut Engine, clip: &Clip) -> Vec<Vec<u8>> {
    let (width, height) = PREVIEW_SIZE;
    let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Jam", 1) };
    let show = Show { width, height, layers: vec![layer], ..Show::new() };
    let warm = (WARM * FPS) as usize;
    let mut frames = Vec::new();
    for frame in 0..warm + FRAMES * EVERY {
        let time = frame as f32 / FPS;
        let beat = time * BPM / 60.0;
        let kick = (1.0 - beat.fract()).powi(4);
        engine.render(&show, time, &Signals::with_bands(beat, time, [kick, 0.4, 0.3]));
        if frame >= warm && (frame - warm).is_multiple_of(EVERY) {
            frames.push(engine.read_preview().chunks(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect());
        }
    }
    frames
}

fn luma(pixel: &[u8]) -> f32 {
    (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) / 255.0
}

/// What a strip looks like in numbers, each 0..1-ish: light, contrast, lit and blown share,
/// colour, detail, motion from frame to frame, and how far it is from the live look.
#[derive(Default)]
struct Stats {
    light: f32,
    contrast: f32,
    lit: f32,
    blown: f32,
    chroma: f32,
    detail: f32,
    motion: f32,
    apart: f32,
}

fn measure(frames: &[Vec<u8>], live: &[Vec<u8>]) -> Stats {
    let width = PREVIEW_SIZE.0 as usize;
    let mut s = Stats::default();
    let mut sq = 0.0;
    let n = (frames.len() * frames[0].len() / 3) as f32;
    for (at, frame) in frames.iter().enumerate() {
        let lumas: Vec<f32> = frame.chunks(3).map(luma).collect();
        for (i, pixel) in frame.chunks(3).enumerate() {
            let l = lumas[i];
            s.light += l;
            sq += l * l;
            s.lit += (l > 0.2) as u8 as f32;
            s.blown += (l > 0.95) as u8 as f32;
            s.chroma += (pixel.iter().max().unwrap() - pixel.iter().min().unwrap()) as f32 / 255.0;
            if i % width + 1 < width && i + width < lumas.len() {
                s.detail += (l - lumas[i + 1]).abs() + (l - lumas[i + width]).abs();
            }
        }
        let diff = |other: &[u8]| frame.iter().zip(other).map(|(a, b)| (*a as f32 - *b as f32).abs()).sum::<f32>() / 255.0;
        if at > 0 {
            s.motion += diff(&frames[at - 1]);
        }
        s.apart += diff(&live[at]);
    }
    s.light /= n;
    s.contrast = (sq / n - s.light * s.light).max(0.0).sqrt();
    s.lit /= n;
    s.blown /= n;
    s.chroma /= n;
    s.detail /= n;
    s.motion /= 3.0 * n * (frames.len() - 1) as f32 / frames.len() as f32;
    s.apart /= 3.0 * n;
    s
}

/// The strip as one JPEG, frames side by side.
fn save_strip(path: &Path, frames: &[Vec<u8>]) {
    let (width, height) = (PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    let mut strip = image::RgbImage::new(width * frames.len() as u32, height);
    for (at, frame) in frames.iter().enumerate() {
        let frame = image::RgbImage::from_raw(width, height, frame.clone()).unwrap();
        image::imageops::replace(&mut strip, &frame, (at as u32 * width) as i64, 0);
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    strip.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(file, 85)).unwrap();
}

fn json(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

/// `count` of `of`, spread evenly through it.
fn spread<T: Clone>(of: &[T], count: usize) -> Vec<T> {
    (0..count.min(of.len())).map(|at| of[at * of.len() / count.min(of.len())].clone()).collect()
}

/// The live looks the sheets start from, each with a title.
fn bases() -> Vec<(String, Clip)> {
    if let Ok(list) = std::env::var("FRAKTVLIZER_JAM_BASES") {
        return list.split(',').map(|name| (name.trim().to_string(), Clip::new(name.trim()))).collect();
    }
    let show = Show::welcome();
    let ground = show.layers.iter().position(|layer| layer.name == "Look").expect("the welcome show has a Look layer");
    let mut scenes = Vec::new();
    for (at, deck) in show.decks.iter().enumerate() {
        let slots = if at == show.deck { show.layers[ground].clips.clone() } else { deck.clips.get(ground).cloned().unwrap_or_default() };
        for (column, clip) in slots.into_iter().enumerate() {
            if let Some(clip) = clip.filter(|clip| generator(clip).is_some()) {
                scenes.push((format!("Welcome · {} {} · {}", deck.name, column + 1, summary(&clip)), clip));
            }
        }
    }
    let mut out = spread(&scenes, LOOKS_EACH);
    if let Ok(earlier) = std::env::var("FRAKTVLIZER_JAM_GREATS") {
        let earlier = Path::new(&earlier);
        let marks = std::fs::read_to_string(earlier.join("marks.txt")).expect("marks.txt beside the earlier run's clips");
        let clips: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(earlier.join("clips.json")).unwrap()).unwrap();
        let greats: Vec<(String, Clip)> = (marks.lines())
            .filter(|line| line.split(' ').nth(1) == Some("great"))
            .filter_map(|line| {
                let tile = line.split(' ').next()?;
                let found = clips.iter().find(|entry| entry["tile"] == tile)?;
                let clip: Clip = serde_json::from_value(found["clip"].clone()).ok()?;
                Some((format!("Great {tile} · {}", summary(&clip)), clip))
            })
            .collect();
        out.extend(spread(&greats, LOOKS_EACH));
    }
    out
}

#[test]
#[ignore]
fn jam_sheets() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else {
        panic!("FRAKTVLIZER_SHOT=<dir> says where the sheets go");
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir.join("strips")).unwrap();
    let gpu = engine::Gpu::open();
    let mut engine = Engine::new(gpu.device, gpu.queue, PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    let jam = Jam::default();
    // the page's data, and every tile's clip for working out afterwards what a dud was made of; each
    // run keeps its own marks, since the tile names repeat from run to run
    let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let mut data = format!(
        "const RUN = \"{run}\";
const SETS = [
"
    );
    let mut clips = Vec::new();
    let bases = bases();
    let sheets = (bases.iter().map(|base| (base, jam.heat))).chain(bases.iter().step_by(2).map(|base| (base, HOT)));
    for (set, ((title, live), heat)) in sheets.enumerate() {
        let set = set + 1;
        let seed = 1 + set as u64 * 1000;
        let tiles = variants(live, seed, heat, jam.colour, jam.light, jam.locks, None);
        let live_frames = play(&mut engine, live);
        save_strip(&dir.join(format!("strips/{set:02}-0.jpg")), &live_frames);
        let live_stats = measure(&live_frames, &live_frames);
        let _ = writeln!(
            data,
            "{{set:{set},title:{},heat:{heat},seed:{seed},live:{{summary:{},stats:{}}},tiles:[",
            json(title),
            json(&summary(live)),
            stats_json(&live_stats)
        );
        for (t, tile) in tiles.iter().enumerate() {
            let frames = play(&mut engine, &tile.clip);
            save_strip(&dir.join(format!("strips/{set:02}-{}.jpg", t + 1)), &frames);
            let stats = measure(&frames, &live_frames);
            let _ = writeln!(
                data,
                "{{kind:{},vibe:{},short:{},label:{},summary:{},stats:{}}},",
                json(tile.kind.name()),
                json(tile.vibe.name()),
                json(&tile.short),
                json(&tile.label),
                json(&summary(&tile.clip)),
                stats_json(&stats)
            );
            clips.push(serde_json::json!({ "tile": format!("{set:02}-{}", t + 1), "clip": tile.clip }));
        }
        data.push_str(
            "]},
",
        );
        clips.push(serde_json::json!({ "tile": format!("{set:02}-0"), "clip": live }));
        println!("set {set:02}: {title} at Heat {heat}");
    }
    data.push_str(
        "];
",
    );
    std::fs::write(dir.join("data.js"), data).unwrap();
    std::fs::write(dir.join("clips.json"), serde_json::to_string_pretty(&clips).unwrap()).unwrap();
    std::fs::write(dir.join("jam.html"), PAGE.replace("{FRAMES}", &FRAMES.to_string())).unwrap();
    println!("open {}", dir.join("jam.html").display());
}

fn stats_json(s: &Stats) -> String {
    format!(
        "{{light:{:.3},contrast:{:.3},lit:{:.3},blown:{:.3},chroma:{:.3},detail:{:.3},motion:{:.4},apart:{:.3}}}",
        s.light, s.contrast, s.lit, s.blown, s.chroma, s.detail, s.motion, s.apart
    )
}

/// The page: each sheet as Jam lays it out (the live look in the middle, tiles by their key),
/// every strip playing. Each tile takes a verdict, how far it went from the live look, reasons
/// (what is wrong for a dud or a meh, what is good for a good or a great) and a note; the live
/// look takes a verdict as a start, and the sheet one as a set. Hovering a tile, keys 1 to 4 set
/// its verdict and Q W E its distance. The marks stay in the browser and go out as text.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>Jam sheets</title>
<style>
:root { --bg:#111; --fg:#ddd; --dim:#888; --line:#333; --dud:#ff5f52; --meh:#ff9e66; --good:#8a6cff; --great:#470ff4; }
body { background:var(--bg); color:var(--fg); font:13px Inter, system-ui, sans-serif; margin:16px; }
h2 { font-size:15px; margin:32px 0 6px; }
.grid { display:grid; grid-template-columns:repeat(3, 320px); gap:10px; align-items:start; }
.tile { border:3px solid transparent; border-radius:4px; background:#181818; }
.tile.dud { border-color:var(--dud); } .tile.meh { border-color:var(--meh); }
.tile.good { border-color:var(--good); } .tile.great { border-color:var(--great); }
.tile.live { background:#222; }
.strip { width:320px; height:180px; background-size:{FRAMES}00% 100%; animation:play 1.6s steps({FRAMES}, jump-none) infinite; }
@keyframes play { from { background-position:0 0; } to { background-position:100% 0; } }
.cap { font-size:11px; color:var(--dim); padding:3px 4px; min-height:28px; }
.cap b { color:var(--fg); }
.marks { padding:6px 6px 8px; display:grid; gap:4px; }
.row { display:grid; grid-template-columns:50px 1fr; column-gap:4px; align-items:start; }
.row i { font-style:normal; color:var(--dim); font-size:11px; line-height:20px; }
.chips { display:flex; flex-wrap:wrap; gap:2px; }
button { background:#1d1d22; color:#bbb; border:1px solid transparent; border-radius:4px; padding:0 5px; height:20px;
  cursor:pointer; font:11px Inter, system-ui, sans-serif; white-space:nowrap; }
button:hover { background:#2a2a31; color:var(--fg); }
button:focus-visible { outline:2px solid var(--good); outline-offset:1px; }
/* verdict and change are scales: one joined bar, each step an equal part */
.seg { display:flex; gap:0; }
.seg button { flex:1; min-width:0; padding:0 3px; border-radius:0; border-right:1px solid var(--bg); height:24px; font-size:12px; }
.seg button:first-child { border-radius:4px 0 0 4px; }
.seg button:last-child { border-radius:0 4px 4px 0; border-right:0; }
.seg button kbd { font:10px "Geist Mono", ui-monospace, monospace; color:var(--dim); margin-left:4px; }
.seg button.on { background:#e8e8ea; color:#000; }
.seg button.on kbd { color:#0008; }
button.v-dud.on { background:var(--dud); } button.v-meh.on { background:var(--meh); }
button.v-good.on { background:var(--good); color:#fff; } button.v-great.on { background:var(--great); color:#fff; }
button.v-good.on kbd, button.v-great.on kbd { color:#fff9; }
/* reasons: quiet until picked, then the verdict's colour */
.why button.on { background:#3a1d1b; color:#ffb4ad; border-color:var(--dud); }
.why.pos button.on { background:#241c45; color:#d6ccff; border-color:var(--good); }
.why { display:none; }
.bad .why.neg, .fine .why.pos { display:grid; }
.hint { color:var(--dim); font-size:11px; padding-left:54px; }
.bad .hint, .fine .hint { display:none; }
input.note { width:100%; box-sizing:border-box; height:24px; background:#000; color:var(--fg); border:1px solid var(--line);
  border-radius:4px; font:12px Inter, system-ui, sans-serif; padding:0 6px; }
input.note:focus { outline:none; border-color:var(--good); }
.set { display:flex; flex-wrap:wrap; gap:4px; align-items:center; margin:2px 0 8px; color:var(--dim); }
#out { position:sticky; top:0; background:var(--bg); padding:8px 0; z-index:1; border-bottom:1px solid var(--line); }
textarea { width:100%; height:70px; background:#000; color:var(--fg); border:1px solid var(--line); }
</style>
<div id="out">Verdict: Dud · Meh · Good · Great (keys 1–4 over a tile). Change: how far it went from the live look (Q W E).
Reasons and a note say why. Mark the live look and the set too. <span id="count"></span><br>
<textarea id="text" readonly></textarea></div>
<div id="sheets"></div>
<script src="data.js"></script>
<script>
const VERDICTS = ["dud", "meh", "good", "great"];
const CHANGES = ["too similar", "good step", "too far"];
const BAD = [
  ["Like live", ["same form", "same colours", "same motion", "change too subtle"]],
  ["Light", ["too dark", "too bright", "washed out", "low contrast"]],
  ["Colour", ["ugly palette", "mud", "garish", "too grey", "clashing pair", "too many colours", "colour fights the form"]],
  ["Form", ["too busy", "too empty", "boring form", "cheap / cliché", "ugly artefacts", "too small / far away"]],
  ["Motion", ["too fast", "too slow", "jittery / flicker", "static", "moves wrong to the beat"]],
  ["Effect", ["effect ruins it", "effect invisible", "effect cheap", "too many effects"]],
  ["Vibe", ["not its tag's energy"]],
];
const GOOD = [["Good", ["colour", "form", "motion", "effect", "energy", "the change", "would play it now"]]];
const SET = ["too samey", "good spread", "all over the place", "no way up", "no way down"];
const KEY = "jam-marks-" + RUN;
let marks = {};
try { marks = JSON.parse(localStorage.getItem(KEY)) || {}; } catch (e) {}
const PLACE = [1, 2, 3, 4, 0, 5, 6, 7, 8];
const mark = id => (marks[id] = marks[id] || { reasons: [] });
function save() {
  try { localStorage.setItem(KEY, JSON.stringify(marks)); } catch (e) {}
  const lines = [];
  for (const id of Object.keys(marks).sort()) {
    const m = marks[id];
    if (!m.verdict && !m.change && !(m.reasons || []).length && !m.note) continue;
    const parts = [m.verdict || "-", m.change || "-", (m.reasons || []).join(",") || "-"];
    lines.push(id + " " + parts.join(" | ") + (m.note ? " | " + JSON.stringify(m.note) : ""));
  }
  document.getElementById("text").value = lines.join("\n");
  const n = v => lines.filter(l => l.split(" ")[1] === v).length;
  document.getElementById("count").textContent = " — " + VERDICTS.map(v => n(v) + " " + v).join(", ");
}
function button(label, cls, on, click, key) {
  const b = document.createElement("button");
  b.textContent = label;
  if (key) {
    const k = document.createElement("kbd");
    k.textContent = key;
    b.appendChild(k);
  }
  b.className = cls + (on ? " on" : "");
  b.setAttribute("aria-pressed", on ? "true" : "false");
  b.onclick = e => { e.stopPropagation(); click(); };
  return b;
}
// a labelled row; what goes in it goes into the returned box, so wrapped buttons line up under each other
function row(box, title, cls, inner) {
  const r = document.createElement("div");
  r.className = "row " + (cls || "");
  const i = document.createElement("i");
  i.textContent = title;
  const c = document.createElement("div");
  c.className = inner || "chips";
  r.append(i, c);
  box.appendChild(r);
  return c;
}
function toggle(list, item) { return list.includes(item) ? list.filter(x => x !== item) : list.concat([item]); }
// draws a tile's (or the live look's) marks again from `marks`
function render(el, id, live) {
  const m = marks[id] || { reasons: [] };
  el.querySelectorAll(".marks").forEach(x => x.remove());
  for (const v of VERDICTS) el.classList.toggle(v, m.verdict === v);
  el.classList.toggle("bad", m.verdict === "dud" || m.verdict === "meh");
  el.classList.toggle("fine", m.verdict === "good" || m.verdict === "great");
  const box = document.createElement("div");
  box.className = "marks";
  const set = (field, value) => { const k = mark(id); k[field] = k[field] === value ? undefined : value; render(el, id, live); save(); };
  const v = row(box, live ? "Start" : "Verdict", "", "seg");
  VERDICTS.forEach((x, at) => v.appendChild(button(x, "v-" + x, m.verdict === x, () => set("verdict", x), String(at + 1))));
  if (!live) {
    const c = row(box, "Change", "", "seg");
    CHANGES.forEach((x, at) => c.appendChild(button(x, "", m.change === x, () => set("change", x), "QWE"[at])));
  }
  const hint = document.createElement("div");
  hint.className = "hint";
  hint.textContent = live ? "" : "A verdict shows the reasons.";
  if (!live) box.appendChild(hint);
  const groups = BAD.map(g => g.concat(["why neg"])).concat(GOOD.map(g => g.concat(["why pos"])));
  for (const [title, reasons, cls] of groups) {
    const r = row(box, title, cls);
    reasons.forEach(x => r.appendChild(button(x, "", (m.reasons || []).includes(x), () => {
      const k = mark(id);
      k.reasons = toggle(k.reasons || [], x);
      render(el, id, live);
      save();
    })));
  }
  const note = document.createElement("input");
  note.className = "note";
  note.placeholder = live ? "note on this start" : "note: what would make it better?";
  note.value = m.note || "";
  note.onclick = e => e.stopPropagation();
  note.onchange = () => { mark(id).note = note.value || undefined; save(); };
  box.appendChild(note);
  el.appendChild(box);
}
let hovered = null;
document.addEventListener("keydown", e => {
  if (!hovered || e.target.tagName === "INPUT") return;
  const [el, id, live] = hovered;
  const k = mark(id);
  const at = "1234".indexOf(e.key);
  if (at >= 0) k.verdict = k.verdict === VERDICTS[at] ? undefined : VERDICTS[at];
  const ch = "qwe".indexOf(e.key.toLowerCase());
  if (ch >= 0 && !live) k.change = k.change === CHANGES[ch] ? undefined : CHANGES[ch];
  if (at >= 0 || ch >= 0) { render(el, id, live); save(); }
});
const root = document.getElementById("sheets");
for (const sheet of SETS) {
  const pad = String(sheet.set).padStart(2, "0");
  const h = document.createElement("h2");
  h.textContent = "Sheet " + pad + " — " + sheet.title + " — Heat " + sheet.heat;
  root.appendChild(h);
  const setRow = document.createElement("div");
  setRow.className = "set";
  const drawSet = () => {
    setRow.textContent = "The eight as a set: ";
    const id = pad + "-set";
    const m = marks[id] || { reasons: [] };
    SET.forEach(x => setRow.appendChild(button(x, "", (m.reasons || []).includes(x), () => {
      const k = mark(id);
      k.reasons = toggle(k.reasons || [], x);
      drawSet();
      save();
    })));
  };
  drawSet();
  root.appendChild(setRow);
  const grid = document.createElement("div");
  grid.className = "grid";
  for (const n of PLACE) {
    const id = pad + "-" + n, live = n === 0;
    const tile = live ? sheet.live : sheet.tiles[n - 1];
    const el = document.createElement("div");
    el.className = "tile" + (live ? " live" : "");
    el.title = (live ? "" : tile.label + "\n") + tile.summary;
    el.innerHTML = '<div class="strip" style="background-image:url(strips/' + id + '.jpg)"></div>'
      + '<div class="cap">' + (live ? "<b>Live</b> · " + tile.summary
        : "<b>" + n + "</b> " + tile.kind + " · " + tile.vibe + " · " + tile.label) + "</div>";
    el.onmouseenter = () => (hovered = [el, id, live]);
    render(el, id, live);
    grid.appendChild(el);
  }
  root.appendChild(grid);
}
save();
</script>
"##;

/// What the picked tiles look like against the ones passed over (user, 2026-11-16: the taste profile
/// plateaued at 43% top 3, its tags can't tell two tiles of one source apart). Measures every tile
/// of every round since `TUNED` (`Engine::measure`) and writes `picks.csv`, a row per tile of the
/// rounds that ended in a pick or a reroll, and `jam-log.jsonl`, the log with each round's
/// tiles' `look` filled in, which `replay_the_log` reads with `FRAKTVLIZER_LOG=<dir>`.
///
/// ```sh
/// FRAKTVLIZER_SHOT=<dir> cargo test --release -p fraktvlizer measure_the_picks -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn measure_the_picks() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else {
        panic!("FRAKTVLIZER_SHOT=<dir> says where the CSV and the log go");
    };
    let dir = Path::new(&dir);
    let gpu = engine::Gpu::open();
    let mut engine = Engine::new(gpu.device, gpu.queue, PREVIEW_SIZE.0, PREVIEW_SIZE.1);
    let names = engine::Look::default().measures().map(|(name, _)| name).join(",");
    let mut csv = format!("round,outcome,tile,picked,kind,vibe,generator,effects,{names}\n");
    let mut log = String::new();
    let mut rounds = std::collections::HashMap::new();
    let mut count = 0;
    for mut line in log::read(&crate::files::settings_dir().expect("a settings folder")) {
        let since = line.at >= super::profile::TUNED;
        let (seed, outcome, picked) = match &mut line.event {
            log::Event::Round { seed, tiles, .. } if since => {
                let looks: Vec<engine::Look> =
                    tiles.iter().map(|tile| tile.clip.as_ref().and_then(|clip| engine.measure(clip)).unwrap_or_default()).collect();
                for (tile, look) in tiles.iter_mut().zip(&looks) {
                    tile.look = Some(look.measures().map(|(_, value)| value).to_vec());
                }
                rounds.insert(*seed, (tiles.clone(), looks));
                (*seed, "", None)
            }
            log::Event::Pick { seed, tile, .. } if since && *tile < 8 => (*seed, "pick", Some(*tile)),
            log::Event::Reroll { seed } if since => (*seed, "reroll", None),
            _ => (0, "", None),
        };
        log.push_str(&serde_json::to_string(&line).unwrap());
        log.push('\n');
        let Some((tiles, looks)) = rounds.get(&seed).filter(|_| !outcome.is_empty()) else { continue };
        count += 1;
        for (index, (tile, look)) in tiles.iter().zip(looks).enumerate() {
            let values = look.measures().map(|(_, value)| format!("{value:.5}")).join(",");
            let generator = tile.clip.as_ref().map_or("", |clip| &clip.generator);
            let effects = tile.clip.as_ref().map_or(0, |clip| clip.effects.len());
            let picked = (picked == Some(index)) as u8;
            let _ = writeln!(csv, "{count},{outcome},{index},{picked},{},{},{generator},{effects},{values}", tile.kind, tile.vibe);
        }
        if count % 50 == 0 {
            println!("{count} rounds");
        }
    }
    std::fs::write(dir.join("picks.csv"), csv).unwrap();
    std::fs::write(dir.join("jam-log.jsonl"), log).unwrap();
    println!("{count} rounds measured");
}
