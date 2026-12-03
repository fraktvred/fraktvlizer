//! A chase (board Chase): the group as the rig sends it now on top with Plays on, Length and steps a
//! bar; the step grid under it (a row per cell, a column per step), painted and erased like a drum
//! machine. The inspector: Shape, Pattern, Colour, the strobe Check and what plays it.
use super::*;
use output::{ChaseColour, ChaseShape, Direction};

/// The smallest a step's cell gets before the grid scrolls sideways (States board: never under 12 px).
const LEAST_CELL: f32 = 12.0;
/// A cell's level counts as down under this and up over `UP`, as the strobe cap counts them.
const DOWN: f32 = 0.25;
const UP: f32 = 0.75;

/// The cells a group runs along, counted: a pixel bar's cells, one for each other light.
fn cell_count(rig: &Rig, group: u32) -> usize {
    rig.group_lights(group)
        .into_iter()
        .map(|i| rig.mode_of(&rig.fixtures[i]).map_or(1, |(_, m)| m.channels.iter().map(|c| c.cell as usize + 1).max().unwrap_or(1)))
        .sum()
}

/// Every cell's level at every step, as the chase plays on `cells` cells.
fn levels(chase: &output::Chase, cells: usize) -> Vec<Vec<f32>> {
    let steps = chase.steps();
    (0..cells).map(|n| (0..steps).map(|k| output::chase_level(chase, n, cells, k, steps)).collect()).collect()
}

/// The most times a second any cell goes from down to up at `bpm` (the strobe cap's count).
pub(super) fn flashes_a_second(chase: &output::Chase, cells: usize, bpm: f32) -> f32 {
    let grid = levels(chase, cells.max(1));
    let rises = grid.iter().map(|row| (0..row.len()).filter(|&k| row[(k + row.len() - 1) % row.len()] < DOWN && row[k] > UP).count());
    let loop_seconds = chase.length_beats * 60.0 / bpm.max(1.0);
    rises.max().unwrap_or(0) as f32 / loop_seconds.max(1e-3)
}

impl Rigging {
    pub(super) fn chase_editor(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32) {
        let Some(chase) = rig.chase(id).cloned() else { return };
        let cells = cell_count(rig, chase.group);
        let sent = engine::lock(&self.sent).clone();
        let group_name = rig.group(chase.group).map_or("No group".to_string(), |g| g.name.clone());
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.label(egui::RichText::new(format!("{group_name}, as the rig sends it now")).font(body(TYPE_NOTE)).color(MUTE));
            let now: Vec<Color32> = rig.group_lights(chase.group).iter().flat_map(|i| shown(rig, &rig.fixtures[*i], &sent)).collect();
            let width = ui.available_width();
            let (strip, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
            let each = strip.width() / now.len().max(1) as f32;
            for (n, colour) in now.iter().enumerate() {
                let cell = Rect::from_min_size(strip.min + Vec2::new(n as f32 * each, 0.0), Vec2::new(each - 2.0, 26.0));
                ui.painter().rect_filled(cell, 0.0, *colour);
                ui.painter().rect_stroke(cell, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
            }
            ui.add_space(6.0);
            self.chase_controls(ui, rig, id);
        });
        if cells == 0 {
            egui::Frame::new()
                .inner_margin(12.0)
                .show(ui, |ui| crate::widgets::note(ui, "It plays on no lights: pick its group in Plays on."));
            return;
        }
        self.steps_grid(ui, rig, id, cells);
    }

    /// Plays on, Length, steps a bar.
    fn chase_controls(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32) {
        let groups: Vec<(u32, String)> = rig.groups.iter().map(|g| (g.id, g.name.clone())).collect();
        let picked = self.picked.len();
        let Some(chase) = rig.chases.iter_mut().find(|c| c.id == id) else { return };
        let mut chosen = None;
        ui.horizontal(|ui| {
            chosen = plays_on_picker(ui, "Plays on", &groups, chase.group, 200.0, picked);
            Value::new("Length", &mut chase.length_beats, 0.25..=output::MOST_BEATS)
                .default(4.0)
                .suffix(" beats")
                .decimals(2)
                .show(ui, 150.0)
                .hint(ui, "desk-length");
            let at = output::STEPS_A_BAR.iter().position(|s| *s == chase.steps_a_bar).unwrap_or(2);
            if let Some(picked) = crate::widgets::segmented(ui, &["4", "8", "16", "32"], at, None) {
                chase.steps_a_bar = output::STEPS_A_BAR[picked];
            }
            ui.label(egui::RichText::new("steps a bar").font(body(TYPE_NOTE)).color(MUTE));
        });
        if let Some(group) = chosen.and_then(|choice| self.plays_on(rig, choice))
            && let Some(chase) = rig.chases.iter_mut().find(|c| c.id == id)
        {
            chase.group = group;
        }
    }

