//! The Info View: hover help at the bottom of the left column in every workspace. It replaces
//! inline help sentences. Any widget feeds it by calling `Hint::hint` (a text from `TEXTS`) or
//! `Hint::hint_with` (a text made on the spot) on its response; the entry stays after the pointer
//! leaves, until another control is hovered. Menu items feed it too (`menu.rs`).
//!
//! Bodies carry light markup (`Info::body`), a few entries a `Figure`. The texts started as the
//! boards' `INFO` objects and were rewritten for this box on 2026-11-14; `every_text_fits_its_box`
//! keeps them short enough.
//!
//! At a left column's foot it folds (Settings › Info View, UI refresh Decision 4): Rises leaves one
//! line there and a card rises over the foot while a control is pointed at (`foot`, then `card`
//! once the frame is drawn); Open is the box as it always was. A pin in either writes the setting.
use crate::files::InfoView;
use crate::style::{
    CONTROL, DIM, FAINT, FG, LINE, LINE_STRONG, MUTE, ORANGE, PANEL, RAISED, RED, TYPE_CAPS, TYPE_TAG, WELL, body, focus, focus_band, mono,
    on, semibold,
};
use eframe::egui::{self, Align2, Color32, Galley, Id, Pos2, Rect, Response, Ui, Vec2};
use egui::text::{LayoutJob, TextFormat};
use std::sync::Arc;

mod texts;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub title: String,
    /// Light markup, drawn by `lay_out`: `*name*` brightens the name of a control or option, `[⌘Z]`
    /// is a key chip, a line break starts a paragraph, a line `- *Term* what it does` is a row of a
    /// term list. `literal` escapes text that is not ours (file paths, names people typed).
    pub body: String,
    /// Key or mouse action, then what it does.
    pub keys: Vec<(String, String)>,
    /// Shown in red: the hovered thing is broken (a patch that does not compile, a missing file).
    pub error: bool,
    /// A measurement drawn as a graph and coloured rows; the body is then a one-line footnote.
    pub chart: Option<Chart>,
    /// A small drawing between the title and the body.
    pub figure: Option<Figure>,
    /// A generator (index in `engine::GENERATORS`) whose live picture shows beside the title; the
    /// app asks for it while this entry shows (`Wanted::source`) and hands it in (`picture`).
    pub source: Option<usize>,
    /// A whole look (a favourite, or a 3D source as a clip) whose live picture shows there instead, drawn under
    /// (`output::CLIP_SLOT`, `favourites::PREVIEW`).
    pub look: Option<engine::Clip>,
    /// Whether using the control changes what goes out, said as a tag under the title: mid-set the one
    /// question before touching anything. Only where the code was checked (`texts::CHANGES_OUTPUT`).
    pub reach: Option<Reach>,
}

/// What a control does to the output, for `Info::reach`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// Using it changes what the outputs show (or the lights), at once or on the next beat.
    Output,
    /// It changes something else (Jam's tiles, Preview, the taste); the outputs stay as they are.
    Stays,
}

impl Reach {
    fn words(self) -> &'static str {
        match self {
            Reach::Output => "changes the output",
            Reach::Stays => "the output stays",
        }
    }

    /// Playing is `focus()`'s job, so what changes the output is said in it; the rest is a plain tag.
    fn colour(self) -> Color32 {
        match self {
            Reach::Output => focus(),
            Reach::Stays => MUTE,
        }
    }
}

/// Drawings for what words describe badly: how a value moves over time or across a fader. Each
/// is a row of small plots, one per option, with the option in use lit (`usize::MAX` lights none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Figure {
    /// The LFO shapes over two swings, in `Shape::ALL` order.
    Waves(usize),
    /// Random's Hold and Glide over a few steps.
    Random(usize),
    /// Side A (light) and side B (violet) across the fader, per curve in `Crossfade::ALL` order.
    Crossfade(usize),
}

/// A load readout for the Info View (the status bar's CPU and GPU): the headline over the last
/// minute as a graph, then a bar of `limit` split by the rows that add up to it, then the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// The headline, one value a second, oldest first.
    pub history: Vec<f32>,
    /// The budget: a line on the graph, and the stacked bar's full width.
    pub limit: f32,
    pub unit: &'static str,
    pub rows: Vec<Row>,
    /// Drawn as a bar per row instead (`part` against `limit`, no graph), each with a tick here: the
    /// Benchmark's costs against what one Jam pick may cost. Compact enough for Settings' Info box.
    pub mark: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    /// Its part of `Chart::limit` on the stacked bar; None for a row that is not part of the sum.
    pub part: Option<f32>,
    pub colour: Color32,
}

impl Info {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Info {
        // key symbols as this system names them (`keys::os`)
        let os = |text: String| crate::keys::os(&text).into_owned();
        Info { title: os(title.into()), body: os(body.into()), ..Info::default() }
    }
    pub fn key(mut self, key: impl Into<String>, action: impl Into<String>) -> Info {
        self.keys.push((crate::keys::os(&key.into()).into_owned(), crate::keys::os(&action.into()).into_owned()));
        self
    }
    pub fn error(mut self) -> Info {
        self.error = true;
        self
    }
    pub fn figure(mut self, figure: Figure) -> Info {
        self.figure = Some(figure);
        self
    }
}

/// Text from outside the app (a path, a typed name) made safe to put in a body: its `*` and `[`
/// are drawn as they are instead of as markup.
pub fn literal(text: &str) -> String {
    text.replace('*', "\\*").replace('[', "\\[")
}

/// The entry shown before anything has been hovered.
fn idle() -> Info {
    Info::new("Info", "Point at any control to see what it does and which keys work on it.")
}

fn id() -> Id {
    Id::unique("info view")
}

fn picture_id() -> Id {
    Id::unique("info view picture")
}

/// The picture of the current entry's `source` for this frame: the atlas and its place in it. The
/// app owns the atlas, so it hands the picture in before the view draws.
pub fn picture(ctx: &egui::Context, picture: Option<(egui::TextureId, Rect)>) {
    ctx.data_mut(|data| data.insert_temp(picture_id(), picture));
}

/// What the Info View shows now.
pub fn current(ctx: &egui::Context) -> Info {
    ctx.data(|data| data.get_temp::<Info>(id())).unwrap_or_else(idle)
}

/// Settings › Hover help, once a frame: while off, nothing a control says reaches the Info View,
/// which stays at its idle text.
pub fn set_hover_help(ctx: &egui::Context, on: bool) {
    let off = Id::unique("info view off");
    if !on && !ctx.data(|data| data.get_temp::<bool>(off).unwrap_or(false)) {
        ctx.data_mut(|data| data.remove::<Info>(id()));
    }
    ctx.data_mut(|data| data.insert_temp(off, !on));
}

