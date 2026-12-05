//! One clip slot: drawing it, dropping onto it, dicing a clip, and its right-click menu.

use super::*;

/// The height of the band a clip's name lies on, over the foot of its picture.
const NAME_BAND: f32 = 16.0;
/// How much of the GROUND band covers the picture under the name (UI refresh Decision 7; a guess).
const NAME_BAND_ALPHA: f32 = 0.78;
/// How much GROUND covers a clip while it is dragged out of its slot (a guess).
const DRAGGED_DIM: f32 = 0.55;

/// What a drop does to a slot, said on it while the drag is over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Landing {
    /// "Drop here" for a new clip on an empty slot, else what happens: "Move", "Swap", "Add effects"…
    pub word: &'static str,
    /// The drop stops a clip that plays: the one there, or the one dragged off its layer.
    pub stops: bool,
}

/// What dropping `drag` on `at` does, or None where `drop_on` refuses it or does nothing. It follows
/// `drop_on` and `clips::drop_clip` case by case, and a test runs each case through both.
pub(crate) fn landing(show: &Show, at: Slot, drag: &Drag, alt: bool, shift: bool) -> Option<Landing> {
    let filled = clips::clip(show, at).is_some();
    let live = |(layer, column): Slot| show.layers.get(layer).is_some_and(|layer| layer.playing == Some(column));
    let said = |word| Some(Landing { word, stops: false });
    match drag {
        Drag::Clip(from) if *from == at => None,
        Drag::Clip(from) => {
            let fx = clips::clip(show, *from).is_some_and(|clip| clip.fx);
            // the dragged clip leaves its slot (and its layer stops) unless ⌥ copies it
            let leaves = !alt && live(*from) && from.0 != at.0;
            Some(if filled && (shift || fx) {
                // the dragged clip's layer stops, but an effect clip's effects play on in a clip
                // that plays: nothing leaves the output then (user, 2026-12-05: "stops" was false)
                Landing { word: "Add effects", stops: !alt && live(*from) && !(fx && live(at)) }
            } else if filled && !alt {
                Landing { word: "Swap", stops: from.0 != at.0 && (live(*from) || live(at)) }
            } else if filled {
                Landing { word: "Replace", stops: live(at) }
            } else {
                Landing { word: if alt { "Copy" } else { "Move" }, stops: leaves }
            })
        }
        Drag::Source(_) | Drag::PluginSource(_) | Drag::Media(_) | Drag::Object(_) if filled => said("Replace source"),
        Drag::Effect(_) if filled => said("Add effect"),
        Drag::Favourite(_) if filled => said("Replace"),
        Drag::Shape(_) if filled => None,
        Drag::Source(_)
        | Drag::PluginSource(_)
        | Drag::Media(_)
        | Drag::Object(_)
        | Drag::Effect(_)
        | Drag::Favourite(_)
        | Drag::Shape(_) => said("Drop here"),
        Drag::Card(..) | Drag::Layer(_) | Drag::Child(_) | Drag::Preset(_) => None,
    }
}

/// A landing's words in the middle of `area`, wrapped where a narrow slot needs it; one that
/// stops a playing clip says so in ORANGE.
fn drop_words(ui: &Ui, area: Rect, landing: Landing) {
    let (text, colour) =
        if landing.stops { (format!("{}\nstops playing", landing.word), ORANGE) } else { (landing.word.to_string(), focus()) };
    let mut job = egui::text::LayoutJob::simple(text, body(TYPE_CAPS), colour, area.width() - 8.0);
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(Pos2::new(area.center().x, area.center().y - galley.size().y / 2.0), galley, colour);
}

/// The swatch the browser gives what a clip is made from: its source's or first effect's folder colour,
/// the shape or media colour, so a listed clip (the Agent's proposals) reads like the browser.
pub(crate) fn clip_swatch(clip: &Clip) -> Color32 {
    if clip.fx {
        let first = clip.effects.first().map_or("", |effect| effect.kind.as_str());
        EFFECT_FOLDERS.iter().find(|(_, _, names)| names.contains(&first)).map_or(FX, |(_, colour, _)| colour.gamma_multiply(0.8))
    } else if clip.shape.is_some() {
        focus()
    } else if clip.video.is_some() {
        FAINT
    } else {
        SOURCE_FOLDERS
            .iter()
            .find(|(_, _, names)| names.contains(&clip.generator.as_str()))
            .map_or(GEN, |(_, colour, _)| colour.gamma_multiply(0.8))
    }
}

