//! The MASTER lane (design canvas "Fraktvlizer master layer", user 2026-12-18): in Classic a lane in the
//! deck's own grid, between the column buttons and the top layer, its header the master's opacity, speed,
//! Strobe, Flash and Blackout, and each composition effect a cell in a column with its values, then a
//! "+ Effect, or drop one" cell; folded, and always in Jam, one strip of the chain's names. Its detail is
//! the inspector's Master panel (M, Inspect).

use super::*;

/// The open lane's height: three rows of the header with its margins.
pub(super) const OPEN: f32 = 6.0 + 3.0 * ROW + 2.0 * 4.0 + 6.0;
/// The folded lane's height, and Jam's strip's.
const STRIP: f32 = 24.0;
/// A value's row in a cell.
const VALUE_ROW: f32 = 18.0;
/// A cell's place in the chain, the payload of a cell dragged to another place.
#[derive(Clone, Copy)]
struct MasterCell(usize);

impl App {
    /// The lane's height in the deck's grid.
    pub(crate) fn master_height(&self) -> f32 {
        if self.prefs.master_folded { STRIP } else { OPEN }
    }

    /// Classic's lane: the header in `header`, effect `i`'s cell at `cell(i)` (the deck's columns), the
    /// cells clipped to `scrolled` as the slots are; `strip` is the folded lane's whole row.
    pub(crate) fn master_lane(
        &mut self,
        ui: &mut Ui,
        show: &mut Show,
        header: Rect,
        cell: &dyn Fn(usize) -> Rect,
        scrolled: Rect,
        strip: Rect,
    ) {
        if self.prefs.master_folded {
            self.master_strip(ui, show, strip, false);
            return;
        }
        let all = ui.clip_rect();
        ui.painter().rect_filled(header, 0.0, PANEL);
        ui.painter().rect_filled(Rect::from_min_size(header.min, Vec2::new(PICKED_EDGE_WIDTH, header.height())), 0.0, focus());
        let inner = Rect::from_min_max(header.min + Vec2::new(PICKED_EDGE_WIDTH + 8.0, 6.0), header.max - Vec2::new(8.0, 6.0));
        let row = |n: usize| Rect::from_min_size(inner.min + Vec2::new(0.0, n as f32 * (ROW + 4.0)), Vec2::new(inner.width(), ROW));
        self.master_title(ui, row(0), true);
        let half = (inner.width() - 4.0) / 2.0;
        let (opacity_rect, speed_rect) = split(row(1), half);
        let opacity = ui.put(opacity_rect, |ui: &mut Ui| {
            Value::new("Opacity", &mut show.master.opacity, 0.0..=1.0).default(1.0).percent().show(ui, half).hint(ui, "master")
        });
        self.map_spot(ui, opacity.rect, Target::MasterOpacity, show);
        let speed = ui.put(speed_rect, |ui: &mut Ui| {
            Value::new("Speed", &mut show.master.speed, 0.0..=2.0).default(1.0).suffix("×").show(ui, half).hint(ui, "speed")
        });
        self.map_spot(ui, speed.rect, Target::MasterSpeed, show);
        self.master_switches(ui, show, row(2));
        ui.set_clip_rect(scrolled);
        let (mut spots, mut mapped) = (Vec::new(), None);
        let signals = self.signals();
        let mut said = Said::default();
        for index in 0..show.effects.len() {
            // a clip picked after the cell wins ⌫, so the cell no longer reads as picked
            let picked = self.master_picked == Some(index) && self.clip_picked.is_none();
            master_cell(ui, (index, picked), &mut show.effects[index], cell(index), &signals, &mut spots, &mut mapped, &mut said);
        }
        self.master_add(ui, show, cell(show.effects.len()));
        ui.set_clip_rect(all);
        self.master_said(show, said);
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        if let Some(target) = mapped {
            self.map_to(target, show);
        }
    }

