//! The inspector: picked layers, a clip's parameters, its effect chain, and blend pickers.

use super::*;

/// Every effect, a submenu per browser folder; `add` gets the one picked.
pub(crate) fn effect_items(ui: &mut Ui, mut add: impl FnMut(&'static str)) {
    for (folder, _, names) in EFFECT_FOLDERS {
        menu::submenu(ui, folder, &format!("{folder} effects."), |ui| {
            for name in *names {
                if menu::item(ui, name, "", engine::about(name)) {
                    add(name);
                }
            }
        });
    }
}

/// A dashed violet outline: a drop target.
pub(crate) fn dashed(ui: &Ui, rect: Rect) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    ui.painter().extend(Shape::dashed_line(&corners, Stroke::new(1.0, focus()), 4.0, 3.0));
}

/// What a drop target in the deck looks like while something it takes is over it: the drop tint
/// and the dashed outline, the same on a slot, a layer header and a group row. Dashes alone also
/// mark Autopilot's plan (its next column, Jam's planned tile), so a target always gets the tint.
pub(crate) fn drop_look(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 0.0, drop_tint());
    dashed(ui, rect.shrink(0.5));
}

pub(crate) fn add_effect(effects: &mut Vec<Effect>, name: &str) {
    if let Some(effect) = Effect::new(name) {
        effects.push(effect);
    }
}

/// "Add effect ▸" with every effect.
pub(crate) fn effect_submenu(ui: &mut Ui, effects: &mut Vec<Effect>, body: &str) {
    menu::submenu(ui, "Add effect", body, |ui| effect_items(ui, |name| add_effect(effects, name)));
}

/// A parameter that can be mapped: its menu's Map to control…, and its place for Map mode. Its modulators' own
/// knobs too, while its modulation row is open.
pub(crate) fn mappable(response: &egui::Response, target: Target, spots: &mut Vec<(Rect, Target)>, mapped: &mut Option<Target>) {
    let mut offer = |response: &egui::Response, target: Target| {
        spots.push((response.rect, target));
        menu::context(response, |ui| {
            if menu::item(ui, "Map to control…", "⌘M", "The next knob, pad or key you move drives this value.") {
                *mapped = Some(target);
            }
        });
    };
    offer(response, target);
    for (modulator, dial, response) in crate::params::knobs(response) {
        target.knob(modulator, dial).into_iter().for_each(|target| offer(&response, target));
    }
}

/// The camera or Kinect `device` that something reading `feed` draws from: the default, or one found. Listed
/// only while open: `cameras` as ffmpeg found them (None: still looking), Kinects by USB, which opens none.
/// Only devices that can give `feed` are offered.
pub(crate) fn device_menu(
    ui: &mut Ui,
    feed: engine::Feed,
    device: &mut Option<String>,
    cameras: Option<Vec<String>>,
    width: f32,
) -> egui::Response {
    let kinect = !matches!(feed, engine::Feed::Camera);
    let (label, default) = if kinect { ("Kinect", "First Kinect") } else { ("Camera", "Camera in Settings") };
    let current = device.clone().unwrap_or_else(|| default.into());
    let mut chosen = None;
    let response = crate::widgets::picker(ui, label, &current, width, |ui| {
        if crate::menu::choice(ui, default, "", device.is_none()) {
            chosen = Some(None);
        }
        let found = if kinect { Some(engine::kinects()) } else { cameras };
        match found {
            None => crate::menu::disabled(ui, "Looking…", "", "ffmpeg is listing the cameras."),
            Some(names) if names.is_empty() => {
                crate::menu::disabled(ui, &format!("No {} found", label.to_lowercase()), "", "None is connected.")
            }
            Some(names) => {
                for name in names {
                    if crate::menu::choice(ui, &name, "", device.as_ref() == Some(&name)) {
                        chosen = Some(Some(name));
                    }
                }
            }
        }
    });
    if let Some(name) = chosen {
        *device = name;
    }
    response
}

/// In the warning colour, when the Kinect `device` is not plugged in and the first one stands in for it
/// (`engine::kinect_stands_in`): not what the show asks.
pub(crate) fn stand_in_note(ui: &mut Ui, device: Option<&str>) {
    if engine::kinect_stands_in(device) {
        let text = "This Kinect is not plugged in: showing the first one.";
        ui.label(egui::RichText::new(text).font(crate::style::body(11.0)).color(crate::style::ORANGE));
    }
}

/// The picture number (under `output::CLIP_SLOT`) of the depth band preview; far above every other lone picture.
const DEPTH_BAND: usize = 1 << 19;

