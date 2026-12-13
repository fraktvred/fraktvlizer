//! The chat pane.

use super::*;

impl App {
    /// The state the agent sees: the app as it is now.
    fn agent_state(&self, show: &Show, setup: &Setup) -> Snapshot {
        Snapshot { show: show.clone(), setup: setup.clone(), mappings: self.mappings.clone(), bpm: engine::lock(&self.tempo).bpm }
    }

    /// Take what the request threads sent. Called once per frame, whether the pane is open or not.
    pub fn agent_answers(&mut self, context: &egui::Context, show: &mut Show, setup: &mut Setup) {
        while let Ok((number, message)) = self.agent.messages.try_recv() {
            if self.agent.waiting != Some(number) {
                continue;
            }
            match message {
                Message::Status(status) => self.agent.progress.status = status,
                Message::Done(answer) => {
                    self.agent.waiting = None;
                    let checked = std::mem::take(&mut self.agent.checking);
                    let line = match answer {
                        Ok(mut reply) => {
                            reply.suggestions.retain(|text| !text.trim().is_empty());
                            reply.suggestions.truncate(4);
                            self.agent.suggestions = std::mem::take(&mut reply.suggestions);
                            if reply.changes_nothing() {
                                if reply.say.trim().is_empty() { "Done.".into() } else { reply.say }
                            } else {
                                self.agent.pending.push(reply);
                                let line = self.propose(show, setup);
                                if !checked && self.prefs.look_check {
                                    self.check_looks(context, &line);
                                }
                                line
                            }
                        }
                        Err(e) if checked => format!("Could not look at the result: {e}"),
                        Err(e) => e,
                    };
                    self.agent.log.push((false, line));
                }
            }
        }
    }

    /// Work out what the pending answers would make of the app now; returns the last one's chat line.
    fn propose(&mut self, show: &Show, setup: &Setup) -> String {
        let base = self.agent.base.clone().unwrap_or_else(|| self.agent_state(show, setup));
        let (state, line) = base.with(&self.agent.pending);
        let (changes, clips) = (changes(&base, &state), proposed_clips(&base.show, &state.show));
        self.agent.proposal = Some(Proposal { state, changes, clips });
        line
    }

    /// Keep: what the pending answers changed goes into the app as it is now (`merge`), so what
    /// was fired or edited by hand meanwhile stays.
    fn keep_proposal(&mut self, show: &mut Show, setup: &mut Setup) {
        let Some(proposal) = self.agent.proposal.take() else { return };
        let before = self.agent_state(show, setup);
        let base = self.agent.base.take().unwrap_or_else(|| before.clone());
        let (kept, lost) = merge(&base, &proposal.state, &before);
        self.put(&kept, show, setup);
        self.agent.pending.clear();
        let changes = changes(&before, &kept);
        let mut line = if changes.is_empty() {
            "Kept.".to_string()
        } else {
            format!("Kept: {}.", changes.iter().map(|(what, how)| format!("{what} {how}")).collect::<Vec<_>>().join("; "))
        };
        if lost {
            line.push_str("\nLayers or columns changed both here and in the answer, so the show is the answer's: edits made since asking are gone (Undo brings them back).");
        }
        self.agent.undo = Some((kept, before));
        self.agent.log.push((false, line));
    }

    fn discard_proposal(&mut self) {
        (self.agent.pending, self.agent.proposal, self.agent.base) = (Vec::new(), None, None);
        self.agent.log.push((false, "Discarded: the app is as it was.".into()));
    }

    /// Undo after Keep: takes back what Keep changed, keeping what was edited since.
    fn undo_kept(&mut self, show: &mut Show, setup: &mut Setup) {
        let Some((kept, before)) = self.agent.undo.take() else { return };
        let (back, lost) = merge(&kept, &before, &self.agent_state(show, setup));
        self.put(&back, show, setup);
        let line = if lost { "Undone, with the show as it was before Keep: layers or columns had changed since." } else { "Undone." };
        self.agent.log.push((false, line.into()));
    }

