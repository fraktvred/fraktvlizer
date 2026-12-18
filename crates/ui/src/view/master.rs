//! The MASTER lane over the deck and over Jam's tiles (design canvas "Fraktvlizer master layer", user
//! 2026-12-18): the composition's effect chain as cells, each with its first values, beside the master's
//! opacity, strobe and flash, so correcting a screen or glueing the picture is always in sight. It folds
//! to one strip (`Settings::master_folded`); its detail is the inspector's Master panel (M).

use super::*;

/// The lane's height folded: one strip.
const FOLDED: f32 = 24.0;
/// The lane's height open: a layer row's, so it reads as the lane above them.
const OPEN: f32 = LANE;
/// A chain cell's width: its name and two value boxes side by side.
const CELL: f32 = 300.0;
/// The values a cell shows, its effect's first; the rest are in the Master panel.
const CELL_VALUES: usize = 2;
/// Strobe's and Flash's buttons in the header.
const SWITCH: f32 = 72.0;
/// A window shorter than this shows the lane folded, whatever the fold says: open, it pushed Jam's
/// bar out of a 500 px window.
const SHORT: f32 = 640.0;

impl App {
    /// The lane's height, as `middle` takes it off the deck.
    pub(crate) fn master_height(&self, ctx: &egui::Context) -> f32 {
        if self.master_folded(ctx) { FOLDED } else { OPEN }
    }

    /// Whether the lane is drawn folded: by its fold, or in a short window.
    fn master_folded(&self, ctx: &egui::Context) -> bool {
        self.prefs.master_folded || master_short(ctx)
    }