/// The inspector's Near / Far preview for a source reading the depth (Depth dust and coral, Depth mask and lines),
/// whose own picture is black until someone stands in range: while its Near or Far is dragged, a Depth picture of
/// the whole reach with that band tinted and the rest dimmed, so the walls Far must stay short of show at soundcheck
/// too. A lone clip picture, never on the output and never in the show.
pub(crate) struct DepthBand {
    /// The Depth clip to draw this frame, set by the source whose Near or Far is dragged.
    pub asked: Option<Clip>,
    /// The picture as drawn last.
    pub shown: Option<(egui::TextureId, Rect)>,
}

impl DepthBand {
    /// Under a source's values: asks for the preview while `near_far` (its Near and Far rows) is dragged, and
    /// shows it. `values` are the source's own with their `names`, read by name so every source fits.
    fn under(
        &mut self,
        ui: &mut Ui,
        near_far: Option<egui::Response>,
        names: &[&str],
        values: &[f32],
        device: &Option<String>,
        width: f32,
    ) {
        // only while held: shown on hover it pushed everything below in and out as the pointer crossed the rows
        if !near_far.is_some_and(|rows| rows.dragged()) {
            return;
        }
        let value = |name: &str| names.iter().position(|had| *had == name).and_then(|at| values.get(at)).copied().unwrap_or(0.0);
        let mut clip = Clip::depth();
        // Fill, Mirror, the whole reach (Near 0, Far all of it), Colour off, View as runs, People, then the band
        let shown = [value("Fill"), value("Mirror"), 0.0, 1.0, 0.0, 0.0, value("People"), value("Near"), value("Far")];
        clip.params = shown.iter().map(|value| Param::new(*value)).collect();
        let tint = focus();
        clip.colours = vec![engine::Colour::from([tint.r(), tint.g(), tint.b()].map(|channel| channel as f32 / 255.0))];
        clip.device = device.clone();
        self.asked = Some(clip);
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
        crate::widgets::thumbnail(ui, rect, self.shown, Color32::WHITE);
    }
}

/// The Near and Far rows' responses together, for `DepthBand::under`, when a source has both.
fn near_far(rows: &[(&str, egui::Response)]) -> Option<egui::Response> {
    let row = |name: &str| rows.iter().find(|(had, _)| *had == name).map(|(_, response)| response.clone());
    Some(row("Near")?.union(row("Far")?))
}