    /// Make the app `state`. A BPM it sets turns Auto off, as a typed one does.
    fn put(&mut self, state: &Snapshot, show: &mut Show, setup: &mut Setup) {
        self.learning = None; // the mappings may have moved
        // mappings the answer set are already the new show's; the person's follow their layers
        let theirs = (state.mappings != self.mappings).then(|| state.mappings.clone());
        *setup = state.setup.clone();
        self.replace_show(show, state.show.clone(), crate::edit::Cause::Agent { bpm: state.bpm });
        if let Some(mappings) = theirs {
            (self.mappings, self.parked) = (mappings, Vec::new());
        }
    }

    /// Forget the conversation: an answer still due is dropped, one not kept is discarded.
    fn new_chat(&mut self) {
        self.agent.stop.stop();
        let Agent { open, draft, sent, message, messages, node_answer, node_answers, .. } = std::mem::take(&mut self.agent);
        // `sent` carries on, so a dropped request's late messages never match a new one
        self.agent = Agent { open, draft, sent, message, messages, node_answer, node_answers, focus: true, ..Agent::default() };
    }

    /// A menu item that opens the Agent about the thing the menu is on.
    pub fn ask_about_item(&mut self, ui: &mut Ui, about: impl FnOnce() -> String) {
        if crate::menu::item(
            ui,
            "Ask agent about this…",
            "",
            "Opens the Agent about this item, so \"make it darker\" knows what \"it\" is.",
        ) {
            (self.agent.about, self.agent.open, self.agent.focus) = (Some(about()), true, true);
        }
    }

    /// The look check: the columns the answer just made are rendered as the output would show
    /// them and sent back with the request to judge and fix them, once. Claude writes clips blind,
    /// with guessed parameters; seeing the result is what catches a black, washed-out or off-brief
    /// look before the person does. Costs a second run of the program.
    fn check_looks(&mut self, context: &egui::Context, said: &str) {
        let (Some(gpu), Some(proposal), Some(base)) = (self.gpu.as_ref(), &self.agent.proposal, &self.agent.base) else { return };
        let columns = changed_columns(&base.show, &proposal.state.show);
        if columns.is_empty() {
            return;
        }
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let state = proposal.state.clone();
        let request = request(&state, &self.agent.log, &format!("LOOK CHECK of your answer \"{said}\". {LOOK_CHECK}"));
        let pictures = move || render_looks(&device, &queue, &state.show, state.bpm, &columns);
        self.agent.checking = self.send(context, "agent look check", "Looking at the result", request, pictures).is_ok();
    }

    /// Runs `request` on a thread named `name`, `pictures` made on that thread: the answer comes back as this
    /// request's number (`agent_answers`), and Stop kills the run.
    fn send(
        &mut self,
        context: &egui::Context,
        name: &str,
        status: &str,
        request: String,
        pictures: impl FnOnce() -> Vec<(String, Vec<u8>)> + Send + 'static,
    ) -> std::io::Result<()> {
        self.agent.sent += 1;
        self.agent.waiting = Some(self.agent.sent);
        self.agent.progress = Progress { started: Some(Instant::now()), status: status.into() };
        self.agent.stop = Stop::default();
        let (number, message, context, model, stop) =
            (self.agent.sent, self.agent.message.clone(), context.clone(), self.prefs.model.clone(), self.agent.stop.clone());
        let report: Report = Arc::new(move |sent| {
            let _ = message.send((number, sent));
            context.request_repaint(); // the window may be idle: wake it to show it
        });
        let started = std::thread::Builder::new().name(name.into()).spawn(move || {
            let pictures = pictures();
            report(Message::Done(ask(&request, &pictures, &model, report.clone(), &stop)));
        });
        if started.is_err() {
            self.agent.waiting = None;
        }
        started.map(drop)
    }

