//! The one dialog look (`CDialogs` board, UI refresh Decision 16): a 24 px strip with the title in
//! capitals and a close cross, the body on CONTROL, a footer of answers right-aligned. A modal dims
//! the window with SCRIM except the Program and Preview monitors: the show is never hidden by a question.
use crate::icons::Icon;
use crate::style::*;
use crate::widgets::{Button, strip_at};
use eframe::egui::{self, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2};

/// The strip's height, as a panel's.
const STRIP: f32 = 24.0;

/// A dialog to show this frame: `modal` (dims the window, keeps the monitors lit) or `window` (Settings,
/// the Media manager, the keyboard overview: the same strip and edge, no dimming).
pub(crate) struct Dialog<'a> {
    id: Id,
    title: &'a str,
    /// Plain text at the strip's right, before the cross.
    note: String,
    width: f32,
    /// The rects left lit by the scrim; None for a window, which has no scrim.
    lit: Option<&'a [Rect]>,
    area: Option<egui::Area>,
    /// The body's ground and inset: CONTROL and 10 × 12 for a question; a window or a dialog that lays out
    /// its own strips and lists gets its own.
    ground: Color32,
    margin: egui::Margin,
    /// Only the Cancel answer closes it: Esc, the cross and a click beside it do nothing (a run under way).
    held: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cancel,
    Plain,
    Danger,
    Default,
}

struct Answer<A> {
    label: String,
    kind: Kind,
    value: Option<A>,
    enabled: bool,
    /// Its Info View text, by name (`info::text`).
    hint: Option<&'static str>,
}

/// The answers along a dialog's foot. They are drawn in one order whatever order they are added in:
/// Cancel, the plain ones, the risky one, the default last.
pub(crate) struct Footer<A> {
    answers: Vec<Answer<A>>,
    /// A line at the footer's left, as what still stands in the way of Done.
    note: Option<(String, Color32)>,
}

impl<A: Clone> Footer<A> {
    pub fn new() -> Self {
        Footer { answers: Vec::new(), note: None }
    }
    fn add(&mut self, label: impl Into<String>, kind: Kind, value: Option<A>) -> &mut Self {
        self.answers.push(Answer { label: label.into(), kind, value, enabled: true, hint: None });
        self
    }
    /// The way out (quiet): also Esc, the cross and a click beside a modal.
    pub fn cancel(&mut self, label: impl Into<String>) -> &mut Self {
        self.add(label, Kind::Cancel, None)
    }
    pub fn button(&mut self, label: impl Into<String>, value: A) -> &mut Self {
        self.add(label, Kind::Plain, Some(value))
    }
    /// A destructive answer, in red; never the default.
    pub fn danger(&mut self, label: impl Into<String>, value: A) -> &mut Self {
        self.add(label, Kind::Danger, Some(value))
    }
    /// The answer ↵ picks, with its ↵ chip; at most one.
    pub fn default(&mut self, label: impl Into<String>, value: A) -> &mut Self {
        self.add(label, Kind::Default, Some(value))
    }
    /// Whether the answer added last can be picked.
    pub fn enabled(&mut self, enabled: bool) -> &mut Self {
        if let Some(answer) = self.answers.last_mut() {
            answer.enabled = enabled;
        }
        self
    }
    /// The Info View text of the answer added last, by name (`info::text`).
    pub fn hint(&mut self, name: &'static str) -> &mut Self {
        if let Some(answer) = self.answers.last_mut() {
            answer.hint = Some(name);
        }
        self
    }
    pub fn note(&mut self, text: impl Into<String>, colour: Color32) -> &mut Self {
        self.note = Some((text.into(), colour));
        self
    }
    fn default_answer(&self) -> Option<&Answer<A>> {
        self.answers.iter().find(|answer| answer.kind == Kind::Default && answer.enabled)
    }
}

/// What came of a dialog this frame.
pub(crate) struct Shown<R, A> {
    pub inner: R,
    /// The answer picked: clicked, or the default by ↵.
    pub picked: Option<A>,
    /// Cancel was clicked, or Esc, the cross or a click beside it.
    pub cancelled: bool,
}

