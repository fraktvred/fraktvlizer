//! The editor's window: header, the catalogue (left; a picker in the header below `WIDE` or in Draw), the wave
//! with its shapes and values (middle), Timing and Output (right). As the "LFO editor (full scale)" board.

use super::naming::{self, Naming, Problem, Typed};
use super::*;
use crate::info::Hint;
use crate::menu;
use crate::style::{CONTROL, DIM, FG, GROUND, LINE_FAINT, ORANGE, PANEL, ROW, TYPE_NOTE, TYPE_TAG, WELL, body, mono, semibold};
use crate::widgets::{Button, Value, group_heading, picker, segmented};
use engine::lfo::{FOLDERS, Feel, Start, built_in};

/// From this wide the catalogue is a column; below it folds into a picker in the header.
pub(super) const WIDE: f32 = 900.0;
const HEADER: f32 = 34.0;
const SIDE: f32 = 236.0;

fn copied_id() -> Id {
    Id::unique("lfo copied")
}

/// Draws the window; `param` None when the value it edits is not drawn this pass.
pub(super) fn show(ctx: &egui::Context, param: Option<&mut Param>, signals: &Signals) {
    let mut state = state(ctx);
    // over the control window while the app is in front, so a click there never buries it; under other apps
    // once they are (user, 2026-12-18). egui applies a changed level to the window it already made.
    let in_front = state.focused || ctx.input(|input| input.viewport().focused) == Some(true);
    let builder = egui::ViewportBuilder::default()
        .with_title("LFO editor")
        .with_decorations(false)
        .with_window_level(if in_front { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal })
        .with_inner_size([1080.0, 620.0])
        .with_min_inner_size([560.0, 440.0]);
    // its window and surface are made in this call, out of the way of other threads' submits (floating.rs)
    let _new_surface = (!state.made).then(engine::hold_submits);
    state.made = true;
    let id = egui::ViewportId::from_hash_of("lfo editor");
    if state.raise {
        state.raise = false;
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
    }
    let mut param = param;
    ctx.show_viewport_immediate(id, builder, |ui, _| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, PANEL);
        editor(ui, &mut state, param.as_deref_mut(), signals);
        let typing = ui.ctx().text_edit_focused();
        let holding = ui.input(|input| input.pointer.any_down()) || typing;
        ui.ctx().data_mut(|data| data.insert_temp(holding_id(), holding));
        set_keeps_keys(state.open && (typing || state.curve.picked.is_some()));
        state.focused = ui.input(|input| input.viewport().focused) == Some(true);
        if ui.input(|input| input.viewport().close_requested()) {
            state.open = false;
        }
    });
    if !state.open {
        // not drawn next pass, so egui closes the window: the next open makes a new one
        state.made = false;
        set_keeps_keys(false);
        ctx.data_mut(|data| data.insert_temp(holding_id(), false));
    }
    set_state(ctx, state);
}