    /// Lets go of the awaited request: its program is killed and a late answer dropped.
    fn stop_request(&mut self) {
        self.agent.stop.stop();
        (self.agent.waiting, self.agent.checking) = (None, false);
    }

    /// Start copying the program monitor's picture off the GPU (`read_png`); None when there is no picture.
    fn program_picture(&self) -> Option<Box<dyn FnOnce() -> Option<Vec<u8>> + Send>> {
        let (gpu, (texture, _)) = (self.gpu.as_ref()?, self.monitor.as_ref()?);
        Some(read_png(&gpu.device, &gpu.queue, texture))
    }

    /// Send the draft on a thread of its own, against the app with any pending answers applied.
    fn ask_agent(&mut self, context: &egui::Context, show: &Show, setup: &Setup) {
        let draft = std::mem::take(&mut self.agent.draft);
        let asked = match self.agent.about.take() {
            Some(about) => format!("(About {about}) {}", draft.trim()),
            None => draft.trim().to_string(),
        };
        let state = match &self.agent.proposal {
            Some(proposal) => proposal.state.clone(),
            None => self.agent_state(show, setup),
        };
        if self.agent.pending.is_empty() {
            self.agent.base = Some(state.clone());
        }
        let request = request(&state, &self.agent.log, &asked);
        self.agent.log.push((true, asked));
        (self.agent.undo, self.agent.suggestions, self.agent.checking) = (None, Vec::new(), false);
        let picture = if self.prefs.send_picture { self.program_picture() } else { None };
        let pictures = move || {
            picture.and_then(|read| read()).map(|png| ("The program output at this moment:".to_string(), png)).into_iter().collect()
        };
        if let Err(error) = self.send(context, "agent", "Starting Claude Code", request, pictures) {
            self.agent.log.push((false, format!("Could not start the request: {error}")));
        }
    }