pub fn set(ctx: &egui::Context, info: Info) {
    if ctx.data(|data| data.get_temp::<bool>(Id::unique("info view off")).unwrap_or(false)) {
        return;
    }
    // stamped every frame of a hover, not only when the entry changes: the card counts on it
    stamp(ctx);
    if current(ctx) != info {
        ctx.data_mut(|data| data.insert_temp(id(), info));
        ctx.request_repaint(); // the Info View may have been drawn before the control that changed it
    }
}

/// The text with this name from any table of `texts`. Panics on a name that is not there, so a typo fails the
/// headless layout tests instead of showing an empty Info View.
pub fn text(name: &str) -> Info {
    let (_, title, body, keys) = texts::all().find(|(key, ..)| *key == name).unwrap_or_else(|| panic!("no Info View text named {name}"));
    let reach = if texts::CHANGES_OUTPUT.contains(&name) {
        Some(Reach::Output)
    } else if texts::OUTPUT_STAYS.contains(&name) {
        Some(Reach::Stays)
    } else {
        None
    };
    Info { reach, ..Info::new(*title, *body).keys_from(keys) }
}

impl Info {
    fn keys_from(self, keys: &[(&str, &str)]) -> Info {
        keys.iter().fold(self, |info, (key, action)| info.key(*key, *action))
    }
}

/// Feeding the Info View from a widget's response.
pub trait Hint: Sized {
    fn hint(self, ui: &Ui, name: &str) -> Self;
    fn hint_with(self, ui: &Ui, info: impl FnOnce() -> Info) -> Self;
}

impl Hint for Response {
    fn hint(self, ui: &Ui, name: &str) -> Self {
        self.hint_with(ui, || text(name))
    }
    fn hint_with(self, ui: &Ui, info: impl FnOnce() -> Info) -> Self {
        if self.hovered() || self.dragged() {
            set(ui.ctx(), info());
        }
        self
    }
}

/// Feed the Info View while the pointer is over `rect` (a painted area with no response of its own).
pub fn over(ui: &Ui, rect: Rect, info: impl FnOnce() -> Info) {
    if ui.rect_contains_pointer(rect) {
        set(ui.ctx(), info());
    }
}

/// A key chip: the key in mono on a raised ground. Returns its width.
pub fn chip(painter: &egui::Painter, at: Pos2, key: &str) -> f32 {
    chip_galley(painter, at, painter.layout_no_wrap(key.to_string(), mono(10.0), FG))
}

/// A key chip around a key already laid out (mono 10, `FG`). Returns its width.
pub fn chip_galley(painter: &egui::Painter, at: Pos2, galley: Arc<Galley>) -> f32 {
    let rect = Rect::from_min_size(at, galley.size() + Vec2::new(10.0, 2.0));
    painter.rect_filled(rect, 0.0, RAISED);
    painter.galley(rect.min + Vec2::new(5.0, 1.0), galley, FG);
    rect.width()
}

const BODY_LINE: f32 = 17.0;
const PARAGRAPH_GAP: f32 = 5.0;
const KEY_LINE: f32 = 16.0;
const FIGURE_HEIGHT: f32 = 40.0;
/// A `source`'s picture, top right; 16:9 like every thumbnail.
const PICTURE: Vec2 = Vec2::new(64.0, 36.0);

/// Everything of an entry placed for a box of `width`: what to paint, relative to the box's top
/// left, and the heights the body and the keys need.
struct Laid {
    galleys: Vec<(Vec2, Arc<Galley>)>,
    /// Title, figure and body.
    top: f32,
    keys: Vec<Vec<(String, String, f32)>>,
}

impl Laid {
    fn height(&self) -> f32 {
        self.top + if self.keys.is_empty() { 0.0 } else { 6.0 + KEY_LINE * self.keys.len() as f32 }
    }
}

/// One paragraph or list description with its markup turned into styles.
fn rich(text: &str, colour: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let plain = TextFormat { font_id: body(12.0), color: colour, line_height: Some(BODY_LINE), ..Default::default() };
    // an error's names stay red: the whole entry is the warning
    let bright = TextFormat { color: if colour == RED { RED } else { FG }, ..plain.clone() };
    let key = TextFormat {
        font_id: mono(10.5),
        color: FG,
        background: RAISED,
        line_height: Some(BODY_LINE),
        valign: egui::Align::Center,
        ..Default::default()
    };
    let (mut lit, mut run) = (false, String::new());
    let mut chars = text.chars().peekable();
    let flush = |job: &mut LayoutJob, run: &mut String, lit: bool| {
        if !run.is_empty() {
            job.append(&std::mem::take(run), 0.0, if lit { bright.clone() } else { plain.clone() });
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' if matches!(chars.peek(), Some('*' | '[')) => run.push(chars.next().unwrap()),
            '*' => {
                flush(&mut job, &mut run, lit);
                lit = !lit;
            }
            '[' => {
                flush(&mut job, &mut run, lit);
                let chip: String = chars.by_ref().take_while(|c| *c != ']').collect();
                // a narrow gap each side, so the chip's ground does not touch the words around it
                job.append(&format!("\u{a0}{chip}\u{a0}"), 3.0, key.clone());
                job.append("", 3.0, plain.clone());
            }
            _ => run.push(c),
        }
    }
    flush(&mut job, &mut run, lit);
    job
}

/// A term list row split into its term and what it does. The term is every `*Name*` the row starts with, joined
/// by ", " or " / " ("*Chase*, *Gap* only it shows" puts both names in the term column); a row with none has no term.
fn list_row(item: &str) -> (String, &str) {
    let mut term = String::new();
    let mut rest = item;
    while let Some((name, after)) = rest.strip_prefix('*').and_then(|after| after.split_once('*')) {
        term.push_str(name);
        rest = after;
        match [", *", " / *"].iter().find(|joint| rest.starts_with(**joint)) {
            Some(joint) => {
                term.push_str(&joint[..joint.len() - 1]);
                rest = &rest[joint.len() - 1..];
            }
            None => break,
        }
    }
    (term, rest.trim_start())
}

/// Lays an entry out for an inner box `width` wide, `room` kept free right of the title (the pin's).
fn lay_out(ctx: &egui::Context, info: &Info, width: f32, room: f32) -> Laid {
    let galley = |job: LayoutJob| ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let (title_colour, body_colour) = if info.error { (RED, RED) } else { (FG, DIM) };
    let mut galleys = Vec::new();
    // the title wraps beside a source's picture, and the body starts under the picture
    let beside = if info.source.is_some() || info.look.is_some() { PICTURE.x + 8.0 } else { 0.0 };
    let title = galley(LayoutJob::simple(info.title.clone(), semibold(13.0), title_colour, width - beside - room));
    let mut y = title.size().y.max(if beside > 0.0 { PICTURE.y } else { 0.0 }) + 6.0;
    galleys.push((Vec2::ZERO, title));
    if let Some(reach) = info.reach {
        let tag = galley(LayoutJob::simple(reach.words().to_string(), mono(10.0), reach.colour(), width));
        let height = tag.size().y;
        galleys.push((Vec2::new(0.0, y - 4.0), tag));
        y += height;
    }
    if info.figure.is_some() {
        y += FIGURE_HEIGHT + 8.0;
    }
    let lines: Vec<&str> = info.body.lines().collect();
    let mut index = 0;
    while index < lines.len() {
        if index > 0 {
            y += PARAGRAPH_GAP;
        }
        if !lines[index].starts_with("- ") {
            let paragraph = galley(rich(lines[index], body_colour, width));
            let height = paragraph.size().y;
            galleys.push((Vec2::new(0.0, y), paragraph));
            y += height;
            index += 1;
            continue;
        }
        // a term list: the terms in a column as wide as the widest, the descriptions wrapping beside it
        let items: Vec<(String, &str)> =
            lines[index..].iter().take_while(|line| line.starts_with("- ")).map(|line| list_row(&line[2..])).collect();
        // a term wider than the column wraps inside it
        let widest = width * 0.4;
        let terms: Vec<Arc<Galley>> =
            items.iter().map(|(term, _)| galley(LayoutJob::simple(term.to_string(), body(12.0), FG, widest))).collect();
        let column = terms.iter().map(|term| term.size().x).fold(0.0, f32::max).min(widest) + 10.0;
        for (term, (_, description)) in terms.into_iter().zip(&items) {
            let description = galley(rich(description, body_colour, width - column));
            let height = description.size().y.max(term.size().y);
            galleys.push((Vec2::new(0.0, y), term));
            galleys.push((Vec2::new(column, y), description));
            y += height + 1.0;
        }
        index += items.len();
    }
    // the keys, wrapping like the board's flex row
    let mut keys: Vec<Vec<(String, String, f32)>> = Vec::new();
    let mut x = 0.0;
    for (key, action) in &info.keys {
        let measure = |text: &str, font| ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_string(), font, FG)).size().x;
        let lead = if is_gesture(key) { measure(key, body(11.0)) } else { measure(key, mono(10.0)) + 10.0 };
        let item = lead + 5.0 + measure(action, body(11.0));
        if keys.is_empty() || x > 0.0 && x + item > width {
            keys.push(Vec::new());
            x = 0.0;
        }
        keys.last_mut().unwrap().push((key.clone(), action.clone(), item));
        x += item + 10.0;
    }
    Laid { galleys, top: y, keys }
}