    /// One strip: MASTER, the chain's names with their lamps, then the master's quick controls (Classic,
    /// folded) or a word that Jam leaves the master alone (`jam`, user 2026-12-18).
    pub(crate) fn master_strip(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect, jam: bool) {
        // an id space of its own: in Jam the Autopilot bar above comes and goes (crates/ui/CLAUDE.md, ids)
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(rect).scope_id(Id::unique(("master strip", jam))));
        let ui = &mut strip;
        ui.painter().rect_filled(rect, 0.0, PANEL);
        let row = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 16.0, ROW));
        let title = self.master_title(ui, Rect::from_min_size(row.min, Vec2::new(HEADER.min(row.width()), ROW)), !jam);
        let right = if jam {
            let placed = ui.painter().text(row.right_center(), Align2::RIGHT_CENTER, "Jam leaves it alone", mono(TYPE_TAG), MUTE);
            placed.left() - 16.0
        } else {
            // Opacity's readout, then Strobe, Flash and Blackout, laid from the right
            let switches = Rect::from_min_max(Pos2::new(row.right() - 3.0 * 80.0 - 8.0, row.top()), row.max);
            self.master_switches(ui, show, switches);
            let words = format!("Opacity {:.0}%", show.master.opacity * 100.0);
            let galley = ui.painter().layout_job(crate::widgets::words_and_numbers(&words, TYPE_TEXT, DIM));
            let left = switches.left() - 12.0 - galley.size().x;
            ui.painter().galley(Pos2::new(left, row.center().y - galley.size().y / 2.0), galley, DIM);
            left - 16.0
        };
        // folded, the names start in the columns, past the header's Inspect and fold
        let start = if jam { title + 16.0 } else { row.left() + HEADER + 12.0 };
        let names = Rect::from_min_max(Pos2::new(start, row.top()), Pos2::new(right, row.bottom()));
        let line = ui.interact(names, ui.scope_id().with("names"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        reachable(ui, &line, || WidgetInfo::labeled(Role::Button, true, "Master effects"));
        let painter = ui.painter().with_clip_rect(names);
        let mut x = names.left();
        for effect in &show.effects {
            let lamp = Pos2::new(x + 3.0, names.center().y);
            paint_lamp(&painter, lamp, effect.enabled);
            let colour = if !effect.enabled {
                MUTE
            } else if line.hovered() {
                FG
            } else {
                DIM
            };
            let placed = painter.text(Pos2::new(x + 12.0, names.center().y), Align2::LEFT_CENTER, &effect.kind, body(TYPE_TEXT), colour);
            x = placed.right() + 16.0;
        }
        let empty = if show.effects.is_empty() { "No effects: drop one here" } else { "+" };
        painter.text(Pos2::new(x, names.center().y), Align2::LEFT_CENTER, empty, body(TYPE_TEXT), MUTE);
        if line.hint(ui, "master-names").clicked() {
            self.inspect = Inspect::Composition;
        }
        take_dropped_effect(ui, rect, show);
    }

    /// MASTER and "after every layer" in `rect`, with Inspect and, where `fold`, the fold at its right.
    /// Returns where the words end.
    fn master_title(&mut self, ui: &mut Ui, rect: Rect, fold: bool) -> f32 {
        let name = ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, "MASTER", semibold(TYPE_TEXT), FG);
        // Jam's strip is the name alone (the canvas's board D)
        if !fold {
            return name.right();
        }
        let folded = self.prefs.master_folded;
        let at = Rect::from_min_size(Pos2::new(rect.right() - ROW, rect.top()), Vec2::splat(ROW));
        let label = if folded { "Open the master lane" } else { "Fold the master lane" };
        let icon = if folded { Icon::Right } else { Icon::Down };
        if ui.put(at, |ui: &mut Ui| Button::icon(icon, label).quiet().show(ui)).hint(ui, "master-lane").clicked() {
            self.prefs.master_folded = !folded;
            self.save_settings();
        }
        let right = at.left() - 2.0;
        let inspect = Rect::from_min_size(Pos2::new(right - 60.0, rect.top()), Vec2::new(60.0, ROW));
        if ui
            .put(inspect, |ui: &mut Ui| Button::new("Inspect").quiet().width(60.0).height(ROW).show(ui))
            .hint(ui, "master-inspect")
            .clicked()
        {
            self.inspect = Inspect::Composition;
        }
        // the canvas's header is wider than the deck's: the words go where they would meet Inspect
        let words = ui.painter().layout_no_wrap("after every layer".into(), mono(TYPE_TAG), MUTE);
        if name.right() + 8.0 + words.size().x + 8.0 > inspect.left() {
            return name.right();
        }
        let at = Pos2::new(name.right() + 8.0, rect.center().y - words.size().y / 2.0);
        let end = at.x + words.size().x;
        ui.painter().galley(at, words, MUTE);
        end
    }

    /// Strobe (as S), Flash (held, as W) and Blackout (as B) side by side in `rect`, each as wide as its
    /// words and key need of the room.
    fn master_switches(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        // Strobe, Flash, Blackout: what each needs at TYPE_TEXT with its key chip
        const NEEDS: [f32; 3] = [64.0, 56.0, 80.0];
        let spare = ((rect.width() - 8.0 - NEEDS.iter().sum::<f32>()) / 3.0).max(0.0);
        let widths = NEEDS.map(|need| need + spare);
        let at = |n: usize| {
            let left: f32 = widths[..n].iter().map(|w| w + 4.0).sum();
            Rect::from_min_size(rect.min + Vec2::new(left, 0.0), Vec2::new(widths[n], ROW))
        };
        let strobing = show.master.strobe || show.master.strobe_auto;
        let strobe = ui.put(at(0), |ui: &mut Ui| {
            let button = if strobing { Button::new("STROBE").chip() } else { Button::new("Strobe") };
            button.key("S").width(widths[0]).height(ROW).show(ui).hint(ui, "strobe")
        });
        if !self.map_spot(ui, strobe.rect, Target::StrobeToggle, show) && strobe.clicked() {
            (show.master.strobe, show.master.strobe_auto) = (!strobing, false);
        }
        let flash = ui.put(at(1), |ui: &mut Ui| {
            let button = if show.master.flash { Button::new("FLASH").chip() } else { Button::new("Flash") };
            button.key("W").width(widths[1]).height(ROW).show(ui).hint(ui, "flash")
        });
        if !self.map_spot(ui, flash.rect, Target::Flash, show) {
            hold_flash(ui, &flash, show);
        }
        let blackout = ui.put(at(2), |ui: &mut Ui| {
            if show.master.blackout {
                Button::new("BLACKOUT").chip().key("B").width(widths[2]).height(ROW).show(ui)
            } else {
                crate::shell::blackout_at_rest(ui, widths[2])
            }
        });
        let blackout = blackout.hint(ui, "blackout");
        if !self.map_spot(ui, blackout.rect, Target::BlackoutToggle, show) && blackout.clicked() {
            show.master.blackout = !show.master.blackout;
        }
    }

    /// The dashed cell after the chain: a click offers every effect, a dropped one joins the chain.
    fn master_add(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        let response = ui.interact(rect, ui.scope_id().with("master add"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "Add master effect"));
        let edge = if response.hovered() { DIM } else { LINE_STRONG };
        let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
        ui.painter().extend(Shape::dashed_line(&corners.map(|p| p + Vec2::splat(0.5)), Stroke::new(1.0, edge), 4.0, 3.0));
        let colour = if response.hovered() { FG } else { MUTE };
        // one line where the column has room, else two, so the words never cross the dashes
        let line = ui.painter().layout_no_wrap("+ Effect, or drop one".into(), body(TYPE_TEXT), colour);
        if line.size().x <= rect.width() - 14.0 {
            ui.painter().galley(rect.center() - line.size() / 2.0, line, colour);
        } else {
            let half = Vec2::new(0.0, ROW / 2.0 - 2.0);
            ui.painter().text(rect.center() - half, Align2::CENTER_CENTER, "+ Effect", body(TYPE_TEXT), colour);
            ui.painter().text(rect.center() + half, Align2::CENTER_CENTER, "or drop one", body(TYPE_TEXT), colour);
        }
        let mut added = None;
        egui::Popup::menu(&response).width(menu::WIDTH).show(|ui| effect_items(ui, |name| added = Some(name)));
        response.hint(ui, "master-add");
        if let Some(name) = added {
            add_effect(&mut show.effects, name);
        }
        take_dropped_effect(ui, rect, show);
    }

    /// What the cells asked for, once they are drawn: the panel opened, an effect removed or moved.
    fn master_said(&mut self, show: &mut Show, said: Said) {
        if said.open {
            self.inspect = Inspect::Composition;
        }
        if let Some(index) = said.pick {
            // picked as a clip is: the inspector shows it, and ⌫ acts on it, not on a clip picked before
            (self.master_picked, self.clip_picked, self.inspect) = (Some(index), None, Inspect::Composition);
            self.also_picked.clear();
        }
        if let Some(index) = said.remove.filter(|index| *index < show.effects.len()) {
            show.effects.remove(index);
            self.master_picked = self.master_picked.filter(|at| *at != index).map(|at| if at > index { at - 1 } else { at });
        } else if let Some((from, to)) = said.moved.filter(|(from, to)| from != to && *from < show.effects.len()) {
            let effect = show.effects.remove(from);
            let to = to.min(show.effects.len());
            show.effects.insert(to, effect);
            // the pick goes with the cell it was on
            self.master_picked = self.master_picked.map(|at| match at {
                at if at == from => to,
                at if from < at && at <= to => at - 1,
                at if to <= at && at < from => at + 1,
                at => at,
            });
        }
    }
}