impl<'a> Dialog<'a> {
    /// A question that blocks the app: the window dims under it, but for the `lit` monitors.
    pub fn modal(salt: &str, title: &'a str, lit: &'a [Rect]) -> Self {
        Dialog {
            id: Id::unique(("dialog", salt)),
            title,
            note: String::new(),
            width: 380.0,
            lit: Some(lit),
            area: None,
            ground: CONTROL,
            margin: egui::Margin { left: 10, right: 10, top: 12, bottom: 12 },
            held: false,
        }
    }
    /// A tool over the app (Settings, the Media manager, the keyboard overview): strip and edge, no dimming;
    /// its body lays itself out on GROUND.
    pub fn window(salt: &str, title: &'a str) -> Self {
        Dialog { lit: None, ground: GROUND, margin: egui::Margin::ZERO, ..Dialog::modal(salt, title, &[]) }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
    pub fn area(mut self, area: egui::Area) -> Self {
        self.area = Some(area);
        self
    }
    /// The body lays out its own strips and margins, on CONTROL.
    pub fn flush(mut self) -> Self {
        self.margin = egui::Margin::ZERO;
        self
    }
    pub fn held(mut self) -> Self {
        self.held = true;
        self
    }
    /// The id its area is shown under, for whoever keeps a size for it.
    pub fn id(&self) -> Id {
        self.id
    }

    pub fn show<R, A: Clone>(self, ctx: &egui::Context, footer: Footer<A>, contents: impl FnOnce(&mut Ui) -> R) -> Shown<R, A> {
        let mut picked = None;
        // Cancel clicked; the cross, Esc and a click beside it only dismiss, which a held dialog ignores
        let mut cancelled = false;
        let mut dismissed = false;
        let modal = egui::Modal::new(self.id)
            .area(self.area.unwrap_or_else(|| egui::Modal::default_area(self.id)))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                if let Some(lit) = self.lit {
                    // the same layer, painted before the dialog: under it, over every panel
                    let screen = ui.ctx().content_rect();
                    let painter = ui.painter().with_clip_rect(screen);
                    for rect in scrim(screen, lit) {
                        painter.rect_filled(rect, 0.0, SCRIM);
                    }
                }
                let frame = egui::Frame::new().fill(self.ground).stroke(Stroke::new(1.0, LINE_STRONG)).shadow(ui.visuals().window_shadow);
                frame
                    .show(ui, |ui| {
                        ui.set_width(self.width);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let (head, _) = ui.allocate_exact_size(Vec2::new(self.width, STRIP), Sense::hover());
                        let cross = Rect::from_min_max(Pos2::new(head.right() - STRIP, head.top()), head.max);
                        ui.painter().rect_filled(head, 0.0, PANEL);
                        strip_at(ui, Rect::from_min_max(head.min, Pos2::new(cross.left() + 6.0, head.bottom())), self.title, &self.note);
                        ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, LINE));
                        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(cross));
                        if Button::icon(Icon::Cross, "Close dialog").quiet().width(STRIP).height(STRIP).show(&mut bar).clicked() {
                            dismissed = true;
                        }
                        let inner = egui::Frame::new()
                            .fill(self.ground)
                            .inner_margin(self.margin)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                contents(ui)
                            })
                            .inner;
                        if !footer.answers.is_empty() {
                            ui.painter().hline(ui.min_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, LINE_FAINT));
                            // ids of their own: rows in the body come and go, and a click on a moved id is lost
                            ui.scope_builder(egui::UiBuilder::new().scope_id(self.id.with("footer")), |ui| {
                                egui::Frame::new().fill(CONTROL).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        answers(ui, &footer, &mut picked, &mut cancelled);
                                        if let Some((text, colour)) = &footer.note {
                                            ui.add_space(8.0);
                                            ui.label(egui::RichText::new(text).font(body(11.0)).color(*colour));
                                        }
                                    });
                                });
                            });
                        }
                        inner
                    })
                    .inner
            });
        // asked only when it counts: should_close consumes the Esc
        if !self.held && (dismissed || modal.should_close()) {
            cancelled = true;
        }
        // ↵ answers with the default unless a field or a focused button (Tab) takes the key itself
        let free = modal.is_top_modal
            && !modal.any_popup_open
            && !ctx.egui_wants_keyboard_input()
            && ctx.memory(|memory| memory.focused()).is_none();
        if picked.is_none()
            && !cancelled
            && free
            && let Some(default) = footer.default_answer()
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
        {
            picked = default.value.clone();
        }
        Shown { inner: modal.inner, picked, cancelled }
    }
}

/// A question's body: its first line says what will happen (`lead`, FG), then the rest (`text`, DIM; may be empty).
pub(crate) fn says(ui: &mut Ui, lead: &str, text: &str) {
    ui.label(egui::RichText::new(lead).font(medium(12.0)).color(FG));
    if !text.is_empty() {
        ui.add_space(5.0);
        ui.label(egui::RichText::new(text).font(body(11.5)).color(DIM));
    }
}

