//! Drawing Jam: the bar and its controls, the live tile and the eight tiles round it.

use super::*;

/// A group of the Jam bar's wrapped rows, kept together: it starts a new row when its width last frame no longer
/// fits, and sits at the right end when `right` and it does. egui's wrapping can't see a group's width before
/// drawing it, so a group would run off the bar or over the next.
fn bar_group(ui: &mut Ui, name: &str, right: bool, add: impl FnOnce(&mut Ui)) {
    const GAP: f32 = 8.0;
    let id = egui::Id::unique(("jam bar group", name));
    let width = ui.ctx().data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
    let mut at_start = ui.cursor().left() <= ui.max_rect().left() + 0.5;
    if !at_start && ui.available_size_before_wrap().x < width + GAP {
        ui.end_row();
        at_start = true;
    }
    if right {
        ui.add_space((ui.available_size_before_wrap().x - width - 0.5).max(0.0));
    } else if !at_start {
        ui.add_space(GAP);
    }
    let drawn = ui.horizontal(add).response.rect.width();
    if (drawn - width).abs() > 0.5 {
        ui.ctx().data_mut(|data| data.insert_temp(id, drawn));
        // not `request_discard`: a discarded pass would ask for the tiles' pictures twice in one frame
        ui.ctx().request_repaint();
    }
}

/// What kind of clip `clip` is, in words, for a clip Jam can't vary.
fn what_plays(clip: &Clip) -> String {
    if clip.patch.is_some() {
        "a patch".into()
    } else if clip.object.is_some() {
        "a 3D source".into()
    } else if clip.text.is_some() {
        "a text".into()
    } else if clip.feed.is_some() {
        "a camera".into()
    } else if let Some(path) = &clip.video {
        if engine::is_still(path) { "an image".into() } else { "a video".into() }
    } else if clip.fx {
        "an effect clip".into()
    } else if clip.shape.is_some() {
        "a shape effect".into()
    } else {
        // a generator this version no longer has (Lasers, Comets): its clip draws nothing
        format!("{}, a source this version doesn't have", clip.generator)
    }
}

