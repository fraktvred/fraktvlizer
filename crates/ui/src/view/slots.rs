//! One clip slot: drawing it, dropping onto it, dicing a clip, and its right-click menu.

use super::*;

/// The height of the band a clip's name lies on, over the foot of its picture.
const NAME_BAND: f32 = 16.0;
/// How much of the GROUND band covers the picture under the name (UI refresh Decision 7; a guess).
const NAME_BAND_ALPHA: f32 = 0.78;
/// How much GROUND covers a clip while it is dragged out of its slot (a guess).
const DRAGGED_DIM: f32 = 0.55;

/// The refusal when a clip command finds no clip picked.
pub(crate) const PICK_FIRST: &str = "Pick a clip first: click its name in the deck";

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
        Drag::Favourite(_) | Drag::Look(_) if filled => said("Replace"),
        Drag::Shape(_) if filled => None,
        Drag::Source(_)
        | Drag::PluginSource(_)
        | Drag::Media(_)
        | Drag::Object(_)
        | Drag::Effect(_)
        | Drag::Favourite(_)
        | Drag::Look(_)
        | Drag::Shape(_) => said("Drop here"),
        Drag::Card(..) | Drag::Layer(_) | Drag::Child(_) | Drag::Preset(_) | Drag::Folder(_) => None,
    }
}