/// A mouse gesture ("Click", "⌥ Drag", "Drop on wire"), drawn as words: only keys get a key chip.
fn is_gesture(key: &str) -> bool {
    ["Click", "click", "Drag", "Drop", "Scroll", "Pinch"].iter().any(|word| key.contains(word))
}

/// The inner box of an Info View drawn into `rect`.
fn inner(rect: Rect) -> Rect {
    rect.shrink2(Vec2::new(12.0, 10.0))
}

/// The Info View itself, filling `rect`: title, a figure, the body, then the keys at the bottom.
pub fn view(ui: &mut Ui, rect: Rect) {
    paint(ui, rect, PANEL, LINE, 0.0);
}

/// The Info View on `ground` under an `edge` line, `room` kept free at the top right for the pin.
fn paint(ui: &mut Ui, rect: Rect, ground: Color32, edge: Color32, room: f32) {
    let info = current(ui.ctx());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, ground);
    painter.hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, edge));
    let inner = inner(rect);
    let laid = lay_out(ui.ctx(), &info, inner.width(), room);
    if let Some(chart) = &info.chart {
        let (offset, title) = &laid.galleys[0];
        let below = inner.top() + offset.y + title.size().y + 6.0;
        painter.galley(inner.min + *offset, title.clone(), FG);
        draw_chart(&painter, Rect::from_min_max(Pos2::new(inner.left(), below), inner.max), chart, &info.body);
        return;
    }
    // the body never runs under the keys: what does not fit is cut (the tests keep our texts short enough)
    let keys_top = inner.bottom() - KEY_LINE * laid.keys.len() as f32;
    let text = painter.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.right(), keys_top - 2.0)));
    for (offset, galley) in &laid.galleys {
        text.galley(inner.min + *offset, galley.clone(), DIM);
    }
    if info.source.is_some() || info.look.is_some() {
        let shown = ui.ctx().data(|data| data.get_temp::<Option<(egui::TextureId, Rect)>>(picture_id())).flatten();
        crate::widgets::thumbnail(
            ui,
            Rect::from_min_size(Pos2::new(inner.right() - room - PICTURE.x, inner.top()), PICTURE),
            shown,
            Color32::WHITE,
        );
    }
    if let Some(figure) = info.figure {
        let top = inner.top() + laid.galleys[0].1.size().y + 8.0;
        draw_figure(&text, Rect::from_min_size(Pos2::new(inner.left(), top), Vec2::new(inner.width(), FIGURE_HEIGHT)), figure);
    }
    let mut y = keys_top;
    for line in laid.keys {
        let mut x = inner.left();
        for (key, action, width) in line {
            let lead = if is_gesture(&key) {
                painter.text(Pos2::new(x, y + 7.0), Align2::LEFT_CENTER, &key, body(11.0), FG).width()
            } else {
                chip(&painter, Pos2::new(x, y), &key)
            };
            painter.text(Pos2::new(x + lead + 5.0, y + 7.0), Align2::LEFT_CENTER, action, body(11.0), MUTE);
            x += width + 10.0;
        }
        y += KEY_LINE;
    }
}

/// Whether `info` fits an Info View of `size` without cutting its body, `room` kept for a pin.
#[cfg(test)]
fn fits(ctx: &egui::Context, info: &Info, size: Vec2, room: f32) -> bool {
    let inner = inner(Rect::from_min_size(Pos2::ZERO, size));
    lay_out(ctx, info, inner.width(), room).height() <= inner.height() + 0.5
}

/// How long the pointer rests on controls before the card rises (a guess, PLAN.md Decision 4).
const RISE: f64 = 0.25;
/// How long the card stays once the pointer has left the controls (a guess, as `RISE`).
const SINK: f64 = 0.4;
/// The folded Info View: one line at the column's foot.
pub const FOLDED_HEIGHT: f32 = 26.0;
/// The pin's square, top right of the card and of the open view.
const PIN: f32 = 16.0;
/// What the title leaves free for the pin.
const PIN_ROOM: f32 = PIN + 6.0;

/// When the pointer last fed the Info View (egui time and pass), and since when it has without a
/// gap long enough for the card to sink. Stamped by `set`, read by `card` once the frame is drawn.
#[derive(Clone, Copy)]
struct Pointed {
    since: f64,
    at: f64,
    pass: u64,
}

fn pointed_id() -> Id {
    Id::unique("info view pointed")
}
/// This frame's folded line, for the card to rise from; `card` takes it.
fn foot_id() -> Id {
    Id::unique("info view foot")
}
/// Settings › Info View as `card` last had it: the columns are laid out before it runs.
fn mode_id() -> Id {
    Id::unique("info view mode")
}
/// What a click on the pin asks Settings › Info View to become.
fn pin_id() -> Id {
    Id::unique("info view pin")
}
fn card_id() -> Id {
    Id::unique("info view card")
}

