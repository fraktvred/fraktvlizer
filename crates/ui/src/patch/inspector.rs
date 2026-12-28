//! The node inspector: a node's parameters, the shader editor with its snippets and error marks, and snapshots.

use super::*;

/// The shader snippets: name, kind (a line at the cursor, or a function above `fn node`), code.
pub(crate) const SNIPPETS: [(&str, &str, &str); 11] = [
    ("uv, centred", "line", "let p = (uv - 0.5) * vec2f(u.aspect, 1.0);"),
    ("time, beat, bar", "line", "let t = u.time;\n    let beat = fract(u.beat);\n    let bar = fract(u.beat / 4.0);"),
    (
        "noise(uv)",
        "fn",
        "fn noise(p: vec2f) -> f32 {\n    let i = floor(p);\n    let \
            f = fract(p);\n    let h = f * f * (3.0 - 2.0 * f);\n    let \
            a = fract(sin(dot(i, vec2f(127.1, 311.7))) * \
            43758.5453);\n    let b = fract(sin(dot(i + vec2f(1.0, 0.0), \
            vec2f(127.1, 311.7))) * 43758.5453);\n    let c = \
            fract(sin(dot(i + vec2f(0.0, 1.0), vec2f(127.1, 311.7))) * \
            43758.5453);\n    let d = fract(sin(dot(i + vec2f(1.0, 1.0), \
            vec2f(127.1, 311.7))) * 43758.5453);\n    return mix(mix(a, \
            b, h.x), mix(c, d, h.x), h.y);\n}",
    ),
    ("hash(p)", "fn", "fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }"),
    (
        "rotate(uv, angle)",
        "fn",
        "fn rotate(p: vec2f, angle: f32) -> vec2f {\n    let c = \
            cos(angle);\n    let s = sin(angle);\n    return vec2f(c * \
            p.x - s * p.y, s * p.x + c * p.y);\n}",
    ),
    ("palette(t)", "fn", "fn palette(t: f32) -> vec3f { return 0.5 + 0.5 * cos(6.28318 * (t + vec3f(0.0, 0.33, 0.67))); }"),
    ("audio: bass, mid, high", "line", "let bass = u.audio.x;\n    let mid = u.audio.y;\n    let high = u.audio.z;"),
    ("input, shifted", "line", "let shifted = in_a(uv + vec2f(0.01, 0.0));"),
    ("polar(p)", "fn", "fn polar(p: vec2f) -> vec2f { return vec2f(atan2(p.y, p.x) / 6.28318 + 0.5, length(p)); }"),
    ("circle(p, r)", "fn", "fn circle(p: vec2f, r: f32) -> f32 { return length(p) - r; }"),
    (
        "box(p, size)",
        "fn",
        "fn box(p: vec2f, size: vec2f) -> f32 {\n    let d = abs(p) - size;\n    \
            return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0);\n}",
    ),
];

/// `code` with a snippet put in: a line at char `cursor`, or a function above `fn node`.
pub fn with_snippet(code: &str, cursor: usize, (_, kind, snippet): (&str, &str, &str)) -> String {
    // a function the code already has would be defined twice, which does not compile
    let declares = snippet.split_once('(').map(|(head, _)| format!("{head}("));
    if kind == "fn" && declares.is_some_and(|declares| code.contains(&declares)) {
        return code.into();
    }
    if kind == "fn" {
        let at = code.find("fn node").unwrap_or(code.len());
        return format!("{}{snippet}\n{}", &code[..at], &code[at..]);
    }
    let at = code.char_indices().nth(cursor).map_or(code.len(), |(byte, _)| byte);
    format!("{}{snippet}{}", &code[..at], &code[at..])
}

/// The numbers (from 1) of the lines of `new` that `old` does not have, for marking an Agent proposal.
pub fn changed_lines(old: &str, new: &str) -> Vec<usize> {
    let before: Vec<&str> = old.lines().map(str::trim).collect();
    new.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !before.contains(&line.trim()))
        .map(|(index, _)| index + 1)
        .collect()
}

