//! Ask Agent in the shader editor: one bar above a shader node's code holds the request, the work,
//! the rewrite waiting for Keep and the next request (board "Ask Agent in the shader editor", user 2026-11-24).

use super::inspector::changed_lines;
use super::*;
use crate::agent::NodeAnswer;
use std::time::Instant;

/// Suggestions the bar shows at most: the quick model's first ones, then a reply's.
const MOST_SUGGESTIONS: usize = 5;

/// The Ask bar's state: what was asked, what is awaited, what came back.
#[derive(Default)]
pub struct ShaderAsk {
    /// The field is shown: the Code strip's Ask Agent toggle.
    pub open: bool,
    /// The field takes the keys once, on the frame it opens (never every frame: that stole them).
    pub(crate) focus: bool,
    pub(crate) draft: String,
    /// The node the bar is about; picking another starts the bar over.
    pub(crate) node: Option<((usize, usize), u32)>,
    /// The last request sent: shown above the field, sent again by Try again.
    pub(crate) asked: Option<String>,
    /// The number of the request awaited, and when it went; an answer to any other number is dropped.
    pub(crate) waiting: Option<u64>,
    pub(crate) started: Option<Instant>,
    /// Requests sent so far, rewrites and ideas alike, so every answer can be told apart.
    pub(crate) sent: u64,
    /// Why the last request failed, said in the bar with what to do.
    pub(crate) failed: Option<String>,
    pub(crate) suggestions: Vec<String>,
    /// The number of the quick model's request for this node's first suggestions: asked once.
    pub(crate) ideas: Option<u64>,
    /// The code the rewrite shown was made from: the show's, kept across further requests.
    pub(crate) base: Option<String>,
}

/// What a press in the bar asks for, done once the bar is drawn.
enum Act {
    Send(String),
    Stop,
    Keep,
    Discard,
    Close,
}

impl App {
    /// The Code strip's Ask Agent was pressed: the bar opens with the keys in its field, or closes.
    pub(super) fn toggle_shader_ask(&mut self) {
        let ask = &mut self.shader_ask;
        (ask.open, ask.focus) = (!ask.open, !ask.open);
    }

    /// Take what the bar's requests answered. A failed request for ideas is said nowhere: without
    /// Claude Code the bar shows no suggestions, and only a request typed and sent says why.
    pub(super) fn node_answers(&mut self) {
        while let Ok(answer) = self.agent.node_answers.try_recv() {
            let ask = &mut self.shader_ask;
            match answer {
                NodeAnswer::Reply(number, answer) if ask.waiting == Some(number) => {
                    ask.waiting = None;
                    match (answer, ask.node) {
                        (Ok(reply), Some((at, node))) => {
                            let old = ask.base.clone().unwrap_or_default();
                            (ask.failed, ask.suggestions) = (None, cleaned(reply.suggestions));
                            self.proposal = Some(Proposal { at, node, old, new: reply.code, say: reply.say });
                        }
                        (Ok(_), None) => {}
                        (Err(error), _) => ask.failed = Some(error),
                    }
                }
                NodeAnswer::Ideas(number, Ok(ideas)) if ask.ideas == Some(number) && ask.suggestions.is_empty() => {
                    ask.suggestions = cleaned(ideas);
                }
                // answered after Stop or for another node, or ideas that failed
                _ => {}
            }
        }
    }

    /// How tall the bar is drawn now (each of its rows 22 high, 8 apart, inside 8 above and below), so
    /// the canvas above makes room for it. 0 while the bar is not shown.
    pub(super) fn shader_ask_height(&self) -> f32 {
        let ask = &self.shader_ask;
        let answer = ask.waiting.is_none() && self.proposal.as_ref().is_some_and(|p| Some((p.at, p.node)) == ask.node);
        let field = ask.open && ask.waiting.is_none();
        let rows = [
            ask.asked.is_some(),
            ask.waiting.is_some(),
            answer,
            answer, // the monitor note under it
            ask.failed.is_some(),
            field,
            field && !ask.suggestions.is_empty(),
        ];
        match rows.iter().filter(|shown| **shown).count() {
            0 => 0.0,
            count => 16.0 + count as f32 * (ROW + 8.0) - 8.0,
        }
    }