/// An effect chain: each effect in a card (drag the grip to reorder, the dot turns it on and off),
/// then "+ Add effect". `target` names a parameter for mapping.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chain(
    ui: &mut Ui,
    title: &str,
    effects: &mut Vec<Effect>,
    signals: &Signals,
    width: f32,
    target: Option<&dyn Fn(usize, usize) -> Target>,
    spots: &mut Vec<(Rect, Target)>,
    mapped: &mut Option<Target>,
    band: &mut DepthBand,
) {
    let chain_id = Id::unique(("chain", title));
    ui.push_id(title, |ui| {
        crate::widgets::group_heading(ui, title, &effects.len().to_string());
        let (mut remove, mut moved) = (None, None);
        for (index, effect) in effects.iter_mut().enumerate() {
            let defaults = EFFECTS.iter().find(|def| def.name == effect.kind).map_or(&[][..], |def| def.params);
            // an FFGL plugin's name and file, what it says of itself where it is found, and why it draws nothing
            let plugin = engine::ffgl::parse(&effect.kind).map(|(name, file)| (name.to_string(), file.to_string()));
            let plugin_info = plugin.as_ref().and_then(|(_, file)| engine::ffgl::usable(file)).map(|(_, info)| info);
            let trouble = plugin.as_ref().and_then(|(_, file)| crate::plugins::trouble(file));
            let card = egui::Frame::new()
                .fill(PANEL)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (grip, grip_response) = ui.allocate_exact_size(Vec2::new(10.0, ROW), Sense::drag());
                        Icon::Grip.paint(ui.painter(), grip, if grip_response.hovered() { FG } else { FAINT });
                        grip_response.dnd_set_drag_payload(Drag::Card(chain_id, index));
                        grip_response.hint(ui, "fxdrag");
                        let shown = plugin.as_ref().map_or(effect.kind.as_str(), |(name, _)| name.as_str());
                        ui.label(egui::RichText::new(shown).font(medium(12.0)).color(if effect.enabled { FG } else { MUTE }));
                        if plugin.is_some() {
                            let (tag, colour) = trouble.as_ref().map_or(("ffgl", MUTE), |trouble| (trouble.tag, trouble.colour));
                            let response = ui.label(egui::RichText::new(tag).font(mono(TYPE_TAG)).color(colour));
                            if let Some(trouble) = &trouble {
                                response.hint_with(ui, || Info::new(shown, trouble.why.clone()));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if Button::icon(Icon::Cross, "Remove").show(ui).hint(ui, "fxremove").clicked() {
                                remove = Some(index);
                            }
                            if let (Some(trouble), Some((_, file))) = (&trouble, &plugin)
                                && trouble.stopped
                                && Button::new("Try again").quiet().show(ui).hint(ui, "fxretry").clicked()
                            {
                                engine::ffgl::try_again(file);
                            }
                            if let (Some(trouble), Some((_, file))) = (&trouble, &plugin)
                                && trouble.missing
                                && Button::new("Find plugin…").quiet().show(ui).hint(ui, "fxfind").clicked()
                            {
                                crate::plugins::find_later(file);
                            }
                            if Button::icon(Icon::Dot(effect.enabled), if effect.enabled { "Effect on" } else { "Effect off" })
                                .on(effect.enabled)
                                .show(ui)
                                .hint(ui, "fxon")
                                .clicked()
                            {
                                effect.enabled = !effect.enabled;
                            }
                        });
                    });
                    if effect.enabled {
                        let inner = ui.available_width();
                        // an effect saved with fewer parameters gets the new ones at their defaults
                        for (_, default) in defaults.iter().skip(effect.params.len()) {
                            effect.params.push(engine::Param::new(*default));
                        }
                        let def = EFFECTS.iter().find(|def| def.name == effect.kind);
                        if def.is_some_and(|def| def.reads_depth()) {
                            device_menu(ui, engine::Feed::Depth, &mut effect.device, None, inner);
                            stand_in_note(ui, effect.device.as_deref());
                        }
                        let live: Vec<f32> = effect.params.iter().map(|param| param.at(signals)).collect();
                        let mut rows = Vec::new();
                        for (p, (param_ref, (name, default))) in effect.params.iter_mut().zip(defaults).enumerate() {
                            let about = crate::params::about_value(&effect.kind, p, engine::about(&effect.kind));
                            let reading = def.map_or(Reading::Plain, |def| def.reading(p));
                            let idle = def.is_some_and(|def| def.idle(p, &live));
                            let asleep = def.and_then(|def| def.asleep(p, &live, !effect.colours.is_empty())).filter(|_| !idle);
                            let said = asleep.map(|why| format!("{about} {why}"));
                            let about = said.as_deref().unwrap_or(about);
                            let response = ui
                                .add_enabled_ui(!idle, |ui| {
                                    // as dim as an idle one, but it drags
                                    if asleep.is_some() {
                                        ui.multiply_opacity(ui.visuals().disabled_alpha());
                                    }
                                    param_read(ui, (title, index, p), name, param_ref, (*default, reading, about), signals, inner)
                                })
                                .inner;
                            if let Some(target) = target {
                                mappable(&response, target(index, p), spots, mapped);
                            }
                            rows.push((*name, response));
                        }
                        if def.is_some_and(|def| def.reads_depth()) {
                            let names: Vec<&str> = defaults.iter().map(|(name, _)| *name).collect();
                            let values: Vec<f32> = effect.params.iter().map(|param| param.at(signals)).collect();
                            band.under(ui, near_far(&rows), &names, &values, &effect.device, inner);
                        }
                        if let Some(info) = &plugin_info {
                            plugin_values(ui, (title, index), &mut effect.params, info, signals, inner, |response, p| {
                                if let Some(target) = target {
                                    mappable(response, target(index, p), spots, mapped);
                                }
                            });
                        }
                        if EFFECTS.iter().any(|def| def.name == effect.kind && def.takes_colours()) {
                            let picked = crate::params::colours_row(ui, ("effect colours", title, index), &mut effect.colours, signals);
                            if let Some((colour, channel)) = picked
                                && let Some(target) = target.and_then(|target| target(index, 0).effect_colour(colour, channel))
                            {
                                *mapped = Some(target);
                            }
                        }
                    }
                })
                .response;
            if card.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Card(id, from) if id == chain_id && from != index))
            {
                ui.painter().hline(card.rect.x_range(), card.rect.top() - 1.0, Stroke::new(2.0, focus()));
            }
            if let Some(drag) = card.dnd_release_payload::<Drag>()
                && let Drag::Card(id, from) = *drag
                && id == chain_id
            {
                moved = Some((from, index));
            }
        }
        if let Some(index) = remove {
            effects.remove(index);
        }
        if let Some((from, to)) = moved.filter(|(from, to)| from != to && *from < effects.len()) {
            let effect = effects.remove(from);
            effects.insert(to.min(effects.len()), effect);
        }
        let mut added = None;
        picker(ui, "", "+ Add effect", width, |ui| effect_items(ui, |name| added = Effect::new(name))).hint(ui, "addfx");
        if let Some(effect) = added {
            effects.push(effect);
        }
        ui.add_space(4.0);
    });
}