fn stamp(ctx: &egui::Context) {
    let (now, pass) = (ctx.input(|input| input.time), ctx.cumulative_frame_nr());
    ctx.data_mut(|data| {
        let since = match data.get_temp::<Pointed>(pointed_id()) {
            Some(was) if now - was.at <= SINK => was.since,
            _ => now,
        };
        data.insert_temp(pointed_id(), Pointed { since, at: now, pass });
    });
}

fn rises(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<InfoView>(mode_id())).unwrap_or_default() == InfoView::Rises
}

/// How tall the Info View is at a left column's foot: one line while it rises, else the whole box.
pub fn foot_height(ctx: &egui::Context) -> f32 {
    if rises(ctx) { FOLDED_HEIGHT } else { crate::shell::INFO_HEIGHT }
}

/// The Info View at a left column's foot, `rect` as tall as `foot_height`: the box with its pin lit,
/// or the folded line the card rises from once the frame is drawn (`card`).
pub fn foot(ui: &mut Ui, rect: Rect) {
    if !rises(ui.ctx()) {
        paint(ui, rect, PANEL, LINE, PIN_ROOM);
        pin(ui, rect, true);
        return;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, PANEL);
    painter.hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, LINE));
    let label = painter.layout_job(crate::widgets::caps_job("Info"));
    let at = Pos2::new(rect.left() + 10.0, rect.center().y);
    let width = label.size().x;
    painter.galley(at - Vec2::new(0.0, label.size().y / 2.0), label, MUTE);
    painter.text(at + Vec2::new(width + 8.0, 0.0), Align2::LEFT_CENTER, "Point at a control", body(11.0), MUTE);
    ui.ctx().data_mut(|data| data.insert_temp(foot_id(), rect));
}

/// The pin, top right of an Info View drawn into `rect`: lit (on(), as anything on) while pinned.
/// A click asks for the other setting, which `card` hands back.
fn pin(ui: &Ui, rect: Rect, pinned: bool) {
    let inner = inner(rect);
    let place = Rect::from_min_size(Pos2::new(inner.right() - PIN, inner.top()), Vec2::splat(PIN));
    let response = ui.interact(place, pin_id(), egui::Sense::click());
    let painter = ui.painter();
    if pinned {
        painter.rect_filled(place, 0.0, on());
    } else if response.hovered() {
        painter.rect_filled(place, 0.0, RAISED);
    }
    let ink = if pinned || response.hovered() { FG } else { MUTE };
    let stroke = egui::Stroke::new(1.2, ink);
    // a push pin in outline, tilted 45° with its head up and to the right; drawn on a 24 grid round (12, 12)
    let (sin, cos) = std::f32::consts::FRAC_PI_4.sin_cos();
    let at = |x: f32, y: f32| {
        let (x, y) = ((x - 12.0) * 0.55, (y - 12.0) * 0.55);
        place.center() + Vec2::new(x * cos - y * sin, x * sin + y * cos)
    };
    let outline = [
        (8.5, 2.5),
        (15.5, 2.5),
        (15.5, 5.0),
        (14.5, 6.0),
        (14.5, 10.5),
        (18.5, 14.5),
        (18.5, 16.5),
        (5.5, 16.5),
        (5.5, 14.5),
        (9.5, 10.5),
        (9.5, 6.0),
        (8.5, 5.0),
    ];
    painter.add(egui::Shape::closed_line(outline.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    painter.line_segment([at(12.0, 16.5), at(12.0, 22.0)], stroke);
    crate::widgets::reachable(ui, &response, || egui::WidgetInfo::selected(egui::Role::CheckBox, true, pinned, "Pin the Info View"));
    if response.clicked() {
        let asked = if pinned { InfoView::Rises } else { InfoView::Open };
        ui.ctx().data_mut(|data| data.insert_temp(pin_id(), asked));
        ui.ctx().request_repaint();
    }
}

/// Once a frame, after everything is drawn (every hover has fed the view by then): keeps `mode` for
/// the next frame's columns, raises or sinks the card over this frame's folded line, and hands back
/// what a click on a pin asks Settings › Info View to become.
pub fn card(ctx: &egui::Context, mode: InfoView) -> Option<InfoView> {
    let (foot, asked) = ctx.data_mut(|data| {
        let foot = data.get_temp::<Rect>(foot_id());
        data.remove::<Rect>(foot_id());
        let asked = data.remove_temp::<InfoView>(pin_id());
        data.insert_temp(mode_id(), asked.unwrap_or(mode));
        (foot, asked)
    });
    if let Some(foot) = foot
        && mode == InfoView::Rises
    {
        rise(ctx, foot);
    }
    asked
}

/// Whether the card is up this frame: the pointer has rested on controls for `RISE`, or left them
/// less than `SINK` ago. The waits are repaints asked for once (`request_repaint_after`), never a timed redraw.
fn up(ctx: &egui::Context) -> bool {
    let Some(pointed) = ctx.data(|data| data.get_temp::<Pointed>(pointed_id())) else { return false };
    let (now, pass) = (ctx.input(|input| input.time), ctx.cumulative_frame_nr());
    let wait = if pointed.pass == pass {
        RISE - (now - pointed.since)
    } else if pointed.at - pointed.since >= RISE {
        // it rose before the pointer left: it stays until SINK has passed
        let left = SINK - (now - pointed.at);
        if left <= 0.0 {
            return false;
        }
        ctx.request_repaint_after_secs(left as f32);
        0.0
    } else {
        return false;
    };
    if wait > 0.0 {
        ctx.request_repaint_after_secs(wait as f32);
        return false;
    }
    true
}

/// A dialog's Info View folded into its footer (Settings, beside Done): the title, then the body
/// run on after it, never cut (user, 2026-11-24). Keys, pictures and charts are left out (Always
/// open shows them). Nothing rises over the dialog's rows (user, 2026-11-24: a card over the
/// settings was not acceptable).
pub fn line(ui: &Ui, rect: Rect, info: &Info) {
    let galley = line_galley(ui.ctx(), info, rect.width());
    ui.painter_at(rect).galley(Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0), galley, DIM);
}

/// How tall `line` draws `info` at `width`.
pub fn line_height(ctx: &egui::Context, info: &Info, width: f32) -> f32 {
    line_galley(ctx, info, width).size().y
}

fn line_galley(ctx: &egui::Context, info: &Info, width: f32) -> Arc<Galley> {
    let (title_colour, body_colour) = if info.error { (RED, RED) } else { (FG, DIM) };
    // a chart's body is the note under its bars, which says nothing alone: the title stands by itself
    let lines = if info.chart.is_some() { "" } else { info.body.as_str() };
    let run_on: Vec<&str> = lines.lines().map(|line| line.strip_prefix("- ").unwrap_or(line)).collect();
    let body = rich(&run_on.join(" "), body_colour, width);
    let mut job = LayoutJob::default();
    let title = TextFormat { font_id: semibold(12.0), color: title_colour, line_height: Some(BODY_LINE), ..Default::default() };
    job.append(&info.title, 0.0, title);
    for (index, section) in body.sections.iter().enumerate() {
        let leading = if index == 0 { 10.0 } else { section.leading_space };
        let (start, end) = (section.byte_range.start.0, section.byte_range.end.0);
        job.append(&body.text[start..end], leading, section.format.clone());
    }
    job.wrap.max_width = width;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The card over the folded line `foot`, if the pointer is on a control or was until a moment ago.
fn rise(ctx: &egui::Context, foot: Rect) {
    let pointer = ctx.pointer_latest_pos();
    let over = pointer.and_then(|at| ctx.layer_id_at(at));
    let over_card = over.is_some_and(|layer| layer.id == card_id());
    // over a window, a menu or a dialog, the card would cover what the pointer is on
    if over.is_some_and(|layer| layer.order != egui::Order::Background) && !over_card {
        return;
    }
    // Only the card's top row, the title and the pin, keeps it up: under its body lie the rows the
    // pointer goes on to (a list's last ones), so there it sinks and they can be reached (user, 2026-11-24).
    let pin_row = ctx.memory(|memory| memory.area_rect(card_id())).map(|card| inner(card).top() + PIN);
    let on_card = over_card && pointer.zip(pin_row).is_some_and(|(at, bottom)| at.y <= bottom);
    if over_card && !on_card {
        return;
    }
    // reaching for its pin keeps it up
    if on_card {
        stamp(ctx);
    }
    if !up(ctx) {
        return;
    }
    let info = current(ctx);
    let width = inner(foot).width();
    // as tall as the entry needs, at most the open box; a chart takes the whole box
    let height = if info.chart.is_some() {
        crate::shell::INFO_HEIGHT
    } else {
        (lay_out(ctx, &info, width, PIN_ROOM).height() + 20.0).min(crate::shell::INFO_HEIGHT)
    };
    let rect = Rect::from_min_max(Pos2::new(foot.left(), foot.bottom() - height), foot.max);
    // never over the control the pointer is on: it would take that control's click
    if !on_card && pointer.is_some_and(|at| rect.contains(at)) {
        return;
    }
    egui::Area::new(card_id()).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        ui.set_min_size(rect.size());
        // the popup shadow, kept inside the column: it would fall on the status bar and the middle
        let column = Rect::from_x_y_ranges(foot.x_range(), f32::NEG_INFINITY..=foot.bottom());
        ui.painter().with_clip_rect(column).add(ui.visuals().popup_shadow.as_shape(rect, 0.0));
        paint(ui, rect, CONTROL, LINE_STRONG, PIN_ROOM);
        pin(ui, rect, false);
    });
}