    /// The lane in `rect`, laid out from the deck's left edge as the layer headers are.
    pub(crate) fn master_lane(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        // an id space of its own: the Autopilot bar above comes and goes (crates/ui/CLAUDE.md, ids)
        let builder = egui::UiBuilder::new().max_rect(rect).scope_id(Id::unique("master lane"));
        let mut lane = ui.new_child(builder);
        let ui = &mut lane;
        let folded = self.master_folded(ui.ctx());
        let short = master_short(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, PANEL);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
        let inner = rect.shrink2(Vec2::new(8.0, if folded { 1.0 } else { 4.0 }));
        let header = Rect::from_min_size(inner.min, Vec2::new(HEADER, if folded { ROW } else { inner.height() }));
        let top = Rect::from_min_size(header.min, Vec2::new(HEADER, ROW));
        // the fold and the name: one button, as a group row's fold
        let name = Rect::from_min_max(top.min, Pos2::new(top.right() - 2.0 * (SWITCH + 4.0), top.bottom()));
        // a short window has no room to open it, so no fold to offer there
        let sense = if short { Sense::hover() } else { Sense::click() };
        let fold = ui.interact(name, ui.scope_id().with("fold"), sense);
        let colour = if fold.hovered() && !short { FG } else { DIM };
        if !short {
            reachable(ui, &fold, || {
                WidgetInfo::labeled(Role::Button, true, if folded { "Open the master lane" } else { "Fold the master lane" })
            });
            let chevron = Rect::from_center_size(Pos2::new(name.left() + 6.0, name.center().y), Vec2::new(8.0, 8.0));
            (if folded { Icon::Right } else { Icon::Down }).paint(ui.painter(), chevron, colour);
        }
        let job = crate::widgets::caps_job("Master");
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(name.left() + 16.0, name.center().y - galley.size().y / 2.0), galley, colour);
        if fold.on_hover_cursor(egui::CursorIcon::PointingHand).hint(ui, "master-lane").clicked() {
            self.prefs.master_folded = !folded;
            self.save_settings();
        }
        let switches = Rect::from_min_max(Pos2::new(name.right(), top.top()), top.max);
        self.master_switches(ui, show, switches);
        if !folded {
            let below = Rect::from_min_size(Pos2::new(header.left(), top.bottom() + 4.0), Vec2::new(HEADER, ROW));
            let opacity = ui.put(below, |ui: &mut Ui| {
                Value::new("Opacity", &mut show.master.opacity, 0.0..=1.0).default(1.0).percent().show(ui, HEADER).hint(ui, "master")
            });
            self.map_spot(ui, opacity.rect, Target::MasterOpacity, show);
        }
        let cells = Rect::from_min_max(Pos2::new(header.right() + GAP + 4.0, inner.top()), inner.max);
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(cells));
        if folded {
            self.master_names(&mut cells_ui, show);
        } else {
            self.master_cells(&mut cells_ui, show);
        }
        // a dragged effect joins the chain wherever it lands on the lane
        let drop = ui.interact(rect, ui.scope_id().with("drop"), Sense::hover());
        if drop.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Effect(_))) {
            drop_look(ui, rect.shrink(1.0));
        }
        if let Some(drag) = drop.dnd_release_payload::<Drag>()
            && let Drag::Effect(name) = &*drag
        {
            add_effect(&mut show.effects, name);
        }
    }

    /// Strobe (a toggle, as S) and Flash (held, as W) at the header's right.
    fn master_switches(&mut self, ui: &mut Ui, show: &mut Show, rect: Rect) {
        let strobe_rect = Rect::from_min_size(rect.min, Vec2::new(SWITCH, ROW));
        let flash_rect = Rect::from_min_size(Pos2::new(rect.right() - SWITCH, rect.top()), Vec2::new(SWITCH, ROW));
        let strobing = show.master.strobe || show.master.strobe_auto;
        let strobe = ui.put(strobe_rect, |ui: &mut Ui| {
            Button::new("Strobe").key("S").toggle(strobing).width(SWITCH).height(ROW).show(ui).hint(ui, "strobe")
        });
        if !self.map_spot(ui, strobe.rect, Target::StrobeToggle, show) && strobe.clicked() {
            show.master.strobe = !show.master.strobe;
            show.master.strobe_auto = false;
        }
        let flash = ui.put(flash_rect, |ui: &mut Ui| {
            let button = if show.master.flash { Button::new("Flash").key("W").on(true) } else { Button::new("Flash").key("W") };
            button.width(SWITCH).height(ROW).show(ui).hint(ui, "flash")
        });
        if self.map_spot(ui, flash.rect, Target::Flash, show) {
            return;
        }
        // held by the pointer: on while it is down on the button, off once let go, so a key's or a
        // pad's flash is never ended by a button nobody pressed
        let holding = Id::unique("master flash held");
        let down = flash.is_pointer_button_down_on();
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

    /// The chain as cells, each its name with its on lamp and its first values, then + Effect.
    fn master_cells(&mut self, ui: &mut Ui, show: &mut Show) {
        let signals = self.signals();
        let (mut spots, mut mapped) = (Vec::new(), None);
        let mut remove = None;
        let mut open = false;
        let height = ui.available_height();
        egui::ScrollArea::horizontal().id_salt("master cells").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP + 2.0, 4.0);
                for (index, effect) in show.effects.iter_mut().enumerate() {
                    let cell = ui.allocate_ui_with_layout(Vec2::new(CELL, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(CELL);
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        let (said, removed) = master_cell(ui, index, effect, &signals, &mut spots, &mut mapped);
                        open |= said;
                        if removed {
                            remove = Some(index);
                        }
                    });
                    if !effect.enabled {
                        ui.painter().rect_filled(cell.response.rect, 0.0, PANEL.gamma_multiply(0.4));
                    }
                }
                let mut added = None;
                let add = Button::new("+ Effect").quiet().width(96.0).height(ROW).show(ui).hint(ui, "master-add");
                egui::Popup::menu(&add).width(menu::WIDTH).show(|ui| effect_items(ui, |name| added = Some(name)));
                if let Some(name) = added {
                    add_effect(&mut show.effects, name);
                }
            });
        });
        if let Some(index) = remove {
            show.effects.remove(index);
        }
        if open {
            self.inspect = Inspect::Composition;
        }
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        if let Some(target) = mapped {
            self.map_to(target, show);
        }
    }

    /// Folded: the chain's names in a line, each with its lamp, a click opening the Master panel.
    fn master_names(&mut self, ui: &mut Ui, show: &mut Show) {
        let rect = ui.max_rect();
        let line = ui.interact(rect, ui.scope_id().with("names"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        reachable(ui, &line, || WidgetInfo::labeled(Role::Button, true, "Master effects"));
        let painter = ui.painter().with_clip_rect(rect);
        let mut x = rect.left();
        if show.effects.is_empty() {
            painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, "no effects", body(TYPE_TEXT), MUTE);
        }
        for effect in &show.effects {
            let dot = Rect::from_center_size(Pos2::new(x + 4.0, rect.center().y), Vec2::splat(8.0));
            Icon::Dot(effect.enabled).paint(&painter, dot, if effect.enabled { focus() } else { MUTE });
            let colour = if effect.enabled { if line.hovered() { FG } else { DIM } } else { MUTE };
            let placed = painter.text(Pos2::new(x + 12.0, rect.center().y), Align2::LEFT_CENTER, &effect.kind, body(TYPE_TEXT), colour);
            x = placed.right() + 14.0;
        }
        if line.hint(ui, "master-names").clicked() {
            self.inspect = Inspect::Composition;
        }
    }
}