    /// The chat pane: the conversation, what the agent is doing, its proposal, suggestions, then
    /// the field to type a request in.
    pub fn chat(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        let heading = strip(ui, "Agent", "");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(heading.shrink2(Vec2::new(4.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let started = !self.agent.log.is_empty() || self.agent.waiting.is_some() || self.agent.about.is_some();
        let new_chat = Button::new("New chat").quiet().enabled(started).height(18.0).show(&mut bar).hint(ui, "more-new-chat");
        if new_chat.clicked() {
            self.new_chat();
        }
        // the heading strip runs edge to edge like every panel's; the margin is the body's
        egui::Frame::new()
            .inner_margin(egui::Margin { left: 12, right: 12, top: 4, bottom: 12 })
            .show(ui, |ui| self.chat_body(ui, show, setup));
    }

    fn chat_body(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        // the field shows three lines and scrolls past them
        let line = ui.fonts_mut(|fonts| fonts.row_height(&body(12.0)));
        let field_height = 3.0 * line + 8.0;
        let about_height = if self.agent.about.is_some() { ROW + 4.0 } else { 0.0 };
        let height = (ui.available_height() - field_height - about_height - 12.0).max(60.0);
        let mut chosen = None;
        egui::ScrollArea::vertical().id_salt("chat").max_height(height).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            if self.agent.log.is_empty() {
                ui.label(
                    RichText::new("Say what you want and Claude does it: clips, effects, patches, the output setup, mappings, tempo.")
                        .color(MUTE),
                );
            }
            for (mine, line) in &self.agent.log {
                ui.label(crate::style::group_label(if *mine { "You" } else { "Agent" }));
                ui.label(RichText::new(line).color(if *mine { FG } else { DIM }));
                ui.add_space(4.0);
            }
            if self.agent.checking {
                // the answer can be kept or discarded while its look check runs; either drops the check
                self.proposal_card(ui, show, setup);
                self.working(ui);
            } else if self.agent.waiting.is_some() {
                self.working(ui);
            } else {
                self.proposal_card(ui, show, setup);
                chosen = self.suggestion_buttons(ui, show);
            }
        });
        ui.add_space(4.0);
        if let Some(about) = self.agent.about.clone() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if Button::icon(Icon::Cross, "Talk about nothing in particular").show(ui).clicked() {
                    self.agent.about = None;
                }
                ui.add(egui::Label::new(RichText::new(format!("About {about}")).color(focus())).truncate());
            });
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = ui.available_width() - 64.0;
            let id = ui.make_persistent_id("agent field");
            // Enter sends and Shift+Enter breaks the line; taken before the multiline field sees it.
            // consume_key ignores Shift, hence the check.
            let entered = ui.memory(|memory| memory.has_focus(id))
                && ui.input_mut(|input| !input.modifiers.shift && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            let field = egui::ScrollArea::vertical()
                .id_salt("agent draft")
                .max_height(field_height)
                .min_scrolled_height(field_height)
                .show(ui, |ui| {
                    ui.add_sized(
                        Vec2::new(width, field_height),
                        egui::TextEdit::multiline(&mut self.agent.draft)
                            .id(id)
                            .hint_text(RichText::new("Ask for anything").color(MUTE))
                            .font(body(12.0))
                            .desired_rows(3)
                            .desired_width(width - 16.0)
                            .margin(egui::Margin::symmetric(7, 4)),
                    )
                })
                .inner
                .hint(ui, "more-ask");
            if std::mem::take(&mut self.agent.focus) {
                field.request_focus();
            }
            if self.agent.waiting.is_some() {
                if Button::new("Stop").width(60.0).show(ui).clicked() {
                    self.stop_request();
                }
            } else if let Some(text) = chosen {
                self.agent.draft = text;
                self.ask_agent(ui.ctx(), show, setup);
            } else if (Button::new("Send").default().width(60.0).height(ROW).show(ui).clicked() || entered)
                && !self.agent.draft.trim().is_empty()
            {
                self.ask_agent(ui.ctx(), show, setup);
                field.request_focus();
            }
        });
    }

    /// In place of a bare "Working…": a row of squares a light runs along, like the beat lamp,
    /// then where the program is and the seconds since the request.
    fn working(&self, ui: &mut Ui) {
        let progress = &self.agent.progress;
        ui.horizontal(|ui| working_lamp(ui, &progress.status, progress.started));
    }

    /// The answers waiting to be kept: what they change, their clips, Keep and Discard;
    /// after Keep, Undo.
    fn proposal_card(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        let (mut keep, mut discard, mut undo) = (false, false, false);
        if let Some(proposal) = &self.agent.proposal {
            ui.add_space(6.0);
            // violet like the cued Preview monitor: the same idea, ready but not on the output
            egui::Frame::new().fill(SLOT).stroke(egui::Stroke::new(1.0, focus().gamma_multiply(0.6))).inner_margin(10).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Not on the output yet").font(medium(12.0)).color(FG));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count = proposal.changes.len();
                        ui.label(RichText::new(format!("{count} change{}", if count == 1 { "" } else { "s" })).color(MUTE));
                    });
                });
                ui.add_space(6.0);
                for (what, how) in &proposal.changes {
                    change_row(ui, what, how);
                }
                if !proposal.clips.is_empty() {
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (place, clip) in &proposal.clips {
                        let title = clip.title();
                        crate::view::browser_row(ui, 0.0, &title, crate::view::clip_swatch(clip), false, place, FG).hint_with(ui, || {
                            Info::new(title.to_string(), format!("New or changed clip on {}.", crate::info::literal(place)))
                        });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let half = ((ui.available_width() - 4.0) / 2.0).floor();
                    keep = Button::new("Keep").default().width(half).show(ui).hint(ui, "more-keep").clicked();
                    discard = Button::new("Discard").width(half).show(ui).hint(ui, "more-discard").clicked();
                });
            });
        } else if self.agent.undo.is_some() {
            undo = Button::new("Undo").quiet().show(ui).hint(ui, "more-agent-undo").clicked();
        }
        if (keep || discard) && self.agent.checking {
            self.stop_request();
        }
        if keep {
            self.keep_proposal(show, setup);
        } else if discard {
            self.discard_proposal();
        } else if undo {
            self.undo_kept(show, setup);
        }
    }

    /// The suggestions as rows to click, or starters while the chat is empty; returns the one clicked.
    /// Rows, not buttons: they read as things to say next, apart from Keep and Discard.
    fn suggestion_buttons(&self, ui: &mut Ui, show: &Show) -> Option<String> {
        let starters = starters(show);
        let shown = if self.agent.log.is_empty() { &starters } else { &self.agent.suggestions };
        let mut chosen = None;
        if !shown.is_empty() {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for text in shown {
                if suggestion_row(ui, text)
                    .hint_with(ui, || Info::new("Suggestion", format!("Sends \"{}\" to the agent.", crate::info::literal(text))))
                    .clicked()
                {
                    chosen = Some(text.clone());
                }
            }
        }
        chosen
    }
}