/// Everything inside the window, for the viewport and for the render test.
pub(crate) fn editor(ui: &mut Ui, state: &mut State, param: Option<&mut Param>, signals: &Signals) {
    let shared = shared(ui.ctx());
    let full = ui.max_rect();
    let wide = full.width() >= WIDE;
    let keys = ui.input(|input| (input.key_pressed(egui::Key::Escape), input.modifiers.command, input.key_pressed(egui::Key::F)));
    // Esc closes it at once, a picked point or not (user, 2026-12-18: a first Esc that only let go of the point
    // read as Esc not working); a field typed in takes Esc for itself
    if keys.0 && !ui.ctx().text_edit_focused() {
        state.open = false;
    }
    if keys.1 && keys.2 {
        state.find = true;
    }
    // a field typed in undoes its own text: only a picked point's ⌘Z is the show's
    if keeps_keys() && !ui.ctx().text_edit_focused() {
        let undo = ui.input_mut(|input| {
            let shift = input.modifiers.shift;
            input
                .consume_key(egui::Modifiers::COMMAND, egui::Key::Z)
                .then_some(shift)
                .or_else(|| input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z).then_some(true))
        });
        if let Some(redo) = undo {
            ask(ui.ctx(), Ask::Undo { redo });
        }
    }
    let header = Rect::from_min_size(full.min, Vec2::new(full.width(), HEADER));
    let body = Rect::from_min_max(Pos2::new(full.left(), header.bottom()), full.max);
    let Some(param) = param else {
        header_strip(ui, state, header, None, &shared, signals, true);
        let words =
            format!("{} is gone or out of sight. Pick an LFO value.", if state.name.is_empty() { "The value" } else { &state.name });
        empty(ui, body, &words, None);
        return;
    };
    // a preset just saved from this value names it, unless the value moved since
    if let (Some((saved, name)), Some(modulation)) = (state.saved.clone(), param.modulation.as_mut()) {
        if same_but_label(&saved, modulation)
            && let Some(lfo) = modulation.lfo.as_deref_mut()
        {
            lfo.preset = Some(name);
        }
        state.saved = None;
    }
    let lfo_source = param.modulation.as_ref().is_some_and(|m| m.source == Source::Lfo);
    if !lfo_source {
        header_strip(ui, state, header, None, &shared, signals, true);
        let words = match &param.modulation {
            None => format!("{} is not modulated.", state.name),
            Some(m) => format!("{} is moved by {} now.", state.name, crate::params::source_label(Some(m.source))),
        };
        if empty(ui, body, &words, Some("Use LFO")) {
            // the amount and gate stay; the wave is the one it had on the LFO
            let modulation = param.modulation.get_or_insert_with(fresh);
            modulation.source = Source::Lfo;
            modulation.lfo = Some(Box::new(lfo_of(modulation)));
        }
        return;
    }
    let Some(before) = param.modulation.clone() else { return };
    let mut m = before.clone();
    let mut lfo = lfo_of(&m);
    let lfo_before = lfo.clone();
    let draw = lfo.shape == Wave::Draw && state.curve.editing;
    let folded = !wide || draw;
    header_strip(ui, state, header, Some((&mut m, &mut lfo)), &shared, signals, folded);
    let (left, rest) = if folded {
        (None, body)
    } else {
        let left = Rect::from_min_size(body.min, Vec2::new(SIDE, body.height()));
        (Some(left), Rect::from_min_max(Pos2::new(left.right(), body.top()), body.max))
    };
    let right = Rect::from_min_max(Pos2::new(rest.right() - SIDE, rest.top()), rest.max);
    let middle = Rect::from_min_max(rest.min, Pos2::new(right.left(), rest.bottom()));
    if let Some(left) = left {
        ui.painter().rect_filled(left, 0.0, GROUND);
        ui.painter().vline(left.right(), left.y_range(), Stroke::new(1.0, LINE));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(left.shrink(10.0)).id_salt("lfo catalogue"));
        catalogue(&mut child, state, &mut m, &mut lfo, &shared);
    }
    ui.painter().vline(right.left(), right.y_range(), Stroke::new(1.0, LINE));
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(middle.shrink2(Vec2::new(14.0, 12.0))).id_salt("lfo middle"));
        wave_pane(&mut child, state, &mut m, &mut lfo, signals);
    }
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right.shrink2(Vec2::new(12.0, 12.0))).id_salt("lfo side"));
        side(&mut child, state, param.value, &before, &mut m, &mut lfo, &shared, signals);
    }
    if lfo != lfo_before || m != before {
        // only a change makes the LFO the modulation's own: an old shape stays on its old path until edited
        if lfo != lfo_before {
            m.lfo = Some(Box::new(lfo));
        }
        param.modulation = Some(m);
    }
}

/// Whether two modulations differ only in the preset's label.
fn same_but_label(a: &Modulation, b: &Modulation) -> bool {
    let strip = |m: &Modulation| {
        let mut m = m.clone();
        if let Some(lfo) = m.lfo.as_deref_mut() {
            lfo.preset = None;
        }
        m
    };
    strip(a) == strip(b)
}

/// A line in the middle of `rect` and, with `button`, a button under it. Returns whether it was clicked.
fn empty(ui: &mut Ui, rect: Rect, words: &str, button: Option<&str>) -> bool {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(24.0)).id_salt("lfo empty"));
    child.add_space(rect.height() * 0.3);
    child
        .vertical_centered(|ui| {
            ui.label(egui::RichText::new(words).font(body(crate::style::TYPE_EMPTY_BODY)).color(crate::style::DIM));
            ui.add_space(12.0);
            button.is_some_and(|label| Button::new(label).default().show(ui).hint(ui, "lfo-use").clicked())
        })
        .inner
}

/// The header: the value's name and what moves it, the preset picker where the catalogue is folded, Follow,
/// the tempo and the close cross; its empty ground drags the window.
fn header_strip(
    ui: &mut Ui,
    state: &mut State,
    rect: Rect,
    edited: Option<(&mut Modulation, &mut Lfo)>,
    shared: &Shared,
    signals: &Signals,
    with_picker: bool,
) {
    let drag = ui.interact(rect, Id::unique("lfo header"), egui::Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    ui.painter().rect_filled(rect, 0.0, CONTROL);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, LINE));
    let painter = ui.painter_at(rect);
    let y = rect.center().y;
    let name = if state.name.is_empty() { "LFO" } else { &state.name };
    let title = painter.text(Pos2::new(rect.left() + 12.0, y), egui::Align2::LEFT_CENTER, name, semibold(crate::style::TYPE_TITLE), FG);
    let tag = if edited.is_some() { "modulated" } else { "LFO editor" };
    crate::widgets::tag(&painter, Pos2::new(title.right() + 8.0, y), egui::Align2::LEFT_CENTER, tag);
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 6.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.0;
    if Button::icon(crate::icons::Icon::Cross, "Close").quiet().show(&mut child).hint(&child, "lfo-close").clicked() {
        state.open = false;
    }
    let bpm = format!("{:.1} BPM", signals.bpm);
    child.label(egui::RichText::new(bpm).font(mono(TYPE_NOTE)).color(MUTE));
    if Button::new("Follow picked value").toggle(state.follow).show(&mut child).hint(&child, "lfo-follow").clicked() {
        state.follow = !state.follow;
    }
    if let (true, Some((m, lfo))) = (with_picker, edited) {
        state.pointed = preset_picker(&mut child, m, lfo, shared, 220.0, None, Id::unique("lfo header naming"));
    }
}