/// A wavy underline from `left` to `right` at `y`.
pub(crate) fn wavy(painter: &egui::Painter, left: f32, right: f32, y: f32, colour: Color32) {
    let points: Vec<Pos2> =
        (0..=((right - left) / 2.0) as usize).map(|i| Pos2::new(left + i as f32 * 2.0, y + if i % 2 == 0 { 0.0 } else { 2.0 })).collect();
    if points.len() > 1 {
        painter.add(Shape::line(points, Stroke::new(1.0, colour)));
    }
}

/// The node id the "Shown in Perform" list gives the snapshot blend, which belongs to no node.
pub(crate) const BLEND_PORT: u32 = u32::MAX;

/// A port of the patch by node id and index, the snapshot blend under `BLEND_PORT`.
pub(crate) fn port_mut(patch: &mut Patch, node: u32, index: usize) -> Option<&mut engine::Port> {
    if node == BLEND_PORT {
        return patch.snapshots.as_mut().map(|s| &mut s.blend);
    }
    patch.nodes.iter_mut().find(|n| n.id == node)?.ports.get_mut(index)
}

/// A snapshot's picture, 64 × 40; a click on a stored one goes to it.
pub(crate) fn snapshot_tile(ui: &mut Ui, b: bool, picture: Option<egui::TextureId>, stored: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(64.0, 40.0), if stored { Sense::click() } else { Sense::hover() });
    let name = if b { "B" } else { "A" };
    match picture.filter(|_| stored) {
        Some(picture) => {
            ui.painter().image(picture, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(rect, 0.0, if stored { RAISED } else { WELL });
        }
    }
    let border = if response.hovered() && stored { LINE_STRONG } else { LINE };
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, border), StrokeKind::Inside);
    let chip = Rect::from_min_size(rect.min + Vec2::splat(3.0), Vec2::new(12.0, 13.0));
    ui.painter().rect_filled(chip, 0.0, GROUND);
    ui.painter().text(chip.center(), Align2::CENTER_CENTER, name, mono(10.0), if stored { FG } else { MUTE });
    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, stored, format!("Snapshot {name}")));
    response.hint(ui, if b { "snapB" } else { "snapA" }).clicked()
}

/// A media node's file: by name, then for a Texture node Picture… and Folder… as an Image clip's inspector has
/// them, for a Video node Video…; past the media a patch draws (`MOST_MEDIA`), in orange why it shows black.
fn media_block(ui: &mut Ui, node: &mut engine::Node, past_room: bool) {
    let video = node.kind == engine::VIDEO_NODE;
    let name = node.path.as_deref().map(|path| std::path::Path::new(path).file_name().map_or(path.into(), |name| name.to_string_lossy()));
    let none = if video { "No video yet: Video…" } else { "No picture yet: Picture… or Folder…" };
    ui.label(egui::RichText::new(name.map_or(none.to_string(), |name| name.into_owned())).font(body(11.5)).color(FG));
    let mut picked = None;
    ui.horizontal(|ui| {
        if video {
            if Button::new("Video…").quiet().show(ui).hint(ui, "patch-video").clicked() {
                picked = rfd::FileDialog::new().add_filter("Video", &crate::clips::VIDEO_EXTENSIONS).pick_file();
            }
            return;
        }
        if Button::new("Picture…").quiet().show(ui).hint(ui, "patch-picture").clicked() {
            picked = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file();
        }
        if Button::new("Folder…").quiet().show(ui).hint(ui, "patch-folder").clicked() {
            picked = rfd::FileDialog::new().pick_folder();
        }
    });
    if let Some(path) = picked {
        node.path = Some(path.to_string_lossy().into_owned());
    }
    if past_room {
        past_room_line(ui);
    }
    ui.add_space(4.0);
}