/// The squares a light runs along, `status` and the seconds since `started`, laid out in the
/// row it is called in: what an agent shows while a request runs (the pane, the shader editor's Ask bar).
pub(crate) fn working_lamp(ui: &mut Ui, status: &str, started: Option<Instant>) {
    const SQUARES: usize = 4;
    let elapsed = started.map_or(0.0, |at| at.elapsed().as_secs_f32());
    ui.spacing_mut().item_spacing.x = 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(SQUARES as f32 * 10.0 - 2.0, 14.0), egui::Sense::hover());
    // one pass along the row per 0.8 s, each square fading out behind the light
    let head = (elapsed / 0.8).fract() * SQUARES as f32;
    for index in 0..SQUARES {
        let behind = (head - index as f32).rem_euclid(SQUARES as f32);
        let glow = (1.0 - behind / 2.0).max(0.0);
        let square = egui::Rect::from_min_size(egui::pos2(rect.left() + index as f32 * 10.0, rect.center().y - 4.0), Vec2::splat(8.0));
        ui.painter().rect_filled(square, 1.0, FILL.lerp_to_gamma(focus(), glow));
    }
    crate::meta::Meta::new().value(None, status.to_string(), body(12.0), MUTE).number(format!("{} s", elapsed as u64), MUTE).show(ui);
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

/// One line of the proposal: the part on the left, what happens to it on the right; "a → b" shows
/// the old value faint and the new one bright.
fn change_row(ui: &mut Ui, what: &str, how: &str) {
    const NAME: f32 = 92.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(Vec2::new(NAME, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(NAME);
            ui.add(egui::Label::new(RichText::new(what).font(medium(12.0)).color(DIM)).truncate());
        });
        let mut job = egui::text::LayoutJob::default();
        let format = |colour| egui::TextFormat::simple(body(12.0), colour);
        match how.split_once(" → ") {
            Some((was, is)) => {
                job.append(was, 0.0, format(MUTE));
                job.append(" → ", 0.0, format(focus()));
                job.append(is, 0.0, format(FG));
            }
            None => job.append(how, 0.0, format(FG)),
        }
        ui.add(egui::Label::new(job).wrap());
    });
}

/// A suggestion: a violet chevron and the text, left-aligned across the pane, lit when hovered.
fn suggestion_row(ui: &mut Ui, text: &str) -> egui::Response {
    let font = body(12.0);
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), font, egui::Color32::PLACEHOLDER, width - 28.0);
    let height = (galley.size().y + 8.0).max(ROW);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    let hot = response.hovered() || response.has_focus();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, if hot { RAISED } else { CONTROL });
    let icon = egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 0.0), Vec2::new(8.0, ROW));
    Icon::Right.paint(painter, icon, if hot { FG } else { focus() });
    painter.galley(egui::pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0), galley, if hot { FG } else { DIM });
    crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    response
}