/// The catalogue as a picker: each folder's presets with a small wave; Save as preset… and, from a value's row
/// (`row`: its id and name), All presets in the editor… last. Returns the preset pointed at, drawn dashed. Save as
/// preset… names it in the picker's place (`naming`, the key its typed name is kept under in egui's memory).
pub(crate) fn preset_picker(
    ui: &mut Ui,
    m: &mut Modulation,
    lfo: &mut Lfo,
    shared: &Shared,
    width: f32,
    row: Option<(Id, &str)>,
    naming: Id,
) -> Option<Preset> {
    let mut saving = m.clone();
    saving.lfo = Some(Box::new(lfo.clone()));
    if let Some(mut typed) = ui.data(|data| data.get_temp::<Naming>(naming)) {
        let keep = match naming::line(ui, &mut typed, &shared.presets, width) {
            Typed::Save => {
                naming::store_new(ui.ctx(), &typed.text, saving);
                false
            }
            Typed::Cancel => false,
            Typed::Typing | Typed::Left => true,
        };
        ui.data_mut(|data| {
            if keep {
                data.insert_temp(naming, typed);
            } else {
                data.remove::<Naming>(naming);
            }
        });
        return None;
    }
    let current = preset_label(m, shared);
    let mut picked = None;
    let mut pointed = None;
    picker(ui, "Preset", &current, width, |ui| {
        // the presets scroll, so the actions under them stay in a short window (the list is taller than the
        // editor's 620 px)
        let room = (ui.ctx().content_rect().height() - MENU_ACTIONS).max(120.0);
        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            for (folder, presets) in folders(shared, "") {
                menu::heading(ui, &folder);
                for preset in presets {
                    let row = preset_row(ui, &preset, preset_of(m, &shared.presets).is_some_and(|(p, _)| p.name == preset.name), 220.0);
                    if row.hovered() {
                        pointed = Some(preset.clone());
                    }
                    if row.clicked() {
                        picked = Some(preset.clone());
                        ui.close();
                    }
                }
            }
        });
        menu::separator(ui);
        if menu::item(ui, "Save as preset…", "", "Keeps this LFO among your presets, named here.") {
            let first = Naming::new(super::presets::name_to_save(&saving, &shared.presets));
            ui.data_mut(|data| data.insert_temp(naming, first));
        }
        if let Some((id, name)) = row
            && menu::item(ui, "All presets in the editor…", "", "Opens the LFO editor on this value.")
        {
            open(ui.ctx(), id, name);
        }
    })
    .hint(ui, "lfo-preset");
    if let Some(preset) = picked {
        preset.apply(m);
        *lfo = lfo_of(m);
    }
    pointed
}

/// The window's height the preset picker's menu leaves for what is not the list: its place below the picker, the
/// actions under the list, the edges.
const MENU_ACTIONS: f32 = 160.0;

/// "Kick pump", "Kick pump (edited)", or "Custom".
pub(crate) fn preset_label(m: &Modulation, shared: &Shared) -> String {
    match preset_of(m, &shared.presets) {
        Some((preset, false)) => preset.name,
        Some((preset, true)) => format!("{} (edited)", preset.name),
        None => "Custom".into(),
    }
}

/// The presets by folder, built-ins first, those matching `search`; empty folders left out.
fn folders(shared: &Shared, search: &str) -> Vec<(String, Vec<Preset>)> {
    let mut names: Vec<String> = FOLDERS.iter().map(|f| f.to_string()).collect();
    for preset in shared.presets.iter() {
        if !names.contains(&preset.folder) {
            names.push(preset.folder.clone());
        }
    }
    names
        .into_iter()
        .map(|folder| {
            let presets: Vec<Preset> = built_in()
                .iter()
                .chain(shared.presets.iter())
                .filter(|preset| preset.folder == folder && crate::widgets::fuzzy(search, &preset.name, &folder))
                .cloned()
                .collect();
            (folder, presets)
        })
        .filter(|(_, presets)| !presets.is_empty())
        .collect()
}