/// An FFGL plugin's values, shown by kind (`ParamKind::reading`), those it lacks added at the
/// plugin's defaults; `each` gets each shown one's response and place. One missing here keeps its
/// values, unshown, since nothing says what they are.
fn plugin_values(
    ui: &mut Ui,
    id: (&str, usize),
    params: &mut Vec<Param>,
    info: &engine::ffgl::PluginInfo,
    signals: &engine::Signals,
    width: f32,
    mut each: impl FnMut(&egui::Response, usize),
) {
    for param in info.params.iter().skip(params.len()) {
        params.push(Param::new(param.default));
    }
    for (p, (param_ref, param)) in params.iter_mut().zip(&info.params).enumerate() {
        let Some(reading) = param.kind.reading() else { continue };
        each(&param_read(ui, (id.0, id.1, p), &param.name, param_ref, (param.default, reading, ""), signals, width), p);
    }
}

/// The few words beside a plugin that draws nothing (missing, can't run here, stopped), with why
/// on hover, and Try again for one that stopped.
fn plugin_trouble(ui: &mut Ui, name: &str, file: &str) {
    let Some(trouble) = crate::plugins::trouble(file) else { return };
    ui.horizontal(|ui| {
        let response = ui.label(egui::RichText::new(trouble.tag).font(mono(TYPE_TAG)).color(trouble.colour));
        response.hint_with(ui, || Info::new(name, trouble.why.clone()));
        if trouble.stopped && Button::new("Try again").quiet().show(ui).hint(ui, "fxretry").clicked() {
            engine::ffgl::try_again(file);
        }
        if trouble.missing && Button::new("Find plugin…").quiet().show(ui).hint(ui, "fxfind").clicked() {
            crate::plugins::find_later(file);
        }
    });
}

/// The blend mode picker of a layer or a group: one list, wherever it shows.
pub fn blend_picker(ui: &mut Ui, label: &str, blend: &mut Blend, size: Vec2) {
    if let Some(picked) = blend_choice(ui, label, Some(*blend), size) {
        *blend = picked;
    }
}

/// The blend mode picker for `current`, or "Mixed" for None (layers picked together that differ);
/// returns the mode picked.
pub fn blend_choice(ui: &mut Ui, label: &str, current: Option<Blend>, size: Vec2) -> Option<Blend> {
    let mut picked = None;
    picker_sized(ui, label, current.map_or("Mixed", |blend| blend.name()), size, true, |ui| {
        for option in Blend::LAYER_BLENDS {
            if menu::choice(ui, option.name(), "", Some(option) == current) {
                picked = Some(option);
            }
        }
    })
    .hint_with(ui, || blend_info(current));
    picked
}

/// The blend pickers' Info View: what the mode in use does (None: the picked layers differ). The
/// list in one text does not fit the box, as with the transitions (`transitions::kind_info`).
pub fn blend_info(current: Option<Blend>) -> crate::info::Info {
    let base = crate::info::text("blend");
    let now = current.map_or("The picked layers differ.".to_string(), |blend| format!("*{}*: {}.", blend.name(), blend_about(blend)));
    crate::info::Info { body: format!("{}\n{now}", base.body), ..base }
}

/// What a layer blend does, in a few words.
pub fn blend_about(blend: Blend) -> &'static str {
    match blend.as_layer() {
        Blend::Normal => "the layer over what is below, by its opacity",
        Blend::Add => "both added, lighter where they cross",
        Blend::Screen => "a softer Add that never burns out",
        Blend::Multiply => "only what is lit in both",
        Blend::Lighten => "the lighter of the two",
        Blend::Darken => "the darker of the two",
        Blend::Overlay => "the layer sets the contrast of what is below",
        Blend::Difference => "black where the two agree",
        Blend::Subtract => "the layer taken from what is below",
        Blend::LumaKey => "dark parts of the layer are see-through",
        Blend::Mask => "what is below shows where the layer is bright",
        Blend::Displace => "what is below bends round the layer's edges, which stays unseen",
        // a transition stopped where the opacity is: 0 what is below, 1 the layer
        Blend::Zoom => "the Zoom transition, run by the opacity",
        Blend::Luma => "the Luma transition, run by the opacity",
        Blend::Dissolve => "the Dissolve transition, run by the opacity",
        Blend::Melt => "the Melt transition, run by the opacity",
        Blend::Liquid => "the Liquid transition, run by the opacity",
        // never left after `as_layer`
        Blend::Cut | Blend::Fade | Blend::Merge | Blend::Morph => "",
    }
}

