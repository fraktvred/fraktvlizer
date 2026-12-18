//! Perform's video transport: the inspector's scrub strip (in, out, cue points, the playhead),
//! playback direction, speed, BPM sync, At end, the cue points and the cue keys (⌥1–4 jump,
//! ⇧⌥1–4 set, built-in mappings acting on the layer picked in Perform).
use engine::{AtEnd, Clip, Clock, Direction, Layer, Show, Signals};

use crate::App;
use crate::info::{Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, Value, note, picker_sized, reachable, section, segmented};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

/// "0:17.40": minutes, seconds and hundredths, as the board writes file times.
pub fn time(seconds: f32) -> String {
    let seconds = seconds.max(0.0);
    format!("{}:{:05.2}", (seconds / 60.0).floor() as u32, seconds % 60.0)
}

/// The clip a layer draws now, to change: the one playing, else the one held from another deck.
fn live_mut(layer: &mut Layer) -> Option<&mut Clip> {
    match layer.playing {
        Some(column) if layer.clips.get(column).is_some_and(Option::is_some) => layer.clips[column].as_mut(),
        _ => layer.held.as_mut().map(|held| &mut held.clip),
    }
}

/// What a drag on the scrub strip moves.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    In,
    Out,
    Playhead,
}

impl App {
    /// A file's length in seconds, read once by a background thread (`engine::probe`); None until
    /// it is known, and for a file ffmpeg cannot read.
    pub fn duration(&self, path: &str) -> Option<f32> {
        let mut known = engine::lock(&self.durations);
        if let Some(length) = known.get(path) {
            return *length;
        }
        known.insert(path.to_string(), None);
        let (shared, path) = (self.durations.clone(), path.to_string());
        // not started: the length stays unknown, as for a file ffmpeg cannot read
        let _ = std::thread::Builder::new().name("probe".into()).spawn(move || {
            let length = engine::probe(&path);
            engine::lock(&shared).insert(path, length);
        });
        None
    }