/// One preset: a small wave, its name, its rate in a fixed tag that never wraps.
fn preset_row(ui: &mut Ui, preset: &Preset, chosen: bool, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, crate::style::RAISED);
    }
    if chosen {
        crate::widgets::picked_row(&painter, rect);
    }
    let wave = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.center().y - 8.0), Vec2::new(36.0, 16.0));
    mini_wave(&painter, wave, &preset.lfo, if chosen { focus() } else { crate::style::DIM });
    let tag = rate_tag(&preset.lfo, preset.beats);
    let tag_left = rect.right() - 62.0;
    painter.text(Pos2::new(rect.right() - 6.0, rect.center().y), egui::Align2::RIGHT_CENTER, &tag, mono(TYPE_TAG), MUTE);
    let room = tag_left - (wave.right() + 8.0) - 4.0;
    let job = crate::widgets::one_line(
        egui::text::LayoutJob::simple_singleline(
            preset.name.clone(),
            body(crate::style::TYPE_TEXT),
            if chosen { FG } else { crate::style::DIM },
        ),
        room,
    );
    let galley = painter.layout_job(job);
    painter.galley(Pos2::new(wave.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, FG);
    crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, &preset.name));
    response.hint_with(ui, || crate::info::Info::new(preset.name.clone(), format!("Puts this {tag} LFO on the value.")))
}

/// The catalogue column: search, folders with counts, rows; Save as preset… at its foot.
fn catalogue(ui: &mut Ui, state: &mut State, m: &mut Modulation, lfo: &mut Lfo, shared: &Shared) {
    let search_id = Id::unique("lfo search");
    if std::mem::take(&mut state.find) {
        ui.memory_mut(|memory| memory.request_focus(search_id));
    }
    crate::widgets::search_field(ui, &mut state.search, search_id, "Search presets", "⌘F", Vec2::new(ui.available_width(), ROW))
        .hint(ui, "lfo-search");
    ui.add_space(6.0);
    // Save as preset: a button, or while a name is typed its field, a note when the name can't be or replaces, and
    // Cancel / Save
    let problem = state.saving.as_ref().and_then(|naming| naming::problem(naming.text.trim(), &shared.presets, None));
    // what the foot lays out under the list, the spacing after each item counted
    let gap = ui.spacing().item_spacing.y;
    let foot = match (&state.saving, &problem) {
        (None, _) => 30.0,
        (Some(_), None) => 4.0 + 2.0 * ROW + 6.0 + 3.0 * gap,
        (Some(_), Some(_)) => 4.0 + 2.0 * ROW + 6.0 + NOTE_LINES + 4.0 * gap,
    };
    let list_height = (ui.available_height() - foot).max(40.0);
    let mut pointed = None;
    let mut picked = None;
    let chosen = preset_of(m, &shared.presets).map(|(preset, _)| preset.name);
    egui::ScrollArea::vertical().max_height(list_height).auto_shrink([false, false]).show(ui, |ui| {
        let all = folders(shared, &state.search);
        if all.is_empty() {
            crate::widgets::nothing_matches(ui, &state.search, None);
        }
        for (folder, presets) in all {
            let open = !state.folded.contains(&folder) || !state.search.is_empty();
            if crate::widgets::folder(ui, &folder, presets.len(), open).clicked() {
                if open {
                    state.folded.push(folder.clone());
                } else {
                    state.folded.retain(|f| *f != folder);
                }
            }
            if !open {
                continue;
            }
            for preset in presets {
                let own = shared.presets.iter().any(|p| p.name == preset.name);
                // Rename… types the new name on the preset's own row
                if let Some((old, naming)) = state.renaming.as_mut().filter(|(old, _)| *old == preset.name) {
                    let typed = naming::field(ui, naming, ui.available_width(), "lfo-rename");
                    let name = naming.text.trim().to_string();
                    let problem = naming::problem(&name, &shared.presets, Some(old));
                    let refusal = naming::refusal(&name, &problem).or_else(|| problem.map(|(words, _)| words));
                    match (typed, refusal) {
                        (Typed::Save, Some(words)) => {
                            ask(ui.ctx(), Ask::Refuse(words));
                            naming.refocus();
                        }
                        (Typed::Save | Typed::Left, None) => {
                            if name != *old {
                                naming::store_rename(ui.ctx(), old, &name, &preset.folder);
                            }
                            state.renaming = None;
                        }
                        // a click away from a name that can't be taken leaves the name as it was
                        (Typed::Cancel | Typed::Left, _) => state.renaming = None,
                        (Typed::Typing, _) => {}
                    }
                    continue;
                }
                let row = preset_row(ui, &preset, chosen.as_deref() == Some(preset.name.as_str()), ui.available_width());
                if row.hovered() {
                    pointed = Some(preset.clone());
                }
                if row.clicked() {
                    picked = Some(preset.clone());
                }
                menu::context(&row, |ui| {
                    if own && menu::item(ui, "Rename", "", "Gives the preset another name, typed on its row.") {
                        state.renaming = Some((preset.name.clone(), Naming::new(preset.name.clone())));
                    }
                    if menu::item(ui, "Duplicate", "⌘D", "Makes a copy among your presets.") {
                        ask(ui.ctx(), Ask::Duplicate(preset.name.clone()));
                    }
                    if own && menu::danger(ui, "Delete", "⌫", "Deletes the preset. Values set from it play on.") {
                        ask(ui.ctx(), Ask::Delete(preset.name.clone()));
                    }
                });
            }
        }
    });
    state.pointed = pointed;
    if let Some(preset) = picked {
        preset.apply(m);
        *lfo = lfo_of(m);
    }
    ui.add_space(4.0);
    let mut saving = m.clone();
    saving.lfo = Some(Box::new(lfo.clone()));
    let Some(naming) = &mut state.saving else {
        if Button::new("Save as preset…").width(ui.available_width()).show(ui).hint(ui, "lfo-save").clicked() {
            state.saving = Some(Naming::new(super::presets::name_to_save(&saving, &shared.presets)));
        }
        return;
    };
    let width = ui.available_width();
    let typed = naming::field(ui, naming, width, "lfo-preset-name");
    ui.add_space(6.0);
    let mut save = typed == Typed::Save;
    let mut cancel = typed == Typed::Cancel;
    if let Some((words, _)) = &problem {
        let galley = ui.painter().layout(words.clone(), body(TYPE_NOTE), ORANGE, width);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, NOTE_LINES), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, ORANGE);
    }
    let refused = naming::refusal(naming.text.trim(), &problem).is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let each = (width - 4.0) / 2.0;
        cancel |= Button::new("Cancel").quiet().width(each).show(ui).hint(ui, "lfo-save-cancel").clicked();
        let answer = if matches!(problem, Some((_, Problem::Yours))) {
            Button::new("Replace").danger()
        } else {
            Button::new("Save").default().key("↵")
        };
        save |= answer.enabled(!refused).width(each).show(ui).hint(ui, "lfo-save-confirm").clicked();
    });
    if save && !refused {
        naming::store_new(ui.ctx(), &naming.text, saving);
        state.saving = None;
    } else if save {
        // ↵ on a name that can't be taken: the note says why, and the field takes the focus again
        naming.refocus();
    } else if cancel {
        state.saving = None;
    }
}