impl crate::App {
    /// Once a frame after `draw`: the Info View's card, and its pin into Settings › Info View.
    pub(crate) fn info_card(&mut self, ctx: &egui::Context) {
        if let Some(view) = card(ctx, self.prefs.info_view) {
            let prefs = crate::files::Settings { info_view: view, ..self.prefs.clone() };
            self.set_prefs(ctx, prefs);
        }
    }
}

/// A `Figure`: one small plot per option, its name under it.
fn draw_figure(painter: &egui::Painter, rect: Rect, figure: Figure) {
    use engine::{Crossfade, Crossfader, Side};
    // each plot's curves as 0..1 values over 0..1 across it, with their colours
    type Curve = (Vec<f32>, Color32);
    let samples = |f: &dyn Fn(f32) -> f32| (0..=64).map(|i| f(i as f32 / 64.0)).collect::<Vec<f32>>();
    let steps = [0.25, 0.8, 0.45, 0.95, 0.15, 0.6];
    let step_at = |x: f32| steps[((x * 4.0) as usize).min(steps.len() - 1)];
    let (names, picked, plots): (Vec<&str>, usize, Vec<Vec<Curve>>) = match figure {
        Figure::Waves(picked) => (
            vec!["Sine", "Saw", "Decay", "Square"], // `Shape::ALL`'s order
            picked,
            engine::Shape::ALL.iter().map(|shape| vec![(samples(&|x| shape.at((x * 2.0).fract())), focus())]).collect(),
        ),
        Figure::Random(picked) => (
            vec!["Hold", "Glide"],
            picked,
            vec![
                vec![(samples(&|x| step_at(x)), focus())],
                vec![(
                    samples(&|x| {
                        // eased into the next value over the step, as Glide's Sine shape does
                        let (from, to) = (step_at(x), step_at(x + 0.25));
                        let t = (x * 4.0).fract();
                        from + (to - from) * (0.5 - 0.5 * (t * std::f32::consts::PI).cos())
                    }),
                    focus(),
                )],
            ],
        ),
        Figure::Crossfade(picked) => (
            Crossfade::ALL.iter().map(|curve| curve.name()).collect(),
            picked,
            Crossfade::ALL
                .iter()
                .map(|curve| {
                    let weight = |side, x| Crossfader { position: x, curve: *curve }.weight(Some(side));
                    vec![(samples(&|x| weight(Side::A, x)), DIM), (samples(&|x| weight(Side::B, x)), focus())]
                })
                .collect(),
        ),
    };
    let gap = 6.0;
    let cell = (rect.width() - gap * (plots.len() - 1) as f32) / plots.len() as f32;
    for (index, (curves, name)) in plots.iter().zip(&names).enumerate() {
        let lit = index == picked;
        let left = rect.left() + index as f32 * (cell + gap);
        let plot = Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(cell, rect.height() - 13.0));
        painter.rect_filled(plot, 0.0, if lit { RAISED } else { WELL });
        let area = plot.shrink2(Vec2::new(3.0, 4.0));
        for (values, colour) in curves {
            let points = values
                .iter()
                .enumerate()
                .map(|(i, v)| Pos2::new(area.left() + i as f32 / 64.0 * area.width(), area.bottom() - v * area.height()))
                .collect();
            let colour = if lit || picked == usize::MAX { *colour } else { colour.gamma_multiply(0.55) };
            painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, colour)));
        }
        painter.text(Pos2::new(left, rect.bottom()), Align2::LEFT_BOTTOM, *name, body(10.5), if lit { FG } else { MUTE });
    }
}