    /// A still picture of a video file for its slot, read once by a background thread
    /// (`engine::still`); None until it is there, and for a file ffmpeg cannot read.
    // shortcut: a still, not the moving picture the other clips' thumbnails are: a live one would run a second ffmpeg per video on screen
    pub fn still(&self, ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Rect)> {
        let mut known = engine::lock(&self.stills);
        if let Some(still) = known.get(path) {
            return still.as_ref().map(|texture| (texture.id(), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0))));
        }
        known.insert(path.to_string(), None);
        let (shared, path, ctx) = (self.stills.clone(), path.to_string(), ctx.clone());
        // not started: no still, as for a file ffmpeg cannot read
        let _ = std::thread::Builder::new().name("still".into()).spawn(move || {
            let size = (output::THUMBNAIL_SIZE.0 * 2, output::THUMBNAIL_SIZE.1 * 2);
            // a slideshow's still is its first picture
            let file = if engine::is_folder(&path) { engine::images_in(&path).into_iter().next() } else { Some(path.clone()) };
            let Some(pixels) = file.and_then(|file| engine::still(&file, size)) else { return };
            let image = egui::ColorImage::from_rgba_unmultiplied([size.0 as usize, size.1 as usize], &pixels);
            let texture = ctx.load_texture(format!("still {path}"), image, Default::default());
            engine::lock(&shared).insert(path, Some(texture));
            ctx.request_repaint();
        });
        None
    }

    /// A cue key: jump the video on the picked layer to cue point `cue`, or with `set` put the cue
    /// point where it is now.
    pub fn cue_point(&mut self, show: &mut Show, cue: usize, set: bool) {
        if cue >= 4 {
            return;
        } // a mappings file or the Agent can name a cue a video does not have
        let now = self.signals();
        let Some(layer) = show.layers.get_mut(self.selected) else { return };
        let clock = layer.clock.unwrap_or(Clock::new(&now));
        let Some(path) = layer.live().and_then(|clip| clip.video.clone()).filter(|path| !engine::is_still(path)) else {
            return self.refuse("Cue points are for a video playing on the layer picked in Perform");
        };
        let duration = self.duration(&path);
        let Some(clip) = live_mut(layer) else { return };
        if set {
            let at = clip.transport.position(&clock, duration, &now).0;
            clip.transport.cues[cue] = Some(at);
            self.say(Ok(format!("Cue {} set at {}", cue + 1, time(at))));
        } else {
            match clip.transport.cues[cue] {
                Some(at) => layer.clock = Some(Clock::from(&now, at)),
                None => self.refuse(format!("Cue {} is not set: ⇧⌥{} sets it", cue + 1, cue + 1)),
            }
        }
    }

    /// The inspector's video section for the clip `layer` draws now, or with `picked` for the clip
    /// in that column, which doesn't play: its settings without the playhead, scrubbing or Set here,
    /// which need a running player. The cue points go into `spots` for Map mode: a set one jumps,
    /// an empty one is set.
    pub fn video_block(
        &mut self,
        ui: &mut Ui,
        layer: &mut Layer,
        picked: Option<usize>,
        now: &Signals,
        width: f32,
        spots: &mut Vec<(egui::Rect, crate::controls::Target)>,
    ) {
        let clock = layer.clock.unwrap_or(Clock::new(now));
        let clip = match picked {
            Some(column) => layer.clips.get_mut(column).and_then(Option::as_mut),
            None => live_mut(layer),
        };
        let Some(clip) = clip else { return };
        let Some(path) = clip.video.clone() else { return };
        let duration = self.duration(&path);
        let position = picked.is_none().then(|| clip.transport.position(&clock, duration, now).0);
        let mut jumped = None;
        if let Some(position) = position {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); // the playhead moves
            let label = format!("{} / {}", time(position), duration.map_or("–".into(), time));
            ui.label(egui::RichText::new(label).font(mono(11.0)).color(DIM));
            match duration {
                Some(length) => jumped = scrub_strip(ui, &mut clip.transport, position, length, width),
                None => note(ui, "Reading the file’s length…"),
            }
            note(ui, "Drag the white handles for in and out, the violet line to scrub. Orange marks are cue points.");
        }
        let transport = &mut clip.transport;
        section(ui, "Playback");
        let picked = Direction::ALL.iter().position(|d| *d == transport.direction).unwrap_or(1);
        let response = ui.scope(|ui| segmented(ui, &["◀ Reverse", "Forward ▶", "Ping-pong"], picked, Some(width)));
        if let Some(choice) = response.inner {
            transport.direction = Direction::ALL[choice];
        }
        response.response.hint(ui, "more-direction");
        let half = (width - 4.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            Value::new("Speed", &mut transport.speed, 0.1..=4.0).default(1.0).suffix("×").show(ui, half).hint(ui, "more-speed");
            let mut end = None;
            picker_sized(ui, "At end", transport.at_end.name(), Vec2::new(half, ROW), true, |ui| {
                for option in AtEnd::ALL {
                    if menu::choice(ui, option.name(), "", option == transport.at_end) {
                        end = Some(option);
                    }
                }
            })
            .hint(ui, "more-at-end");
            if let Some(end) = end {
                transport.at_end = end;
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let sync = ui.scope(|ui| segmented(ui, &["Free", "BPM sync"], usize::from(transport.bars.is_some()), Some(half)));
            if let Some(choice) = sync.inner {
                transport.bars = (choice == 1).then_some(transport.bars.unwrap_or(8.0));
            }
            sync.response.hint(ui, "more-bpm-sync");
            let mut bars = transport.bars.unwrap_or(8.0);
            if Value::new("Loop is", &mut bars, 1.0..=64.0)
                .default(8.0)
                .integer()
                .suffix(" bars")
                .show(ui, half)
                .hint(ui, "more-loop-length")
                .changed()
            {
                transport.bars = Some(bars);
            }
        });
        if let Some(length) = duration {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (start, end) = transport.span(Some(length));
                let (mut first, mut last) = (start, end);
                Value::new("In", &mut first, 0.0..=length).default(0.0).decimals(2).suffix(" s").show(ui, half).hint(ui, "more-in-point");
                Value::new("Out", &mut last, 0.0..=length)
                    .default(length)
                    .decimals(2)
                    .suffix(" s")
                    .show(ui, half)
                    .hint(ui, "more-out-point");
                if first != start {
                    transport.start = first.min(end - 1.0 / 30.0);
                }
                if last != end {
                    transport.end = (last < length).then_some(last.max(start + 1.0 / 30.0));
                }
            });
        }
        section(ui, "Cue points (⌥1–4 jumps, ⇧⌥1–4 sets)");
        let mut set_here = None;
        for pair in [[0, 1], [2, 3]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for cue in pair {
                    let name = (cue + 1).to_string();
                    match &mut transport.cues[cue] {
                        Some(at) => {
                            let response = Value::new(&name, at, 0.0..=duration.unwrap_or(f32::MAX))
                                .decimals(2)
                                .suffix(" s")
                                .show(ui, half)
                                .hint_with(ui, || {
                                    Info::new(
                                        format!("Cue {name}"),
                                        "Sets where this cue point sits in the clip. Its keys act on the video of the layer picked in Perform.",
                                    )
                                    .key(format!("⌥{name}"), "Jump")
                                    .key(format!("⇧⌥{name}"), "Set here")
                                });
                            spots.push((response.rect, crate::controls::Target::Cue { cue, set: false }));
                            let mut clear = false;
                            menu::context(&response, |ui| {
                                if menu::danger(ui, "Clear cue", "", "Removes this cue point.") {
                                    clear = true;
                                }
                            });
                            if clear {
                                transport.cues[cue] = None;
                            }
                        }
                        None => {
                            let button = Button::new(&format!("Set {name} here"))
                                .quiet()
                                .enabled(position.is_some())
                                .width(half)
                                .show(ui)
                                .hint_with(ui, || {
                                Info::new(format!("Cue {name}"), "Not set yet; sets it where the clip is now.")
                                    .key("Click", "Set here")
                                    .key(format!("⇧⌥{name}"), "Set here")
                            });
                            spots.push((button.rect, crate::controls::Target::Cue { cue, set: true }));
                            if button.clicked() && !self.map_mode {
                                set_here = Some(cue);
                            }
                        }
                    }
                }
            });
        }
        if let (Some(cue), Some(position)) = (set_here, position) {
            transport.cues[cue] = Some(position);
        }
        section(ui, "File");
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&path).font(mono(11.0)).color(DIM));
        });
        if let Some(at) = jumped {
            layer.clock = Some(Clock::from(now, at));
        }
    }
}