/// Room for the inline save's note: two lines of `TYPE_NOTE`.
const NOTE_LINES: f32 = 32.0;

/// The wave (or Draw's curve), the shapes and the shape's values.
fn wave_pane(ui: &mut Ui, state: &mut State, m: &mut Modulation, lfo: &mut Lfo, signals: &Signals) {
    let width = ui.available_width();
    let values_height = 2.0 * ROW + SHAPE_BUTTON + 36.0 + 28.0;
    let height = (ui.available_height() - values_height).max(140.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    if lfo.shape == Wave::Draw && state.curve.editing {
        curve::show(ui, rect, lfo, m, signals, &mut state.curve);
    } else {
        display(ui, rect, lfo, m, signals, state.pointed.as_ref());
    }
    ui.add_space(10.0);
    // the seven waves, each with a picture of it over its name; then, apart and wider, Draw, which is no wave but
    // the curve editor in place of the picture above
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let each = (width - 4.0 * 8.0 - DRAW_APART - 1.0) / (7.0 + DRAW_WIDER);
        for wave in WAVES {
            let picked = lfo.shape == wave;
            let draw = wave == Wave::Draw;
            if draw {
                let (gap, _) = ui.allocate_exact_size(Vec2::new(DRAW_APART - 4.0, SHAPE_BUTTON), egui::Sense::hover());
                // the item spacing either side of the gap is alike, so its middle is the buttons' middle
                ui.painter().vline(gap.center().x, gap.y_range().shrink(6.0), Stroke::new(1.0, LINE));
            }
            let (name, look, hint) = if draw { ("Draw curve", each * DRAW_WIDER, "lfo-draw") } else { (wave.name(), each, "lfo-shape") };
            let response = Button::new("").named(name).picked(picked).width(look).height(SHAPE_BUTTON).show(ui).hint(ui, hint);
            shape_face(ui, response.rect, wave, name, picked || response.hovered() || response.has_focus());
            if response.clicked() && draw {
                // the curve starts as the wave shown (a preset just picked too), never as points drawn earlier
                // and kept under another shape: what the user sees is what they edit. A drawn wave is edited on
                if lfo.shape != Wave::Draw {
                    lfo.points = lfo.points_from(m.amount);
                    lfo.shape = wave;
                    state.curve.picked = None;
                }
                state.curve.editing = true;
            } else if response.clicked() && lfo.shape != wave {
                lfo.shape = wave;
                state.curve.picked = None;
            }
        }
    });
    ui.add_space(8.0);
    // the shape's values; one it ignores is dimmed and can't be dragged. Five to a line where each keeps its
    // label, else three and two
    let one_line = width >= 5.0 * MIN_VALUE + 16.0;
    let each = if one_line { (width - 4.0 * 4.0) / 5.0 } else { (width - 4.0 * 2.0) / 3.0 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_enabled_ui(lfo.shape.skews(), |ui| {
            Value::new("Skew", &mut lfo.skew, -1.0..=1.0).default(0.0).signed().show(ui, each).hint(ui, "lfo-skew");
        });
        ui.add_enabled_ui(lfo.shape == Wave::Pulse, |ui| {
            Value::new("Width", &mut lfo.width, engine::lfo::WIDTH.0..=engine::lfo::WIDTH.1)
                .default(0.5)
                .show(ui, each)
                .hint(ui, "lfo-width");
        });
        Value::new("Smooth", &mut lfo.smooth, 0.0..=1.0).default(0.0).show(ui, each).hint(ui, "lfo-smooth");
        if one_line {
            rest_of_values(ui, lfo, each);
        }
    });
    if !one_line {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            rest_of_values(ui, lfo, each);
        });
    }
}