/// Why a media node past `MOST_MEDIA` shows black.
fn past_room_line(ui: &mut Ui) {
    let why = format!("Shows black: a patch draws {} pictures and texts at most.", engine::MOST_MEDIA);
    ui.label(egui::RichText::new(why).font(body(11.0)).color(ORANGE));
}

/// A 3D object node's source: a picker of the show's 3D sources by name (`objects`: id and name), None among them;
/// past the media a patch draws, in orange why it shows black.
fn object_block(ui: &mut Ui, node: &mut engine::Node, objects: &[(u32, String)], past_room: bool) {
    let current = objects.iter().find(|(id, _)| Some(*id) == node.object).map_or("None", |(_, name)| name.as_str());
    crate::widgets::picker(ui, "", current, ui.available_width(), |ui| {
        if menu::choice(ui, "None", "", node.object.is_none()) {
            node.object = None;
        }
        for (id, name) in objects {
            if menu::choice(ui, name, "", node.object == Some(*id)) {
                node.object = Some(*id);
            }
        }
    })
    .hint(ui, "patch-object");
    if objects.is_empty() {
        crate::widgets::note(ui, "This show has no 3D source yet: add one in the 3D tab.");
    }
    if past_room {
        past_room_line(ui);
    }
    ui.add_space(4.0);
}

