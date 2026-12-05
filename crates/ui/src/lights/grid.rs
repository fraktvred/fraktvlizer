//! The channel grid of one universe: 32 cells a row, each filled to what was last sent in its light's
//! colour, the light's number on its first channel, the picked lights ringed, clashes hatched. It shows
//! the rows up to the last light and one more, the rest as "free" in the legend, so a small rig leaves
//! the room to the canvas. It folds like Output's sections and unfolds by itself when a clash appears
//! (Decided 13).
use super::*;

const SECTION: &str = "Channels";
const COLUMNS: usize = 32;
const ROWS: usize = 16;

/// The grid's rows for `universe`: up to the row of its last taken channel and one more, at least one.
pub(super) fn rows_shown(rig: &Rig, universe: u16) -> usize {
    let last = rig.fixtures.iter().filter(|f| f.universe == universe).map(|f| f.address as usize - 1 + rig.footprint(f) as usize).max();
    last.map_or(1, |end| (end.saturating_sub(1) / COLUMNS + 2).min(ROWS))
}
/// Room under the cells for the legend and the hover readout.
const LEGEND: f32 = 22.0;

impl Rigging {
    /// How tall the grid is this frame, and its cells: they grow while the canvas keeps the most room.
    pub(super) fn grid_height(&mut self, ui: &Ui, rig: &Rig) -> (f32, f32) {
        // stacked in a narrow window the grid starts folded (board Narrow), so the lights and the
        // inspector are in reach; a clash still unfolds it
        if !self.fold_checked {
            self.fold_checked = true;
            if ui.ctx().content_rect().width() < NARROW {
                self.folded.push(SECTION);
            }
        }
        let clashes = rig.clashes().iter().filter(|c| c.universe == self.universe).count();
        if clashes > self.clashes_seen {
            self.folded.retain(|name| *name != SECTION);
        }
        self.clashes_seen = clashes;
        if self.folded.contains(&SECTION) {
            return (24.0, 12.0);
        }
        // at least 12 px, so a light's number (10 px) fits; at most 20. Sized for a whole universe, so
        // cells keep their size as lights come and go
        let cell = ((ui.available_height() * 0.36 - 24.0 - 16.0 - LEGEND) / ROWS as f32 - 2.0).clamp(12.0, 20.0);
        (24.0 + 16.0 + LEGEND + rows_shown(rig, self.universe) as f32 * (cell + 2.0), cell)
    }