/// A value box narrower than this drops its label.
const MIN_VALUE: f32 = 128.0;

fn rest_of_values(ui: &mut Ui, lfo: &mut Lfo, each: f32) {
    let mut steps = lfo.steps as f32;
    Value::new("Steps", &mut steps, 0.0..=engine::lfo::MOST_STEPS as f32).default(0.0).integer().show(ui, each).hint(ui, "lfo-steps");
    lfo.steps = steps.round() as u32;
    Value::new("Phase", &mut lfo.phase, 0.0..=1.0).default(0.0).show(ui, each).hint(ui, "lfo-phase");
}

/// A shape button's height: its wave's picture over its name.
const SHAPE_BUTTON: f32 = 46.0;

/// Draw's button is this many shape buttons wide, and this far from the waves (a divider between).
const DRAW_WIDER: f32 = 1.5;
const DRAW_APART: f32 = 14.0;

/// A shape button's face, over its empty `Button`: two cycles of the plain wave (as the catalogue draws its
/// presets), its name under it. Draw shows a line through points, as its curve editor draws them.
fn shape_face(ui: &Ui, rect: Rect, wave: Wave, name: &str, lit: bool) {
    let colour = if lit { FG } else { DIM };
    let painter = ui.painter_at(rect);
    let half = (rect.width() / 2.0 - 8.0).min(20.0);
    let picture =
        Rect::from_min_max(Pos2::new(rect.center().x - half, rect.top() + 7.0), Pos2::new(rect.center().x + half, rect.top() + 21.0));
    if wave == Wave::Draw {
        let at = |x: f32, y: f32| Pos2::new(picture.left() + x * picture.width(), picture.bottom() - y * picture.height());
        let points = [at(0.0, 0.15), at(0.35, 0.9), at(0.65, 0.3), at(1.0, 0.75)];
        painter.add(Shape::line(points.to_vec(), Stroke::new(1.4, colour)));
        for point in points {
            painter.rect_filled(Rect::from_center_size(point, Vec2::splat(4.0)), 0.0, colour);
        }
    } else {
        let lfo = Lfo { shape: wave, ..Lfo::default() };
        paint_wave(&painter, picture, &lfo, 0.5, (0.0, 2.0), Stroke::new(1.4, colour), false);
    }
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 5.0), egui::Align2::CENTER_BOTTOM, name, body(12.0), colour);
}

