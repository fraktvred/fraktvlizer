//! Play live (board Pads, lights desk D8): the REACH strip, six rows of pads (Colour, Position, Beam,
//! Moves, Chases, Hold; Q4), the masters and what is playing now. Played mid-set from a mapped
//! controller, so the screen can stay on Perform (Decided 2). A press is never an undo step (Decided 9):
//! it changes `PadsLive`, not the rig; putting something on a pad or clearing one is a rig edit.
use super::*;
use build::Item;
use output::{Does, HoldAction, Look, Pad, PadRow, PadsLive, Pressed, ROW as PADS_A_PAGE, Reach};

/// A pad's height (board: 82).
const PAD: f32 = 64.0;
/// The rows' names column.
const NAMES: f32 = 96.0;
/// How long the reach chips flash after a refused press, in seconds.
const REFUSED_FOR: f64 = 1.0;
/// The speeds the Speed master offers.
const SPEEDS: [(f32, &str); 5] = [(0.25, "¼×"), (0.5, "½×"), (1.0, "1×"), (2.0, "2×"), (4.0, "4×")];

/// How a pad shows (States board "A pad, every state").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PadState {
    Ready,
    /// Pressed, waiting for its beat: how far from the press to the start, and beats left.
    Waiting(f32, f32),
    Playing,
    /// A hold pad held down.
    Held,
    /// On, but Blackout or Dark holds the lights back (the output is not the show).
    HeldBack(&'static str),
    /// On, but every light it sets is taken by pads started later (Q5).
    Covered,
}

/// The state of pad `pad` now.
pub(super) fn pad_state(rig: &Rig, live: &PadsLive, pad: &Pad, beat: f32, out: Option<&'static str>, fog_held: bool) -> PadState {
    let Some(on) = live.on.iter().find(|o| o.pad == Some(pad.id) && o.until.is_none()) else { return PadState::Ready };
    if on.start > beat && on.start - beat < 64.0 {
        return PadState::Waiting(0.0, on.start - beat);
    }
    if fog_held {
        return PadState::HeldBack("held back");
    }
    if let Some(why) = out {
        return PadState::HeldBack(why);
    }
    if matches!(pad.does, Does::Hold(_)) {
        return PadState::Held;
    }
    // Q5: a preset whose every light a later preset of its row also sets changes nothing
    let row_of = |id: Option<u32>| id.and_then(|p| rig.pad(p)).map(|p| p.row);
    let covered = matches!(pad.does, Does::Preset(_))
        && !on.lights.is_empty()
        && on.lights.iter().all(|light| {
            live.on.iter().any(|o| o.order > on.order && row_of(o.pad) == Some(pad.row) && o.lights.contains(light) && o.start <= beat)
        });
    if covered { PadState::Covered } else { PadState::Playing }
}

/// What a pad is called: its own name, else what it plays.
pub(super) fn pad_name(rig: &Rig, pad: &Pad) -> String {
    if !pad.name.is_empty() {
        return pad.name.clone();
    }
    match pad.does {
        Does::Preset(id) => build::item_name(rig, Item::Preset(id)),
        Does::Chase(id) => build::item_name(rig, Item::Chase(id)),
        Does::Move(id) => build::item_name(rig, Item::Move(id)),
        Does::Hold(hold) => hold.action.name().to_string(),
        Does::Stop if pad.row == PadRow::Colour => "Picture".into(),
        Does::Stop => format!("Stop {}", pad.row.name().to_lowercase()),
    }
}