/// The scrub strip: in and out as white handles, cue points as orange numbers, the playhead in
/// violet. Dragging a handle moves that point; a click or a drag anywhere else scrubs, which is
/// returned as the time to jump to.
fn scrub_strip(ui: &mut Ui, transport: &mut engine::Transport, position: f32, length: f32, width: f32) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click_and_drag());
    let x_of = |t: f32| rect.left() + (t / length).clamp(0.0, 1.0) * rect.width();
    let t_of = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) * length;
    let (start, end) = transport.span(Some(length));
    let grip_id = Id::unique("scrub grip");
    if response.drag_started()
        && let Some(p) = response.interact_pointer_pos()
    {
        let grip = if (p.x - x_of(start)).abs() < 6.0 {
            Grip::In
        } else if (p.x - x_of(end)).abs() < 6.0 {
            Grip::Out
        } else {
            Grip::Playhead
        };
        ui.data_mut(|data| data.insert_temp(grip_id, grip));
    }
    let mut jump = None;
    if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        let t = t_of(p.x);
        match ui.data(|data| data.get_temp::<Grip>(grip_id)).filter(|_| response.dragged()).unwrap_or(Grip::Playhead) {
            Grip::In => transport.start = t.min(end - 1.0 / 30.0),
            Grip::Out => transport.end = (t < length).then_some(t.max(start + 1.0 / 30.0)),
            Grip::Playhead => jump = Some(t.clamp(start, end)),
        }
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, WELL);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    painter.rect_filled(Rect::from_min_max(rect.min, Pos2::new(x_of(start), rect.bottom())), 0.0, Color32::from_black_alpha(140));
    painter.rect_filled(Rect::from_min_max(Pos2::new(x_of(end), rect.top()), rect.max), 0.0, Color32::from_black_alpha(140));
    for t in [start, end] {
        painter.rect_filled(Rect::from_center_size(Pos2::new(x_of(t), rect.center().y), Vec2::new(3.0, rect.height() + 4.0)), 0.0, FG);
    }
    for (cue, at) in transport.cues.iter().enumerate() {
        let Some(at) = at else { continue };
        let chip = Rect::from_min_size(Pos2::new(x_of(*at) - 5.0, rect.top() + 2.0), Vec2::new(10.0, 12.0));
        painter.rect_filled(chip, 0.0, ORANGE);
        painter.text(chip.center(), Align2::CENTER_CENTER, (cue + 1).to_string(), mono(TYPE_TAG), GROUND);
    }
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(x_of(position), rect.center().y), Vec2::new(2.0, rect.height() + 8.0)),
        0.0,
        focus(),
    );
    reachable(ui, &response, || WidgetInfo::slider(true, position as f64, "Scrub"));
    response.hint(ui, "more-scrub");
    jump
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_times_read_as_minutes_seconds_and_hundredths() {
        assert_eq!((super::time(17.4), super::time(62.0), super::time(-1.0)), ("0:17.40".into(), "1:02.00".into(), "0:00.00".into()));
    }
}