/// The big wave: two cycles (one when slower than 30 s), the beat grid or seconds, the axis, the playhead and
/// a meter of the value it gives now; Skew's (or Pulse's Width) handle on top, dragged sideways.
fn display(ui: &mut Ui, rect: Rect, lfo: &mut Lfo, m: &Modulation, signals: &Signals, pointed: Option<&Preset>) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, WELL);
    let meter = Rect::from_min_max(Pos2::new(rect.right() - 10.0, rect.top() + 8.0), Pos2::new(rect.right() - 4.0, rect.bottom() - 8.0));
    // the top margin holds Skew's handle clear of a wave at full height
    let inner = Rect::from_min_max(Pos2::new(rect.left() + 34.0, rect.top() + 30.0), Pos2::new(meter.left() - 10.0, rect.bottom() - 22.0));
    let cycles = cycles_shown(lfo);
    // the grid: beats on the beat (bars stronger), seconds in hertz
    let (span, unit, strong) = match lfo.hz() {
        Some(hz) => (cycles / hz, 1.0_f32.max((cycles / hz / 8.0).ceil()), 0.0),
        None => {
            let beats = cycles * lfo.period(m.beats);
            (
                beats,
                if beats > 32.0 {
                    4.0
                } else if beats < 2.0 {
                    0.25
                } else {
                    1.0
                },
                engine::beats_per_bar() as f32,
            )
        }
    };
    let mut t = 0.0;
    while t <= span + 1e-3 {
        let x = inner.left() + t / span * inner.width();
        let bar = strong > 0.0 && (t / strong).fract().abs() < 1e-3;
        painter.vline(x, inner.y_range(), Stroke::new(1.0, if bar { LINE_STRONG } else { LINE_FAINT }));
        t += unit;
    }
    let ruler = match lfo.hz() {
        Some(_) => format!("{span:.1} s"),
        None => format!("{} beats", crate::params::rate_label(span).trim_end_matches(" beats")),
    };
    painter.text(Pos2::new(inner.right(), rect.bottom() - 6.0), egui::Align2::RIGHT_BOTTOM, ruler, mono(TYPE_TAG), MUTE);
    // the axis: 1 / 0, or +1 / 0 / −1 either side
    let labels: &[(&str, f32)] = if lfo.bipolar { &[("+1", 1.0), ("0", 0.5), ("−1", 0.0)] } else { &[("1", 1.0), ("0", 0.0)] };
    for (label, at) in labels {
        let y = inner.bottom() - at * inner.height();
        painter.hline(inner.x_range(), y, Stroke::new(1.0, LINE));
        painter.text(Pos2::new(inner.left() - 8.0, y), egui::Align2::RIGHT_CENTER, *label, mono(TYPE_TAG), MUTE);
    }
    let now = lfo.cycles(signals, m.beats);
    let from = (now / cycles).floor() * cycles;
    paint_wave(&painter, inner, lfo, m.amount, (from, cycles), Stroke::new(2.0, focus()), false);
    if let Some(preset) = pointed {
        paint_wave(&painter, inner, &preset.lfo, preset.amount, (from, cycles), Stroke::new(1.4, MUTE), true);
    }
    let x = inner.left() + ((now - from) / cycles).clamp(0.0, 1.0) * inner.width();
    painter.vline(x, inner.y_range(), Stroke::new(1.0, LINE_STRONG));
    let v = lfo.wave_at(now, m.amount);
    painter.circle_filled(Pos2::new(x, inner.bottom() - v * inner.height()), 4.0, focus());
    // what the value gets now: the wave, either side of 0 when bipolar
    painter.rect_filled(meter, 1.0, CONTROL);
    let level = Rect::from_min_max(Pos2::new(meter.left(), meter.bottom() - v * meter.height()), meter.max);
    painter.rect_filled(level, 1.0, focus());
    // the handle: Skew moves the peak, Pulse's Width its edge
    let handle = match lfo.shape {
        Wave::Pulse => Some(lfo.width),
        shape if shape.skews() => Some(0.5 + 0.45 * lfo.skew),
        _ => None,
    };
    if let Some(at) = handle {
        let cycle = inner.width() / cycles;
        // the wave is drawn shifted back by Phase (`Lfo::raw` adds it before the warp), so its handle is too
        let centre = Pos2::new(inner.left() + (at - lfo.phase).rem_euclid(1.0) * cycle, inner.top() - 16.0);
        let hit = Rect::from_center_size(centre, Vec2::splat(16.0));
        let response = ui.interact(hit, Id::unique("lfo handle"), egui::Sense::drag()).hint(ui, "lfo-handle");
        let hot = response.hovered() || response.dragged();
        painter.circle(centre, if hot { 6.0 } else { 5.0 }, if hot { focus() } else { CONTROL }, Stroke::new(1.5, focus()));
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let place = ((pointer.x - inner.left()) / cycle).clamp(0.0, 1.0) + lfo.phase.rem_euclid(1.0);
            let place = if place > 1.0 { place - 1.0 } else { place };
            if lfo.shape == Wave::Pulse {
                lfo.width = place.clamp(engine::lfo::WIDTH.0, engine::lfo::WIDTH.1);
            } else {
                lfo.skew = ((place - 0.5) / 0.45).clamp(-1.0, 1.0);
            }
        }
        if response.double_clicked() {
            (lfo.width, lfo.skew) = (0.5, 0.0);
        }
    }
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
}