/// What the cells of one frame asked for (`App::master_said`).
#[derive(Default)]
struct Said {
    open: bool,
    pick: Option<usize>,
    remove: Option<usize>,
    moved: Option<(usize, usize)>,
}

/// `rect` cut into two of `half` width with 4 px between.
fn split(rect: Rect, half: f32) -> (Rect, Rect) {
    (
        Rect::from_min_size(rect.min, Vec2::new(half, rect.height())),
        Rect::from_min_max(Pos2::new(rect.right() - half, rect.top()), rect.max),
    )
}

/// A cell's on lamp: a focus() dot when on, a MUTE ring when off.
fn paint_lamp(painter: &egui::Painter, centre: Pos2, on: bool) {
    if on {
        painter.circle_filled(centre, 3.0, focus());
    } else {
        painter.circle_stroke(centre, 2.5, Stroke::new(1.0, MUTE));
    }
}

/// Flash while the pointer is down on `button`, off once let go; a key's or a pad's flash is never
/// ended by a button nobody pressed.
fn hold_flash(ui: &Ui, button: &egui::Response, show: &mut Show) {
    let holding = button.id.with("held");
    let down = button.is_pointer_button_down_on();
    let was = ui.data(|data| data.get_temp::<bool>(holding).unwrap_or(false));
    if down {
        show.master.flash = true;
    } else if was {
        show.master.flash = false;
    }
    if down != was {
        ui.data_mut(|data| data.insert_temp(holding, down));
    }
}