impl App {
    pub(crate) fn slot(&mut self, ui: &mut Ui, show: &mut Show, at: Slot, rect: Rect) {
        let (layer, column) = at;
        let response = ui.interact(rect, ui.scope_id().with(("slot", layer, column)), Sense::click_and_drag());
        let hot = response.hovered();
        let (alt, shift) = ui.input(|input| (input.modifiers.alt, input.modifiers.shift));
        let filled = clips::clip(show, at).is_some();
        if filled {
            response.dnd_set_drag_payload(Drag::Clip(at));
        }
        let landing = response.dnd_hover_payload::<Drag>().and_then(|drag| landing(show, at, &drag, alt, shift));
        let file_over =
            ui.input(|input| !input.raw.hovered_files.is_empty() && input.pointer.hover_pos().is_some_and(|pos| rect.contains(pos)));
        let dragged = egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_some_and(|drag| *drag == Drag::Clip(at));
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            self.drop_on(show, at, &drag, alt, shift);
        }
        if response.clicked() && !(self.map_mode && filled) {
            let now = ui.input(|input| input.modifiers.shift);
            match (filled, alt) {
                (true, true) => self.cue = Some(at),
                (true, false) => {
                    self.fire(Fire::Clip(at), show, now);
                    (self.clip_picked, self.selected) = (Some(at), layer);
                }
                (false, _) => {
                    if let Some(clip) = clips::source(self.armed) {
                        clips::put(show, at, clip);
                        (self.clip_picked, self.selected) = (Some(at), layer);
                    }
                }
            }
        }
        if response.double_clicked()
            && let Some(clip) = clips::clip(show, at)
        {
            self.renaming = Some((Rename::Clip(at), clip.title().to_string()));
        }
        let soloing = show.layers.iter().any(|l| l.solo);
        let lane = &show.layers[layer];
        let painter = ui.painter();
        // the column Autopilot fires next
        let planned = self.autopilot_column() == Some(column);
        let Some(clip) = &lane.clips[column] else {
            painter.rect_filled(rect, 0.0, if planned { focus_band() } else { SLOT });
            if landing.is_some() || file_over {
                drop_look(ui, rect);
                drop_words(ui, rect, landing.unwrap_or(Landing { word: "Drop here", stops: false }));
            } else if hot {
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
            }
            let name = lane.name.clone();
            reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("{name}, column {}: empty", column + 1)));
            let armed = self.armed;
            let response = response.hint_with(ui, || info::text("empty").key("Click", format!("Place {}", source_name(armed))));
            if self.clipboard.is_some() {
                menu::context(&response, |ui| {
                    if menu::item(ui, "Paste", "⌘V", "Puts the copied clip here.")
                        && let Some(clip) = self.clipboard.clone()
                    {
                        clips::put(show, at, clip);
                    }
                });
            }
            return;
        };
        let live = lane.playing == Some(column);
        let missing = crate::media::clip_paths(clip).any(|path| !self.file_exists(path));
        // an FFGL source that draws nothing: not found here, can't run here, or stopped
        let plugin_trouble = engine::ffgl::parse(&clip.generator).and_then(|(_, file)| crate::plugins::trouble(file));
        painter.rect_filled(rect, 0.0, PANEL);
        // the picture fills the cell; the name lies on a band over its foot (the Details board)
        let picture = rect;
        let label = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - NAME_BAND), rect.max);
        if missing {
            painter.rect_filled(picture, 0.0, WELL);
            painter.text(picture.center(), Align2::CENTER_CENTER, "missing", body(11.0), RED);
        } else if let Some(trouble) = &plugin_trouble {
            painter.rect_filled(picture, 0.0, WELL);
            painter.text(picture.center(), Align2::CENTER_CENTER, trouble.tag, body(11.0), trouble.colour);
        } else if let Some(effect) = &clip.shape {
            // a shape effect has no picture: what it does and where stands in for one. Its words are
            // DIM, not the FX colour, which sits too near the playing ring's focus() in the blue accents
            // (user, 2026-12-05: FX stays on node edges, swatches and add menus)
            painter.rect_filled(picture, 0.0, WELL);
            let text = format!("{} on {}", effect.kind.name(), effect.group.as_deref().unwrap_or("all slices"));
            painter.with_clip_rect(picture.shrink(2.0)).text(
                picture.center(),
                Align2::CENTER_CENTER,
                text,
                body(11.0),
                if lane.shown(soloing) { DIM } else { MUTE },
            );
        } else if clip.fx {
            // an effect clip has no picture of its own: its effects stand in for one
            painter.rect_filled(picture, 0.0, WELL);
            // the chain as running text under the FX tag, over as many lines as fit, ending in "…"
            let colour = if lane.shown(soloing) { DIM } else { MUTE };
            let area = Rect::from_min_max(picture.min + Vec2::new(4.0, 20.0), Pos2::new(picture.right() - 4.0, label.top() - 2.0));
            let names: Vec<&str> = clip.effects.iter().map(|effect| crate::plugins::shown(&effect.kind)).collect();
            let mut job = egui::text::LayoutJob::simple(names.join(" → "), body(11.0), colour, area.width());
            job.wrap.max_rows = ((area.height() / 13.0).floor() as usize).max(1);
            painter.galley(area.min, painter.layout_job(job), colour);
        } else if let Some(path) = &clip.video {
            // the render thread draws no picture for a video (and the slot's cell may still hold the clip before it)
            thumbnail(ui, picture, self.still(ui.ctx(), path), if lane.shown(soloing) { Color32::WHITE } else { Color32::from_gray(100) });
        } else {
            thumbnail(
                ui,
                picture,
                self.picture(ui, at, picture),
                if lane.shown(soloing) { Color32::WHITE } else { Color32::from_gray(100) },
            );
        }
        let tag = if clip.text.is_some() {
            Some("TEXT")
        } else if clip.feed.is_some() {
            Some("LIVE")
        } else if clip.shape.is_some() {
            Some("SHAPE")
        } else if clip.fx {
            Some("FX")
        } else if clip.video.as_deref().is_some_and(engine::is_still) {
            Some("IMAGE")
        } else if clip.video.is_some() {
            Some("VIDEO")
        } else if clip.lone_shader().is_some() {
            Some("SHADER")
        } else if clip.patch.is_some() {
            Some("PATCH")
        } else if engine::ffgl::parse(&clip.generator).is_some() {
            Some("FFGL")
        } else {
            None
        };
        if let Some(tag) = tag {
            let galley = painter.layout_no_wrap(tag.to_string(), mono(TYPE_TAG), DIM);
            let chip = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), galley.size() + Vec2::new(6.0, 0.0));
            painter.rect_filled(chip, 0.0, GROUND);
            painter.galley(chip.min + Vec2::new(3.0, 0.0), galley, DIM);
        }
        if self.cue == Some(at) {
            // the Preview panel's word; a narrow slot keeps its kind tag clear with the short one
            let word = if rect.width() >= 96.0 { "PREVIEW" } else { "PRE" };
            let galley = painter.layout_no_wrap(word.into(), mono(TYPE_TAG), FG);
            let chip =
                Rect::from_min_size(Pos2::new(rect.right() - galley.size().x - 9.0, rect.top() + 3.0), galley.size() + Vec2::new(6.0, 0.0));
            painter.rect_filled(chip, 0.0, GROUND);
            painter.galley(chip.min + Vec2::new(3.0, 0.0), galley, FG);
        }
        if let Some(progress) = crate::transitions::incoming(show, layer, column, &self.signals()) {
            crate::transitions::progress_bar(ui, rect, progress);
        }
        // picked (the clip ⌫, ⌘C, ⌘D and Dice act on; the inspector shows the layer's playing clip)
        // is the picked look of every tab: RAISED with the focus() edge along its foot, beside the
        // playing ring rather than under it
        let picked = self.clip_picked == Some(at);
        if picked {
            crate::widgets::picked_tab(painter, label);
        } else {
            painter.rect_filled(label, 0.0, GROUND.gamma_multiply(NAME_BAND_ALPHA));
        }
        let mut x = label.left() + 5.0;
        if live {
            Icon::Play.paint(painter, Rect::from_center_size(Pos2::new(x + 3.0, label.center().y), Vec2::new(6.0, 7.0)), focus());
            x += 10.0;
        }
        let renaming = self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Clip(at));
        if !renaming {
            // elided, not clipped: two names cut flat at the edge looked the same (the hover says it whole)
            let colour = if live || picked { FG } else { DIM };
            let mut job = egui::text::LayoutJob::simple(clip.title().into_owned(), body(11.0), colour, label.right() - x - 2.0);
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.overflow_character = Some('…');
            let galley = painter.layout_job(job);
            painter.galley(Pos2::new(x, label.center().y - galley.size().y / 2.0), galley, colour);
        }
        let queued = self.queued.iter().any(|(_, fire)| *fire == Fire::Clip(at));
        let ring = if missing {
            RED
        } else if let Some(trouble) = &plugin_trouble {
            trouble.colour
        } else if live {
            focus()
        } else if self.cue == Some(at) {
            FG.gamma_multiply(0.6)
        } else if hot {
            // hover alone: queued has its bar and picked its edge, so neither reads as the pointer
            LINE_STRONG
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, ring), StrokeKind::Inside);
        if queued {
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), label.top() - 3.0), Pos2::new(rect.right(), label.top())),
                0.0,
                focus().gamma_multiply(0.5),
            );
        }
        if landing.is_some() || file_over {
            // the empty slot's drop look over the picture; the name band stays, so it says what is replaced
            let over = Rect::from_min_max(rect.min, Pos2::new(rect.right(), label.top()));
            painter.rect_filled(over, 0.0, drop_tint());
            dashed(ui, rect.shrink(0.5));
            if let Some(landing) = landing {
                drop_words(ui, over, landing);
            }
        } else if planned {
            dashed(ui, rect.shrink(0.5));
        }
        if dragged {
            // the clip being carried: its place dims, as a dragged layer header's does
            painter.rect_filled(rect, 0.0, GROUND.gamma_multiply(DRAGGED_DIM));
        }
        let (name, video, lane_name) = (clip.title().to_string(), clip.video.is_some(), lane.name.clone());
        if renaming {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(label));
            self.rename_field(&mut child, label.width());
        }
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, live, format!("{lane_name}, column {}: {name}", column + 1)));
        if self.map_spot(ui, rect, Target::Clip { layer, column }, show) {
            return;
        }
        let response = if missing {
            let response = response.hint_with(ui, || Info { title: format!("{name} (missing file)"), ..info::text("missing") }.error());
            if response.clicked() {
                self.media_manager = true;
            }
            response
        } else if let Some(trouble) = plugin_trouble {
            response.hint_with(ui, || Info::new(&name, trouble.why.clone()).error())
        } else {
            let fx = clips::clip(show, at).is_some_and(|clip| clip.fx);
            let still = clips::clip(show, at).and_then(|clip| clip.video.as_deref()).is_some_and(engine::is_still);
            let text = clips::clip(show, at).is_some_and(|clip| clip.text.is_some());
            response.hint_with(ui, || match (fx, video) {
                (true, _) => Info { title: format!("{name} (effect clip)"), ..info::text("fxclip") },
                (false, false) if text => Info { title: format!("{name} (text clip)"), ..info::text("text") },
                (false, true) if still => Info { title: format!("{name} (image clip)"), ..info::text("image") },
                (false, true) => Info { title: format!("{name} (video clip)"), ..info::text("video") },
                (false, false) => Info { title: format!("{name} (clip)"), ..info::text("clip") },
            })
        };
        self.clip_menu(&response, show, at);
    }

    /// What a drop on a slot does.
    pub(crate) fn drop_on(&mut self, show: &mut Show, at: Slot, drag: &Drag, alt: bool, shift: bool) {
        match drag {
            Drag::Clip(from) if shift => {
                clips::add_effects(show, *from, at, alt);
                self.clip_picked = Some(at);
            }
            Drag::Clip(from) => {
                clips::drop_clip(show, *from, at, alt);
                self.clip_picked = Some(at);
            }
            Drag::Source(index) => {
                if let Some(clip) = clips::source(*index) {
                    clips::replace_source(show, at, clip);
                }
            }
            Drag::PluginSource(kind) => clips::replace_source(show, at, Clip::new(kind)),
            // a 3D file plays as a 3D source: the show's one of it, else a new one
            Drag::Media(path) if engine::is_model(path) => {
                self.import_model(std::path::Path::new(path), show, Some(at));
            }
            Drag::Media(path) => clips::replace_source(show, at, Clip::video(std::path::Path::new(path))),
            Drag::Effect(name) => match show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) {
                Some(clip) => add_effect(&mut clip.effects, name),
                None => {
                    if let Some(clip) = Clip::effect(name) {
                        clips::put(show, at, clip);
                    }
                }
            },
            Drag::Shape(kind) => match clips::clip(show, at) {
                None => clips::put(show, at, Clip::shape_effect(*kind)),
                Some(_) => self.say(Err("A shape effect goes on an empty slot".into())),
            },
            // the whole look, with values, modulation, effects and colours, under the name it was given
            Drag::Favourite(index) => {
                if let Some(favourite) = self.favourites.get(*index) {
                    clips::put(show, at, Clip { name: favourite.name.clone(), ..favourite.clip.clone() });
                    self.clip_picked = Some(at);
                }
            }
            Drag::Object(id) => {
                if let Some(object) = show.object(*id) {
                    clips::replace_source(show, at, Clip::of_object(object));
                    self.clip_picked = Some(at);
                }
            }
            Drag::Card(..) | Drag::Layer(_) | Drag::Child(_) | Drag::Preset(_) => {}
        }
    }

    /// Whether Dice and Mutate do anything to the clip in `at`: a generator or a patch clip.
    pub(crate) fn dice_able(&mut self, show: &Show, at: Slot) -> bool {
        clips::clip(show, at).is_some_and(|clip| clips::dice(&mut clip.clone(), &[], &mut crate::graph::Rng(1), false).is_some())
    }

    /// Dice (or Mutate) the clip in `at`, keeping the parameters a mapping drives.
    pub fn dice_clip(&mut self, show: &mut Show, at: Slot, mutate: bool) {
        let kept: Vec<usize> = self
            .mappings
            .iter()
            .filter_map(|mapping| match mapping.target {
                Target::ClipParam { layer, column, param } if (layer, column) == at => Some(param),
                _ => None,
            })
            .collect();
        let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) else {
            return self.say(Err("Pick a clip first: click it in the deck".into()));
        };
        match clips::dice(clip, &kept, &mut self.rng, mutate) {
            Some(changed) if mutate => self.say(Ok(format!("Mutate moved {changed} values. ⌘Z undoes."))),
            Some(changed) => self.say(Ok(format!("Dice changed {changed} values. ⌘Z undoes."))),
            None => self.say(Err("Dice works on generator and patch clips".into())),
        }
    }

    pub(crate) fn clip_menu(&mut self, response: &egui::Response, show: &mut Show, at: Slot) {
        menu::context(response, |ui| {
            if menu::item(ui, "Play", "Click", "Plays this clip on its layer.") {
                self.fire(Fire::Clip(at), show, false);
            }
            if menu::item(ui, "Preview", "⌥ Click", "Shows it in *Preview*; the audience does not see it.") {
                self.cue = Some(at);
            }
            if let Some(clip) = clips::clip(show, at).cloned() {
                let (label, body) = match crate::favourites::find(&self.favourites, &clip) {
                    Some(_) => ("Unfavourite", "Takes the clip out of your favourites."),
                    None => ("Favourite", "Keeps the clip as it is, with its effects and values, among your favourites: looks you like."),
                };
                if menu::item(ui, label, "", body) {
                    let name = show.name.clone();
                    self.favourite(&clip, "Classic", &name, None);
                }
            }
            menu::separator(ui);
            if menu::item(ui, "Cut", "⌘X", "Removes the clip and keeps it for *Paste*.") {
                self.clipboard = clips::clear(show, at);
            }
            if menu::item(ui, "Copy", "⌘C", "Keeps a copy of the clip with its effects and parameters.") {
                self.clipboard = clips::clip(show, at).cloned();
            }
            if self.clipboard.is_some() {
                if menu::item(ui, "Paste", "⌘V", "Puts the copied clip here, replacing this one.")
                    && let Some(clip) = self.clipboard.clone()
                {
                    clips::put(show, at, clip);
                }
            } else {
                menu::disabled(ui, "Paste", "⌘V", "Nothing copied yet; *Copy* or *Cut* a clip first.");
            }
            if menu::item(ui, "Duplicate", "⌘D", "Copies the clip into the next empty slot on this layer.")
                && clips::duplicate(show, at).is_none()
            {
                self.say(Err("No empty slot on this layer to duplicate into".into()));
            }
            menu::separator(ui);
            menu::submenu(ui, "Replace source", "Swaps the source; the effects and name stay.", |ui| {
                let query = menu::filter(ui, &mut self.menu_find);
                let item = |ui: &mut Ui, index: usize| {
                    let about = engine::about(source_name(index));
                    let body = if about.is_empty() { "Plays this source through the clip’s effects." } else { about };
                    menu::item(ui, source_name(index), "", body).then_some(index)
                };
                // folders as submenus; a filter lists the matches flat, still in folder order
                let mut picked = None;
                for (folder, _, names) in SOURCE_FOLDERS {
                    if query.is_empty() {
                        menu::submenu(ui, folder, &format!("{folder} sources."), |ui| {
                            for index in source_indices(names) {
                                picked = picked.or(item(ui, index));
                            }
                        });
                    } else {
                        for index in source_indices(names).filter(|i| crate::widgets::fuzzy(&query, source_name(*i), folder)) {
                            picked = picked.or(item(ui, index));
                        }
                    }
                }
                if let Some(clip) = picked.and_then(clips::source) {
                    clips::replace_source(show, at, clip);
                }
            });
            if let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) {
                effect_submenu(ui, &mut clip.effects, "Adds an effect to the end of this clip’s chain.");
            }
            let layer_transition = show.layers[at.0].transition;
            if let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) {
                crate::transitions::clip_submenu(ui, &mut clip.transition, layer_transition);
            }
            if self.dice_able(show, at) {
                if menu::item(ui, "Dice", "⌘R", "Sets the parameters at random; mapped and modulated ones stay. [⌘Z] undoes.") {
                    self.dice_clip(show, at, false);
                }
                if menu::item(ui, "Mutate", "⇧⌘R", "Moves each parameter a little; mapped and modulated ones stay. [⌘Z] undoes.") {
                    self.dice_clip(show, at, true);
                }
            }
            if clips::clip(show, at).is_some_and(|clip| crate::graph::convert(clip).is_some())
                && menu::item(
                    ui,
                    "Convert to patch",
                    "",
                    "Turns the clip into a patch with the same look, its source and effects as nodes. Its mappings move along.",
                )
            {
                self.convert_clip(show, at, false);
            }
            if clips::clip(show, at).is_some_and(|clip| crate::graph::fork(clip).is_some())
                && menu::item(
                    ui,
                    "Open as patch",
                    "",
                    "Turns the clip into a patch whose source is a copy of its shader code, to change by hand. Its mappings \
                     move along. The copy no longer gets the app's later fixes to that source.",
                )
            {
                self.convert_clip(show, at, true);
            }
            self.map_item(ui, Target::Clip { layer: at.0, column: at.1 }, show);
            self.ask_about_item(ui, || {
                let title = clips::clip(show, at).map_or("".into(), |clip| clip.title());
                format!("the clip “{title}” on layer {} ({}), column {}", at.0 + 1, show.layers[at.0].name, at.1 + 1)
            });
            menu::separator(ui);
            if menu::item(ui, "Rename", "↵", "Gives the clip its own name.") {
                self.renaming = clips::clip(show, at).map(|clip| (Rename::Clip(at), clip.title().to_string()));
            }
            if menu::danger(ui, "Clear slot", "⌫", "Removes the clip; [⌘Z] brings it back.") {
                clips::clear(show, at);
            }
        });
    }
}