    /// The bar above the code of shader node `node`: shown while open, working, failed or with a
    /// rewrite of this node waiting for Keep.
    pub(super) fn shader_ask_bar(&mut self, ui: &mut Ui, show: &mut Show, node: &engine::Node) {
        let place = (self.patch_at, node.id);
        if self.shader_ask.node != Some(place) {
            let ask = &mut self.shader_ask;
            *ask = ShaderAsk { open: ask.open, focus: ask.focus, sent: ask.sent, node: Some(place), ..ShaderAsk::default() };
        }
        let proposal = self.proposal.clone().filter(|p| (p.at, p.node) == place);
        let ask = &self.shader_ask;
        if !ask.open && ask.waiting.is_none() && ask.failed.is_none() && proposal.is_none() {
            return;
        }
        if ask.open && ask.ideas.is_none() && ask.suggestions.is_empty() && ask.waiting.is_none() && proposal.is_none() {
            self.ask_shader_ideas(ui.ctx(), &node.code);
        }
        let mut act = None;
        egui::Frame::new().fill(PANEL).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            let ask = &mut self.shader_ask;
            if let Some(asked) = &ask.asked {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("You").font(medium(12.0)).color(MUTE));
                    ui.label(egui::RichText::new(asked).color(DIM));
                });
            }
            if ask.waiting.is_some() {
                ui.horizontal(|ui| {
                    crate::agent::working_lamp(ui, "Writing the code", ask.started);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let stop = Button::new("Stop").show(ui).hint(ui, "patch-ask-stop");
                        if stop.clicked() {
                            act = Some(Act::Stop);
                        }
                    });
                });
            } else if let Some(proposal) = &proposal {
                answer_rows(ui, proposal, &mut act);
            }
            if let Some(failed) = &ask.failed {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::new(6.0, ROW), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.0, RED);
                    if let Some(asked) = ask.asked.clone() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if Button::new("Try again").show(ui).hint(ui, "patch-ask-retry").clicked() {
                                act = Some(Act::Send(asked));
                            }
                            ui.add(egui::Label::new(egui::RichText::new(failed).color(FG)).wrap());
                        });
                    } else {
                        ui.add(egui::Label::new(egui::RichText::new(failed).color(FG)).wrap());
                    }
                });
            }
            if ask.open && ask.waiting.is_none() {
                Self::ask_field(ui, ask, proposal.is_some(), &mut act);
            }
        });
        match act {
            Some(Act::Send(asked)) => self.ask_shader(ui.ctx(), node, asked),
            Some(Act::Stop) => self.shader_ask.waiting = None,
            Some(Act::Close) => self.shader_ask.open = false,
            Some(Act::Keep) => {
                if let Some(proposal) = &proposal
                    && let Some(target) =
                        patch_at(show, proposal.at).and_then(|patch| patch.nodes.iter_mut().find(|n| n.id == proposal.node))
                {
                    target.set_code(proposal.new.clone());
                }
                self.answer_done();
            }
            Some(Act::Discard) => self.answer_done(),
            None => {}
        }
    }

    /// The field with Ask and the close cross, then the suggestions to send with one click.
    fn ask_field(ui: &mut Ui, ask: &mut ShaderAsk, answered: bool, act: &mut Option<Act>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = ui.available_width() - 56.0 - ROW - 8.0;
            let hint = if answered { "Change it further" } else { "What should this shader do?" };
            let field = crate::widgets::field(ui, &mut ask.draft, hint, width).hint(ui, "patch-ask-field");
            if std::mem::take(&mut ask.focus) {
                field.request_focus();
            }
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let button = if answered { Button::new("Ask") } else { Button::new("Ask").default() };
            if (button.width(56.0).show(ui).clicked() || entered) && !ask.draft.trim().is_empty() {
                *act = Some(Act::Send(ask.draft.trim().to_string()));
            }
            if Button::icon(Icon::Cross, "Close Ask Agent").quiet().show(ui).clicked() {
                *act = Some(Act::Close);
            }
        });
        if !ask.suggestions.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for text in &ask.suggestions {
                    let response = Button::new(text)
                        .quiet()
                        .show(ui)
                        .hint_with(ui, || Info::new("Suggestion", format!("Asks \"{}\".", info::literal(text))));
                    if response.clicked() {
                        *act = Some(Act::Send(text.clone()));
                    }
                }
            });
        }
    }

    /// Send `asked` about shader node `node`: about the rewrite shown, if there is one, which still
    /// counts from the show's code.
    fn ask_shader(&mut self, context: &egui::Context, node: &engine::Node, asked: String) {
        let proposal = self.proposal.as_ref().filter(|p| (p.at, p.node) == (self.patch_at, node.id));
        let (code, base) = proposal.map_or_else(|| (node.code.clone(), node.code.clone()), |p| (p.new.clone(), p.old.clone()));
        let (answer, model, context) = (self.agent.node_answer.clone(), self.prefs.model.clone(), context.clone());
        let ask = &mut self.shader_ask;
        ask.sent += 1;
        let number = ask.sent;
        (ask.waiting, ask.started, ask.failed, ask.base, ask.asked) =
            (Some(number), Some(Instant::now()), None, Some(base), Some(asked.clone()));
        ask.draft.clear();
        ask.suggestions.clear();
        let started = std::thread::Builder::new().name("agent node".into()).spawn(move || {
            let _ = answer.send(NodeAnswer::Reply(number, crate::agent::ask_node(&code, &asked, &model)));
            context.request_repaint();
        });
        if let Err(error) = started {
            (ask.waiting, ask.failed) = (None, Some(format!("Could not ask the Agent: {error}")));
        }
    }

    /// Ask the quick model, once, what to try on this node's picture.
    fn ask_shader_ideas(&mut self, context: &egui::Context, code: &str) {
        let ask = &mut self.shader_ask;
        ask.sent += 1;
        let number = ask.sent;
        ask.ideas = Some(number);
        let (answer, code, context) = (self.agent.node_answer.clone(), code.to_string(), context.clone());
        // a thread that cannot start leaves the bar without suggestions, as a failed request does
        let _ = std::thread::Builder::new().name("agent ideas".into()).spawn(move || {
            let _ = answer.send(NodeAnswer::Ideas(number, crate::agent::node_ideas(&code)));
            context.request_repaint();
        });
    }

    /// Keep or Discard is done: the bar starts over, and new ideas are asked for the code as it is now.
    fn answer_done(&mut self) {
        self.proposal = None;
        let ask = &mut self.shader_ask;
        (ask.asked, ask.failed, ask.base, ask.ideas) = (None, None, None, None);
        ask.suggestions.clear();
    }
}