/// The footer's answers, right to left: the default first, so it ends up last.
fn answers<A: Clone>(ui: &mut Ui, footer: &Footer<A>, picked: &mut Option<A>, cancelled: &mut bool) {
    for kind in [Kind::Default, Kind::Danger, Kind::Plain, Kind::Cancel] {
        for answer in footer.answers.iter().rev().filter(|answer| answer.kind == kind) {
            let button = match kind {
                Kind::Cancel => Button::new(&answer.label).quiet(),
                Kind::Plain => Button::new(&answer.label),
                Kind::Danger => Button::new(&answer.label).danger(),
                Kind::Default => Button::new(&answer.label).default().key("↵"),
            };
            let response = button.enabled(answer.enabled).show(ui);
            let response = match answer.hint {
                Some(name) => crate::info::Hint::hint(response, ui, name),
                None => response,
            };
            if response.clicked() {
                match kind {
                    Kind::Cancel => *cancelled = true,
                    _ => *picked = answer.value.clone(),
                }
            }
        }
    }
}

/// The parts of `screen` outside every `lit` rect, as bands of rectangles: with the monitors side by
/// side, the four around them and the gap between.
pub(crate) fn scrim(screen: Rect, lit: &[Rect]) -> Vec<Rect> {
    let lit: Vec<Rect> = lit.iter().map(|rect| rect.intersect(screen)).filter(|rect| rect.is_positive()).collect();
    let mut ys: Vec<f32> = lit.iter().flat_map(|rect| [rect.top(), rect.bottom()]).chain([screen.top(), screen.bottom()]).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    let mut out = Vec::new();
    for band in ys.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let mut holes: Vec<(f32, f32)> =
            lit.iter().filter(|rect| rect.top() < bottom && rect.bottom() > top).map(|rect| (rect.left(), rect.right())).collect();
        holes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut x = screen.left();
        for (left, right) in holes.into_iter().chain([(screen.right(), screen.right())]) {
            if left > x {
                out.push(Rect::from_min_max(Pos2::new(x, top), Pos2::new(left, bottom)));
            }
            x = x.max(right);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// A question with Cancel, a risky answer and a default; the state is what came of it, as words.
    fn question() -> Harness<'static, Vec<&'static str>> {
        // the fonts go in on the first frame and are used from the next
        let mut themed = false;
        Harness::builder().with_size(Vec2::new(600.0, 400.0)).build_ui_state(
            move |ui, said: &mut Vec<&'static str>| {
                if !themed {
                    crate::style::theme(ui.ctx());
                    themed = true;
                    return;
                }
                let mut footer = Footer::new();
                footer.cancel("Cancel").danger("Discard", "discard").default("Save", "save");
                let shown = Dialog::modal("test", "Test", &[]).show(ui.ctx(), footer, |ui| says(ui, "It saves", ""));
                said.extend(shown.picked);
                if shown.cancelled {
                    said.push("cancel");
                }
            },
            Vec::new(),
        )
    }

    #[test]
    fn esc_cancels_enter_picks_the_default_and_a_click_leaves_no_focus_ring() {
        let mut harness = question();
        harness.run_steps(3);
        harness.key_press(Key::Escape);
        harness.run_steps(1);
        harness.key_press(Key::Enter);
        harness.run_steps(1);
        assert_eq!(*harness.state(), ["cancel", "save"]);
        let at = harness.get_by_label("Discard").rect().center();
        harness.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        harness.run_steps(2);
        assert_eq!(harness.state().last(), Some(&"discard"));
        assert!(harness.ctx.memory(|memory| memory.focused()).is_none(), "a click gives no focus, so no ring shows");
        // Tab moves the focus to a button: ↵ is that button's, not the default's
        harness.key_press(Key::Tab);
        harness.run_steps(1);
        assert!(harness.ctx.memory(|memory| memory.focused()).is_some());
        let before = harness.state().len();
        harness.key_press(Key::Enter);
        harness.run_steps(1);
        assert!(!harness.state()[before..].contains(&"save"), "{:?}", harness.state());
    }

    fn area(rects: &[Rect]) -> f32 {
        rects.iter().map(|rect| rect.area()).sum()
    }

    #[test]
    fn the_scrim_covers_all_but_the_monitors() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 50.0));
        assert_eq!(scrim(screen, &[]), vec![screen]);
        let preview = Rect::from_min_size(Pos2::new(60.0, 10.0), Vec2::new(16.0, 9.0));
        let program = Rect::from_min_size(Pos2::new(80.0, 10.0), Vec2::new(16.0, 9.0));
        let dimmed = scrim(screen, &[program, preview]);
        assert_eq!(area(&dimmed), 5000.0 - 2.0 * 144.0);
        assert!(dimmed.iter().all(|rect| !rect.intersects(program.shrink(0.1)) && !rect.intersects(preview.shrink(0.1))));
        // the gap between them is dimmed too, and an overlap counts once
        assert!(dimmed.iter().any(|rect| rect.contains(Pos2::new(78.0, 15.0))));
        assert_eq!(area(&scrim(screen, &[program, program.translate(Vec2::new(-8.0, 0.0))])), 5000.0 - 24.0 * 9.0);
    }
}