/// A pad's swatch and the line under its name.
fn pad_detail(rig: &Rig, pad: &Pad) -> (Option<Color32>, String) {
    let group_name = |id: u32| rig.group(id).map_or(String::new(), |g| g.name.clone());
    let kind = |group: u32| rig.group_lights(group).first().map(|i| swatch(rig, &rig.fixtures[*i]));
    match pad.does {
        Does::Preset(id) => match rig.preset(id).map(|p| (&p.look, p.arrive)) {
            Some((Look::Colour { colour, .. }, _)) => {
                let [r, g, b] = colour.rgb().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                (Some(Color32::from_rgb(r, g, b)), String::new())
            }
            Some((Look::Position { .. }, output::Arrive::Fade(beats))) => {
                (Some(LIGHT_MOVER), format!("glide {}", build::length_words(beats)))
            }
            Some((Look::Beam { values }, _)) => {
                (Some(LIGHT_MOVER), values.iter().map(|(f, _)| feature_name(f).to_lowercase()).collect::<Vec<_>>().join(" "))
            }
            _ => (Some(LIGHT_MOVER), String::new()),
        },
        Does::Chase(id) => rig.chase(id).map_or((None, String::new()), |c| (kind(c.group), group_name(c.group))),
        Does::Move(id) => rig.moves_by_id(id).map_or((None, String::new()), |m| (Some(LIGHT_MOVER), group_name(m.group))),
        Does::Hold(hold) => (hold.group.and_then(kind), hold.group.map_or("every light".into(), group_name)),
        Does::Stop => (None, String::new()),
    }
}

/// The mapping target of a desk control.
fn desk_target(control: crate::controls::DeskControl) -> crate::controls::Target {
    crate::controls::Target::Lights(LightsControl::Desk(control.code()))
}

/// A pad's place as a desk control.
fn pad_control(row: PadRow, slot: u16) -> crate::controls::DeskControl {
    crate::controls::DeskControl::Pad { row: PadRow::ALL.iter().position(|r| *r == row).unwrap_or(0), slot: slot as usize }
}

impl Rigging {
    /// A press (or a release) of pad `id`, from the screen or a mapped controller.
    pub(crate) fn press_pad(&mut self, rig: &Rig, id: u32, down: bool) {
        let Some(pad) = rig.pad(id) else { return };
        if let Does::Hold(hold) = pad.does {
            if hold.action == HoldAction::Dark {
                // a toggle: the Lights' own Dark, as ⇧B
                if down {
                    let mut live = engine::lock(&self.live);
                    live.dark = !live.dark;
                }
                return;
            }
            let mut pads = engine::lock(&self.pads);
            if down {
                pads.release(id);
                pads.press(rig, id, self.beat);
            } else {
                pads.release(id);
            }
            return;
        }
        if !down {
            return;
        }
        let start = self.building.start_on.start(self.beat);
        let pressed = engine::lock(&self.pads).press(rig, id, start);
        if pressed == Pressed::Nowhere {
            self.building.refused_at = Some(self.now);
            self.say(Err("Pick a group first: colour, position and beam pads go to the picked groups.".into()));
        }
    }

    pub(super) fn play(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig) {
        let _ = setup;
        if rig.pads.is_empty() && rig.presets.is_empty() && rig.chases.is_empty() && rig.moves.is_empty() {
            self.desk_strip(ui, false);
            let area = build::bounded(ui);
            ui.painter().rect_filled(area, 0.0, STAGE);
            let page = crate::widgets::Stage {
                title: "No pads yet",
                sentence: "Colour and position rows fill from your presets. Put a chase or move on a pad from Build.",
                button: Some("Go to Build"),
                lands: &[],
                sketch_height: 0.0,
            };
            let answer = page.show(ui, area, |_, _| {});
            if answer.pressed || answer.enter {
                self.desk = Desk::Build;
            }
            return;
        }
        let out = if show.master.blackout {
            Some("blackout")
        } else if engine::lock(&self.live).dark {
            Some("dark")
        } else {
            None
        };
        let aspect = show.width.max(1) as f32 / show.height.max(1) as f32;
        crate::shell::columns(
            self,
            ui,
            &mut (out, &mut *rig),
            crate::shell::Sides::new("Playing", "Masters").left_second(),
            |tab, ui, (_, rig)| tab.playing_now(ui, rig),
            |tab, ui, (_, rig)| {
                egui::ScrollArea::vertical().id_salt("masters").show(ui, |ui| tab.masters(ui, rig));
            },
            |tab, ui, (out, rig)| tab.pads_page(ui, rig, *out, aspect),
        );
    }