/// A `Chart` under the title: graph, stacked bar, rows, and `note` at the bottom.
fn draw_chart(painter: &egui::Painter, rect: Rect, chart: &Chart, note: &str) {
    if let Some(mark) = chart.mark {
        return draw_bars(painter, rect, chart, mark, note);
    }
    let peak = chart.history.iter().copied().fold(0.0, f32::max);
    // the graph's top: room above the peak, and the budget line in view once the load nears it
    let top = (peak * 1.25).max(chart.limit * 0.25).max(f32::EPSILON);
    let graph = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 36.0));
    painter.rect_filled(graph, 0.0, WELL);
    let at = |index: usize, value: f32| {
        let x = graph.right() - (chart.history.len() - 1 - index) as f32 * graph.width() / 59.0;
        Pos2::new(x, graph.bottom() - (value / top).min(1.0) * graph.height())
    };
    let points: Vec<Pos2> = chart.history.iter().enumerate().map(|(index, value)| at(index, *value)).collect();
    for pair in points.windows(2) {
        let floor = |p: Pos2| Pos2::new(p.x, graph.bottom());
        painter.add(egui::Shape::convex_polygon(vec![pair[0], pair[1], floor(pair[1]), floor(pair[0])], focus_band(), egui::Stroke::NONE));
    }
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, focus())));
    if chart.limit <= top {
        let y = graph.bottom() - chart.limit / top * graph.height();
        painter.hline(graph.x_range(), y, egui::Stroke::new(1.0, ORANGE.gamma_multiply(0.6)));
    }
    // on a backing, so the line never runs through them
    let scale = format!("{} {}", number(top), chart.unit);
    for (anchor, align, text) in [(graph.left_top(), Align2::LEFT_TOP, scale.as_str()), (graph.left_bottom(), Align2::LEFT_BOTTOM, "1 min")]
    {
        let galley = painter.layout_no_wrap(text.to_string(), mono(TYPE_TAG), FAINT);
        let place = align
            .anchor_size(anchor + Vec2::new(2.0, if align == Align2::LEFT_TOP { 2.0 } else { -2.0 }), galley.size() + Vec2::new(4.0, 0.0));
        painter.rect_filled(place, 0.0, WELL);
        painter.galley(place.min + Vec2::new(2.0, 0.0), galley, FAINT);
    }
    // the stacked bar: each row's part of the budget, in its colour
    let bar = Rect::from_min_size(Pos2::new(rect.left(), graph.bottom() + 6.0), Vec2::new(rect.width(), 6.0));
    painter.rect_filled(bar, 0.0, WELL);
    let mut x = bar.left();
    for row in &chart.rows {
        let Some(part) = row.part else { continue };
        let width = (part / chart.limit.max(f32::EPSILON) * bar.width()).min(bar.right() - x).max(0.0);
        painter.rect_filled(Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(width, bar.height())), 0.0, row.colour);
        x += width;
    }
    let mut y = bar.bottom() + 6.0;
    for row in &chart.rows {
        if y + 14.0 > rect.bottom() - 14.0 {
            break;
        }
        let middle = y + 7.0;
        painter.rect_filled(Rect::from_center_size(Pos2::new(rect.left() + 3.0, middle), Vec2::splat(6.0)), 0.0, row.colour);
        let value = painter.text(Pos2::new(rect.right(), middle), Align2::RIGHT_CENTER, &row.value, mono(11.0), FG);
        let room = value.left() - rect.left() - 18.0;
        let label = painter.layout(row.label.clone(), body(11.0), DIM, f32::INFINITY);
        let label = if label.size().x > room { painter.layout(row.label.clone(), body(11.0), DIM, room.max(1.0)) } else { label };
        let clip = Rect::from_min_max(Pos2::new(rect.left() + 12.0, y), Pos2::new(value.left() - 6.0, y + 14.0));
        painter.with_clip_rect(clip).galley(Pos2::new(rect.left() + 12.0, middle - label.size().y / 2.0), label, DIM);
        y += 14.0;
    }
    painter.text(Pos2::new(rect.left(), rect.bottom()), Align2::LEFT_BOTTOM, note, body(10.5), MUTE);
}

/// A `Chart` with a `mark`: a bar a row, its name and value inside it, a tick at `mark`, and `note`.
fn draw_bars(painter: &egui::Painter, rect: Rect, chart: &Chart, mark: f32, note: &str) {
    // five rows and the note in Settings' 112-point Info box; 12 so the names stand at the words' floor
    const PITCH: f32 = 12.0;
    let full = chart.limit.max(f32::EPSILON);
    let mut y = rect.top();
    for row in &chart.rows {
        if y + PITCH > rect.bottom() - 11.0 {
            break;
        }
        let bar = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), PITCH - 1.0));
        painter.rect_filled(bar, 0.0, WELL);
        let width = (row.part.unwrap_or(0.0) / full).clamp(0.0, 1.0) * bar.width();
        painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(width, bar.height())), 0.0, row.colour.gamma_multiply(0.55));
        painter.vline(bar.left() + (mark / full).clamp(0.0, 1.0) * bar.width(), bar.y_range(), egui::Stroke::new(1.0, FG));
        let value = painter.text(Pos2::new(bar.right() - 4.0, bar.center().y), Align2::RIGHT_CENTER, &row.value, mono(TYPE_TAG), FG);
        let clip = Rect::from_min_max(bar.min, Pos2::new(value.left() - 6.0, bar.bottom()));
        painter.with_clip_rect(clip).text(
            Pos2::new(bar.left() + 4.0, bar.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            body(TYPE_CAPS),
            FG,
        );
        y += PITCH;
    }
    painter.text(Pos2::new(rect.left(), rect.bottom()), Align2::LEFT_BOTTOM, note, body(10.5), MUTE);
}

/// A graph scale: whole numbers past 10, one decimal below.
fn number(value: f32) -> String {
    if value >= 10.0 { format!("{value:.0}") } else { format!("{value:.1}") }
}