/// An effect dragged from the browser and let go over `rect` joins the master chain.
fn take_dropped_effect(ui: &Ui, rect: Rect, show: &mut Show) {
    let hovered = ui.rect_contains_pointer(rect);
    let carried = egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_some_and(|drag| matches!(*drag, Drag::Effect(_)));
    if !(hovered && carried) {
        return;
    }
    drop_look(ui, rect.shrink(1.0));
    if ui.input(|input| input.pointer.any_released())
        && let Some(drag) = egui::DragAndDrop::take_payload::<Drag>(ui.ctx())
        && let Drag::Effect(name) = &*drag
    {
        add_effect(&mut show.effects, name);
    }
}

/// Effect `index`'s cell in `rect`, `picked` or not: a click picks it (⌫ then removes it), a drag off its
/// values moves it in the chain, its lamp switches it, its menu removes it; each value that fits is a row
/// dragged sideways to set it.
#[allow(clippy::too_many_arguments)]
fn master_cell(
    ui: &mut Ui,
    (index, picked): (usize, bool),
    effect: &mut Effect,
    rect: Rect,
    signals: &Signals,
    spots: &mut Vec<(Rect, Target)>,
    mapped: &mut Option<Target>,
    said: &mut Said,
) {
    let id = ui.scope_id().with(("master cell", index));
    if picked {
        crate::widgets::picked_tab(ui.painter(), rect);
    } else {
        ui.painter().rect_filled(rect, 0.0, CONTROL);
    }
    // the whole cell is its handle, as an effect card is: made first, so the lamp, name and value
    // rows laid over it keep their own presses
    let handle = ui.interact(rect, id.with("handle"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Grab);
    handle.dnd_set_drag_payload(MasterCell(index));
    if handle.clicked() || handle.drag_started() {
        said.pick = Some(index);
    }
    let inner = rect.shrink2(Vec2::new(7.0, 6.0));
    let head = Rect::from_min_size(inner.min, Vec2::new(inner.width(), VALUE_ROW));
    let lamp_rect = Rect::from_min_size(head.min, Vec2::new(14.0, VALUE_ROW));
    let lamp = ui.interact(lamp_rect, id.with("lamp"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    reachable(ui, &lamp, || WidgetInfo::labeled(Role::Button, true, if effect.enabled { "Effect on" } else { "Effect off" }));
    paint_lamp(ui.painter(), Pos2::new(lamp_rect.left() + 3.0, head.center().y), effect.enabled);
    if lamp.hint(ui, "fxon").clicked() {
        effect.enabled = !effect.enabled;
    }
    let name_rect = Rect::from_min_max(Pos2::new(lamp_rect.right(), head.top()), head.max);
    let name = ui.interact(name_rect, id.with("name"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Grab);
    reachable(ui, &name, || WidgetInfo::labeled(Role::Button, true, &effect.kind));
    let colour = if !effect.enabled {
        MUTE
    } else if name.hovered() {
        Color32::WHITE
    } else {
        FG
    };
    let job = egui::text::LayoutJob::simple_singleline(effect.kind.clone(), medium(TYPE_TEXT), colour);
    let mut job = job;
    job.wrap = egui::text::TextWrapping::truncate_at_width(name_rect.width());
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(Pos2::new(name_rect.left(), head.center().y - galley.size().y / 2.0), galley, colour);
    let name = name.hint(ui, "master-cell");
    if name.clicked() || name.drag_started() {
        said.pick = Some(index);
    }
    name.dnd_set_drag_payload(MasterCell(index));
    if let Some(from) = name
        .dnd_release_payload::<MasterCell>()
        .or_else(|| ui.interact(rect, id.with("drop"), Sense::hover()).dnd_release_payload::<MasterCell>())
    {
        said.moved = Some((from.0, index));
    }
    let carried = egui::DragAndDrop::payload::<MasterCell>(ui.ctx()).map(|from| from.0);
    if carried.is_some_and(|from| from != index) && ui.rect_contains_pointer(rect) {
        // where it lands: before this cell coming from the right, after it coming from the left
        let x = if carried.is_some_and(|from| from > index) { rect.left() - 1.0 } else { rect.right() + 1.0 };
        ui.painter().vline(x, rect.y_range(), Stroke::new(2.0, focus()));
    }
    if carried == Some(index) {
        // the cell carried dims, and its name rides at the pointer
        ui.painter().rect_filled(rect, 0.0, PANEL.gamma_multiply(0.6));
        if let Some(pointer) = ui.ctx().pointer_latest_pos() {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("tag")));
            let text = painter.layout_no_wrap(effect.kind.clone(), medium(TYPE_TEXT), FG);
            let tag = Rect::from_min_size(pointer + Vec2::new(12.0, 8.0), text.size() + Vec2::new(14.0, 8.0));
            painter.rect(tag, 0.0, RAISED, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
            painter.galley(tag.min + Vec2::new(7.0, 4.0), text, FG);
        }
    }
    for response in [&name, &handle] {
        menu::context(response, |ui| {
            if menu::item(ui, "Open in Master", "M", "Every value of the master chain, in the inspector.") {
                said.open = true;
            }
            if menu::danger(ui, "Remove", "", "Takes the effect out of the master chain.") {
                said.remove = Some(index);
            }
        });
    }
    let Some(def) = EFFECTS.iter().find(|def| def.name == effect.kind) else { return };
    // an effect saved with fewer parameters gets the new ones at their defaults, as in the chain
    for (_, default) in def.params.iter().skip(effect.params.len()) {
        effect.params.push(Param::new(*default));
    }
    let fits = ((inner.bottom() - head.bottom()) / (VALUE_ROW + 3.0)).floor().max(0.0) as usize;
    for (p, (param, (label, default))) in effect.params.iter_mut().zip(def.params).take(fits).enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(inner.left(), head.bottom() + 3.0 + p as f32 * (VALUE_ROW + 3.0)),
            Vec2::new(inner.width(), VALUE_ROW),
        );
        let response = ui.interact(row, id.with(("value", p)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Slider, true, *label));
        if response.dragged() {
            param.value = (param.value + response.drag_delta().x / row.width()).clamp(0.0, 1.0);
        }
        if response.double_clicked() {
            param.value = *default;
        }
        let modulated = param.modulation.is_some();
        let shown = param.at(signals);
        let at_rest = !modulated && (param.value - default).abs() < 0.005;
        let value_colour = if modulated {
            focus()
        } else if at_rest || !effect.enabled {
            MUTE
        } else {
            FG
        };
        let label_colour = if response.hovered() || response.dragged() { FG } else { MUTE };
        let painter = ui.painter().with_clip_rect(row.intersect(ui.clip_rect()));
        let text = def.reading(p).show(shown);
        let placed = painter.text(row.right_center(), Align2::RIGHT_CENTER, text, mono(TYPE_NOTE), value_colour);
        let mut job = egui::text::LayoutJob::simple_singleline((*label).to_string(), body(TYPE_NOTE), label_colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width((placed.left() - row.left() - 6.0).max(0.0));
        let galley = painter.layout_job(job);
        painter.galley(Pos2::new(row.left(), row.center().y - galley.size().y / 2.0), galley, label_colour);
        let response = response.hint(ui, "master-value");
        mappable(&response, Target::CompositionEffect { effect: index, param: p }, spots, mapped);
    }
    if !effect.enabled {
        ui.painter().rect_filled(rect, 0.0, PANEL.gamma_multiply(0.35));
    }
}
