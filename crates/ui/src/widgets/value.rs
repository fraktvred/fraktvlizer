//! The one value box for every slider and number.
use super::*;
use std::ops::RangeInclusive;
use std::time::Duration;

/// How a value is shown and typed: `shown = value × scale`, with `decimals` and `suffix`.
#[derive(Clone, Copy)]
struct Format {
    scale: f32,
    decimals: usize,
    suffix: &'static str,
}

/// The one widget for every slider and number (the board's `.box`). Drag left/right or up/down to
/// change it by how far you drag, ⇧ for fine; click without moving to type; double-click resets;
/// the arrows step 1% with keyboard focus. A modulated parameter shows its range as a band and the
/// live value as a tick.
pub struct Value<'a> {
    label: &'a str,
    value: &'a mut f32,
    range: RangeInclusive<f32>,
    default: f32,
    format: Format,
    integer: bool,
    band: Option<(f32, f32)>,
    live: Option<f32>,
    quiet: bool,
    fill: bool,
    centred: bool,
    /// The fill runs from 0 to the value, for a range either side of 0, and a value above 0 shows its +.
    signed: bool,
    height: f32,
    enabled: bool,
    /// How a 0..1 parameter reads: steps or a range, shown, typed and stepped in its own terms.
    reading: Option<engine::Reading>,
    /// Stands for several values that differ (layers picked together): shows "Mixed" and no fill;
    /// a drag moves on from the value given, typing starts empty.
    mixed: bool,
    /// A colour picker's channel: in place of the fill, a strip along the foot in the colours the
    /// value goes through (each fraction's colour) and a tick at the value.
    strip: Option<&'a dyn Fn(f32) -> Color32>,
    /// The range is round (a hue): the modulation's band wraps past either end.
    round: bool,
}

/// How long after a click a second one still makes it a double-click; typing starts only then, so
/// a double-click resets instead of opening the field.
const DOUBLE_CLICK: f64 = 0.3;

#[derive(Clone)]
enum Editing {
    /// Clicked at this time; typing starts unless a second click comes first.
    Pending(f64),
    Typing(String),
}