/// The rewrite waiting: its sentence, how many lines it changed, Discard and Keep, then what the monitor plays.
fn answer_rows(ui: &mut Ui, proposal: &Proposal, act: &mut Option<Act>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new("Agent").font(medium(12.0)).color(MUTE));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let keep = Button::new("Keep").default().show(ui).hint(ui, "patch-ask-keep");
            if keep.clicked() {
                *act = Some(Act::Keep);
            }
            let discard = Button::new("Discard").show(ui).hint(ui, "patch-ask-discard");
            if discard.clicked() {
                *act = Some(Act::Discard);
            }
            let lines = changed_lines(&proposal.old, &proposal.new).len();
            ui.add_space(4.0);
            ui.label(egui::RichText::new(format!("{lines} line{}", if lines == 1 { "" } else { "s" })).font(mono(11.0)).color(MUTE));
            // what is left of the row, from the left: the sentence beside "Agent"
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(&proposal.say).color(FG)).truncate());
            });
        });
    });
    egui::Frame::new().fill(focus_band()).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (eye, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::hover());
            Icon::Eye.paint(ui.painter(), eye, focus());
            ui.label(
                egui::RichText::new("The monitor plays this version. The show keeps the old code until Keep.").font(body(11.0)).color(DIM),
            );
        });
    });
}

/// Suggestions as the bar shows them: no empty ones, at most `MOST_SUGGESTIONS`.
fn cleaned(mut suggestions: Vec<String>) -> Vec<String> {
    suggestions.retain(|text| !text.trim().is_empty());
    suggestions.iter_mut().for_each(|text| *text = text.trim().to_string());
    suggestions.truncate(MOST_SUGGESTIONS);
    suggestions
}