type Text = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_name_is_unique() {
        let mut names: Vec<&str> = texts::all().map(|(name, ..)| *name).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "a name is used twice");
    }

    /// The Info View of the left column, and of the Settings window at a common width.
    const LEFT_BOX: Vec2 = Vec2::new(crate::shell::LEFT - 1.0, crate::shell::INFO_HEIGHT);
    const SETTINGS_BOX: Vec2 = crate::settings::INFO_SIZE;

    fn themed() -> egui::Context {
        let ctx = egui::Context::default();
        crate::style::theme(&ctx);
        // fonts are loaded at the first pass
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        ctx
    }

    /// Hover help off: nothing reaches the Info View, and what it showed goes; on again, it shows texts again.
    #[test]
    fn hover_help_off_keeps_the_info_view_idle() {
        let ctx = egui::Context::default();
        set(&ctx, text("set-tap"));
        set_hover_help(&ctx, false);
        assert_eq!(current(&ctx), idle());
        set(&ctx, text("set-tap"));
        assert_eq!(current(&ctx), idle());
        set_hover_help(&ctx, true);
        set(&ctx, text("set-tap"));
        assert_eq!(current(&ctx).title, "Tap listens to the last");
    }

    /// Every text fits its box, so none is cut off under its keys.
    #[test]
    fn every_text_fits_its_box() {
        let ctx = themed();
        let too_long: Vec<&str> = texts::all()
            .map(|(name, ..)| *name)
            .filter(|name| {
                let (size, room) = if name.starts_with("set") { (SETTINGS_BOX, 0.0) } else { (LEFT_BOX, PIN_ROOM) };
                !fits(&ctx, &text(name), size, room)
            })
            .collect();
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// Generator and effect descriptions fit with the browser's key row under them, and a generator's picture.
    #[test]
    fn every_description_fits_its_box() {
        let ctx = themed();
        let names = engine::GENERATORS.iter().map(|def| def.name).chain(engine::EFFECTS.iter().map(|def| def.name));
        let too_long: Vec<&str> = names
            .filter(|name| {
                let info = Info {
                    source: engine::GENERATORS.iter().position(|def| def.name == *name),
                    ..Info::new(*name, engine::about(name)).key("Click", "Arm").key("Drag", "Place")
                };
                !fits(&ctx, &info, LEFT_BOX, PIN_ROOM)
            })
            .collect();
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// A list row's term is every name it starts with, so "*Chase*, *Gap*" lands in the term column whole.
    #[test]
    fn a_list_row_takes_every_name_it_starts_with() {
        assert_eq!(list_row("*Loop* starts it again"), ("Loop".into(), "starts it again"));
        assert_eq!(list_row("*Chase*, *Gap* only it shows"), ("Chase, Gap".into(), "only it shows"));
        assert_eq!(list_row("*NDI* / *Syphon* other programs"), ("NDI / Syphon".into(), "other programs"));
        assert_eq!(list_row("*Bass*, *Mid* the sound, *not* a term"), ("Bass, Mid".into(), "the sound, *not* a term"));
        assert_eq!(list_row("no term here"), (String::new(), "no term here"));
    }

    /// Every name tagged with what it does to the output is a text, and none is tagged both ways.
    #[test]
    fn every_reach_names_a_text() {
        for name in texts::CHANGES_OUTPUT.iter().chain(texts::OUTPUT_STAYS) {
            assert!(texts::all().any(|(key, ..)| key == name), "no Info View text named {name}");
        }
        assert!(!texts::CHANGES_OUTPUT.iter().any(|name| texts::OUTPUT_STAYS.contains(name)));
    }

    /// No text has a run of spaces (a `\` continuation that lost its backslash shows them all).
    #[test]
    fn no_text_has_a_run_of_spaces() {
        let bad: Vec<&str> =
            texts::all().filter(|(_, title, body, _)| title.contains("  ") || body.contains("  ")).map(|(name, ..)| *name).collect();
        assert!(bad.is_empty(), "spaces in a row: {bad:?}");
    }

    /// Whether a body reads at a glance (crates/ui/CLAUDE.md, "Info View texts"): at most two paragraphs of
    /// prose, `GLANCE` characters of it in all, and at most `MOST_TERMS` list rows of `TERM_ROW` characters.
    /// None when it does, else why not.
    fn unglanceable(body: &str) -> Option<String> {
        const GLANCE: usize = 140;
        const MOST_TERMS: usize = 6;
        const TERM_ROW: usize = 60;
        let (terms, prose): (Vec<&str>, Vec<&str>) = body.lines().partition(|line| line.starts_with("- "));
        let prose_length: usize = prose.iter().map(|line| line.chars().count()).sum();
        if prose.len() > 2 {
            return Some(format!("{} paragraphs", prose.len()));
        }
        if prose_length > GLANCE {
            return Some(format!("{prose_length} characters of prose"));
        }
        if terms.len() > MOST_TERMS {
            return Some(format!("{} list rows", terms.len()));
        }
        terms.iter().find(|row| row.chars().count() > TERM_ROW).map(|row| format!("a list row of {} characters", row.chars().count()))
    }

    /// The engine's texts for people read at a glance too: generators', effects', 3D presets' and 3D sources' `about`.
    #[test]
    fn every_engine_text_reads_at_a_glance() {
        let abouts = engine::GENERATORS
            .iter()
            .map(|def| (def.name, def.about))
            .chain(engine::EFFECTS.iter().map(|def| (def.name, def.about)))
            .chain(engine::PRESETS.iter().map(|def| (def.name, def.about)))
            .chain(engine::CRAZY.iter().chain(&engine::GENERATIVE).map(|def| (def.name, def.about)));
        let long: Vec<String> = abouts.filter_map(|(name, about)| unglanceable(about).map(|why| format!("{name}: {why}"))).collect();
        assert!(long.is_empty(), "{} texts to cut down:\n{}", long.len(), long.join("\n"));
    }

    /// A 3D preset's value box hover fits in the worst case, as `every_value_text_fits_its_box` for generators.
    #[test]
    fn every_preset_value_text_fits_its_box() {
        let ctx = themed();
        let envelope = engine::Envelope { attack: 1000, decay: 1000, sustain: 100, release: 1000, trigger: 4 };
        let moved = engine::Param {
            value: 0.0,
            modulation: Some(engine::Modulation {
                source: engine::Source::Envelope(envelope),
                amount: -1.0,
                shape: engine::Shape::Sine,
                beats: 1.0,
                gate: 0.0,
                ..Default::default()
            }),
        };
        let mut too_long = Vec::new();
        for def in engine::PRESETS {
            for (index, (name, default)) in def.params.iter().enumerate() {
                let text = engine::preset_param_about(def.name, index).unwrap_or(def.about);
                let info = crate::params::info(name, &moved, (*default, def.reading(index), text), false, &engine::Signals::default());
                if !fits(&ctx, &info, LEFT_BOX, PIN_ROOM) {
                    too_long.push(format!("{} › {name}", def.name));
                }
            }
        }
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// Every text reads at a glance: the box is a hint while a hand is on a control, not a page to read.
    #[test]
    fn every_text_reads_at_a_glance() {
        let long: Vec<String> =
            texts::all().filter_map(|(name, _, body, _)| unglanceable(body).map(|why| format!("{name}: {why}"))).collect();
        assert!(long.is_empty(), "{} texts to cut down:\n{}", long.len(), long.join("\n"));
    }

    /// Heat's text gives the values where a tile changes more things: those of `jam::MORE_CHANGES`.
    #[test]
    fn heat_says_where_more_things_change() {
        let body = text("jamheat").body;
        for from in crate::jam::MORE_CHANGES {
            assert!(body.contains(&format!("{from:.2}")), "Heat's text lacks {from:.2}: {body}");
        }
    }

    /// The transition pickers' text fits for every kind, and for layers that differ.
    #[test]
    fn every_transition_text_fits_its_box() {
        let ctx = themed();
        let kinds = engine::TransitionKind::TRANSITIONS.into_iter().map(Some).chain([None]);
        let too_long: Vec<String> = kinds
            .filter(|kind| !fits(&ctx, &crate::transitions::kind_info(*kind), LEFT_BOX, PIN_ROOM))
            .map(|kind| format!("{kind:?}"))
            .collect();
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// The blend pickers' text fits for every mode, and for layers that differ.
    #[test]
    fn every_blend_text_fits_its_box() {
        let ctx = themed();
        let blends = engine::Blend::LAYER_BLENDS.into_iter().map(Some).chain([None]);
        let too_long: Vec<String> = blends
            .filter(|blend| !fits(&ctx, &crate::view::blend_info(*blend), LEFT_BOX, PIN_ROOM))
            .map(|blend| format!("{blend:?}"))
            .collect();
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// A generator's or effect's value box hover fits in the worst case it can be: its own text (else its owner's),
    /// moved by an envelope (the longest modulation sentence), its readings at both ends in the title, Reset's default.
    #[test]
    fn every_value_text_fits_its_box() {
        let ctx = themed();
        let envelope = engine::Envelope { attack: 1000, decay: 1000, sustain: 100, release: 1000, trigger: 4 };
        let by = |source| engine::Modulation { source, ..Default::default() };
        let with = engine::With { how: engine::How::Add, modulation: by(engine::Source::Envelope(envelope)) };
        let moved = engine::Param {
            value: 0.0,
            modulation: Some(engine::Modulation {
                source: engine::Source::Envelope(envelope),
                amount: -1.0,
                shape: engine::Shape::Sine,
                beats: 1.0,
                gate: 0.0,
                with: vec![with; engine::MOST_WITH],
                ..Default::default()
            }),
        };
        let signals = engine::Signals::default();
        let generators = engine::GENERATORS
            .iter()
            .map(|def| (def.name, def.params, def.about, (0..def.params.len()).map(|i| def.reading(i)).collect::<Vec<_>>()));
        let effects = engine::EFFECTS
            .iter()
            .map(|def| (def.name, def.params, def.about, (0..def.params.len()).map(|i| def.reading(i)).collect::<Vec<_>>()));
        let mut too_long = Vec::new();
        for (kind, params, about, readings) in generators.chain(effects) {
            for (index, ((name, default), reading)) in params.iter().zip(readings).enumerate() {
                let text = crate::params::about_value(kind, index, about);
                let info = crate::params::info(name, &moved, (*default, reading, text), false, &signals);
                if !fits(&ctx, &info, LEFT_BOX, PIN_ROOM) {
                    too_long.push(format!("{kind} › {name}"));
                }
            }
        }
        // with why it does nothing just now (`EffectDef::asleep`), at each value off or full
        let still = engine::Param::new(0.0);
        let mut seen = std::collections::HashSet::new();
        for def in engine::EFFECTS.iter().filter(|def| ["Backdrop", "Copies", "Motion", "Surface"].contains(&def.name)) {
            for bits in 0..1_u32 << def.params.len() {
                let values: Vec<f32> = (0..def.params.len()).map(|i| (bits >> i & 1) as f32).collect();
                for (index, (name, default)) in def.params.iter().enumerate() {
                    for why in [false, true].into_iter().filter_map(|own| def.asleep(index, &values, own)) {
                        if !seen.insert((def.name, index, why)) {
                            continue;
                        }
                        let text = format!("{} {why}", crate::params::about_value(def.name, index, def.about));
                        let info = crate::params::info(name, &still, (*default, def.reading(index), &text), false, &signals);
                        if !fits(&ctx, &info, LEFT_BOX, PIN_ROOM) {
                            too_long.push(format!("{} › {name}: {why}", def.name));
                        }
                    }
                }
            }
        }
        assert!(seen.len() > 10, "{seen:?}");
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// The New panel's texts of the crazy shapes and Generative sources fit, as do their values'.
    #[test]
    fn every_formula_source_text_fits_its_box() {
        let ctx = themed();
        let too_long: Vec<&str> = engine::CRAZY
            .iter()
            .chain(&engine::GENERATIVE)
            .filter(|def| !fits(&ctx, &Info::new(def.name, def.about), LEFT_BOX, PIN_ROOM))
            .map(|def| def.name)
            .collect();
        assert!(too_long.is_empty(), "too long for the Info View: {too_long:?}");
    }

    /// A Jam tile's hover text (its vibe and its kind, with the longest label it gets) fits.
    #[test]
    fn every_jam_tile_text_fits_its_box() {
        let ctx = themed();
        for vibe in crate::jam::Vibe::ALL {
            for kind in crate::jam::Kind::ALL {
                // as `jam_tile` builds it: the tile's own change in the title, all of a hot tile's in the text
                let title = format!("{} ({}): Chromatic aberration → Mosh bleed", kind.name(), vibe.name());
                let label = "Pixel sort → Mosh bleed, + Hex kaleido; Dice; \
                             Random → Chromatic aberration Amount, Kick → Thickness; Magenta; Brighter";
                for text in [format!("{} {}", vibe.about(), kind.about()), format!("With it: {}.", literal(label))] {
                    let info = Info::new(title.clone(), text).key("1", "Pick").key("⇧ Click", "Pick now").key("Right-click", "Let go");
                    assert!(fits(&ctx, &info, LEFT_BOX, PIN_ROOM), "{vibe:?} {kind:?} is too long for the Info View: {}", info.body);
                }
            }
        }
    }

    #[test]
    fn markup_is_styled_and_literal_text_is_not() {
        let job = rich("Press [⌘Z] in *Perform*.", DIM, 200.0);
        let shown: String = job.text.clone();
        assert_eq!(shown, "Press \u{a0}⌘Z\u{a0} in Perform.");
        assert!(job.sections.iter().any(|section| section.format.background == RAISED));
        assert!(job.sections.iter().any(|section| section.format.color == FG));
        let path = literal("/shows/*best*/[a].mov");
        assert_eq!(rich(&path, DIM, 200.0).text, "/shows/*best*/[a].mov");
    }

    /// Renders a contact sheet of Info Views: `FRAKTVLIZER_SHOT=dir cargo test -p fraktvlizer
    /// render_the_info_view -- --ignored`.
    #[test]
    #[ignore]
    fn render_the_info_view() {
        let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
        let names: Vec<&str> = std::env::var("FRAKTVLIZER_INFO")
            .map(|list| list.split(',').map(|name| &*name.to_string().leak()).collect())
            .unwrap_or_else(|_| texts::all().map(|(name, ..)| *name).collect());
        let mut infos: Vec<Info> = names.iter().map(|name| text(name)).collect();
        infos.insert(0, Info::new("LFO shape", "How the value moves over one swing.").figure(Figure::Waves(1)));
        infos.insert(1, Info::new("Random", "x").figure(Figure::Random(0)));
        let columns = 6;
        let rows = infos.len().div_ceil(columns);
        let size = Vec2::new(LEFT_BOX.x * columns as f32, LEFT_BOX.y * rows as f32);
        let mut frames = 0;
        let mut harness = egui_kittest::Harness::builder().with_size(size).build_ui(move |ui| {
            frames += 1;
            if frames == 1 {
                crate::style::theme(ui.ctx()); // the fonts arrive with the next frame
                return;
            }
            for (index, info) in infos.iter().enumerate() {
                set(ui.ctx(), info.clone());
                let at = Pos2::new((index % columns) as f32 * LEFT_BOX.x, (index / columns) as f32 * LEFT_BOX.y);
                view(ui, Rect::from_min_size(at, LEFT_BOX));
            }
        });
        harness.run_steps(2);
        harness.render().expect("a GPU").save(format!("{dir}/info.png")).unwrap();
    }
}