impl App {
    /// The layers picked in the deck, top to bottom as numbered: the selected one and those ⇧- or
    /// ⌘-clicked with it, while the layer inspector shows.
    pub(crate) fn picked_layers(&self, show: &Show) -> Vec<usize> {
        if self.inspect != Inspect::Layer {
            return Vec::new();
        }
        let mut layers: Vec<usize> =
            std::iter::once(self.selected).chain(self.also_selected.iter().copied()).filter(|i| *i < show.layers.len()).collect();
        layers.sort_unstable();
        layers.dedup();
        layers
    }

    /// The inspector for several picked layers: their settings, each control standing for all of
    /// them. A control whose value differs between them reads "Mixed"; changing it gives every
    /// picked layer the new value. Clips and effect chains stay per layer.
    pub(crate) fn layers_inspector(&mut self, ui: &mut Ui, show: &mut Show, layers: &[usize]) {
        let signals = self.signals();
        let width = ui.available_width();
        // no "Layers" heading: the strip above already says "n layers"
        crate::widgets::note(ui, format!("A change here goes to all {} layers. Pick one layer for its clip and effects.", layers.len()));
        let first = show.layers[layers[0]].clone();
        let mixed = crate::params::Mixed::of(layers.iter().map(|i| &show.layers[*i].opacity));
        let mut opacity = first.opacity.clone();
        let response = crate::params::param_percent(ui, "opacity", "Opacity", &mut opacity, 1.0, &signals, width, mixed);
        // a double-click resets them all, though the first may be at the default already
        let reset = response.double_clicked();
        for i in layers {
            let layer = &mut show.layers[*i];
            if opacity.value != first.opacity.value || reset {
                layer.opacity.value = opacity.value;
            }
            if opacity.modulation != first.opacity.modulation {
                layer.opacity.modulation = opacity.modulation.clone();
            }
        }
        let same_blend = layers.iter().all(|i| show.layers[*i].blend == first.blend);
        if let Some(blend) = blend_choice(ui, "Blend", same_blend.then_some(first.blend), Vec2::new(width, ROW)) {
            for i in layers {
                show.layers[*i].blend = blend;
            }
        }
        let mixed = crate::transitions::Mixed::of(layers.iter().map(|i| (&show.layers[*i].transition, show.layers[*i].side)));
        if let Some(edit) = crate::transitions::layer_block(ui, &first.transition, first.side, width, mixed) {
            for i in layers {
                let layer = &mut show.layers[*i];
                edit.apply(&mut layer.transition, &mut layer.side);
            }
        }
    }