impl<'a> Value<'a> {
    pub fn new(label: &'a str, value: &'a mut f32, range: RangeInclusive<f32>) -> Self {
        let default = *range.start();
        Value {
            label,
            value,
            range,
            default,
            format: Format { scale: 1.0, decimals: 2, suffix: "" },
            integer: false,
            band: None,
            live: None,
            quiet: false,
            fill: true,
            centred: false,
            signed: false,
            height: ROW,
            enabled: true,
            reading: None,
            mixed: false,
            strip: None,
            round: false,
        }
    }
    /// A colour channel: `colour_at` gives the colour each fraction of the range shows.
    pub fn strip(mut self, colour_at: &'a dyn Fn(f32) -> Color32) -> Self {
        self.strip = Some(colour_at);
        self
    }
    /// The range goes round (a hue), so a modulation's band past one end comes in at the other.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }
    /// The values it stands for differ: it says "Mixed" until changed.
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
    /// Show, type and step a 0..1 parameter as `reading` says (a stepped one snaps while dragged).
    pub fn reading(mut self, reading: engine::Reading) -> Self {
        self.reading = (reading != engine::Reading::Plain).then_some(reading);
        self
    }
    pub fn default(mut self, default: f32) -> Self {
        self.default = default;
        self
    }
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.format.decimals = decimals;
        self
    }
    pub fn suffix(mut self, suffix: &'static str) -> Self {
        self.format.suffix = suffix;
        self
    }
    /// Shown and typed as a percentage of 1.
    pub fn percent(mut self) -> Self {
        self.format = Format { scale: 100.0, decimals: 0, suffix: "%" };
        self
    }
    /// A turn of 0..1 shown and typed in whole degrees (a colour's Hue).
    pub fn degrees(mut self) -> Self {
        self.format = Format { scale: 360.0, decimals: 0, suffix: "°" };
        self
    }
    /// Whole numbers only, a drag moves one step per 8 points.
    pub fn integer(mut self) -> Self {
        self.integer = true;
        self.format.decimals = 0;
        self
    }
    /// The range a modulator moves it over, and where it is this frame.
    pub fn modulated(mut self, band: (f32, f32), live: f32) -> Self {
        self.band = Some(band);
        self.live = Some(live);
        self
    }
    /// The label small and in mute (a layer header's Opacity).
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }
    /// A number with no fill bar (BPM, a grid size).
    pub fn number(mut self) -> Self {
        self.fill = false;
        self
    }
    /// A value either side of 0 (a range from below 0 to above it): filled from 0 out, signed.
    pub fn signed(mut self) -> Self {
        self.signed = true;
        self
    }
    pub fn centred(mut self) -> Self {
        self.centred = true;
        self.fill = false;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// The stored value that reads 0, when the fill should run out from it: `signed`, or a reading's
    /// range either side of 0 (the 3D Placement turns, -180..180 stored 0..1).
    fn zero(&self) -> Option<f32> {
        match self.reading {
            Some(engine::Reading::Range { min, max }) if min < 0.0 && max > 0.0 => Some(-min / (max - min)),
            _ => self.signed.then_some(0.0),
        }
    }

    /// Where the fill starts (a stored value): 0 for a value read either side of it (`zero`), else
    /// the default where it lies inside the range, so only a change from it shows; a default at an
    /// end (Opacity's 100 %, anything defaulting to 0) fills from the range's start, as Opacity at
    /// 30 % filling from 30 to 100 would read backwards.
    pub(super) fn fill_origin(&self) -> f32 {
        let (start, end) = (*self.range.start(), *self.range.end());
        self.zero().unwrap_or(if self.default > start && self.default < end { self.default } else { start })
    }

    pub(super) fn shown(&self, value: f32) -> String {
        if let Some(reading) = &self.reading {
            let shown = reading.show(value);
            let above_zero = self.zero().is_some() && shown.parse::<f32>().is_ok_and(|number| number > 0.0);
            return if above_zero && !shown.starts_with('+') { format!("+{shown}") } else { shown };
        }
        let sign = if self.signed && value * self.format.scale >= 0.5 * 0.1f32.powi(self.format.decimals as i32) { "+" } else { "" };
        format!("{sign}{:.*}{}", self.format.decimals, value * self.format.scale, self.format.suffix)
    }

    fn fraction(&self, value: f32) -> f32 {
        let span = self.range.end() - self.range.start();
        if span <= 0.0 { 0.0 } else { ((value - self.range.start()) / span).clamp(0.0, 1.0) }
    }

    pub(super) fn parse(&self, typed: &str) -> Option<f32> {
        if let Some(reading) = &self.reading {
            return reading.parse(typed);
        }
        // "nan" parses as a number and passes every clamp; saved, it is `null`, which no show loads again
        let number: f32 = typed
            .trim()
            .trim_end_matches(self.format.suffix)
            .trim()
            .replace(',', ".")
            .parse()
            .ok()
            .filter(|number: &f32| number.is_finite())?;
        let value = (number / self.format.scale).clamp(*self.range.start(), *self.range.end());
        Some(if self.integer { value.round() } else { value })
    }

    pub fn show(self, ui: &mut Ui, width: f32) -> Response {
        let size = Vec2::new(width.max(24.0), self.height);
        let sense = if self.enabled { Sense::click_and_drag() } else { Sense::hover() };
        let (rect, mut response) = ui.allocate_exact_size(size, sense);
        let id = response.id;
        let now = ui.input(|input| input.time);
        let mut editing = ui.data(|data| data.get_temp::<Editing>(id));
        let before = *self.value;
        let span = self.range.end() - self.range.start();

        if response.double_clicked() {
            *self.value = self.default;
            editing = None;
        } else if response.clicked() {
            editing = Some(Editing::Pending(now));
            ui.ctx().request_repaint_after(Duration::from_secs_f64(DOUBLE_CLICK + 0.02));
        }
        if let Some(Editing::Pending(at)) = editing
            && now - at > DOUBLE_CLICK
        {
            editing = Some(Editing::Typing(self.typed_start()));
        }
        if response.dragged() {
            let delta = response.drag_delta();
            let fine = if ui.input(|input| input.modifiers.shift) { 0.1 } else { 1.0 };
            // the larger way this frame, so a diagonal drag (right and down) doesn't cancel itself out
            let moved = if delta.x.abs() >= delta.y.abs() { delta.x } else { -delta.y } * fine;
            let snapping = self.reading.filter(|reading| matches!(reading, engine::Reading::Steps(_)));
            if let Some(reading) = snapping {
                // the unsnapped value follows the pointer, so a slow drag still reaches the next step
                let raw_id = id.with("raw");
                let raw = if response.drag_started() { *self.value } else { ui.data(|data| data.get_temp(raw_id)).unwrap_or(*self.value) };
                let raw = (raw + moved / size.x * span).clamp(*self.range.start(), *self.range.end());
                ui.data_mut(|data| data.insert_temp(raw_id, raw));
                *self.value = reading.snap(raw);
            } else if self.integer {
                let acc_id = id.with("drag");
                let acc = ui.data(|data| data.get_temp::<f32>(acc_id)).unwrap_or(0.0) + moved / 8.0;
                let steps = acc.trunc();
                ui.data_mut(|data| data.insert_temp(acc_id, acc - steps));
                *self.value = (*self.value + steps).clamp(*self.range.start(), *self.range.end());
            } else {
                *self.value = (*self.value + moved / size.x * span).clamp(*self.range.start(), *self.range.end());
            }
        }
        if response.gained_focus()
            && editing.is_none()
            && ui.data_mut(|data| data.remove_temp::<f64>(tabbed_id())).is_some_and(|at| now - at < 0.5)
        {
            editing = Some(Editing::Typing(self.typed_start()));
        }
        if response.has_focus() && !matches!(editing, Some(Editing::Typing(_))) {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
            });
            let (up, down, enter) = ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp),
                    input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown),
                    input.key_pressed(Key::Enter),
                )
            });
            let step = if self.integer { 1.0 } else { span * 0.01 };
            let way = up as i32 - down as i32;
            let moved = way as f32 * step;
            if let Some(next) = self.reading.and_then(|reading| reading.step(*self.value, way)).filter(|_| way != 0) {
                *self.value = next;
            } else if moved != 0.0 {
                *self.value = (*self.value + moved).clamp(*self.range.start(), *self.range.end());
            }
            if enter {
                editing = Some(Editing::Typing(self.typed_start()));
            }
        }

        let typing = matches!(editing, Some(Editing::Typing(_)));
        let hot = response.hovered() && self.enabled;
        if self.enabled && !typing {
            if response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if hot {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
        well(ui, rect, hot, typing || response.dragged(), if typing { GROUND } else { WELL });
        let painter = ui.painter_at(rect.shrink(1.0));
        let inner = rect.shrink(1.0);
        let x_of = |fraction: f32| inner.left() + inner.width() * fraction;
        let mixed = self.mixed && *self.value == before && !response.dragged();
        if self.fill && !typing && !mixed {
            if let Some((low, high)) = self.band {
                let band = |a: f32, b: f32| {
                    painter.rect_filled(Rect::from_x_y_ranges(x_of(a)..=x_of(b), inner.y_range()), 0.0, focus_band());
                };
                if self.round {
                    // a round range is 0..1 (a hue): the band past one end comes back in at the other
                    let (a, b) = (low.min(high), low.max(high));
                    if b - a >= 1.0 {
                        band(0.0, 1.0);
                    } else {
                        let (from, to) = (a.rem_euclid(1.0), b.rem_euclid(1.0));
                        if from <= to {
                            band(from, to);
                        } else {
                            band(from, 1.0);
                            band(0.0, to);
                        }
                    }
                } else {
                    band(self.fraction(low.min(high)), self.fraction(low.max(high)));
                }
            }
            if let Some(colour_at) = self.strip {
                const STEPS: usize = 48;
                let foot = (inner.bottom() - 3.0)..=inner.bottom();
                for step in 0..STEPS {
                    let (a, b) = (step as f32 / STEPS as f32, (step + 1) as f32 / STEPS as f32);
                    painter.rect_filled(Rect::from_x_y_ranges(x_of(a)..=x_of(b), foot.clone()), 0.0, colour_at((a + b) / 2.0));
                }
                let x = x_of(self.fraction(*self.value)).clamp(inner.left() + 1.0, inner.right() - 1.0);
                painter.rect_filled(Rect::from_x_y_ranges((x - 1.0)..=(x + 1.0), (inner.bottom() - 8.0)..=inner.bottom()), 0.0, FG);
            } else {
                let fill = if response.dragged() { FILL_ACTIVE } else { FILL_QUIET };
                let origin = self.fill_origin();
                let (from, to) = (x_of(self.fraction(origin)), x_of(self.fraction(*self.value)));
                painter.rect_filled(Rect::from_x_y_ranges(from.min(to)..=from.max(to), inner.y_range()), 0.0, fill);
                if origin != *self.range.start() {
                    painter.vline(from, inner.y_range(), Stroke::new(1.0, LINE_STRONG));
                }
            }
            if let Some(live) = self.live {
                let x = x_of(self.fraction(live));
                painter.rect_filled(Rect::from_x_y_ranges((x - 1.0)..=(x + 1.0), inner.y_range()), 0.0, focus());
            }
        }
        let fade = |colour: Color32| if self.enabled { colour } else { colour.gamma_multiply(0.4) };
        let (label_font, label_colour) =
            if self.quiet || !self.fill { (body(11.0), MUTE) } else { (body(if self.height < ROW { 11.0 } else { 12.0 }), DIM) };
        let y = rect.center().y;
        let shown_width = painter.layout_no_wrap(self.shown(*self.value), mono(11.0), FG).size().x;
        let label_width = painter.layout_no_wrap(self.label.to_string(), label_font.clone(), FG).size().x;
        // a long stepped value ("Left onto right") ran over the label in a narrow node box: as a
        // picker does, the label goes when both don't fit, and the Info View names the control
        let label_fits = typing || room_for_label(label_width, shown_width, rect.width());
        if !self.label.is_empty() && !self.centred && label_fits {
            painter.text(Pos2::new(rect.left() + 7.0, y), Align2::LEFT_CENTER, self.label, label_font, fade(label_colour));
        }
        match editing {
            Some(Editing::Typing(mut typed)) => {
                let edit_id = id.with("typing");
                let field =
                    Rect::from_min_max(Pos2::new(rect.center().x, rect.top() + 1.0), Pos2::new(rect.right() - 4.0, rect.bottom() - 1.0));
                let field = if self.label.is_empty() || self.centred { rect.shrink2(Vec2::new(4.0, 1.0)) } else { field };
                let edit = egui::TextEdit::singleline(&mut typed)
                    .id(edit_id)
                    .font(mono(11.0))
                    .text_color(FG)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(2, 3))
                    .align(if self.centred { Align2::CENTER_CENTER } else { Align2::RIGHT_CENTER });
                let output = ui.put(field, edit);
                if !output.has_focus() && !output.lost_focus() {
                    output.request_focus();
                    // the whole value selected, so typing replaces it
                    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), edit_id).unwrap_or_default();
                    let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(typed.chars().count()));
                    state.cursor.set_char_range(Some(all));
                    state.store(ui.ctx(), edit_id);
                }
                let (enter, escape) = ui.input(|input| (input.key_pressed(Key::Enter), input.key_pressed(Key::Escape)));
                let out_of_range = !typed.trim().is_empty() && self.parse(&typed).is_none();
                if out_of_range {
                    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, RED), StrokeKind::Inside);
                    info::set(ui.ctx(), self.unreadable_info());
                }
                if escape {
                    editing = None;
                } else if enter && out_of_range {
                    // ↵ on what can't be read keeps the field open to fix it; clicking away still drops it
                    output.request_focus();
                    editing = Some(Editing::Typing(typed));
                } else if output.lost_focus() || enter {
                    if let Some(value) = self.parse(&typed) {
                        *self.value = value;
                    }
                    editing = None;
                    if ui.input(|input| input.key_pressed(Key::Tab)) {
                        // Tab moved the focus on: the box it lands on opens for typing, as this one was
                        ui.data_mut(|data| data.insert_temp(tabbed_id(), now));
                    } else {
                        response.request_focus(); // so the arrows keep working on it
                    }
                } else {
                    editing = Some(Editing::Typing(typed));
                }
            }
            _ => {
                // the id the typing field takes, so the widgets after this box keep theirs when it
                // comes and goes (the next box, tabbed into, lost its typing with a new id)
                ui.skip_ahead_auto_ids(1);
                let shown = if mixed { "Mixed".to_string() } else { self.shown(*self.value) };
                // violet while something moves it; mute at a default the fill runs out from, the box then empty
                let origin = self.fill_origin();
                let colour = if self.live.is_some() {
                    focus()
                } else if self.fill && !mixed && origin != *self.range.start() && *self.value == origin {
                    MUTE
                } else {
                    FG
                };
                if self.centred {
                    painter.text(rect.center(), Align2::CENTER_CENTER, shown, mono(11.0), fade(colour));
                } else {
                    painter.text(Pos2::new(rect.right() - 7.0, y), Align2::RIGHT_CENTER, shown, mono(11.0), fade(colour));
                }
            }
        }
        ui.data_mut(|data| match &editing {
            Some(editing) => {
                data.insert_temp(id, editing.clone());
            }
            None => {
                data.remove::<Editing>(id);
            }
        });
        if *self.value != before {
            response.mark_changed();
        }
        let (name, value) = (self.label.to_string(), *self.value as f64);
        reachable(ui, &response, || WidgetInfo::slider(self.enabled, value, &name));
        response
    }

    /// The Info View text while typed text can't be read: what the box takes, in shown units.
    fn unreadable_info(&self) -> Info {
        let name = if self.label.is_empty() { "Value" } else { self.label };
        let body = match self.reading {
            Some(engine::Reading::Steps(steps)) if !steps.names.is_empty() => {
                format!("{name} takes {} to {}.", steps.label(0), steps.label(steps.count() - 1))
            }
            Some(reading) => format!("{name} takes a number from {} to {}.", reading.show(0.0), reading.show(1.0)),
            None => format!("{name} takes a number from {} to {}.", self.shown(*self.range.start()), self.shown(*self.range.end())),
        };
        Info::new(name, body)
    }

    fn typed_start(&self) -> String {
        if self.mixed {
            return String::new();
        }
        if let Some(reading) = &self.reading {
            return reading.show(*self.value);
        }
        format!("{:.*}", self.format.decimals, *self.value * self.format.scale)
    }
}

/// When a typing value box last handed the focus on with Tab.
fn tabbed_id() -> egui::Id {
    egui::Id::unique("value tabbed from typing")
}

/// Whether a value box `width` wide holds its label and its value side by side: each `inset` (7 px)
/// from its edge and at least `label-gap` (12 px) apart, as a picker's are.
pub(super) fn room_for_label(label: f32, value: f32, width: f32) -> bool {
    7.0 + label + 12.0 + value + 7.0 <= width
}

/// The Info View text of a value box that has no text of its own: its name, the exact value, and
/// the value box's keys.
pub fn value_info(name: &str, shown: String) -> Info {
    Info::new(format!("{name} {shown}"), info::text("value").body)
        .key("Drag", "Change")
        .key("⇧ Drag", "Fine")
        .key("Click", "Type")
        .key("Double-click", "Reset")
}