/// What dropping the picked clips `picked`, carried by the one in `from`, on `at` does: each moves as
/// far as `from` to `at` (`clips::drop_many`). Tried on a copy of the show, so "stops playing" is
/// exact; None where one would land off the deck or nothing moves.
pub(crate) fn group_landing(show: &Show, picked: &[Slot], from: Slot, at: Slot, alt: bool, shift: bool) -> Option<Landing> {
    if from == at {
        return None;
    }
    let by = (at.0 as isize - from.0 as isize, at.1 as isize - from.1 as isize);
    let mut after = show.clone();
    clips::drop_many(&mut after, picked, by, alt, shift)?;
    let stops = show.layers.iter().zip(&after.layers).any(|(before, after)| before.playing.is_some() && after.playing.is_none());
    let word = match (shift, alt) {
        (true, _) => "Add effects",
        (false, true) => "Copy all",
        (false, false) => "Move all",
    };
    Some(Landing { word, stops })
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
        let landing = response.dnd_hover_payload::<Drag>().and_then(|drag| match (&*drag, self.carried(&drag)) {
            (Drag::Clip(from), Some(picked)) => group_landing(show, &picked, *from, at, alt, shift),
            _ => landing(show, at, &drag, alt, shift),
        });
        let file_over =
            ui.input(|input| !input.raw.hovered_files.is_empty() && input.pointer.hover_pos().is_some_and(|pos| rect.contains(pos)));
        let dragged = egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_some_and(|drag| *drag == Drag::Clip(at));
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            self.drop_on(show, at, &drag, alt, shift);
        }
        if response.clicked() && !(self.map_mode && filled) {
            let modifiers = ui.input(|input| input.modifiers);
            // the name band picks, the picture plays; a click from the keyboard (no pointer) plays
            let on_name = response.interact_pointer_pos().is_some_and(|pos| pos.y >= rect.bottom() - NAME_BAND);
            match (filled, alt) {
                (true, false) if on_name || modifiers.command => self.pick_click(show, at, modifiers),
                // Preview is one monitor: it shows what was asked for last
                (true, true) => (self.cue, self.solo_node) = (Some(at), None),
                (true, false) => {
                    self.fire(Fire::Clip(at), show, modifiers.shift);
                    self.pick_clip(at);
                    self.selected = layer;
                }
                // a click beside the clips lets go of them, as in a list (user, 2026-12-18)
                (false, _) => {
                    self.clip_picked = None;
                    self.also_picked.clear();
                }
            }
        }
        if response.double_clicked() {
            match clips::clip(show, at) {
                Some(clip) => self.renaming = Some((Rename::Clip(at), clip.title().to_string())),
                // the first click of the two found it empty
                None => {
                    if !self.map_mode
                        && let Some(clip) = clips::source(self.armed)
                    {
                        clips::put(show, at, clip);
                        self.pick_clip(at);
                        self.selected = layer;
                    }
                }
            }
        }
        let soloing = show.layers.iter().any(|l| l.solo);
        let lane = &show.layers[layer];
        let painter = ui.painter();
        // the column Autopilot fires next
        let planned = self.autopilot_column() == Some(column) && !self.classic_leaves(show, layer);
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
            let response = response.hint_with(ui, || info::text("empty").key("Double-click", format!("Place {}", source_name(armed))));
            menu::context(&response, |ui| {
                if menu::item(ui, "Generate visual", "", "Makes a random look here: a source with effects and motion, by Jam's taste.") {
                    self.generate_clips(show, &[at]);
                    self.pick_clip(at);
                    self.selected = layer;
                }
                if !self.clipboard.is_empty() && menu::item(ui, "Paste", "⌘V", "Puts the copied clips here.") {
                    self.clip_command(crate::keys::Command::Paste, show, vec![at]);
                }
            });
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
        } else if let Some(path) = clip.video.as_ref().filter(|path| !(engine::is_still(path) && clip.effects.iter().any(|e| e.enabled))) {
            // the render thread draws no picture for a video (and the slot's cell may still hold the clip before it);
            // an image shows its file, until it wears effects: a dark logo is black on black without its ground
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
        } else if let Some((_, file)) = engine::ffgl::parse(&clip.generator) {
            Some(if engine::ffgl::is_scene(file.as_ref()) { "THREE.JS" } else { "FFGL" })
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
        // picked (the clips ⌫, ⌘C, ⌘D and Dice act on; the inspector shows the first one picked)
        // is the picked look of every tab: RAISED with the focus() edge along its foot, beside the
        // playing ring rather than under it
        let picked = self.clip_picked == Some(at) || self.also_picked.contains(&at);
        // the name lights by itself, since a click on it picks where one on the picture plays (user,
        // 2026-12-28); ⌥ previews from anywhere on the clip
        let on_name = !alt && response.hover_pos().is_some_and(|pos| label.contains(pos));
        if picked {
            crate::widgets::picked_tab(painter, label);
        } else if on_name {
            painter.rect_filled(label, 0.0, RAISED);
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
            let colour = if live || picked || on_name { FG } else { DIM };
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
        } else if hot && !on_name {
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
            // a picked clip carries the others picked with it, each moved as far (`group_landing` says it)
            Drag::Clip(from) if let Some(picked) = self.carried(drag) => {
                let by = (at.0 as isize - from.0 as isize, at.1 as isize - from.1 as isize);
                match clips::drop_many(show, &picked, by, alt, shift) {
                    // the lead stays the lead where it landed
                    Some(landed) => self.pick_all(landed),
                    None => self.refuse("The picked clips don't fit there: one would land off the deck"),
                }
            }
            Drag::Clip(from) if shift => {
                clips::add_effects(show, *from, at, alt);
                self.pick_clip(at);
            }
            Drag::Clip(from) => {
                clips::drop_clip(show, *from, at, alt);
                self.pick_clip(at);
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
                Some(clip) => {
                    add_effect(&mut clip.effects, name);
                    // an effect added by hand to the clip Jam autopilot plays counts as the inspector's edits do
                    let jams = self.autopilot.on[1] && self.jam_layer(show) == at.0 && show.layers[at.0].playing == Some(at.1);
                    if jams && !self.autopilot.jam.hold {
                        self.autopilot_hand(true, show);
                    }
                }
                None => {
                    if let Some(clip) = Clip::effect(name) {
                        clips::put(show, at, clip);
                    }
                }
            },
            Drag::Shape(kind) => match clips::clip(show, at) {
                None => clips::put(show, at, Clip::shape_effect(*kind)),
                Some(_) => self.refuse("A shape effect goes on an empty slot"),
            },
            // the whole look, with values, modulation, effects and colours, under the name it was given
            Drag::Favourite(index) => {
                if let Some(favourite) = self.favourites.get(*index) {
                    clips::put(show, at, Clip { name: favourite.name.clone(), ..favourite.clip.clone() });
                    self.pick_clip(at);
                }
            }
            Drag::Look(clip) => {
                clips::put(show, at, (**clip).clone());
                self.pick_clip(at);
            }
            Drag::Object(id) => {
                if let Some(object) = show.object(*id) {
                    clips::replace_source(show, at, Clip::of_object(object));
                    self.pick_clip(at);
                }
            }
            Drag::Card(..) | Drag::Layer(_) | Drag::Child(_) | Drag::Preset(_) | Drag::Folder(_) => {}
        }
    }

    /// Whether Dice and Mutate do anything to the clip in `at`: a generator or a patch clip.
    pub(crate) fn dice_able(&mut self, show: &Show, at: Slot) -> bool {
        clips::clip(show, at).is_some_and(|clip| clips::dice(&mut clip.clone(), &[], &mut crate::graph::Rng(1), false).is_some())
    }

    /// Dice (or Mutate) the clips in `slots`, keeping the parameters a mapping drives; clips Dice
    /// can't take are passed over.
    pub fn dice_clips(&mut self, show: &mut Show, slots: &[Slot], mutate: bool) {
        let (mut values, mut diced, mut found) = (0, 0, false);
        for at in slots {
            let kept: Vec<usize> = self
                .mappings
                .iter()
                .filter_map(|mapping| match mapping.target {
                    Target::ClipParam { layer, column, param } if (layer, column) == *at => Some(param),
                    _ => None,
                })
                .collect();
            let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) else { continue };
            found = true;
            if let Some(changed) = clips::dice(clip, &kept, &mut self.rng, mutate) {
                (values, diced) = (values + changed, diced + 1);
            }
        }
        let verb = if mutate { "Mutate moved" } else { "Dice changed" };
        match diced {
            0 if !found => self.refuse(PICK_FIRST),
            0 => self.refuse("Dice works on generator and patch clips"),
            1 => self.say(Ok(format!("{verb} {values} values. ⌘Z undoes."))),
            _ => self.say(Ok(format!("{verb} {values} values in {diced} clips. ⌘Z undoes."))),
        }
    }

    /// Puts a generated look (`jam::generated`) into each of `slots` that is empty; filled ones stay.
    pub(crate) fn generate_clips(&mut self, show: &mut Show, slots: &[Slot]) {
        let empty: Vec<Slot> = slots.iter().copied().filter(|at| clips::clip(show, *at).is_none()).collect();
        let (homes, room) = (self.taste.profile.homes(), self.jam_room(show));
        for at in &empty {
            clips::put(show, *at, crate::jam::generated(&self.jam, &homes, &room, &mut self.rng));
        }
        match empty.len() {
            0 => self.refuse("No empty slot there to fill"),
            1 => self.say(Ok("Generated a visual. ⌘Z undoes.".into())),
            n => self.say(Ok(format!("Generated {n} visuals. ⌘Z undoes."))),
        }
    }

    /// Picks `at` alone: the clip ⌫, ⌘C and Dice act on and the inspector shows.
    pub(crate) fn pick_clip(&mut self, at: Slot) {
        self.clip_picked = Some(at);
        self.also_picked.clear();
    }

    /// Every picked clip, the one picked first (the inspector's) leading.
    pub(crate) fn picked_clips(&self) -> Vec<Slot> {
        self.clip_picked.into_iter().chain(self.also_picked.iter().copied()).collect()
    }

    /// The picked clips a drag carries: all of them when it carries one of several picked, else None.
    fn carried(&self, drag: &Drag) -> Option<Vec<Slot>> {
        let picked = self.picked_clips();
        matches!(drag, Drag::Clip(from) if picked.len() > 1 && picked.contains(from)).then_some(picked)
    }

    /// What a clip's menu acts on: every picked clip when it is one of them, else it alone.
    fn acting_on(&self, at: Slot) -> Vec<Slot> {
        let picked = self.picked_clips();
        if picked.contains(&at) { picked } else { vec![at] }
    }

    /// A click on a clip's name picks it without playing it (Resolume's way); ⇧ picks every clip
    /// from the first picked to it, ⌘ (Ctrl elsewhere) adds or takes out this one, as on the layers.
    fn pick_click(&mut self, show: &Show, at: Slot, modifiers: egui::Modifiers) {
        match self.clip_picked {
            Some(lead) if modifiers.shift => {
                // clips of layers folded away in a group are out of sight, so they stay out
                let shown = |layer: usize| show.layers[layer].group.and_then(|g| show.groups.get(g)).is_none_or(|group| !group.folded);
                let columns = lead.1.min(at.1)..=lead.1.max(at.1);
                self.also_picked = (lead.0.min(at.0)..=lead.0.max(at.0))
                    .filter(|layer| shown(*layer))
                    .flat_map(|layer| columns.clone().map(move |column| (layer, column)))
                    .filter(|slot| *slot != lead && clips::clip(show, *slot).is_some())
                    .collect();
            }
            Some(lead) if modifiers.command => {
                if at == lead {
                    // the next one picked leads, and the inspector shows it
                    self.clip_picked = (!self.also_picked.is_empty()).then(|| self.also_picked.remove(0));
                    self.selected = self.clip_picked.map_or(self.selected, |at| at.0);
                } else if let Some(index) = self.also_picked.iter().position(|slot| *slot == at) {
                    self.also_picked.remove(index);
                } else {
                    self.also_picked.push(at);
                }
            }
            _ => {
                self.pick_clip(at);
                self.selected = at.0;
                // the inspector shows one layer's clip, not the several layers' common values
                self.also_selected.clear();
                // the pane under the deck follows a name clicked; a clip played (picked too) leaves it alone
                if self.patch_is_under() && self.patch_at != at {
                    self.open_patch(at);
                }
            }
        }
        self.inspect = Inspect::Layer;
    }

    /// ⌘X ⌘C ⌘V ⌘D on `slots`: the picked clips, or those a clip's menu acts on. Paste puts the
    /// copied clips down from the first slot, in the shape they were copied in.
    pub(crate) fn clip_command(&mut self, command: crate::keys::Command, show: &mut Show, slots: Vec<Slot>) {
        use crate::keys::Command;
        let Some(&first) = slots.first() else { return self.refuse(PICK_FIRST) };
        match command {
            Command::Cut => {
                self.clipboard = clips::copy_of(show, &slots);
                self.clear_clips(show, &slots);
            }
            Command::Copy => self.clipboard = clips::copy_of(show, &slots),
            Command::Paste if self.clipboard.is_empty() => self.refuse("Nothing copied yet: ⌘C a clip first"),
            Command::Paste => {
                let filled = clips::paste(show, first, &self.clipboard);
                if filled.len() < self.clipboard.len() {
                    self.refuse(format!("{} copied clips fell off the deck and were left out", self.clipboard.len() - filled.len()));
                }
                self.pick_all(filled);
            }
            _ => {
                let copies: Vec<Slot> = slots.iter().filter_map(|at| clips::duplicate(show, *at)).collect();
                if copies.len() < slots.len() {
                    self.refuse("No empty slot on this layer to duplicate into");
                }
                self.pick_all(copies);
            }
        }
    }

    /// Empties `slots`, which are picked no more.
    pub(crate) fn clear_clips(&mut self, show: &mut Show, slots: &[Slot]) {
        for at in slots {
            clips::clear(show, *at);
        }
        self.cue = self.cue.filter(|cue| !slots.contains(cue));
        self.pick_all(self.picked_clips().into_iter().filter(|at| !slots.contains(at)).collect());
    }

    /// Empties every slot of `layers` in the deck shown; the layers stay.
    pub(crate) fn clear_layers(&mut self, show: &mut Show, layers: &[usize]) {
        let slots: Vec<Slot> =
            layers.iter().flat_map(|&layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column))).collect();
        self.clear_clips(show, &slots);
    }

    /// Picks `slots`, the first leading; none picked when it is empty.
    fn pick_all(&mut self, slots: Vec<Slot>) {
        let mut slots = slots.into_iter();
        self.clip_picked = slots.next();
        self.also_picked = slots.collect();
    }

    pub(crate) fn clip_menu(&mut self, response: &egui::Response, show: &mut Show, at: Slot) {
        menu::context(response, |ui| {
            if menu::item(ui, "Play", "Click", "Plays this clip on its layer.") {
                self.fire(Fire::Clip(at), show, false);
            }
            if menu::item(ui, "Preview", "⌥ Click", "Shows it in *Preview*; the audience does not see it.") {
                (self.cue, self.solo_node) = (Some(at), None);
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
            // on a picked clip, the menu's edits act on every picked clip
            use crate::keys::Command;
            if menu::item(ui, "Cut", "⌘X", "Removes the clip (all picked ones) and keeps it for *Paste*.") {
                self.clip_command(Command::Cut, show, self.acting_on(at));
            }
            if menu::item(ui, "Copy", "⌘C", "Keeps a copy of the clip (all picked ones) with its effects and parameters.") {
                self.clip_command(Command::Copy, show, self.acting_on(at));
            }
            if self.clipboard.is_empty() {
                menu::disabled(ui, "Paste", "⌘V", "Nothing copied yet; *Copy* or *Cut* a clip first.");
            } else if menu::item(ui, "Paste", "⌘V", "Puts the copied clips here, replacing what is there.") {
                self.clip_command(Command::Paste, show, vec![at]);
            }
            if menu::item(ui, "Duplicate", "⌘D", "Copies the clip (all picked ones) into the next empty slot on its layer.") {
                self.clip_command(Command::Duplicate, show, self.acting_on(at));
            }
            menu::separator(ui);
            menu::submenu(
                ui,
                "Replace source",
                "Swaps the source; the effects and name stay. Text & logos bring their own effects.",
                |ui| {
                    let query = menu::filter(ui, &mut self.menu_find);
                    let item = |ui: &mut Ui, index: usize| {
                        let name = source_name(index);
                        let about = crate::text_looks::about(name).unwrap_or_else(|| engine::about(name));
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
                },
            );
            if let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) {
                effect_submenu(ui, &mut clip.effects, "Adds an effect to the end of this clip’s chain.");
            }
            let layer_transition = show.layers[at.0].transition;
            if let Some(clip) = show.layers.get_mut(at.0).and_then(|layer| layer.clips.get_mut(at.1)?.as_mut()) {
                crate::transitions::clip_submenu(ui, &mut clip.transition, layer_transition);
            }
            if self.dice_able(show, at) {
                // the labels say the difference: a menu's help shows only with the Info View open
                if menu::item(
                    ui,
                    "Dice: all new values",
                    "⌘R",
                    "Sets every parameter at random; mapped and modulated ones stay. [⌘Z] undoes.",
                ) {
                    self.dice_clips(show, &self.acting_on(at), false);
                }
                if menu::item(
                    ui,
                    "Mutate: nudge values",
                    "⇧⌘R",
                    "Moves each parameter a little; mapped and modulated ones stay. [⌘Z] undoes.",
                ) {
                    self.dice_clips(show, &self.acting_on(at), true);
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
            if menu::danger(ui, "Clear slot", "⌫", "Removes the clip (all picked ones); [⌘Z] brings it back.") {
                self.clear_clips(show, &self.acting_on(at));
            }
        });
    }
}