    pub(super) fn grid(&mut self, ui: &mut Ui, rig: &mut Rig, cell: f32) {
        let number = self.universe;
        let clashes: Vec<output::Clash> = rig.clashes().into_iter().filter(|c| c.universe == number).collect();
        let mut owner: Vec<Option<usize>> = vec![None; 512];
        let mut clashing = [false; 512];
        for (i, fixture) in rig.fixtures.iter().enumerate().filter(|(_, f)| f.universe == number) {
            let first = fixture.address as usize - 1;
            for channel in first..(first + rig.footprint(fixture) as usize).min(512) {
                match owner[channel] {
                    Some(_) => clashing[channel] = true,
                    None => owner[channel] = Some(i),
                }
            }
        }
        let used = owner.iter().filter(|o| o.is_some()).count();
        let clash_words = match clashes.len() {
            0 => "no clash".to_string(),
            1 => "1 clash".into(),
            n => format!("{n} clashes"),
        };
        let summary = format!("Universe {number}\t{used} of 512 used\t{clash_words}");
        let first_clash = clashes.first().cloned();
        let mut moved: Option<(usize, u16)> = None;
        let open = crate::mapping::section(ui, &mut self.folded, SECTION, &summary, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(egui::RichText::new(format!("{used} of 512 used")).font(body(11.0)).color(MUTE));
            if let Some(clash) = &first_clash {
                let later = clash.fixtures[1];
                if let Some(free) = clash_fix(rig, later) {
                    let text = format!("Move {} to {}", rig.fixtures[later].name, address(number, free));
                    if Button::new(&text).height(18.0).show(ui).hint(ui, "lights-grid-clash").clicked() {
                        moved = Some((later, free));
                    }
                }
                let [a, b] = clash.fixtures.map(|i| rig.fixtures[i].name.clone());
                let at = address(number, clash.channels[0]);
                ui.label(egui::RichText::new(format!("{at}: {a} and {b}")).font(body(11.0)).color(RED));
            }
            ui.label(egui::RichText::new(format!("Universe {number}")).font(body(11.0)).color(DIM));
        });
        if let Some((later, free)) = moved {
            rig.fixtures[later].address = free;
        }
        if !open {
            return;
        }
        let sent = engine::lock(&self.sent).universe(number);
        let width = ui.available_width();
        let rows = rows_shown(rig, number);
        let shown = rows * COLUMNS;
        let (area, response) = ui.allocate_exact_size(Vec2::new(width, 16.0 + rows as f32 * (cell + 2.0) + LEGEND), Sense::hover());
        let painter = ui.painter();
        let cells =
            Rect::from_min_max(area.min + Vec2::new(10.0 + 28.0, 8.0), Pos2::new(area.right() - 10.0, area.bottom() - 8.0 - LEGEND));
        let column = (cells.width() + 2.0) / COLUMNS as f32;
        let place = |channel: usize| {
            let (row, col) = (channel / COLUMNS, channel % COLUMNS);
            Rect::from_min_size(cells.min + Vec2::new(col as f32 * column, row as f32 * (cell + 2.0)), Vec2::new(column - 2.0, cell))
        };
        for row in 0..rows {
            let left = Pos2::new(cells.left() - 4.0, cells.top() + row as f32 * (cell + 2.0) + cell / 2.0);
            painter.text(left, Align2::RIGHT_CENTER, format!("{:03}", row * COLUMNS + 1), mono(10.0), MUTE);
        }
        let hovered = response.hover_pos().and_then(|p| (0..shown).find(|c| place(*c).contains(p)));
        for channel in 0..shown {
            let rect = place(channel);
            painter.rect_filled(rect, 0.0, SLOT);
            let Some(i) = owner[channel] else { continue };
            let fixture = &rig.fixtures[i];
            // taken channels show as taken even while dark
            painter.rect_filled(rect, 0.0, swatch(rig, fixture).gamma_multiply(0.22));
            if clashing[channel] {
                hatch(painter, rect);
            } else {
                let level = sent[channel] as f32 / 255.0;
                let fill = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - rect.height() * level), rect.max);
                painter.rect_filled(fill, 0.0, swatch(rig, fixture));
                if level < 0.02 {
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0), rect.max),
                        0.0,
                        swatch(rig, fixture),
                    );
                }
            }
            if self.picked.contains(&i) {
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
            }
            if channel + 1 == fixture.address as usize {
                let at = rect.left_center() + Vec2::new(2.0, 0.0);
                painter.text(at + Vec2::new(0.5, 0.5), Align2::LEFT_CENTER, (i + 1).to_string(), mono(10.0), WELL);
                painter.text(at, Align2::LEFT_CENTER, (i + 1).to_string(), mono(10.0), FG);
            }
        }
        // the legend: each kind of light in this universe, a clash, and what is under the pointer
        let legend_y = area.bottom() - 8.0 - LEGEND / 2.0;
        let mut x = area.left() + 10.0;
        let mut kinds: Vec<(Color32, &str)> = Vec::new();
        for fixture in rig.fixtures.iter().filter(|f| f.universe == number) {
            let named = match rig.mode_of(fixture).map(|(d, _)| d.kind) {
                Some(LightKind::Par) => "Pars",
                Some(LightKind::PixelBar) => "Pixel bars",
                Some(LightKind::Strobe) => "Strobes",
                Some(LightKind::Mover) => "Movers",
                Some(LightKind::Fog) => "Fog",
                Some(LightKind::Panel) => "Panels",
                None => "Missing",
            };
            if !kinds.iter().any(|(_, n)| *n == named) {
                kinds.push((swatch(rig, fixture), named));
            }
        }
        for (colour, name) in kinds {
            painter.rect_filled(Rect::from_center_size(Pos2::new(x + 4.0, legend_y), Vec2::splat(8.0)), 0.0, colour);
            let galley = painter.layout_no_wrap(name.to_string(), body(11.0), MUTE);
            let w = galley.size().x;
            painter.galley(Pos2::new(x + 12.0, legend_y - galley.size().y / 2.0), galley, MUTE);
            x += w + 26.0;
        }
        if clashing.iter().any(|c| *c) {
            hatch(painter, Rect::from_center_size(Pos2::new(x + 4.0, legend_y), Vec2::splat(8.0)));
            let galley = painter.layout_no_wrap("Clash".to_string(), body(11.0), RED);
            let w = galley.size().x;
            painter.galley(Pos2::new(x + 12.0, legend_y - galley.size().y / 2.0), galley, RED);
            x += w + 26.0;
        }
        if shown < 512 {
            painter.text(Pos2::new(x, legend_y), Align2::LEFT_CENTER, format!("{:03}–512 free", shown + 1), mono(10.5), MUTE);
        }
        if let Some(channel) = hovered {
            let words = match owner[channel] {
                Some(i) => format!("{}\t{}\t{}", address(number, channel as u16 + 1), what(rig, i, channel), sent[channel]),
                None => format!("{}\tfree", address(number, channel as u16 + 1)),
            };
            crate::meta::Meta::split(&words, mono(10.5), DIM).paint(
                painter,
                Pos2::new(area.right() - 10.0, legend_y),
                Align2::RIGHT_CENTER,
            );
        }
        response.hint(ui, "lights-channels");
    }
}

/// What a light's channel does: "LED bar px 1 G".
fn what(rig: &Rig, i: usize, channel: usize) -> String {
    let fixture = &rig.fixtures[i];
    let Some((_, mode)) = rig.mode_of(fixture) else { return format!("{} (missing)", fixture.name) };
    let Some(c) = mode.channels.get(channel + 1 - fixture.address as usize) else { return fixture.name.clone() };
    let feature = match &c.feature {
        Feature::Red => "R".to_string(),
        Feature::Green => "G".into(),
        Feature::Blue => "B".into(),
        other => feature_name(other),
    };
    let fine = if c.fine { " fine" } else { "" };
    let cells = mode.channels.iter().map(|c| c.cell + 1).max().unwrap_or(1);
    if cells > 1 { format!("{} px {} {feature}{fine}", fixture.name, c.cell + 1) } else { format!("{} {feature}{fine}", fixture.name) }
}

/// A clash's hatching: red stripes on dark red, so a clash is not told by colour alone.
fn hatch(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, DANGER_HOVER);
    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let mut x = rect.left() - rect.height();
    while x < rect.right() {
        clipped.line_segment([Pos2::new(x, rect.bottom()), Pos2::new(x + rect.height(), rect.top())], Stroke::new(1.5, RED));
        x += 4.0;
    }
}