    /// The step grid: Paint | Erase, Level, Clear, then a row per cell and a column per step.
    fn steps_grid(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32, cells: usize) {
        let Some(at) = rig.chases.iter().position(|c| c.id == id) else { return };
        let header = crate::widgets::strip(ui, "Steps", "");
        let title = crate::widgets::caps_job("Steps");
        let mut bar = crate::toolbar::Toolbar::new(ui, header, title);
        if bar.end("clear", |ui| Button::new("Clear").quiet().show(ui).hint(ui, "desk-clear")).is_some_and(|r| r.clicked()) {
            let chase = &mut rig.chases[at];
            let steps = chase.steps();
            // Q2: one undo step, said how back
            (chase.shape, chase.own) = (ChaseShape::Own, vec![vec![0.0; steps]; cells]);
            self.say(Ok("Cleared the steps. ⌘Z undoes.".into()));
        }
        let mut level = self.building.level;
        if let Some(r) = bar.end("level", |ui| Value::new("Level", &mut level, 0.0..=1.0).default(1.0).percent().show(ui, 110.0)) {
            r.hint(ui, "desk-level");
        }
        self.building.level = level;
        let erase = self.building.erase as usize;
        if let Some(Some(picked)) = bar.add("paint", |ui| crate::widgets::segmented(ui, &["Paint", "Erase"], erase, None)) {
            self.building.erase = picked == 1;
        }
        let chase = rig.chases[at].clone();
        let grid = levels(&chase, cells);
        let steps = chase.steps();
        let playhead = self.playhead(&chase);
        let room = ui.available_width() - 40.0;
        let height = bounded(ui).height();
        let cell = Vec2::new((room / steps as f32).max(LEAST_CELL), ((height - 30.0) / cells as f32).clamp(8.0, 22.0));
        let mut paint: Option<(usize, usize)> = None;
        egui::ScrollArea::both().id_salt("chase steps").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            let size = Vec2::new(36.0 + cell.x * steps as f32, 18.0 + cell.y * cells as f32);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let response = response.hint(ui, "desk-steps");
            let painter = ui.painter_at(rect);
            let origin = rect.min + Vec2::new(36.0, 18.0);
            let bar_steps = chase.steps_a_bar as usize;
            let beat_steps = (bar_steps / engine::beats_per_bar() as usize).max(1);
            // the ruler: bar.beat over every beat's first step
            for k in (0..steps).step_by(beat_steps) {
                let label = format!("{}.{}", k / bar_steps + 1, (k % bar_steps) / beat_steps + 1);
                let colour = if playhead == Some(k / beat_steps * beat_steps) { focus() } else { MUTE };
                painter.text(
                    Pos2::new(origin.x + k as f32 * cell.x + 2.0, rect.top() + 2.0),
                    Align2::LEFT_TOP,
                    label,
                    mono(TYPE_TAG),
                    colour,
                );
            }
            let lit = match &chase.colour {
                ChaseColour::Own(colour) => colour.rgb(),
                ChaseColour::Preset(p) => match rig.preset(*p).map(|p| &p.look) {
                    Some(Look::Colour { colour, .. }) => colour.rgb(),
                    _ => [1.0; 3],
                },
                ChaseColour::Picture => [1.0; 3],
            };
            let lit = Color32::from_rgb((lit[0] * 255.0) as u8, (lit[1] * 255.0) as u8, (lit[2] * 255.0) as u8);
            for (n, row) in grid.iter().enumerate() {
                let y = origin.y + n as f32 * cell.y;
                if n % 4 == 0 || n + 1 == cells {
                    painter.text(
                        Pos2::new(origin.x - 6.0, y + cell.y / 2.0),
                        Align2::RIGHT_CENTER,
                        (n + 1).to_string(),
                        mono(TYPE_TAG),
                        MUTE,
                    );
                }
                for (k, value) in row.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(origin.x + k as f32 * cell.x, y), cell).shrink(1.0);
                    let empty = if playhead == Some(k) {
                        crate::style::focus_band()
                    } else if k % beat_steps == 0 {
                        CONTROL
                    } else {
                        PANEL
                    };
                    painter.rect_filled(r, 0.0, if *value > 0.0 { lit.gamma_multiply(value.max(0.15)) } else { empty });
                }
            }
            if (response.dragged() || response.clicked())
                && let Some(p) = response.interact_pointer_pos()
            {
                let at = p - origin;
                if at.x >= 0.0 && at.y >= 0.0 {
                    let (k, n) = ((at.x / cell.x) as usize, (at.y / cell.y) as usize);
                    if k < steps && n < cells {
                        paint = Some((n, k));
                    }
                }
            }
        });
        if let Some((n, k)) = paint {
            let chase = &mut rig.chases[at];
            if chase.shape != ChaseShape::Own || chase.own.len() != cells || chase.own.first().is_some_and(|r| r.len() != steps) {
                // painting starts from what is shown: a shape becomes the painting it draws
                chase.own = grid.clone();
                chase.shape = ChaseShape::Own;
            }
            chase.own[n][k] = if self.building.erase { 0.0 } else { self.building.level };
        }
    }

    /// The step a chase is on now, when it plays (on a pad or as Build's preview).
    fn playhead(&self, chase: &output::Chase) -> Option<usize> {
        let pads = engine::lock(&self.pads);
        let on = pads.on.iter().chain(pads.building.as_ref()).find(|o| o.does == output::Does::Chase(chase.id))?;
        let since = (self.beat - on.start).max(0.0) * pads.speed;
        Some((since * chase.steps_a_beat()) as usize % chase.steps())
    }

    pub(super) fn chase_inspector(&mut self, ui: &mut Ui, show: &Show, rig: &mut Rig, id: u32) {
        let _ = show;
        self.item_strip(ui, rig, "Chase", Item::Chase(id));
        let cells = rig.chase(id).map_or(0, |c| cell_count(rig, c.group));
        let cap = rig.bridges.iter().map(|b| b.strobe_cap).fold(f32::INFINITY, f32::min);
        let cap = if cap.is_finite() { cap } else { 3.0 };
        let colours: Vec<(u32, String)> =
            rig.presets.iter().filter(|p| p.look.kind() == PresetKind::Colour).map(|p| (p.id, p.name.clone())).collect();
        let (bpm, beat) = (self.bpm, self.beat);
        let folded = &mut self.folded;
        let Some(chase) = rig.chases.iter_mut().find(|c| c.id == id) else { return };
        let signals = engine::Signals::default();
        let mut replaced = None;
        let shapes: Vec<(ChaseShape, &str)> = ChaseShape::ALL.iter().map(|s| (*s, s.name())).collect();
        fold(ui, folded, "Shape", chase.shape.name(), chase.shape.name(), |ui| {
            let still = chase.clone();
            let picture = |painter: &egui::Painter, well: Rect, shape: ChaseShape, hovered: bool| {
                chase_picture(painter, well, &still, shape, hovered.then_some(beat));
            };
            let shown = shape_tiles(ui, &shapes, chase.shape, "desk-chase-shape", picture);
            if ui.rect_contains_pointer(ui.min_rect()) {
                // a tile steps on the beat while pointed at
                ui.ctx().request_repaint();
            }
            if let Some(shape) = shown.filter(|s| *s != chase.shape) {
                // Q2: a shape over painted steps replaces them without asking; Own keeps the painting
                let painted = chase.shape == ChaseShape::Own && chase.own.iter().flatten().any(|v| *v > 0.0);
                chase.shape = shape;
                if painted && shape != ChaseShape::Own {
                    replaced = Some(shape);
                }
            }
        });
        fold(ui, folded, "Pattern", "", "", |ui| {
            let width = ui.available_width();
            Value::new("Tail", &mut chase.tail, 0.0..=16.0).default(4.0).suffix(" steps").decimals(0).show(ui, width).hint(ui, "desk-tail");
            let directions = [Direction::Forward, Direction::Back, Direction::Bounce];
            let at = directions.iter().position(|d| *d == chase.direction).unwrap_or(0);
            if let Some(picked) = crate::widgets::segmented(ui, &["Forward", "Back", "Bounce"], at, Some(width)) {
                chase.direction = directions[picked];
            }
            ui.horizontal(|ui| {
                if Button::new("Mirror").toggle(chase.mirror).width(width / 2.0 - 2.0).show(ui).hint(ui, "desk-mirror").clicked() {
                    chase.mirror = !chase.mirror;
                }
                let mut blocks = chase.blocks as f32;
                Value::new("Blocks", &mut blocks, 1.0..=16.0).default(1.0).integer().show(ui, width / 2.0 - 2.0).hint(ui, "desk-blocks");
                chase.blocks = blocks.round() as u16;
            });
            if let Some(picked) = crate::widgets::segmented(ui, &["Snap", "Fade"], chase.fade as usize, Some(width)) {
                chase.fade = picked == 1;
            }
        });
        let at = match chase.colour {
            ChaseColour::Own(_) => 0,
            ChaseColour::Preset(_) => 1,
            ChaseColour::Picture => 2,
        };
        let source = ["Own", "Preset", "Picture"][at];
        fold(ui, folded, "Colour", "", source, |ui| {
            let width = ui.available_width();
            if let Some(picked) = crate::widgets::segmented(ui, &["Own", "Preset", "Picture"], at, Some(width))
                && picked != at
            {
                chase.colour = match picked {
                    0 => ChaseColour::Own(engine::Colour::from([1.0; 3])),
                    1 => colours.first().map_or(ChaseColour::Picture, |(p, _)| ChaseColour::Preset(*p)),
                    _ => ChaseColour::Picture,
                };
            }
            let half = Vec2::new(width / 2.0 - 2.0, ROW);
            ui.horizontal(|ui| {
                match &mut chase.colour {
                    ChaseColour::Own(colour) => {
                        crate::colour_picker::colour_button(
                            ui,
                            ("chase lit", id),
                            colour,
                            &signals,
                            half,
                            crate::colour_picker::Offers::VALUES,
                            || Info::new("Lit", "The colour of a lit step."),
                        );
                    }
                    ChaseColour::Preset(preset) => {
                        let current = colours.iter().find(|(p, _)| p == preset).map_or("none", |(_, n)| n.as_str());
                        let mut chosen = None;
                        crate::widgets::picker(ui, "Lit", current, half.x, |ui| {
                            for (p, name) in &colours {
                                if crate::menu::choice(ui, name, "", p == preset) {
                                    chosen = Some(*p);
                                }
                            }
                        });
                        if let Some(p) = chosen {
                            *preset = p;
                        }
                    }
                    ChaseColour::Picture => {
                        Button::new("Lit by the picture").enabled(false).width(half.x).show(ui);
                    }
                }
                crate::colour_picker::colour_button(
                    ui,
                    ("chase unlit", id),
                    &mut chase.unlit,
                    &signals,
                    half,
                    crate::colour_picker::Offers::VALUES,
                    || Info::new("Unlit", "The colour of a step at rest; black leaves it dark."),
                );
            });
        });
        // the strobe check (Primer: the editor warns as you build)
        let rate = flashes_a_second(chase, cells, bpm);
        let reading = format!("{rate:.2} Hz");
        fold(ui, folded, "Check", &reading, &reading, |ui| {
            if rate > cap {
                let words = format!(
                    "{} flashes {rate:.1} times a second at {bpm:.0} BPM. The {cap:.0} Hz strobe cap holds it to {cap:.0}, so it will look \
                     slower than drawn. Use fewer steps a bar, or raise the cap in the Bridge.",
                    chase.name
                );
                ui.label(egui::RichText::new(words).font(body(TYPE_NOTE)).color(ORANGE));
            } else {
                crate::widgets::note(ui, format!("Each cell lights {rate:.2} times a second, under the {cap:.0} Hz strobe cap."));
            }
        });
        if let Some(shape) = replaced {
            self.say(Ok(format!("{} replaced your painted steps. ⌘Z brings them back.", shape.name())));
        }
        self.players(ui, rig, Item::Chase(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_counts_each_cell_s_flashes_a_second() {
        // a sweep over 4 cells, 4 steps a bar of 4 beats: each cell once a bar, 0.5 Hz at 120 BPM
        let chase = output::Chase { shape: ChaseShape::Sweep, steps_a_bar: 4, length_beats: 4.0, ..output::Chase::default() };
        assert!((flashes_a_second(&chase, 4, 120.0) - 0.5).abs() < 1e-4);
        // odd and even, 32 steps a bar: every cell 16 times a bar, 8 Hz, over the cap
        let fast = output::Chase { shape: ChaseShape::OddEven, steps_a_bar: 32, ..chase };
        assert!((flashes_a_second(&fast, 4, 120.0) - 8.0).abs() < 1e-4);
    }
}