/// Timing and Output, then Reset to preset, Copy LFO and Paste.
#[allow(clippy::too_many_arguments)]
fn side(
    ui: &mut Ui,
    state: &mut State,
    value: f32,
    before: &Modulation,
    m: &mut Modulation,
    lfo: &mut Lfo,
    shared: &Shared,
    signals: &Signals,
) {
    let width = ui.available_width();
    ui.spacing_mut().item_spacing.y = 6.0;
    group_heading(ui, "Timing", "");
    let on_beat = lfo.hz().is_none();
    if let Some(pick) = segmented(ui, &["Beat", "Hz"], if on_beat { 0 } else { 1 }, Some(width)) {
        lfo.rate = if pick == 0 { Rate::Beat } else { Rate::Hz(lfo.hz().unwrap_or(0.5)) };
    }
    if lfo.hz().is_none() {
        let mut rate = None;
        picker(ui, "Every", &crate::params::rate_label(m.beats), width, |ui| {
            for beats in crate::params::LFO_BEATS {
                if menu::choice(ui, &crate::params::rate_label(beats), "", beats == m.beats) {
                    rate = Some(beats);
                }
            }
        })
        .hint(ui, "lfo-every");
        if let Some(beats) = rate {
            m.beats = beats;
        }
        let feels = [Feel::Straight, Feel::Dotted, Feel::Triplet];
        let at = feels.iter().position(|feel| *feel == lfo.feel).unwrap_or(0);
        if let Some(pick) = segmented(ui, &["Straight", "Dotted", "Triplet"], at, Some(width)) {
            lfo.feel = feels[pick];
        }
    } else {
        let mut hz = lfo.hz().unwrap_or(0.5);
        Value::new("Hz", &mut hz, engine::lfo::HZ.0..=engine::lfo::HZ.1).default(0.5).decimals(2).show(ui, width).hint(ui, "lfo-hz");
        lfo.rate = Rate::Hz(hz);
    }
    // where a cycle starts; Launch is not offered until the clip's age is in the signals
    let starts: Vec<Start> = [Start::Free, Start::Kick].into_iter().chain((1..=engine::GATES as u32).map(Start::Gate)).collect();
    let mut start = None;
    picker(ui, "Starts", &start_label(lfo.start), width, |ui| {
        for option in &starts {
            if menu::choice(ui, &start_label(*option), "", *option == lfo.start) {
                start = Some(*option);
            }
        }
    })
    .hint(ui, "lfo-start");
    if let Some(start) = start {
        lfo.start = start;
    }
    note(ui, start_sentence(lfo.start), MUTE);
    match lfo.start {
        Start::Kick if signals.kick_ago >= engine::NEVER * 0.5 => {
            note(ui, "No audio input: it runs as Free until a kick is heard.".into(), ORANGE)
        }
        Start::Gate(n) if !shared.gates_mapped.get(n as usize - 1).copied().unwrap_or(false) => {
            note(ui, format!("Gate {n} has no mapping."), ORANGE);
            if Button::new("Map to control…").small().show(ui).hint(ui, "lfo-map-gate").clicked() {
                ask(ui.ctx(), Ask::MapGate(n));
            }
        }
        _ => {}
    }
    ui.add_space(8.0);
    group_heading(ui, "Output", "");
    Value::new("Amount", &mut m.amount, -1.0..=1.0).default(0.5).signed().show(ui, width).hint(ui, "lfo-amount");
    if let Some(pick) = segmented(ui, &["Unipolar", "Bipolar"], usize::from(lfo.bipolar), Some(width)) {
        lfo.bipolar = pick == 1;
    }
    // what it moves: the value's box with the band it sweeps and where it is now (clamped at 0 and 1)
    let live = {
        let shown = Param { value, modulation: Some(Modulation { lfo: Some(Box::new(lfo.clone())), ..m.clone() }) };
        shown.at(signals)
    };
    let (low, high) = if lfo.bipolar { (value - m.amount.abs(), value + m.amount.abs()) } else { (value, value + m.amount) };
    let mut shown_value = value;
    let band = (low.min(high).clamp(0.0, 1.0), low.max(high).clamp(0.0, 1.0));
    ui.add_enabled_ui(false, |ui| {
        Value::new(&state.name, &mut shown_value, 0.0..=1.0).modulated(band, live).show(ui, width);
    })
    .response
    .hint(ui, "lfo-moves");
    ui.add_space(8.0);
    let preset = preset_of(before, &shared.presets);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let third = (width - 8.0) / 3.0;
        let edited = preset.as_ref().is_some_and(|(_, edited)| *edited);
        if Button::new("Reset").width(third).enabled(edited).show(ui).hint(ui, "lfo-reset").clicked()
            && let Some((preset, _)) = &preset
        {
            preset.apply(m);
            *lfo = lfo_of(m);
        }
        if Button::new("Copy LFO").width(third).show(ui).hint(ui, "lfo-copy").clicked() {
            let copied = Modulation { lfo: Some(Box::new(lfo.clone())), ..m.clone() };
            if let Ok(json) = serde_json::to_string(&copied) {
                ui.ctx().copy_text(json);
            }
            ui.ctx().data_mut(|data| data.insert_temp(copied_id(), copied));
        }
        let copied = ui.ctx().data(|data| data.get_temp::<Modulation>(copied_id()));
        if Button::new("Paste").width(third).enabled(copied.is_some()).show(ui).hint(ui, "lfo-paste").clicked()
            && let Some(copied) = copied
        {
            let gate = m.gate;
            *m = Modulation { gate, ..copied };
            *lfo = lfo_of(m);
        }
    });
}

fn note(ui: &mut Ui, text: String, colour: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(TYPE_NOTE)).color(colour)).wrap());
}

pub(crate) fn start_label(start: Start) -> String {
    match start {
        Start::Free => "Free".into(),
        Start::Launch => "Launch".into(),
        Start::Kick => "Kick".into(),
        Start::Gate(n) => format!("Gate {n}"),
    }
}

fn start_sentence(start: Start) -> String {
    match start {
        Start::Free | Start::Launch => "Follows the beat count: every value on this LFO moves together.".into(),
        Start::Kick => "Starts again on every kick the audio input hears.".into(),
        Start::Gate(n) => format!("Starts when Gate {n} is pressed and holds where it was let go."),
    }
}