    /// The middle: the strip (views, Start on, Release all), REACH, the six rows.
    fn pads_page(&mut self, ui: &mut Ui, rig: &mut Rig, out: Option<&'static str>, aspect: f32) {
        let header = crate::widgets::strip(ui, "Lights", "");
        let mut bar = crate::toolbar::Toolbar::new(ui, header, crate::widgets::caps_job("Lights"));
        if let Some(release) = bar.end("release", |ui| Button::new("Release all").quiet().show(ui).hint(ui, "desk-release-all")) {
            self.spots.push((release.rect, desk_target(crate::controls::DeskControl::ReleaseAll)));
            if release.clicked() {
                engine::lock(&self.pads).release_all();
            }
        }
        let at = output::StartOn::ALL.iter().position(|s| *s == self.building.start_on).unwrap_or(2);
        let names: Vec<&str> = output::StartOn::ALL.iter().map(|s| s.name()).collect();
        if let Some(Some(picked)) = bar.end("start on", |ui| crate::widgets::segmented(ui, &names, at, None)) {
            self.building.start_on = output::StartOn::ALL[picked];
        }
        bar.end("start on label", |ui| ui.label(egui::RichText::new("Start on").font(body(TYPE_NOTE)).color(MUTE)));
        self.desk_segment(&mut bar);
        // the rig as sent: what a press does, without going to Rig (board EasyPlay)
        let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::hover());
        self.rig_strip(ui, strip, aspect, rig);
        ui.painter().text(strip.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "Rig  as sent", body(TYPE_NOTE), MUTE);
        ui.painter().hline(strip.x_range(), strip.bottom(), Stroke::new(1.0, LINE));
        self.reach_strip(ui, rig);
        let fog_held = engine::lock(&self.sent).fog_held.clone();
        let live = engine::lock(&self.pads).clone();
        let mut act: Option<PadAct> = None;
        egui::ScrollArea::vertical().id_salt("pad rows").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                for (r, row) in PadRow::ALL.into_iter().enumerate() {
                    self.pad_row(ui, rig, &live, row, r, out, &fog_held, &mut act);
                }
            });
        });
        if let Some(act) = act {
            self.pad_act(rig, act);
        }
        // the status line: the next pad waiting
        if let Some(next) =
            live.on.iter().filter(|o| o.start > self.beat && o.start - self.beat < 64.0).min_by(|a, b| a.start.total_cmp(&b.start))
            && let Some(pad) = next.pad.and_then(|p| rig.pad(p))
        {
            let beats = (next.start - self.beat).ceil().max(1.0);
            let bar_of = (next.start / engine::beats_per_bar() as f32).floor() as i64 + 1;
            ui.label(
                egui::RichText::new(format!("{} starts in {beats:.0} beats, on bar {bar_of}.", pad_name(rig, pad)))
                    .font(body(TYPE_NOTE))
                    .color(MUTE),
            );
        }
    }

    /// REACH: All, then each group; colour, position and beam pads go to the picked ones.
    fn reach_strip(&mut self, ui: &mut Ui, rig: &Rig) {
        let refused = self.building.refused_at.is_some_and(|at| self.now - at < REFUSED_FOR);
        if refused {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(REFUSED_FOR));
        }
        let mut reach = engine::lock(&self.pads).reach.clone();
        let before = reach.clone();
        ui.horizontal(|ui| {
            ui.set_height(ROW + 10.0);
            ui.add_space(10.0);
            ui.label(crate::widgets::caps_job("Reach"));
            ui.spacing_mut().item_spacing.x = 2.0;
            let all = reach == Reach::All;
            let response = Button::new("All").toggle(all).show(ui).hint(ui, "desk-reach-group");
            self.spots.push((response.rect, desk_target(crate::controls::DeskControl::Reach(None))));
            if response.clicked() {
                reach = if all { Reach::Groups(Vec::new()) } else { Reach::All };
            }
            for (g, group) in rig.groups.iter().enumerate() {
                let on = matches!(&reach, Reach::Groups(g) if g.contains(&group.id));
                let response = Button::new(&group.name).toggle(on).show(ui).hint(ui, "desk-reach-group");
                self.spots.push((response.rect, desk_target(crate::controls::DeskControl::Reach(Some(g)))));
                if refused {
                    ui.painter().rect_stroke(response.rect, 0.0, Stroke::new(1.0, ORANGE), StrokeKind::Inside);
                }
                if response.clicked() {
                    let mut picked = match &reach {
                        Reach::All => Vec::new(),
                        Reach::Groups(g) => g.clone(),
                    };
                    match picked.iter().position(|g| *g == group.id) {
                        Some(at) => _ = picked.remove(at),
                        None => picked.push(group.id),
                    }
                    reach = Reach::Groups(picked);
                }
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new("colour, position and beam pads go to these").font(body(TYPE_NOTE)).color(MUTE));
        });
        if reach != before {
            engine::lock(&self.pads).reach = reach;
        }
    }

    /// One row: its name and page, then a page of pads.
    #[allow(clippy::too_many_arguments)]
    fn pad_row(
        &mut self,
        ui: &mut Ui,
        rig: &Rig,
        live: &PadsLive,
        row: PadRow,
        r: usize,
        out: Option<&'static str>,
        fog_held: &[u32],
        act: &mut Option<PadAct>,
    ) {
        let most = rig.pads.iter().filter(|p| p.row == row).map(|p| p.slot as usize + 1).max().unwrap_or(0);
        let pages = most.div_ceil(PADS_A_PAGE).max(1) + usize::from(most % PADS_A_PAGE == 0 && most > 0);
        let page = self.building.pages[r].min(pages - 1);
        self.building.pages[r] = page;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (names, _) = ui.allocate_exact_size(Vec2::new(NAMES, PAD), Sense::hover());
            let painter = ui.painter();
            painter.text(names.left_top() + Vec2::new(0.0, 6.0), Align2::LEFT_TOP, row.name().to_uppercase(), semibold(TYPE_CAPS), MUTE);
            let note = match row {
                PadRow::Colour | PadRow::Position | PadRow::Beam => "to the reach",
                PadRow::Moves | PadRow::Chases => "their own groups",
                PadRow::Hold => "while held",
            };
            painter.text(names.left_top() + Vec2::new(0.0, 22.0), Align2::LEFT_TOP, note, body(TYPE_NOTE), MUTE);
            if pages > 1 {
                let label = format!("{} / {pages}", page + 1);
                let mut sub = ui.new_child(
                    egui::UiBuilder::new().max_rect(Rect::from_min_size(names.left_top() + Vec2::new(0.0, 40.0), Vec2::new(NAMES, ROW))),
                );
                if Button::new(&label).quiet().show(&mut sub).hint(&sub, "desk-page").clicked() {
                    self.building.pages[r] = (page + 1) % pages;
                }
            }
            let width = ((ui.available_width() - 4.0 * (PADS_A_PAGE - 1) as f32) / PADS_A_PAGE as f32).max(48.0);
            for k in 0..PADS_A_PAGE {
                let slot = (page * PADS_A_PAGE + k) as u16;
                match rig.pads.iter().find(|p| p.row == row && p.slot == slot) {
                    Some(pad) => {
                        let fog = matches!(pad.does, Does::Hold(h) if h.action == HoldAction::Fog)
                            && pad_lights(rig, pad).iter().any(|l| fog_held.contains(l));
                        let state = pad_state(rig, live, pad, self.beat, out, fog);
                        let state = match state {
                            PadState::Waiting(_, left) => {
                                let press = live.on.iter().find(|o| o.pad == Some(pad.id)).map_or(left, |o| o.start - self.beat);
                                let quantum = match self.building.start_on {
                                    output::StartOn::Now => 1.0,
                                    output::StartOn::Beat => 1.0,
                                    output::StartOn::Bar => engine::beats_per_bar() as f32,
                                    output::StartOn::Phrase => 8.0 * engine::beats_per_bar() as f32,
                                };
                                PadState::Waiting(1.0 - (press / quantum).clamp(0.0, 1.0), left)
                            }
                            other => other,
                        };
                        self.draw_pad(ui, rig, pad, state, width, act);
                    }
                    None => self.empty_slot(ui, rig, row, slot, width, act),
                }
            }
        });
        ui.add_space(4.0);
    }

    fn draw_pad(&mut self, ui: &mut Ui, rig: &Rig, pad: &Pad, state: PadState, width: f32, act: &mut Option<PadAct>) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, PAD), Sense::click_and_drag());
        let name = pad_name(rig, pad);
        let (swatch, sub) = pad_detail(rig, pad);
        let painter = ui.painter_at(rect);
        let (ground, text, tag, tag_colour) = match state {
            PadState::Ready => (if response.hovered() { RAISED } else { CONTROL }, FG, String::new(), MUTE),
            PadState::Waiting(_, left) => (CONTROL, FG, format!("in {:.0} beats", left.ceil().max(1.0)), focus()),
            PadState::Playing => (on(), Color32::WHITE, "on".into(), Color32::WHITE),
            PadState::Held => (on(), Color32::WHITE, "held".into(), Color32::WHITE),
            PadState::HeldBack(why) => (ARMED, FG, why.into(), ORANGE),
            PadState::Covered => (on().gamma_multiply(0.45), DIM, "covered".into(), DIM),
        };
        let tag = if tag.is_empty() && matches!(pad.does, Does::Hold(_)) {
            if matches!(pad.does, Does::Hold(h) if h.action == HoldAction::Dark) { "toggle".into() } else { "hold".into() }
        } else {
            tag
        };
        painter.rect_filled(rect, 0.0, ground);
        match state {
            PadState::Waiting(progress, _) => {
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
                painter.rect_filled(
                    Rect::from_min_size(rect.left_bottom() - Vec2::new(0.0, 2.0), Vec2::new(rect.width() * progress, 2.0)),
                    0.0,
                    focus(),
                );
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            PadState::HeldBack(_) => {
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, ORANGE), StrokeKind::Inside);
            }
            // pressed sinks: a WELL line along the top
            PadState::Held => {
                painter.hline(rect.x_range(), rect.top() + 1.5, Stroke::new(3.0, WELL));
            }
            _ => {}
        }
        let inner = rect.shrink2(Vec2::new(8.0, 7.0));
        if let Some(colour) = swatch {
            let band = if matches!(pad.does, Does::Preset(_)) && pad.row == PadRow::Colour {
                Rect::from_min_size(inner.min, Vec2::new(inner.width() - 40.0, 8.0))
            } else {
                Rect::from_min_size(inner.min, Vec2::new(18.0, 6.0))
            };
            painter.rect_filled(band, 0.0, colour);
        }
        painter.text(inner.right_top(), Align2::RIGHT_TOP, tag, mono(TYPE_TAG), tag_colour);
        let job = egui::text::LayoutJob::simple_singleline(name.clone(), medium(TYPE_TEXT), text);
        let galley = painter.layout_job(crate::widgets::one_line(job, inner.width()));
        painter.galley(Pos2::new(inner.left(), inner.center().y - galley.size().y / 2.0), galley, text);
        let sub_colour = if matches!(state, PadState::Playing | PadState::Held) { Color32::WHITE.gamma_multiply(0.75) } else { MUTE };
        painter.text(inner.left_bottom(), Align2::LEFT_BOTTOM, sub, mono(TYPE_TAG), sub_colour);
        let label = format!("{name}, pad");
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, matches!(state, PadState::Playing | PadState::Held), &label));
        let response = response.hint(ui, "desk-pad");
        self.spots.push((rect, desk_target(pad_control(pad.row, pad.slot))));
        let hold = matches!(pad.does, Does::Hold(h) if h.action != HoldAction::Dark);
        if hold {
            // on while the pointer holds it down, as a controller's pad
            let down = response.is_pointer_button_down_on();
            let was = self.building.held.contains(&pad.id);
            if down && !was {
                self.building.held.push(pad.id);
                *act = Some(PadAct::Press(pad.id, true));
            } else if !down && was {
                self.building.held.retain(|p| *p != pad.id);
                *act = Some(PadAct::Press(pad.id, false));
            }
        } else if response.clicked() {
            *act = Some(PadAct::Press(pad.id, true));
        }
        let id = pad.id;
        crate::menu::context(&response, |ui| {
            crate::menu::separator(ui);
            if crate::menu::danger(ui, "Clear pad", "", "Takes it off this pad; what it played stays in the Library.") {
                *act = Some(PadAct::Clear(id));
            }
        });
    }

    /// An empty slot: a click offers what its row can hold.
    fn empty_slot(&mut self, ui: &mut Ui, rig: &Rig, row: PadRow, slot: u16, width: f32, act: &mut Option<PadAct>) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, PAD), Sense::click());
        // only the row's next free pad says +, so the rows read as what was kept, not a sea of empty
        // places; the others stay faint where a controller's grid has them (board EasyPlay)
        let next = build::free_slot(rig, row) == slot;
        if next || response.hovered() {
            ui.painter().rect_filled(rect, 0.0, if response.hovered() { PANEL } else { GROUND });
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", body(TYPE_TITLE), FAINT);
        } else {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_FAINT), StrokeKind::Inside);
        }
        let response = response.hint(ui, "desk-empty-pad");
        // an empty place can be mapped too: a controller's grid is laid on before every pad is filled
        self.spots.push((rect, desk_target(pad_control(row, slot))));
        let offers: Vec<(String, Does)> = match row {
            PadRow::Colour | PadRow::Position | PadRow::Beam => {
                let kind = match row {
                    PadRow::Colour => output::PresetKind::Colour,
                    PadRow::Position => output::PresetKind::Position,
                    _ => output::PresetKind::Beam,
                };
                let mut offers: Vec<(String, Does)> =
                    rig.presets.iter().filter(|p| p.look.kind() == kind).map(|p| (p.name.clone(), Does::Preset(p.id))).collect();
                offers.push((
                    if row == PadRow::Colour { "Picture".into() } else { format!("Stop {}", row.name().to_lowercase()) },
                    Does::Stop,
                ));
                offers
            }
            PadRow::Moves => {
                rig.moves.iter().map(|m| (m.name.clone(), Does::Move(m.id))).chain([("Stop moves".into(), Does::Stop)]).collect()
            }
            PadRow::Chases => {
                rig.chases.iter().map(|c| (c.name.clone(), Does::Chase(c.id))).chain([("Stop chases".into(), Does::Stop)]).collect()
            }
            PadRow::Hold => {
                let mut offers = Vec::new();
                for action in [HoldAction::Full, HoldAction::Strobe, HoldAction::Out, HoldAction::Fog] {
                    offers.push((format!("{} on every light", action.name()), Does::Hold(output::Hold { action, group: None })));
                    for group in &rig.groups {
                        offers.push((
                            format!("{} on {}", action.name(), group.name),
                            Does::Hold(output::Hold { action, group: Some(group.id) }),
                        ));
                    }
                }
                offers.push(("Dark (lights only)".into(), Does::Hold(output::Hold { action: HoldAction::Dark, group: None })));
                offers
            }
        };
        egui::Popup::menu(&response).width(crate::menu::WIDTH).show(|ui| {
            ui.set_min_width(crate::menu::WIDTH);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                // only its Stop to offer: say where the rest comes from
                if offers.len() == 1 && row != PadRow::Hold {
                    let why = "Build one first: Build › New in the Library.";
                    let what = row.name().to_lowercase();
                    let label = match row {
                        PadRow::Moves | PadRow::Chases => format!("No {what} built yet"),
                        _ => format!("No {what} presets yet"),
                    };
                    crate::menu::disabled(ui, &label, "", why);
                }
                for (name, does) in &offers {
                    if crate::menu::item(ui, name, "", "Puts it on this pad.") {
                        *act = Some(PadAct::Put(row, slot, *does));
                        ui.close();
                    }
                }
            });
        });
    }

    fn pad_act(&mut self, rig: &mut Rig, act: PadAct) {
        match act {
            PadAct::Press(id, down) => self.press_pad(rig, id, down),
            PadAct::Clear(id) => {
                rig.pads.retain(|p| p.id != id);
                engine::lock(&self.pads).on.retain(|o| o.pad != Some(id));
                self.say(Ok("Cleared the pad. ⌘Z undoes.".into()));
            }
            PadAct::Put(row, slot, does) => {
                let name = match does {
                    Does::Hold(hold) => match hold.group.and_then(|g| rig.group(g)) {
                        Some(group) => format!("{} {}", group.name, hold.action.name().to_lowercase()),
                        None => hold.action.name().to_string(),
                    },
                    _ => String::new(),
                };
                rig.pads.push(Pad { id: output::fresh_id(), row, slot, does, name });
            }
        }
    }

    /// The right column: Speed, Size and each group's level; the Lights master stays in Perform.
    fn masters(&mut self, ui: &mut Ui, rig: &Rig) {
        crate::widgets::strip(ui, "Masters", "");
        let mut pads = engine::lock(&self.pads).clone();
        let before = pads.clone();
        let beat = self.beat;
        let mut spots = Vec::new();
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
            use crate::controls::DeskControl;
            let width = ui.available_width();
            crate::widgets::note(ui, "The Lights master is in Perform.");
            crate::widgets::group_heading(ui, "Chases and moves", "");
            let at = SPEEDS.iter().position(|(s, _)| (s - pads.speed).abs() < 1e-3);
            let names: Vec<&str> = SPEEDS.iter().map(|(_, n)| *n).collect();
            let speed = ui.scope(|ui| crate::widgets::segmented(ui, &names, at.unwrap_or(usize::MAX), Some(width)));
            spots.push((speed.response.rect, desk_target(DeskControl::Speed)));
            if let Some(picked) = speed.inner {
                pads.set_speed(SPEEDS[picked].0, beat);
            }
            let size = Value::new("Size", &mut pads.size, 0.0..=2.0).default(1.0).percent().show(ui, width).hint(ui, "desk-size-master");
            spots.push((size.rect, desk_target(DeskControl::Size)));
            crate::widgets::group_heading(ui, "Groups", &rig.groups.len().to_string());
            for (g, group) in rig.groups.iter().enumerate() {
                let mut level = pads.level(group.id);
                let response =
                    Value::new(&group.name, &mut level, 0.0..=1.0).default(1.0).percent().show(ui, width).hint(ui, "desk-group-level");
                spots.push((response.rect, desk_target(DeskControl::Level(g))));
                if response.changed() {
                    pads.levels.retain(|(g, _)| *g != group.id);
                    if level < 1.0 {
                        pads.levels.push((group.id, level));
                    }
                }
            }
            ui.add_space(6.0);
            self.pad_grid(ui, rig, &pads);
        });
        self.spots.extend(spots);
        if pads != before {
            let mut shared = engine::lock(&self.pads);
            (shared.speed, shared.size, shared.levels) = (pads.speed, pads.size, pads.levels);
            // set_speed moved the starts; take them along
            for on in &mut shared.on {
                if let Some(moved) = pads.on.iter().find(|o| o.pad == on.pad && o.order == on.order) {
                    on.start = moved.start;
                }
            }
        }
    }

    /// The pads as a pad controller's grid shows them (board EasyPlay): a row a pad row, each row's page
    /// of eight, filled in the pad's own colour, lit while on, outlined while waiting. Named after the ready
    /// layout laid onto the mappings, if one is, so a glance at the screen matches the hands.
    fn pad_grid(&self, ui: &mut Ui, rig: &Rig, live: &PadsLive) {
        let title = self.controller.map_or_else(|| "Pad grid".to_string(), |name| format!("On your {name}"));
        crate::widgets::group_heading(ui, &title, "");
        let width = ui.available_width();
        let cell = ((width - 3.0 * (PADS_A_PAGE - 1) as f32) / PADS_A_PAGE as f32).floor();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, PadRow::ALL.len() as f32 * (cell * 0.7 + 3.0)), Sense::hover());
        let painter = ui.painter_at(rect);
        for (r, row) in PadRow::ALL.into_iter().enumerate() {
            let page = self.building.pages[r];
            for k in 0..PADS_A_PAGE {
                let at = Rect::from_min_size(
                    rect.min + Vec2::new(k as f32 * (cell + 3.0), r as f32 * (cell * 0.7 + 3.0)),
                    Vec2::new(cell, cell * 0.7),
                );
                let slot = (page * PADS_A_PAGE + k) as u16;
                let Some(pad) = rig.pads.iter().find(|p| p.row == row && p.slot == slot) else {
                    painter.rect_stroke(at, 0.0, Stroke::new(1.0, LINE_FAINT), StrokeKind::Inside);
                    continue;
                };
                let on = live.on.iter().find(|o| o.pad == Some(pad.id) && o.until.is_none());
                let colour = pad_detail(rig, pad).0.unwrap_or(DIM);
                match on {
                    Some(o) if o.start > self.beat => {
                        painter.rect_filled(at, 0.0, colour.gamma_multiply(0.3));
                        painter.rect_stroke(at, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
                    }
                    Some(_) => _ = painter.rect_filled(at, 0.0, colour),
                    None => _ = painter.rect_filled(at, 0.0, colour.gamma_multiply(0.3)),
                }
            }
        }
        response.hint(ui, "desk-pad-grid");
    }

    /// The left column: what plays now, and what waits.
    fn playing_now(&mut self, ui: &mut Ui, rig: &Rig) {
        let live = engine::lock(&self.pads).clone();
        let on: Vec<&output::PadOn> = live.on.iter().filter(|o| o.until.is_none()).collect();
        crate::widgets::strip(ui, "Playing now", &on.len().to_string());
        ui.spacing_mut().item_spacing.y = 0.0;
        for o in on {
            let Some(pad) = o.pad.and_then(|p| rig.pad(p)) else { continue };
            let waiting = o.start > self.beat && o.start - self.beat < 64.0;
            let tag = if waiting {
                format!("in {:.0} beats", (o.start - self.beat).ceil().max(1.0))
            } else {
                match pad.does {
                    Does::Preset(id) => rig.preset(id).map_or("preset", |p| match p.look.kind() {
                        output::PresetKind::Colour => "colour",
                        output::PresetKind::Position => "position",
                        output::PresetKind::Beam => "beam",
                    }),
                    Does::Chase(_) => "chase",
                    Does::Move(_) => "move",
                    Does::Hold(_) => "held",
                    Does::Stop => "",
                }
                .to_string()
            };
            let name = pad_name(rig, pad);
            let shown = tree::Row {
                indent: 10.0,
                swatch: pad_detail(rig, pad).0,
                name: &name,
                tag: &tag,
                picked: false,
                marked: false,
                wrong: false,
                strong: false,
            };
            if tree::row(ui, shown, "playing pad").hint(ui, "desk-playing").clicked() {
                self.press_pad(rig, pad.id, true);
            }
        }
        if live.on.is_empty() {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| crate::widgets::note(ui, "Nothing on."));
        }
    }
}

/// The lights a pad plays on (ids): its hold group's, its chase's or move's group, a preset's groups.
fn pad_lights(rig: &Rig, pad: &Pad) -> Vec<u32> {
    let group = |g: u32| rig.group(g).map(|g| g.lights.clone()).unwrap_or_default();
    match pad.does {
        Does::Hold(hold) => hold.group.map_or_else(|| rig.fixtures.iter().map(|f| f.id).collect(), group),
        Does::Chase(id) => rig.chase(id).map_or_else(Vec::new, |c| group(c.group)),
        Does::Move(id) => rig.moves_by_id(id).map_or_else(Vec::new, |m| group(m.group)),
        Does::Preset(id) => rig.preset(id).map_or_else(Vec::new, |p| output::reached(rig, &Reach::All, &p.groups)),
        Does::Stop => Vec::new(),
    }
}

/// What a pad click or menu asked for, done after the rows are drawn.
enum PadAct {
    Press(u32, bool),
    Clear(u32),
    Put(PadRow, u16, Does),
}