impl App {
    /// The code of the picked shader node: line numbers, the failing line marked, Snippets, Ask Agent.
    pub(crate) fn shader_editor(&mut self, ui: &mut Ui, show: &mut Show, id: u32) {
        let at = self.patch_at;
        let Some(node) = patch_at(show, at).and_then(|patch| patch.nodes.iter().find(|node| node.id == id)).cloned() else { return };
        let error = self.shader_error(&node);
        let header = strip_named(ui, "Code", node.title(), "");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(header.shrink2(Vec2::new(10.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 8.0;
        let ask = Button::new("Ask Agent").toggle(self.shader_ask.open).height(18.0).show(&mut bar).hint(ui, "patch-ask");
        if ask.clicked() {
            self.toggle_shader_ask();
        }
        let mut snippet = None;
        picker_sized(&mut bar, "", "Snippets", Vec2::new(96.0, 18.0), true, |ui| {
            for (index, (name, kind, _)) in SNIPPETS.iter().enumerate() {
                if menu::item(ui, name, kind, "A line goes in at the cursor, a function above node().") {
                    snippet = Some(index);
                }
            }
        })
        .hint(ui, "patch-snippets");
        // beside the nodes in Perform the strip is too narrow for where they come from
        let from = if header.width() < 560.0 { "" } else { " from uniform lines" };
        if header.width() >= canvas::CODE_LEAST {
            bar.label(egui::RichText::new(format!("{} parameters{from}", node.ports.len())).font(body(11.0)).color(MUTE));
        }

        self.shader_ask_bar(ui, show, &node);
        let proposal = self.proposal.clone().filter(|p| p.at == at && p.node == id);
        let edit_id = Id::unique(("shader code", at, id));
        let mut code = proposal.as_ref().map_or(node.code.clone(), |p| p.new.clone());
        let changed = proposal.as_ref().map(|p| changed_lines(&p.old, &p.new)).unwrap_or_default();
        let height = ui.available_height() - if error.is_some() { 26.0 } else { 0.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height.max(60.0)), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, WELL);
        let gutter = Rect::from_min_size(rect.min, Vec2::new(34.0, rect.height()));
        let mut editor_ui =
            ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(gutter.right() + 10.0, rect.top() + 6.0), rect.max)));
        let output = egui::ScrollArea::both()
            .id_salt("shader scroll")
            .show(&mut editor_ui, |ui| {
                let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                    let job = egui::text::LayoutJob::single_section(
                        text.as_str().to_string(),
                        egui::TextFormat { font_id: mono(11.5), color: DIM, line_height: Some(18.0), ..Default::default() },
                    );
                    ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
                };
                egui::TextEdit::multiline(&mut code)
                    .id(edit_id)
                    .frame(egui::Frame::NONE)
                    .code_editor()
                    .layouter(&mut layouter)
                    .desired_width(f32::INFINITY)
                    .desired_rows(8)
                    .show(ui)
            })
            .inner;
        egui::Response::clone(&output.response).hint(ui, "patch-code");
        let painter = ui.painter_at(rect);
        for (index, row) in output.galley.rows.iter().enumerate() {
            let y = output.galley_pos.y + row.rect().center().y;
            let line = index + 1;
            let bad = error.as_ref().and_then(|(line, _)| *line) == Some(line);
            if changed.contains(&line) {
                painter.rect_filled(Rect::from_x_y_ranges((gutter.right() + 2.0)..=rect.right(), (y - 9.0)..=(y + 9.0)), 0.0, CHANGED);
            }
            if bad {
                painter.circle_filled(Pos2::new(gutter.left() + 7.0, y), 3.0, RED);
                wavy(
                    &painter,
                    output.galley_pos.x + row.rect().left(),
                    output.galley_pos.x + row.rect().right().max(row.rect().left() + 20.0),
                    y + 7.0,
                    RED,
                );
            }
            painter.text(
                Pos2::new(gutter.right() - 8.0, y),
                Align2::RIGHT_CENTER,
                line.to_string(),
                mono(11.5),
                if bad { RED } else { FAINT },
            );
        }
        if let Some(index) = snippet {
            let cursor = egui::TextEdit::load_state(ui.ctx(), edit_id)
                .and_then(|state| state.cursor.char_range())
                .map_or(code.chars().count(), |range| range.primary.index.into());
            code = with_snippet(&code, cursor, SNIPPETS[index]);
        }
        if proposal.is_none()
            && code != node.code
            && let Some(target) = patch_at(show, at).and_then(|patch| patch.nodes.iter_mut().find(|node| node.id == id))
        {
            target.set_code(code); // the code decides which parameters the node has
        }
        if let Some((line, message)) = error {
            egui::Frame::new().fill(RED.gamma_multiply(0.1)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let at_line = line.map_or(String::new(), |line| format!("Line {line}: "));
                ui.label(
                    egui::RichText::new(format!("{at_line}{message}. Still playing the last version that compiled."))
                        .font(body(11.5))
                        .color(FG),
                );
            });
        }
    }

    pub(crate) fn node_inspector(&mut self, ui: &mut Ui, show: &mut Show) {
        let header = strip(ui, "Monitor", "");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(header.shrink2(Vec2::new(10.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if let Some(picked) = segmented_sized(&mut bar, &["Program", "This patch"], self.monitor_patch as usize, None, 18.0) {
            self.monitor_patch = picked == 1;
        }
        info::over(ui, header, || info::text("patch-monitor"));
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let width = ui.available_width();
            if self.monitor_patch || self.node_alone() {
                self.patch_monitor(ui, show, width);
            } else {
                self.program(ui, width).hint(ui, "monitor");
            }
        });
        self.node_values(ui, show);
    }

    /// The monitor of the patch, or of its soloed node with a chip to end that.
    pub(crate) fn patch_monitor(&mut self, ui: &mut Ui, show: &Show, width: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
        crate::widgets::thumbnail(ui, rect, self.picture(ui, output::PREVIEW_SLOT, rect), Color32::WHITE);
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Outside);
        if let Some(solo) = self.solo_node
            && let Some(node) = patch_in(show, self.patch_at).and_then(|patch| patch.node(solo))
        {
            let label = format!("Solo {}", title(&node.kind));
            let chip = Rect::from_min_size(
                rect.min + Vec2::splat(6.0),
                Vec2::new(ui.painter().layout_no_wrap(label.clone(), body(11.0), FG).size().x + 34.0, 20.0),
            );
            ui.painter().rect_filled(chip, 0.0, on());
            ui.painter().text(Pos2::new(chip.left() + 8.0, chip.center().y), Align2::LEFT_CENTER, label, body(11.0), Color32::WHITE);
            let close = Rect::from_center_size(Pos2::new(chip.right() - 11.0, chip.center().y), Vec2::splat(16.0));
            let response = ui.interact(close, ui.scope_id().with("end solo"), Sense::click());
            Icon::Cross.paint(ui.painter(), close, Color32::WHITE);
            reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "End solo"));
            if response.hint(ui, "patch-end-solo").clicked() {
                self.solo_node = None;
            }
        }
        info::over(ui, rect, || info::text("patch-monitor-solo"));
    }

    /// The picked node's values, what the patch shows in Perform, and its snapshots.
    pub(crate) fn node_values(&mut self, ui: &mut Ui, show: &mut Show) {
        let signals = self.signals();
        let objects: Vec<(u32, String)> = show.objects.iter().map(|object| (object.id, object.name.clone())).collect();
        let Some(patch) = patch_at(show, self.patch_at) else { return };
        let mut remove = None;
        let mut dice = None;
        let mut map = None;
        let mut ramp_act = None;
        let forgetful = self.node.filter(|id| patch.forgetful().contains(id)).is_some();
        let past_room = self.node.filter(|id| patch.media_past_room().contains(id)).is_some();
        let past_passes = self.node.filter(|id| patch.passes_past_room().contains(id)).is_some();
        match self.node.and_then(|id| patch.nodes.iter_mut().find(|node| node.id == id)) {
            Some(node) => {
                let node_id = node.id;
                let kind_name = match category(&node.kind).1 {
                    "GEN" => "Generator node",
                    "FX" => "Effect node",
                    "OP" => "Operator node",
                    "WGSL" => "Shader node",
                    "LIVE" => "Camera node",
                    "IMG" => "Texture node",
                    "VID" => "Video node",
                    "3D" => "3D object node",
                    _ => "Output node",
                };
                let header = strip(ui, node.title(), "");
                let mut bar = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(header.shrink2(Vec2::new(10.0, 3.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                bar.spacing_mut().item_spacing.x = 8.0;
                if node.kind != OUTPUT && Button::new("Dice").height(18.0).show(&mut bar).hint(ui, "patch-dice").clicked() {
                    dice = Some(node.id);
                }
                bar.label(egui::RichText::new(kind_name).font(body(11.0)).color(MUTE));
                egui::Frame::new().inner_margin(8).show(ui, |ui| {
                    let width = ui.available_width();
                    if node.kind != OUTPUT {
                        let mut text = node.name.clone().unwrap_or_default();
                        let edit = egui::TextEdit::singleline(&mut text).hint_text(title(&node.kind)).margin(egui::Margin::symmetric(6, 3));
                        let field = ui.add_sized(Vec2::new(width, ROW), edit).hint(ui, "patch-node-name");
                        if std::mem::take(&mut self.name_node) {
                            field.request_focus();
                        }
                        if field.changed() {
                            // kept as typed, so a space between two words survives the keystroke
                            node.name = (!text.trim().is_empty()).then_some(text);
                        }
                        ui.add_space(4.0);
                    }
                    // a Text clip's settings, its Size to Line spacing being this node's values below
                    if let Some(text) = &mut node.text {
                        if past_room {
                            past_room_line(ui);
                        }
                        crate::text_clip::words(ui, text, width);
                        crate::text_clip::type_row(ui, text, width, &self.path);
                    }
                    if forgetful {
                        // orange: what plays is not what the effect does on a clip (`Patch::forgetful`)
                        let why = format!(
                            "Reads only now, no earlier frames: a patch keeps them for {} nodes that look back at most, \
                             and {} passes.",
                            engine::MOST_PAST_RINGS,
                            engine::MOST_PASSES
                        );
                        ui.label(egui::RichText::new(why).font(body(11.0)).color(ORANGE));
                        ui.add_space(4.0);
                    }
                    if past_passes {
                        // orange: the picture is right, but what feeds this node runs again for every read of it
                        let why = format!(
                            "Past the patch's {} passes: what feeds this node runs again each time it is read, which \
                             costs the GPU. Fewer nodes read twice, or by an effect that moves the picture, make room.",
                            engine::MOST_PASSES
                        );
                        ui.label(egui::RichText::new(why).font(body(11.0)).color(ORANGE));
                        ui.add_space(4.0);
                    }
                    if [engine::TEXTURE_NODE, engine::VIDEO_NODE].contains(&node.kind.as_str()) {
                        media_block(ui, node, past_room);
                    }
                    if node.kind == engine::OBJECT_NODE {
                        object_block(ui, node, &objects, past_room);
                    }
                    if node.kind == engine::CAMERA_NODE {
                        self.device_picker(ui, engine::Feed::Camera, &mut node.device, width);
                    }
                    let is_ramp = node.kind == engine::RAMP_NODE;
                    if is_ramp {
                        let (act, mapped) = super::ramp::ramp_block(ui, node, &mut self.ramp_stop, &signals, width);
                        ramp_act = act.map(|act| (node_id, act));
                        map = map.or(mapped.map(|port| (node_id, port)));
                    }
                    // a Ramp shows only its picked stop's Position; its colour is the swatch, Stops and Blend the bar's
                    let position = engine::ramp_port(self.ramp_stop, 0);
                    let names = node.params();
                    if names.is_empty() {
                        crate::widgets::note(
                            ui,
                            if node.kind == OUTPUT {
                                "What is wired into this node is the patch's picture."
                            } else {
                                "This node has no parameters."
                            },
                        );
                    }
                    let (readings, about, kind) = (node.readings(), node.about(), node.kind.clone());
                    let live: Vec<f32> = node.ports.iter().map(|port| port.param.at(&signals)).collect();
                    let idle: Vec<bool> = (0..node.ports.len()).map(|index| node.idle(index, &live)).collect();
                    for (index, ((port, (name, default)), reading)) in node.ports.iter_mut().zip(names).zip(readings).enumerate() {
                        if is_ramp && index != position {
                            continue;
                        }
                        let name = if is_ramp { "Position".to_string() } else { name };
                        // twenty values in one run are hard to scan: where it sits is a group of its own
                        if kind == "Noise" && name == "x" {
                            crate::widgets::section(ui, "Transform");
                        }
                        let mut exposed = port.exposed;
                        let says = match crate::text_clip::TEXT_ABOUT.get(index) {
                            Some(says) if kind == engine::TEXT_NODE => says,
                            _ => crate::params::about_value(&kind, index, about),
                        };
                        let meta = (default, reading, says);
                        let response = ui
                            .add_enabled_ui(!idle[index], |ui| {
                                param_with(ui, ("node", index), &name, &mut port.param, meta, &signals, width, ROW + 4.0, |ui| {
                                    let fader = Button::icon(Icon::Fader, if exposed { "Shown in Perform" } else { "Show in Perform" })
                                        .on(exposed)
                                        .show(ui);
                                    if fader.hint(ui, "patch-expose").clicked() {
                                        exposed = !exposed;
                                    }
                                })
                            })
                            .inner;
                        port.exposed = exposed;
                        menu::context(&response, |ui| {
                            if menu::choice(ui, "Show on node", "", port.on_node) {
                                port.on_node = !port.on_node;
                            }
                            if menu::choice(ui, "Show in Perform", "", port.exposed) {
                                port.exposed = !port.exposed;
                            }
                            if menu::item(ui, "Reset", "Double-click", "Back to its default.") {
                                port.param.value = default;
                            }
                            if menu::item(
                                ui,
                                "Map to control…",
                                "",
                                "Shows it in Perform; the next knob, pad or key you move \
                                drives it.",
                            ) {
                                map = Some((node_id, index));
                            }
                        });
                    }
                    if let Some(text) = &mut node.text {
                        // shortcut: its colour maps to no control, as `Target::Colour` names clips and effects only;
                        // give it a place there if a knob on it is missed (a Tint node after it has values that map)
                        let offers = crate::colour_picker::Offers { modulation: true, mapping: false };
                        crate::text_clip::colour_row(ui, Some(node_id), text, &signals, offers);
                        crate::text_clip::motion(ui, text, width);
                        ui.add_space(4.0);
                    }
                    if node.kind != OUTPUT && Button::new("Delete node").danger().show(ui).clicked() {
                        remove = Some(node.id);
                    }
                });
            }
            None => {
                strip(ui, "Node", "none picked");
            }
        }
        if let Some(id) = dice {
            let changed = graph::dice(patch, &[id], &mut self.rng);
            self.say(Ok(format!("Dice changed {changed} values. ⌘Z undoes.")));
        }
        if map.is_some() {
            self.map_node = map;
        }
        let Some(patch) = patch_at(show, self.patch_at) else { return };
        match ramp_act {
            Some((id, super::ramp::RampAct::Add(at))) => self.ramp_stop = patch.add_ramp_stop(id, at).unwrap_or(self.ramp_stop),
            Some((id, super::ramp::RampAct::Remove(stop))) => {
                patch.remove_ramp_stop(id, stop);
                self.ramp_stop = stop.saturating_sub(1);
            }
            Some((id, super::ramp::RampAct::Flip)) => patch.flip_ramp(id),
            None => {}
        }
        if let Some(id) = remove {
            graph::remove_joined(patch, id);
            self.node = None;
        }
        let mut shown: Vec<(u32, usize, String, String)> = patch
            .nodes
            .iter()
            .flat_map(|node| {
                let names = node.params();
                node.ports.iter().enumerate().filter(|(_, port)| port.exposed).map(move |(index, port)| {
                    (
                        node.id,
                        index,
                        port.label.clone().unwrap_or_else(|| names.get(index).map_or(String::new(), |(name, _)| name.clone())),
                        title(&node.kind).to_string(),
                    )
                })
            })
            .collect();
        if let Some(blend) = patch.snapshots.as_ref().map(|s| &s.blend).filter(|blend| blend.exposed) {
            shown.push((BLEND_PORT, 0, blend.label.clone().unwrap_or_else(|| engine::BLEND_NAME.into()), "Snapshots".into()));
        }
        strip(ui, "Shown in Perform", &shown.len().to_string());
        ui.spacing_mut().item_spacing.y = 0.0;
        if shown.is_empty() {
            egui::Frame::new()
                .inner_margin(8)
                .show(ui, |ui| crate::widgets::note(ui, "Nothing shown in Perform yet. The fader icon by a value shows it there."));
        }
        for (node, index, name, kind) in shown {
            let renaming = self.port_renaming.as_ref().is_some_and(|(n, i, _)| *n == node && *i == index);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, 0.0, CONTROL);
            }
            if renaming {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 2.0))));
                let Some((_, _, text)) = &mut self.port_renaming else { continue };
                let field = child.add_sized(
                    Vec2::new(rect.width() - 16.0, 18.0),
                    egui::TextEdit::singleline(text).margin(egui::Margin::symmetric(4, 1)),
                );
                if !field.has_focus() && !field.lost_focus() {
                    field.request_focus();
                }
                if field.lost_focus() {
                    let label = text.trim().to_string();
                    if let Some(port) = port_mut(patch, node, index) {
                        port.label = (!label.is_empty()).then_some(label);
                    }
                    self.port_renaming = None;
                }
                continue;
            }
            ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, &name, body(12.0), DIM);
            ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, &kind, mono(11.0), MUTE);
            reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("{name}, shown in Perform")));
            let response = response.hint(ui, "patch-exposed");
            if response.double_clicked() {
                self.port_renaming = Some((node, index, name.clone()));
            }
            // no ⌫ while the pointer is over the row: the same press deleted the picked node (`patch_keys`)
            let mut hide = false;
            menu::context(&response, |ui| {
                if menu::item(ui, "Rename", "", "Gives the slider its own name in Perform.") {
                    self.port_renaming = Some((node, index, name.clone()));
                }
                if menu::danger(ui, "Hide from Perform", "", "Takes the slider off the clip in Perform.") {
                    hide = true;
                }
            });
            if hide && let Some(port) = port_mut(patch, node, index) {
                port.exposed = false;
            }
        }
        self.snapshots(ui, show);
    }

    /// Snapshots A and B with their pictures, the Blend between them, Store A / Store B, and the
    /// blend's modulation and Show in Perform.
    pub(crate) fn snapshots(&mut self, ui: &mut Ui, show: &mut Show) {
        let at = self.patch_at;
        strip(ui, "Snapshots", "blend between two looks");
        let pictures =
            [self.snapshot_pictures.get(&(at, false)).map(|(_, id)| *id), self.snapshot_pictures.get(&(at, true)).map(|(_, id)| *id)];
        // the clip's thumbnail is what Store keeps, so it is drawn while this section shows
        self.wanted.borrow_mut().slots.push(at);
        let Some(patch) = patch_at(show, at) else { return };
        let mut store = None;
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let width = ui.available_width();
            let snapshots = patch.snapshots.get_or_insert_with(Default::default);
            let stored = [snapshots.a.is_some(), snapshots.b.is_some()];
            let before = snapshots.blend.param.value;
            let mut go = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if snapshot_tile(ui, false, pictures[0], stored[0]) {
                    go = Some(0.0);
                }
                let band = snapshots
                    .blend
                    .param
                    .range()
                    .map(|(low, high)| ((low.clamp(0.0, 1.0), high.clamp(0.0, 1.0)), snapshots.blend.param.at(&self.signals())));
                let mut value = Value::new("Blend", &mut snapshots.blend.param.value, 0.0..=1.0).default(0.0);
                if let Some((band, live)) = band {
                    value = value.modulated(band, live);
                }
                value.show(ui, width - 2.0 * (64.0 + 6.0)).hint(ui, "morph");
                if snapshot_tile(ui, true, pictures[1], stored[1]) {
                    go = Some(1.0);
                }
            });
            let after = snapshots.blend.param.value;
            let open_id = ui.scope_id().with(("blend modulation", at));
            let mut open = ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let half = (width - 2.0 * ROW - 3.0 * 4.0) / 2.0;
                if Button::new("Store A").width(half).show(ui).hint(ui, "store").clicked() {
                    store = Some(false);
                }
                let wave = crate::shell::mod_icon(ui, snapshots.blend.param.modulation.is_some(), open).hint(ui, "morph");
                if wave.clicked() {
                    open = !open;
                }
                if wave.secondary_clicked() {
                    snapshots.blend.param.modulation = None;
                    open = false;
                }
                let shown = snapshots.blend.exposed;
                if Button::icon(Icon::Fader, if shown { "Shown in Perform" } else { "Show in Perform" })
                    .on(shown)
                    .show(ui)
                    .hint(ui, "expose")
                    .clicked()
                {
                    snapshots.blend.exposed = !shown;
                }
                if Button::new("Store B").width(half).show(ui).hint(ui, "store").clicked() {
                    store = Some(true);
                }
            });
            if open {
                crate::params::modulation_row(ui, &mut snapshots.blend.param, width, false, self.signals().beat);
            }
            ui.data_mut(|data| data.insert_temp(open_id, open));
            if *snapshots == engine::Snapshots::default() {
                patch.snapshots = None;
            } // nothing stored: no section in the file
            if let Some(t) = go {
                patch.go_to(t);
            } else if after != before {
                patch.go_to(after);
            }
        });
        if let Some(b) = store {
            patch.store(b);
            if let Some(picture) = self.keep_picture(at)
                && let Some((_, old)) = self.snapshot_pictures.insert((at, b), picture)
            {
                self.free_picture(old);
            }
            self.say(Ok(format!("Stored snapshot {}", if b { "B" } else { "A" })));
        }
    }
}