    /// The column whose clip the inspector shows on layer `selected`: the picked clip when it lies on
    /// that layer (a click on a clip's name inspects it without playing it), else the one it plays.
    pub(crate) fn inspected_column(&self, show: &Show, selected: usize) -> Option<usize> {
        let layer = show.layers.get(selected)?;
        let picked = self.clip_picked.filter(|at| at.0 == selected).map(|at| at.1);
        picked.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some)).or(layer.playing)
    }

    pub(crate) fn inspector(&mut self, ui: &mut Ui, show: &mut Show, selected: usize) {
        profiling::scope!("inspector");
        let (mut spots, mut mapped) = (Vec::new(), None);
        let jams = self.jam_clip_edited_from(show, selected);
        self.inspector_params(ui, show, selected, &mut spots, &mut mapped);
        self.jam_clip_edited(jams, show, selected);
        self.find_plugin(show);
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        if let Some(target) = mapped {
            self.map_to(target, show);
        }
    }

    /// `device_menu` for a Live clip, the 3D depth camera or a patch's Camera node, the cameras listed by ffmpeg
    /// on a thread (`look_for_cameras`, asked again at each click).
    pub(crate) fn device_picker(&mut self, ui: &mut Ui, feed: engine::Feed, device: &mut Option<String>, width: f32) {
        let cameras = engine::lock(&self.cameras).clone();
        if device_menu(ui, feed, device, cameras, width).clicked() && matches!(feed, engine::Feed::Camera) {
            self.look_for_cameras();
        }
    }

    /// A `DepthBand` for an inspector this frame, with the picture as drawn last.
    pub(crate) fn depth_band(&self) -> DepthBand {
        DepthBand { asked: None, shown: self.shown_picture((output::CLIP_SLOT, DEPTH_BAND)) }
    }

    /// Asks for the band's picture when a source's Near or Far was dragged this frame.
    pub(crate) fn ask_depth_band(&self, band: DepthBand) {
        if let Some(clip) = band.asked {
            self.wanted.borrow_mut().clips.push((DEPTH_BAND, clip));
        }
    }

    pub(crate) fn inspector_params(
        &mut self,
        ui: &mut Ui,
        show: &mut Show,
        selected: usize,
        spots: &mut Vec<(Rect, Target)>,
        mapped: &mut Option<Target>,
    ) {
        let signals = self.signals();
        let width = ui.available_width();
        let mut band = self.depth_band();
        let shown = self.inspected_column(show, selected);
        let paused = self.own_paused(show, selected);
        let layer = &mut show.layers[selected];
        let top = ui.cursor().top();
        if let Some((column, clip)) =
            shown.and_then(|column| Some((column, layer.clips.get_mut(column)?.as_mut()?))).filter(|(_, clip)| clip.text.is_some())
        {
            section_named(ui, "Text clip", &clip.title());
            let colour = crate::text_clip::text_block(ui, clip, &signals, width, &self.path, &mut |response, param| {
                mappable(response, Target::ClipParam { layer: selected, column, param }, spots, mapped)
            });
            if let Some(channel) = colour {
                *mapped = Some(Target::Colour { layer: Some(selected), column: Some(column), effect: None, colour: None, channel });
            }
        }
        if let Some((column, clip, feed)) = shown.and_then(|column| {
            let clip = layer.clips.get_mut(column)?.as_mut()?;
            let feed = clip.feed?;
            Some((column, clip, feed))
        }) {
            section_named(ui, feed.name(), &clip.title());
            self.device_picker(ui, feed, &mut clip.device, width);
            for (index, (name, default)) in feed.params().iter().enumerate() {
                // a clip saved with fewer parameters gets them at their defaults
                if clip.params.len() <= index {
                    clip.params.push(engine::Param::new(*default));
                }
                let read = (*default, feed.reading(index), feed.about().unwrap_or(""));
                let response = crate::params::param_read(ui, (feed.name(), index), name, &mut clip.params[index], read, &signals, width);
                mappable(&response, Target::ClipParam { layer: selected, column, param: index }, spots, mapped);
            }
            let device = clip.device.as_deref();
            match (feed.error(device), feed) {
                (Some(error), _) => crate::widgets::note(ui, &error),
                (None, engine::Feed::Camera) if device.is_none() => crate::widgets::note(ui, "The camera chosen in Settings › Inputs."),
                (None, engine::Feed::Camera) => {}
                (None, engine::Feed::Depth | engine::Feed::Infrared) => crate::widgets::note(
                    ui,
                    "An Azure Kinect on USB 3. Wide reaches 0.25 to 2.9 m, Narrow 0.5 to 3.9 m. Each Kinect sends one \
                     View at a time: while any layer plays a Narrow clip of it, its clips all show Narrow.",
                ),
            }
            if !matches!(feed, engine::Feed::Camera) {
                stand_in_note(ui, device);
            }
            if matches!(feed, engine::Feed::Camera) && Button::new("Camera settings").quiet().show(ui).clicked() {
                (self.settings_open, self.settings_category) = (true, crate::settings::Category::Inputs);
            }
            // the rule above, when it bites this clip (a Wide one shown Narrow; the other way round lasts only while the
            // stream switches): say so in the warning colour, as other things that are not what the show asks
            let values: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
            if engine::depth_view_elsewhere(feed, &values, clip.device.as_deref()) == Some("Narrow") {
                let text = "Showing Narrow: another layer plays a Narrow clip of this Kinect, which sends one View at a time.";
                ui.label(egui::RichText::new(text).font(crate::style::body(11.0)).color(crate::style::ORANGE));
            }
        }
        if let Some((column, clip)) = shown
            .and_then(|column| Some((column, layer.clips.get_mut(column)?.as_mut()?)))
            .filter(|(_, clip)| clip.video.as_deref().is_some_and(engine::is_still))
        {
            section_named(ui, "Image", &clip.title());
            crate::text_clip::logo_rows(ui, clip, width);
            let folder = clip.video.as_deref().is_some_and(engine::is_folder);
            for (index, (name, default)) in engine::IMAGE_PARAMS.iter().enumerate() {
                // a clip saved with fewer parameters gets them at their defaults
                if clip.params.len() <= index {
                    clip.params.push(Param::new(*default));
                }
                // Every steps a folder's pictures; a single picture has nothing to step
                if index == 4 && !folder {
                    continue;
                }
                let reading = engine::image_reading(index);
                let response = param_read(
                    ui,
                    ("image", index),
                    name,
                    &mut clip.params[index],
                    (*default, reading, engine::IMAGE_ABOUT),
                    &signals,
                    width,
                );
                mappable(&response, Target::ClipParam { layer: selected, column, param: index }, spots, mapped);
            }
            let mut swap = None;
            ui.horizontal(|ui| {
                if Button::new("Picture…").quiet().show(ui).hint(ui, "imagefile").clicked() {
                    swap = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file();
                }
                if Button::new("Folder…").quiet().show(ui).hint(ui, "imagefolder").clicked() {
                    swap = rfd::FileDialog::new().pick_folder();
                }
            });
            if let Some(path) = swap {
                // the clip keeps its parameters, effects and name; only what it shows changes
                let fresh = Clip::video(&path);
                (clip.video, clip.generator) = (fresh.video, fresh.generator);
            }
            crate::widgets::note(
                ui,
                if folder {
                    "Its pictures by name, the next every Every; pictures put in the folder join as they arrive."
                } else {
                    "Drawn over black: blend it with Add or Screen to lay it over the layers under it."
                },
            );
        }
        // the playing video is the running player's (with a playhead); a picked one that doesn't play is its column's
        let not_playing = shown.filter(|column| layer.playing != Some(*column));
        let video = match not_playing {
            Some(column) => layer.clips.get(column).and_then(Option::as_ref),
            None => layer.live(),
        };
        if let Some(title) =
            video.filter(|clip| clip.video.as_deref().is_some_and(|path| !engine::is_still(path))).map(|clip| clip.title().to_string())
        {
            section_named(ui, "Video", &title);
            self.video_block(ui, layer, not_playing, &signals, width, spots);
        }
        if let Some((column, clip)) = shown.and_then(|column| Some((column, layer.clips.get_mut(column)?.as_mut()?))) {
            let title = clip.title().to_string();
            if let Some(patch) = &mut clip.patch {
                section_named(ui, "Patch", &title);
                let readings = patch.exposed_readings();
                let exposed = patch.exposed();
                if exposed.is_empty() {
                    crate::widgets::note(ui, "Nothing shown in Perform yet. The fader icon by a value in Patch shows it here.");
                }
                for (index, ((name, param_ref), (default, reading))) in exposed.into_iter().zip(readings).enumerate() {
                    let response = param_read(ui, ("exposed", index), &name, param_ref, (default, reading, ""), &signals, width);
                    mappable(&response, Target::PatchParam { layer: selected, column, index }, spots, mapped);
                }
                // a Shader clip opens on its one node, where its code is
                let shader = clip.lone_shader();
                if Button::new(if shader.is_some() { "Edit shader" } else { "Edit patch" }).quiet().show(ui).clicked() {
                    self.edit_patch((selected, column), shader);
                }
            }
            if let Some(effect) = &mut clip.shape {
                section_named(ui, "Shape effect", &title);
                let groups = engine::lock(&self.setup)
                    .screens
                    .iter()
                    .flat_map(|screen| &screen.slices)
                    .filter_map(|slice| slice.group.clone())
                    .collect::<std::collections::BTreeSet<_>>();
                crate::shape_fx::shape_block(ui, effect, &groups, &signals, width);
            }
            if clip.fx {
                section_named(ui, "Effect clip", &title);
                let applies = if layer.group.is_some() { "the layers under it in its group" } else { "everything drawn under it" };
                crate::widgets::note(ui, format!("Applies to {applies}; the layer’s opacity mixes it in."));
            }
            if let Some(id) = clip.object {
                section_named(ui, "3D", &title);
                // the values shown in Perform, the object's own first: they are the source's, so every clip of it moves
                match show.objects.iter().position(|object| object.id == id) {
                    Some(at) => {
                        let object = &mut show.objects[at];
                        for index in object.shown.clone() {
                            let Some((name, default, value)) = object.own_value(index) else { continue };
                            let meta = (default, engine::placement_reading(index), "");
                            let response = param_read(ui, ("3d", id, index), name, value, meta, &signals, width);
                            mappable(&response, Target::ObjectValue { object: at, child: None, param: index }, spots, mapped);
                        }
                        for (row, child) in object.children.iter_mut().enumerate() {
                            let Some(def) = engine::preset(&child.kind) else { continue };
                            let count = child.params.len();
                            for index in child.shown.clone().into_iter().filter(|index| *index < count) {
                                let name = format!("{}: {}", child.kind, def.params.get(index).map_or("value", |(name, _)| name));
                                let about = crate::params::about_preset_value(def, index);
                                let meta = (def.params.get(index).map_or(0.0, |(_, default)| *default), def.reading(index), about);
                                let response =
                                    param_read(ui, ("3d", child.id, index), &name, &mut child.params[index], meta, &signals, width);
                                mappable(&response, Target::ObjectValue { object: at, child: Some(row), param: index }, spots, mapped);
                            }
                        }
                        if object.shown.is_empty() && object.children.iter().all(|child| child.shown.is_empty()) {
                            crate::widgets::note(ui, "Nothing shown in Perform yet. The fader icon by a value in 3D shows it here.");
                        }
                    }
                    None => crate::widgets::note(ui, "Its 3D source is gone."),
                }
                if Button::new("Edit in 3D").quiet().show(ui).clicked() {
                    (self.three.picked, self.workspace) = (Some(id), Workspace::ThreeD);
                }
            }
            if let Some(def) = GENERATORS
                .iter()
                .find(|def| def.name == clip.generator && !clip.fx && clip.patch.is_none() && clip.video.is_none() && clip.object.is_none())
            {
                section_named(ui, "Clip", &title);
                if def.reads_depth() {
                    self.device_picker(ui, engine::Feed::Depth, &mut clip.device, width);
                    stand_in_note(ui, clip.device.as_deref());
                }
                // a clip saved before generators had parameters gets them the first time it is inspected
                for (index, (_, default)) in def.params.iter().enumerate().skip(clip.params.len()) {
                    clip.params.insert(index, Param::new(*default));
                }
                // live values, so a modulated mode switch dims and frees its sliders as it plays
                let live: Vec<f32> = clip.params.iter().map(|param| param.at(&signals)).collect();
                let mut rows = Vec::new();
                for (index, (param_ref, (name, default))) in clip.params.iter_mut().zip(def.params).enumerate() {
                    let response = ui
                        .add_enabled_ui(!def.idle(index, &live), |ui| {
                            param_read(
                                ui,
                                ("generator", index),
                                name,
                                param_ref,
                                (*default, def.reading(index), crate::params::about_value(def.name, index, def.about)),
                                &signals,
                                width,
                            )
                        })
                        .inner;
                    mappable(&response, Target::ClipParam { layer: selected, column, param: index }, spots, mapped);
                    rows.push((*name, response));
                }
                if def.reads_depth() {
                    let names: Vec<&str> = def.params.iter().map(|(name, _)| *name).collect();
                    let values: Vec<f32> = clip.params.iter().map(|param| param.at(&signals)).collect();
                    band.under(ui, near_far(&rows), &names, &values, &clip.device, width);
                }
                if def.takes_colours()
                    && let Some((colour, channel)) = crate::params::colours_row(ui, "clip colours", &mut clip.colours, &signals)
                {
                    *mapped =
                        Some(Target::Colour { layer: Some(selected), column: Some(column), effect: None, colour: Some(colour), channel });
                }
                if def.hears() {
                    crate::widgets::note(ui, "Follows the audio input by itself: with no sound coming in it stays still or dark.");
                }
            }
            // an FFGL source: its values by kind, and why it draws nothing when it doesn't
            if let Some((name, file)) = engine::ffgl::parse(&clip.generator)
                .filter(|_| !clip.fx && clip.patch.is_none() && clip.video.is_none() && clip.object.is_none())
                .map(|(name, file)| (name.to_string(), file.to_string()))
            {
                section_named(ui, "Clip", &title);
                plugin_trouble(ui, &name, &file);
                if let Some((_, info)) = engine::ffgl::usable(&file) {
                    plugin_values(ui, ("ffgl source", 0), &mut clip.params, &info, &signals, width, |response, param| {
                        mappable(response, Target::ClipParam { layer: selected, column, param }, spots, mapped);
                    });
                }
            }
            crate::transitions::clip_row(ui, &mut clip.transition, layer.transition, width);
            crate::autopilot::own_rows(ui, &mut clip.autopilot, "Layer's", width, paused);
            chain(
                ui,
                "Clip effects",
                &mut clip.effects,
                &signals,
                width,
                Some(&|effect, param| Target::ClipEffect { layer: selected, column, effect, param }),
                spots,
                mapped,
                &mut band,
            );
        }
        // a line between what belongs to the clip and what to the layer, while a clip shows any; with
        // no clip above, the strip ("LAYER name") already heads the layer's own controls
        if ui.cursor().top() > top {
            ui.add_space(4.0);
            let (line, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
            ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, LINE));
            ui.add_space(2.0);
            section(ui, "Layer");
        } else {
            ui.add_space(6.0);
        }
        let response = param_percent(ui, "opacity", "Opacity", &mut layer.opacity, 1.0, &signals, width, Default::default());
        mappable(&response, Target::LayerOpacity(selected), spots, mapped);
        let mixed = crate::transitions::Mixed::default();
        if let Some(edit) = crate::transitions::layer_block(ui, &layer.transition, layer.side, width, mixed) {
            edit.apply(&mut layer.transition, &mut layer.side);
        }
        crate::autopilot::own_rows(ui, &mut layer.autopilot, "Off", width, paused);
        chain(
            ui,
            "Layer effects",
            &mut layer.effects,
            &signals,
            width,
            Some(&|effect, param| Target::LayerEffect { layer: selected, effect, param }),
            spots,
            mapped,
            &mut band,
        );
        self.ask_depth_band(band);
    }
}