/// Whether the window is too short for the open lane.
fn master_short(ctx: &egui::Context) -> bool {
    ctx.content_rect().height() < SHORT
}

/// One effect's cell: the lamp switches it, the name opens the Master panel (said in the first of the
/// answer), its menu removes it (the second); its first values are the inspector's own value boxes.
fn master_cell(
    ui: &mut Ui,
    index: usize,
    effect: &mut Effect,
    signals: &Signals,
    spots: &mut Vec<(Rect, Target)>,
    mapped: &mut Option<Target>,
) -> (bool, bool) {
    let (mut open, mut remove) = (false, false);
    let def = EFFECTS.iter().find(|def| def.name == effect.kind);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let lamp = Button::icon(Icon::Dot(effect.enabled), if effect.enabled { "Effect on" } else { "Effect off" })
            .on(effect.enabled)
            .show(ui)
            .hint(ui, "fxon");
        if lamp.clicked() {
            effect.enabled = !effect.enabled;
        }
        let width = ui.available_width();
        let name = Button::new(&effect.kind).quiet().width(width).height(ROW).show(ui).hint(ui, "master-cell");
        open = name.clicked();
        menu::context(&name, |ui| {
            if menu::item(ui, "Open in Master", "M", "Every value of the master chain, in the inspector.") {
                open = true;
            }
            if menu::danger(ui, "Remove", "", "Takes the effect out of the master chain.") {
                remove = true;
            }
        });
    });
    let Some(def) = def.filter(|_| effect.enabled) else { return (open, remove) };
    // an effect saved with fewer parameters gets the new ones at their defaults, as in the chain
    for (_, default) in def.params.iter().skip(effect.params.len()) {
        effect.params.push(Param::new(*default));
    }
    let shown = def.params.len().min(CELL_VALUES);
    if shown == 0 {
        return (open, remove);
    }
    let each = (CELL - 4.0 * (shown - 1) as f32) / shown as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (p, (param, (name, default))) in effect.params.iter_mut().zip(def.params).take(shown).enumerate() {
            let about = crate::params::about_value(&effect.kind, p, engine::about(&effect.kind));
            let response = param_read(ui, ("master cell", index, p), name, param, (*default, def.reading(p), about), signals, each);
            mappable(&response, Target::CompositionEffect { effect: index, param: p }, spots, mapped);
        }
    });
    (open, remove)
}