impl App {
    /// The deck's place in Jam: the nine tiles, and under them Heat, the locks, Back, Reroll and Keep.
    pub fn jam_view(&mut self, ui: &mut Ui, show: &mut Show, area: Rect) {
        // three rows: playing it (Heat, the transition, Reroll / Keep), the colour scheme, then the locks, the vibe and Back / Forward
        const BAR: f32 = ROW * 3.0 + 8.0 + 16.0;
        const LABEL: f32 = 20.0;
        const GAP: f32 = 4.0;
        // the rows wrap where the deck is narrow, so the bar is as high as it came out last frame
        let bar_height = egui::Id::unique("jam bar height");
        let bar_tall = ui.ctx().data(|data| data.get_temp(bar_height)).unwrap_or(BAR);
        let bar = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - bar_tall), area.max);
        let room = Rect::from_min_max(area.min, Pos2::new(area.right(), bar.top())).shrink(8.0);
        let live = base(show, self.selected).cloned();
        self.autopilot.pointer_on_tiles = ui.rect_contains_pointer(room);
        self.jam.added.retain(|(seed, ..)| *seed == self.jam.seed);
        self.jam_steer(show);
        let tiles = self.jam_tiles(show);
        // 16:9 pictures as wide as the room allows, lower when it is not high enough
        let width = (room.width() - 2.0 * GAP) / 3.0;
        let height = (width * 9.0 / 16.0 + LABEL).min((room.height() - 2.0 * GAP) / 3.0).max(LABEL + 24.0);
        let top = room.center().y - (height * 3.0 + GAP * 2.0) / 2.0;
        let (mut picked, mut hovered) = (None, None);
        for place in 0..9 {
            let min = Pos2::new(room.left() + (place % 3) as f32 * (width + GAP), top + (place / 3) as f32 * (height + GAP));
            let rect = Rect::from_min_size(min, Vec2::new(width, height));
            if place == 4 {
                picked = self.jam_live_tile(ui, show, rect, live.as_ref()).map(|look| (8, look)).or(picked);
                continue;
            }
            let tile = place - usize::from(place > 4);
            if ui.rect_contains_pointer(rect) {
                hovered = Some(tile);
            }
            let look = self.jam_tile(ui, rect, tile, &tiles[tile]);
            // the column keys and pads pick the tiles while Jam is on, so a tile maps as its column
            if !self.map_spot(ui, rect, Target::Column(tile), show) {
                picked = look.map(|look| (tile, look)).or(picked);
            }
        }
        self.jam.hovered = hovered;
        if let Some((tile, way)) = self.jam.voting.take() {
            self.jam_vote(tile, way, show);
        }
        if let Some(tile) = self.jam.starring.take() {
            self.jam_star(tile, show);
        }
        if let Some((tile, vibe)) = self.jam.retagging.take() {
            self.jam_retag(tile, vibe, show);
        }
        if let Some((tile, (clip, label))) = picked {
            let now = ui.input(|input| input.modifiers.shift);
            self.jam_take(tile, clip, label, show, now);
        }
        ui.painter().rect_filled(bar, 0.0, PANEL);
        ui.painter().hline(bar.x_range(), bar.top(), Stroke::new(1.0, LINE));
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(8.0, 8.0))));
        bar_ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        bar_ui.horizontal_wrapped(|ui| {
            // what Autopilot drives from the music draws as a modulated value; moving it by hand takes over
            let auto = &self.prefs.autopilot;
            let driven = |on: bool, value: f32, low: f32| on.then_some(((low, value), value));
            let (heat_driven, colour_driven, light_driven, time_driven) = (
                driven(self.autopilot_on() && auto.heat_from_music, self.jam.heat, 0.0),
                driven(self.autopilot_on() && auto.colour_from_music, self.jam.colour, -1.0),
                driven(self.autopilot_on() && auto.light_from_music, self.jam.light, -1.0),
                self.autopilot_on() && auto.time_from_music,
            );
            bar_group(ui, "values", false, |ui| {
                let heat = Value::new("Heat", &mut self.jam.heat, 0.0..=1.0).default(0.5);
                let heat = match heat_driven {
                    Some((band, live)) => heat.modulated(band, live),
                    None => heat,
                };
                let heat = heat.show(ui, 120.0).hint(ui, "jamheat");
                self.map_spot(ui, heat.rect, Target::Jam(JamControl::Heat), show);
                // with a scheme set, Colour pulls towards it, which its text says
                let colour_hint = if self.jam.scheme.is_empty() { "jamcolour" } else { "jamcolourscheme" };
                let colour = Value::new("Colour", &mut self.jam.colour, -1.0..=1.0).default(0.0).signed();
                let colour = match colour_driven {
                    Some((band, live)) => colour.modulated(band, live),
                    None => colour,
                };
                let colour = colour.show(ui, 120.0).hint(ui, colour_hint);
                self.map_spot(ui, colour.rect, Target::Jam(JamControl::Colour), show);
                let light = Value::new("Light", &mut self.jam.light, -1.0..=1.0).default(0.0).signed();
                let light = match light_driven {
                    Some((band, live)) => light.modulated(band, live),
                    None => light,
                };
                let light = light.show(ui, 120.0).hint(ui, "jamlight");
                self.map_spot(ui, light.rect, Target::Jam(JamControl::Light), show);
            });
            // the layer's own transition, here because every pick runs through it
            bar_group(ui, "transition", false, |ui| {
                if let Some(layer) = show.layers.get_mut(self.selected)
                    && let Some(edit) = crate::transitions::compact(ui, &layer.transition, 112.0, time_driven)
                {
                    edit.apply(&mut layer.transition, &mut layer.side);
                }
            });
            bar_group(ui, "reroll", true, |ui| {
                let reroll = Button::new("Reroll").key("R").show(ui).hint(ui, "jamreroll");
                if !self.map_spot(ui, reroll.rect, Target::Jam(JamControl::Reroll), show) && reroll.clicked() {
                    self.jam_reroll(show);
                }
                let liked = (show.layers.get(self.selected).and_then(|layer| layer.live()))
                    .is_some_and(|live| crate::favourites::find(&self.favourites, live).is_some());
                let favourite = Button::new("Favourite").key("F").toggle(liked).show(ui).hint(ui, "jamfavourite");
                if !self.map_spot(ui, favourite.rect, Target::Jam(JamControl::Favourite), show) && favourite.clicked() {
                    self.jam_favourite(show);
                }
                let keep = Button::new("Keep").show(ui).hint(ui, "jamkeep");
                if !self.map_spot(ui, keep.rect, Target::Jam(JamControl::Keep), show) && keep.clicked() {
                    self.jam_keep(show);
                }
            });
        });
        // the colour scheme Colour pulls towards, on a row of its own: the row above is full at a narrow deck
        bar_ui.horizontal(|ui| {
            ui.label(caps("Scheme"));
            self.jam_scheme_row(ui, show);
            // the way back after a hand took Heat, Colour, Light or Time from Autopilot; on this row, which has room
            if self.autopilot_on() && self.autopilot_taken_over() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let from_music = Button::new("From music").show(ui).hint(ui, "jamfrommusic");
                    if !self.map_spot(ui, from_music.rect, Target::Jam(JamControl::FromMusic), show) && from_music.clicked() {
                        self.autopilot_from_music();
                    }
                });
            }
        });
        bar_ui.horizontal_wrapped(|ui| {
            bar_group(ui, "lock", false, |ui| {
                ui.label(caps("Lock"));
                for (index, kind) in Kind::ALL.into_iter().enumerate() {
                    let response = Button::new(kind.name()).toggle(self.jam.locks[index]).show(ui).hint(ui, "jamlock");
                    if !self.map_spot(ui, response.rect, Target::Jam(JamControl::Lock(index)), show) && response.clicked() {
                        self.jam_lock(index);
                    }
                }
            });
            // the energy to play now: one press sends all eight tiles there, and the others stay a press away
            bar_group(ui, "vibe", false, |ui| {
                ui.label(caps("Vibe"));
                for (index, vibe) in Vibe::ALL.into_iter().enumerate() {
                    let response = Button::new(vibe.name()).picked(self.jam.focus == Some(vibe)).show(ui).hint(ui, "jamfocus");
                    if !self.map_spot(ui, response.rect, Target::Jam(JamControl::Focus(index)), show) && response.clicked() {
                        self.jam_focus(index);
                    }
                }
            });
            bar_group(ui, "steer", false, |ui| {
                let steer = Button::new("Steer").toggle(!self.taste.profile.off).show(ui).hint(ui, "jamsteer");
                if !self.map_spot(ui, steer.rect, Target::Jam(JamControl::Steer), show) && steer.clicked() {
                    self.jam_toggle_steer();
                }
            });
            // on this row: the one above is full with the transition at a narrow deck
            bar_group(ui, "back", true, |ui| {
                let back = Button::new("Back").enabled(!self.jam.trail.is_empty()).show(ui).hint(ui, "jamback");
                if !self.map_spot(ui, back.rect, Target::Jam(JamControl::Back), show) && back.clicked() {
                    self.jam_back(show);
                }
                let forward = Button::new("Forward").enabled(!self.jam.ahead.is_empty()).show(ui).hint(ui, "jamforward");
                if !self.map_spot(ui, forward.rect, Target::Jam(JamControl::Forward), show) && forward.clicked() {
                    self.jam_forward(show);
                }
            });
        });
        let wanted = bar_ui.min_rect().height() + 16.0;
        if (wanted - bar_tall).abs() > 0.5 {
            ui.ctx().data_mut(|data| data.insert_temp(bar_height, wanted));
            ui.ctx().request_repaint();
        }
        // a click on a tile, a drop or Back landed a look after the middle tile asked for its pictures: ask
        // for the look going out now, in the batch that draws the new show, or the slot's picture shows
        // the new look at full for a batch before the dissolve can start (a one-frame flash)
        self.want_outgoing(show);
    }

    /// Ask for the look going out of the selected layer's running transition under `OUTGOING`, once.
    fn want_outgoing(&self, show: &Show) -> Option<Clip> {
        let layer = show.layers.get(self.selected)?;
        let from = layer.fade.as_ref().filter(|_| layer.playing.is_some())?.from.clone()?;
        let mut wanted = self.wanted.borrow_mut();
        wanted.clips.retain(|(number, _)| *number != OUTGOING);
        wanted.clips.push((OUTGOING, from.clone()));
        Some(from)
    }

    /// The middle tile: the look that is live on the layer.
    pub(crate) fn jam_live_tile(&mut self, ui: &mut Ui, show: &Show, rect: Rect, live: Option<&Clip>) -> Option<(Clip, String)> {
        const LABEL: f32 = 20.0;
        let response = ui.interact(rect, ui.scope_id().with("jam live"), Sense::hover());
        let painter = ui.painter();
        let picture = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - LABEL));
        let label = Rect::from_min_max(Pos2::new(rect.left(), picture.bottom()), rect.max);
        painter.rect_filled(label, 0.0, GROUND);
        let column = show.layers.get(self.selected).and_then(|layer| layer.playing);
        // a tile of a video plays by the live clip's clock, so it shows the file where the output is; with nothing
        // live, a tile bringing one in plays it from the app's start
        let clock = show.layers.get(self.selected).and_then(|layer| layer.clock);
        self.wanted.borrow_mut().video_clock = Some(clock.unwrap_or(engine::Clock { beat: 0.0, seconds: 0.0, at: None }));
        match (live, column) {
            (Some(clip), Some(column)) => {
                let progress = crate::transitions::incoming(show, self.selected, column, &self.signals());
                // the slot already holds the incoming look: while the transition runs, the look going out
                // (drawn alone under `OUTGOING`) dissolves into it, so the tile does not jump ahead of the output
                let outgoing = progress.and_then(|_| self.want_outgoing(show));
                // the live look always moves, whatever Settings › Thumbnails says of the deck
                self.wanted.borrow_mut().slots.push((self.selected, column));
                let incoming = self.shown_picture((self.selected, column));
                match outgoing {
                    Some(_) => {
                        thumbnail(ui, picture, self.shown_picture((output::CLIP_SLOT, OUTGOING)).or(incoming), Color32::WHITE);
                        let alpha = (progress.unwrap_or(1.0).clamp(0.0, 1.0) * 255.0) as u8;
                        crate::widgets::thumbnail_over(ui, picture, incoming, Color32::from_white_alpha(alpha));
                    }
                    None => thumbnail(ui, picture, incoming, Color32::WHITE),
                }
                if let Some(progress) = progress {
                    let bar = Rect::from_min_max(Pos2::new(rect.left(), label.top() - 3.0), Pos2::new(rect.right(), label.top()));
                    painter.rect_filled(bar, 0.0, GROUND);
                    painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress, 3.0)), 0.0, focus());
                }
                Icon::Play.paint(
                    painter,
                    Rect::from_center_size(Pos2::new(label.left() + 9.0, label.center().y), Vec2::new(6.0, 7.0)),
                    focus(),
                );
                let at = Pos2::new(label.left() + 18.0, label.center().y);
                painter.with_clip_rect(label.shrink(1.0)).text(at, Align2::LEFT_CENTER, summary(clip), body(11.0), FG);
            }
            _ => {
                painter.rect_filled(picture, 0.0, WELL);
                let (start, from) = self.jam_start(show);
                // say what plays: "no generator clip" over a patch read as Jam being broken (user, 2026-11-21)
                let plays = match show.layers.get(self.selected).and_then(|layer| layer.live()) {
                    Some(clip) => format!("This layer plays {}, which Jam can't vary.", what_plays(clip)),
                    None => "This layer plays nothing.".into(),
                };
                // the source alone: a favourite's whole chain ran past the tile
                let text = format!("{plays}\nThe tiles start from {from}:\n{}", start.generator);
                // wrapped clear of the LIVE tag in the corner; on a low tile its first lines show, not its middle
                let galley = painter.layout(text, body(11.0), MUTE, picture.width() - 80.0);
                let at = picture.center() - galley.size() / 2.0;
                let at = Pos2::new(at.x, at.y.max(picture.top() + 4.0));
                painter.with_clip_rect(picture).galley(at, galley, MUTE);
                // a text or 3D clip may be live: Jam just can't vary it
                let plays = show.layers.get(self.selected).is_some_and(|layer| layer.live().is_some());
                let said = if plays { "Live, but not a look Jam can vary" } else { "Nothing live" };
                let at = Pos2::new(label.left() + 6.0, label.center().y);
                painter.with_clip_rect(label.shrink(1.0)).text(at, Align2::LEFT_CENTER, said, body(11.0), MUTE);
            }
        }
        tag(painter, rect, "LIVE", FG);
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, focus()), StrokeKind::Inside);
        response.clone().hint(ui, "jamlive");
        let look = live.cloned().unwrap_or_else(|| self.jam_base(show));
        let made = self.jam_drop(ui, &response, rect, &look).filter(|(_, let_go)| *let_go).map(|(made, _)| made);
        if let Some((clip, label)) = &made {
            self.jam_dropped(8, &look, clip, label);
        }
        made
    }

    /// One of the eight tiles; the look to take when it was clicked, or when a generator or an
    /// effect was dropped on it (the tile's look with that added).
    pub(crate) fn jam_tile(&mut self, ui: &mut Ui, rect: Rect, tile: usize, variant: &Variant) -> Option<(Clip, String)> {
        const LABEL: f32 = 20.0;
        let response = ui.interact(rect, ui.scope_id().with(("jam tile", tile)), Sense::click());
        let hot = response.hovered() || response.has_focus();
        let queued = self.jam.queued.as_ref().map(|(_, tile, ..)| *tile);
        let waits = queued == Some(tile);
        // Autopilot's plan waits in the same place, but shows as NEXT and leaves the others lit: they are still a pick away
        let auto = self.jam.queued.as_ref().is_some_and(|(at, queued, clip, ..)| self.autopilot_planned(*at, *queued, clip));
        let held = self.jam.held.iter().any(|(other, _)| *other == tile);
        let picture = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - LABEL));
        if ui.is_rect_visible(rect) {
            self.wanted.borrow_mut().clips.push((tile, variant.clip.clone()));
        }
        // while one tile waits for its beat the others step back
        let tint = if queued.is_some() && !waits && !auto { Color32::from_gray(90) } else { Color32::WHITE };
        let drawn = self.shown_picture((output::CLIP_SLOT, tile));
        thumbnail(ui, picture, drawn, tint);
        // a tile not drawn yet would read as a dark look
        if drawn.is_none() {
            ui.painter().text(picture.center(), Align2::CENTER_CENTER, "drawing…", body(11.0), MUTE);
        }
        let painter = ui.painter();
        let label = Rect::from_min_max(Pos2::new(rect.left(), picture.bottom()), rect.max);
        painter.rect_filled(label, 0.0, GROUND);
        let colour = variant.kind.colour();
        painter.rect_filled(Rect::from_center_size(Pos2::new(label.left() + 9.0, label.center().y), Vec2::splat(7.0)), 0.0, colour);
        let mut text = label.shrink(1.0);
        if waits {
            let when = match self.autopilot.jam.bars_left(self.beat_now()).filter(|_| auto) {
                Some(1) => "NEXT 1 bar".to_string(),
                Some(bars) => format!("NEXT {bars} bars"),
                None if self.edits.published.0.launch == Launch::Beat => "next beat".into(),
                None => "next bar".into(),
            };
            let galley = painter.layout_no_wrap(when, mono(10.0), focus());
            text.max.x -= galley.size().x + 10.0;
            painter.galley(Pos2::new(text.right() + 4.0, label.center().y - galley.size().y / 2.0), galley, focus());
        }
        let at = Pos2::new(label.left() + 18.0, label.center().y);
        let said = variant.label_row();
        painter.with_clip_rect(text).text(at, Align2::LEFT_CENTER, said, body(11.0), if hot || waits { FG } else { DIM });
        let key = info::chip(painter, rect.min + Vec2::new(4.0, 4.0), &(tile + 1).to_string());
        let vibe = self.jam.retagged(tile).unwrap_or(variant.vibe);
        let chip = vibe_tag(painter, rect.min + Vec2::new(4.0 + key + 3.0, 4.0), vibe);
        if held {
            tag(painter, rect, "HELD", focus());
        } else {
            tag(painter, rect, &variant.kind.name().to_uppercase(), colour);
        }
        if waits && auto {
            dashed(ui, rect.shrink(1.0));
        } else if waits {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, FG), StrokeKind::Inside);
        } else if held {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
        } else if hot {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
        }
        let name = format!("{}, {}: {}", variant.vibe.name(), variant.kind.name(), variant.label);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, &name));
        // the tag says which vibe the tile feels like, over the tile so a press neither picks nor holds it
        let tag = ui.interact(chip, ui.scope_id().with(("jam vibe", tile)), Sense::click()).hint(ui, "jamretag");
        reachable(ui, &tag, || WidgetInfo::labeled(Role::Button, true, format!("Vibe of tile {}", tile + 1)));
        egui::Popup::menu(&tag).width(crate::menu::WIDTH).show(|ui| {
            ui.set_min_width(crate::menu::WIDTH);
            crate::menu::heading(ui, "Feels like");
            for other in Vibe::ALL {
                if crate::menu::choice(ui, other.name(), "", other == vibe) {
                    self.jam.retagging = Some((tile, other));
                }
            }
        });
        // the votes, in the picture's corner while the pointer is on the tile, and lit while voted. They lie over
        // the tile, so a press on one neither picks nor holds it.
        // The star beside them makes the tile's look a favourite and is lit while it is one.
        let vote = self.jam.vote(tile);
        let starred = crate::favourites::find(&self.favourites, &variant.clip).is_some();
        if vote != 0 || starred || ui.rect_contains_pointer(rect) {
            const SIDE: f32 = 18.0;
            let corner = Rect::from_min_max(
                picture.right_bottom() - Vec2::new(3.0 * SIDE + 8.0, SIDE + 4.0),
                picture.right_bottom() - Vec2::splat(4.0),
            );
            let mut votes = ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::left_to_right(egui::Align::Center)));
            votes.spacing_mut().item_spacing.x = 2.0;
            let name = format!("Favourite tile {}", tile + 1);
            if Button::icon(Icon::Star, &name).small().on(starred).show(&mut votes).hint(ui, "jamstar").clicked() {
                self.jam.starring = Some(tile);
            }
            for (way, hint) in [(1, "jamup"), (-1, "jamdown")] {
                let name = format!("{} like tile {}", if way > 0 { "More" } else { "Less" }, tile + 1);
                if Button::icon(Icon::Vote(way > 0), &name).small().on(vote == way).show(&mut votes).hint(ui, hint).clicked() {
                    self.jam.voting = Some((tile, way));
                }
            }
        }
        let response = response.hint_with(ui, || {
            let title = format!("{} ({}): {}", variant.kind.name(), variant.vibe.name(), info::literal(&variant.short));
            // a tile that changed more lists it all in place of what its kind does: the box has room for one
            let text = match variant.label.strip_prefix(variant.short.as_str()).and_then(|rest| rest.strip_prefix("; ")) {
                Some(rest) => format!("With it: {}.", info::literal(rest)),
                None => format!("{} {}", variant.vibe.about(), variant.kind.about()),
            };
            Info::new(title, text)
                // a press on the waiting tile calls the pick off (`jam_take`)
                .key(format!("{} or Click", tile + 1), if waits && !auto { "Call off" } else { "Pick" })
                .key("⇧ Click", "Pick now")
                .key("Right-click", if held { "Let go" } else { "Hold" })
        });
        if response.secondary_clicked() {
            self.jam.held.retain(|(other, _)| *other != tile);
            if !held {
                self.jam.held.push((tile, variant.clone()));
            }
            return None;
        }
        // a drop changes this tile only; it goes live when the tile is picked
        if let Some(((clip, label), true)) = self.jam_drop(ui, &response, rect, &variant.clip) {
            self.jam_dropped(tile, &variant.clip, &clip, &label);
            let made = Variant { clip, label: format!("{}; {label}", variant.label), short: label, ..variant.clone() };
            // a held tile takes the drop as the look it holds
            match self.jam.held.iter_mut().find(|(other, _)| *other == tile) {
                Some((_, holds)) => *holds = made,
                None => {
                    self.jam.added.retain(|(_, other, _)| *other != tile);
                    self.jam.added.push((self.jam.seed, tile, made));
                }
            }
            return None;
        }
        response.clicked().then(|| (variant.clip.clone(), variant.label.clone()))
    }
}
