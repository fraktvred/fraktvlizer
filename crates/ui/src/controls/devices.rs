//! The Control workspace's inputs: the audio input, MIDI and OSC devices, DMX in and the phone.

use super::*;
use control::DeskPort;

/// sACN universes run 1 to 63999 (E1.31; the rest are reserved).
const MOST_SACN_UNIVERSE: u16 = 63999;

/// How DMX in's port reads: "Art-Net 0:0:1", "sACN universe 7".
fn desk_name(port: DeskPort) -> String {
    match port {
        DeskPort::ArtNet(port) => format!("Art-Net {}", crate::lights::port_name(port)),
        DeskPort::Sacn { sacn } => format!("sACN universe {sacn}"),
    }
}

/// What a port draft starts as: the port in use when its protocol matches, else that protocol's first.
fn draft_of(port: Option<DeskPort>, sacn: bool) -> String {
    match (port, sacn) {
        (Some(DeskPort::Sacn { sacn }), true) => sacn.to_string(),
        (Some(DeskPort::ArtNet(port)), false) => crate::lights::port_name(port),
        (_, true) => "1".into(),
        (_, false) => "0:0:1".into(),
    }
}

impl App {
    /// The audio input the bands listen to, as the Audio panel's header shows it.
    pub fn audio_picker(&mut self, ui: &mut Ui, size: Vec2) {
        let current = self.audio_input.clone().unwrap_or_else(|| "Default input".into());
        let mut chosen = None;
        let response = picker_sized(ui, "", &current, size, true, |ui| {
            if menu::choice(ui, "Default input", "", self.audio_input.is_none()) {
                chosen = Some(None);
            }
            for name in self.audio_inputs.clone() {
                if menu::choice(ui, &name, "", self.audio_input.as_ref() == Some(&name)) {
                    chosen = Some(Some(name));
                }
            }
        })
        .hint(ui, "audioinput");
        if response.clicked() {
            self.audio_inputs = control::audio_inputs();
        }
        if let Some(name) = chosen {
            self.open_audio(name);
        }
    }

    /// Listen to the audio input named (None: the default) and remember it for the next start.
    pub fn open_audio(&mut self, name: Option<String>) {
        // the old stream must stop first: some systems hand an input to one stream at a time
        self.audio = None;
        let mut in_use = name.clone();
        match control::listen(self.levels.clone(), name.as_deref()) {
            Ok(stream) => {
                self.audio = Some(stream);
                self.say(Ok(format!("Listening to {}", name.as_deref().unwrap_or("the default input"))));
            }
            // a named input not there: the default one listens meanwhile, as at start, never nothing
            Err(e)
                if name.is_some()
                    && let Ok(stream) = control::listen(self.levels.clone(), None) =>
            {
                self.audio = Some(stream);
                in_use = None;
                self.say(Err(format!(
                    "Could not open {}: {e}. The bands listen to the default input",
                    name.as_deref().unwrap_or_default()
                )));
            }
            Err(e) => self.say(Err(format!("Could not open the audio input: {e}"))),
        }
        self.audio_input = in_use;
        if self.prefs.audio_input != name {
            self.prefs.audio_input = name;
            self.save_settings();
        }
    }

    /// An input that stops sending blocks without an error (2026-11-22: 40 minutes at a show, the
    /// bands frozen, Autopilot reading a breakdown, nothing said) is opened again once and said;
    /// once it sends again the watch starts over. Silence still sends blocks, so a quiet room is no stall.
    /// An input that has sent nothing since the app started is no stall: some send nothing until sound
    /// comes, and a red error on a first start with nothing playing reads as broken (user, 2026-12-04).
    /// It gets one calm note after `NEVER_HEARD` instead (a denied microphone permission looks the same).
    pub(crate) fn audio_tend(&mut self) {
        const STALLED: std::time::Duration = std::time::Duration::from_secs(3);
        const NEVER_HEARD: std::time::Duration = std::time::Duration::from_secs(10);
        let blocks = self.levels.blocks();
        if self.audio.is_none() || blocks != self.audio_heard.0 {
            if self.audio_stalled && self.audio.is_some() {
                engine::trail::note("the audio input sends again");
            }
            (self.audio_heard, self.audio_stalled) = ((blocks, std::time::Instant::now()), false);
            return;
        }
        let wait = if blocks == 0 { NEVER_HEARD } else { STALLED };
        if self.audio_stalled || self.audio_heard.1.elapsed() < wait {
            return;
        }
        self.audio_stalled = true;
        if blocks == 0 {
            engine::trail::note("the audio input has sent nothing since the start");
            self.say(Ok("The audio input hasn't sent anything yet. If the bands stay still with music playing, \
                         check the microphone permission or pick another input in Control"
                .into()));
            return;
        }
        engine::trail::warn("the audio input sent nothing for 3 s");
        // the old stream must stop first: some systems hand an input to one stream at a time
        self.audio = None;
        match control::listen(self.levels.clone(), self.audio_input.as_deref()) {
            Ok(stream) => {
                self.audio = Some(stream);
                self.say(Err("The audio input sent nothing for 3 s and was opened again. If the bands stay still, \
                              check its cable or pick it again in Control"
                    .into()));
            }
            Err(e) => self.say(Err(format!("The audio input stopped sending and would not open again ({e}): pick one in Control"))),
        }
    }

    /// The inputs: each MIDI device and OSC and the keyboard, with a light while it sends; Rescan
    /// MIDI; the OSC port; the last input and what sent it.
    pub(super) fn devices(&mut self, ui: &mut Ui, show: &Show) {
        let header = strip(ui, "Inputs", "");
        let rescan = Rect::from_min_max(
            Pos2::new(header.right() - 90.0, header.top() + 3.0),
            Pos2::new(header.right() - 6.0, header.bottom() - 3.0),
        );
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(rescan).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if Button::new("Rescan MIDI").quiet().height(18.0).show(&mut bar).hint(ui, "rescan").clicked() {
            self.rescan_midi();
        }
        let now = self.start.elapsed().as_secs_f64();
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(4.0);
        let lit = |seen: Option<&f64>| seen.is_some_and(|at| now - at < 0.15);
        for name in self.midi_inputs.clone() {
            device_row(ui, &name, "MIDI", MUTE, lit(self.devices_seen.get(&name))).hint(ui, "device");
        }
        if self.midi_inputs.is_empty() {
            device_row(ui, "No MIDI input", "MIDI", MUTE, false).hint(ui, "rescan");
        }
        let osc_lit = lit(self.devices_seen.get("OSC"));
        let osc = match self.osc_refused() {
            None => device_row(ui, "OSC", &format!("UDP {}", self.osc_port), MUTE, osc_lit).hint(ui, "oscinput"),
            Some((words, tag)) => device_row(ui, "OSC", &tag, RED, osc_lit).hint_with(ui, || {
                let why = format!("Not listening on UDP {}: {words}.\n{}", self.osc_port, self.osc_status);
                Info::new("OSC", crate::info::literal(&why)).key("Right-click", "Change port").error()
            }),
        };
        if osc.secondary_clicked() || osc.double_clicked() {
            self.osc_port_draft = Some(self.osc_port.to_string());
        }
        menu::context(&osc, |ui| {
            if menu::item(ui, "Change port…", "", "Listens on another UDP port; remembered in *Settings*.") {
                self.osc_port_draft = Some(self.osc_port.to_string());
            }
        });
        let done = self.osc_port_draft.as_mut().is_some_and(|draft| port_field(ui, draft, "Port"));
        if done && let Some(draft) = self.osc_port_draft.take() {
            match draft.trim().parse::<u16>() {
                Ok(port) if port > 0 => self.listen_osc(port, self.prefs.osc_local),
                _ => self.say(Err(format!("{draft} is not a UDP port (1 to 65535)"))),
            }
        }
        self.dmx_in_row(ui, lit(self.devices_seen.get("DMX in")));
        self.phone_row(ui, lit(self.devices_seen.get("Phone")));
        device_row(ui, "Keyboard", "this window", MUTE, lit(self.devices_seen.get("Keyboard"))).hint(ui, "keyboardinput");
        self.audio_input(ui, show);
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(WELL)
            .inner_margin(8)
            .outer_margin(egui::Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(group_label("Last input"));
                ui.add_space(4.0);
                match &self.last_input {
                    Some(event) => {
                        crate::meta::Meta::new()
                            .value(None, source_text(&event.source), mono(12.0), FG)
                            .value(None, format!("{:.2}", event.value), mono(12.0), FG)
                            .show(ui);
                        let ago = self.input_values.get(&event.source).map_or(0.0, |(_, at)| now - at);
                        let when = if ago < 2.0 { "now".to_string() } else { format!("{ago:.0} s ago") };
                        let device = if event.device.is_empty() { "Unknown".to_string() } else { event.device.clone() };
                        crate::meta::Meta::new().item(device, MUTE).item(when, MUTE).show(ui);
                    }
                    None => {
                        ui.label(egui::RichText::new("Nothing received yet").color(MUTE));
                    }
                }
            })
            .response
            .hint(ui, "last");
        if self.devices_seen.values().any(|at| now - at < 0.15) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    /// The audio input as one more input (user, 2026-11-22: it had a whole panel in the mapping
    /// inspector): the input picked, its level in three bands, Gain and Auto. The spectrum, Kick and
    /// Hats and Release are on Perform's Audio panel.
    fn audio_input(&mut self, ui: &mut Ui, show: &Show) {
        let bands = self.levels.bands();
        egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 0 }).show(ui, |ui| {
            let width = ui.available_width();
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
            self.audio_picker(ui, Vec2::new(width, ROW));
            crate::widgets::band_meters(ui, bands, bands).hint(ui, "audio");
            ui.horizontal(|ui| {
                // Auto's own width and the gap, so the pair ends where the picker does
                let gain = self.gain_value(ui, width - 51.0);
                self.map_spot(ui, gain.rect, Target::AudioGain, show);
                self.auto_gain_button(ui, show);
            });
        });
        // the one timed redraw of Control (user, 2026-11-22): the meters stood still unless the pointer moved
        if self.audio.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// DMX in (Lights M9): a lighting desk over Art-Net as a third input. Its row (the port, or off;
    /// a click types the port), and while on, the desk's first 16 channels as last received.
    fn dmx_in_row(&mut self, ui: &mut Ui, lit: bool) {
        let tag = self.dmx_in.map_or("off".to_string(), desk_name);
        let row = device_row(ui, "DMX in", &tag, MUTE, lit).hint(ui, "dmxinput");
        let sacn = matches!(self.dmx_in, Some(DeskPort::Sacn { .. }));
        if row.clicked() || row.double_clicked() {
            self.dmx_port_draft = Some((draft_of(self.dmx_in, sacn), sacn));
        }
        menu::context(&row, |ui| {
            if menu::item(ui, "Listen on Art-Net…", "", "A desk's Art-Net universe; saved with the mappings.") {
                self.dmx_port_draft = Some((draft_of(self.dmx_in, false), false));
            }
            if menu::item(ui, "Listen to sACN…", "", "A desk's sACN universe; saved with the mappings.") {
                self.dmx_port_draft = Some((draft_of(self.dmx_in, true), true));
            }
            if self.dmx_in.is_some() && menu::item(ui, "Turn off", "", "Stops listening to the desk.") {
                self.dmx_in = None;
            }
        });
        let done = self.dmx_port_draft.as_mut().is_some_and(|(draft, sacn)| {
            let hint = if *sacn { "sACN universe" } else { "Art-Net port" };
            port_field(ui, draft, hint)
        });
        if done && let Some((draft, sacn)) = self.dmx_port_draft.take() {
            let port = if sacn {
                draft.trim().parse::<u16>().ok().filter(|u| (1..=MOST_SACN_UNIVERSE).contains(u)).map(|sacn| DeskPort::Sacn { sacn })
            } else {
                parse_port(&draft).map(DeskPort::ArtNet)
            };
            match port {
                None if sacn => self.say(Err(format!("{draft} is not an sACN universe: 1 to {MOST_SACN_UNIVERSE}"))),
                None => self.say(Err(format!("{draft} is not an Art-Net port: net:sub:universe like 0:0:1, or 0 to 32767"))),
                Some(port) => match self.dmx_in_refused(port) {
                    Some(why) => self.say(Err(why)),
                    None => {
                        self.dmx_in = Some(port);
                        self.say(Ok(format!("DMX in listens on {}", desk_name(port))));
                    }
                },
            }
        }
        let Some(port) = self.dmx_in else { return };
        if let Some(why) = self.dmx_in_refused(port) {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(format!("Not listening: {why}")).font(body(11.0)).color(RED));
            });
            return;
        }
        let (desk, priority, problem) = {
            let status = engine::lock(&self.rigging.dmx);
            (status.desk, status.desk_priority, status.error.clone().filter(|e| e.starts_with("sACN in")))
        };
        ui.add_space(4.0);
        egui::Frame::new().fill(WELL).inner_margin(8).outer_margin(egui::Margin::symmetric(10, 0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(problem) = problem {
                return ui.label(egui::RichText::new(problem).font(body(11.0)).color(RED));
            }
            let Some((channels, from)) = desk else {
                let words = format!("Nothing from a desk on {} yet.", desk_name(port));
                return ui.label(egui::RichText::new(words).font(body(11.0)).color(MUTE));
            };
            // over sACN the highest-priority desk plays: say which priority won
            let desk = crate::meta::Meta::new().keyed("Desk", std::net::Ipv4Addr::from(from).to_string(), DIM);
            let priority = priority.map_or(String::new(), |priority| priority.to_string());
            desk.keyed("Priority", priority, DIM).show(ui);
            ui.add_space(4.0);
            // the first 16 channels as bars, violet where a mapping listens, as the board draws them
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
            let width = (rect.width() - 15.0 * 2.0) / 16.0;
            let painter = ui.painter();
            for (n, value) in channels[..16].iter().enumerate() {
                let mapped = self.mappings.iter().any(|m| m.source == Some(Source::Dmx { channel: n as u16 + 1 }));
                let x = rect.left() + n as f32 * (width + 2.0);
                let well = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, 38.0));
                painter.rect_filled(well, 0.0, CONTROL);
                let level = Rect::from_min_max(Pos2::new(x, well.bottom() - 38.0 * *value as f32 / 255.0), well.right_bottom());
                painter.rect_filled(level, 0.0, if mapped { focus() } else { DIM });
                painter.text(Pos2::new(well.center().x, rect.bottom()), Align2::CENTER_BOTTOM, (n + 1).to_string(), mono(TYPE_TAG), MUTE);
            }
            ui.label(egui::RichText::new("Violet: mapped. Map a channel with Learn: move its fader.").font(body(11.0)).color(MUTE))
        });
    }

    /// The phone remote (Settings › Phone remote) as one more input (UI review P2): off, on, or how many
    /// phones are connected, lit as a phone's act comes in (`companion_act`). A click or right-click
    /// offers switching it and the pairing code. The count is read as Control redraws, never on a timer.
    fn phone_row(&mut self, ui: &mut Ui, lit: bool) {
        let on = self.prefs.phone;
        let row = match (&self.companion.problem, &self.companion.server) {
            (Some(problem), _) if on => device_row(ui, "Phone", "not listening", RED, lit)
                .hint_with(ui, || Info::new("Phone", crate::info::literal(problem)).key("Click", "Phone remote").error()),
            (_, server) => {
                let tag = phone_tag(on, server.as_ref().map_or(0, crate::companion::Server::phones));
                device_row(ui, "Phone", &tag, MUTE, lit).hint(ui, "phoneinput")
            }
        };
        // one menu for both buttons: egui's click menu and context menu share an id, and each closes the other
        let open = (row.clicked() || row.secondary_clicked()).then_some(egui::SetOpenCommand::Bool(true));
        let mut picked = None;
        egui::Popup::context_menu(&row).open_memory(open).show(|ui| {
            ui.set_min_width(menu::WIDTH);
            ui.set_max_width(menu::WIDTH);
            if !on && menu::item(ui, "Turn on", "", "Serves the phone page on this network.") {
                picked = Some(PhoneMenu::On(true));
            }
            if menu::item(ui, "Show pairing code…", "", "Opens *Settings › Phone remote* with its QR code.") {
                picked = Some(PhoneMenu::Code);
            }
            if on && menu::item(ui, "New code", "", "Every phone paired before is let go and must scan again.") {
                picked = Some(PhoneMenu::NewCode);
            }
            if on && menu::item(ui, "Turn off", "", "Stops listening; connected phones are let go.") {
                picked = Some(PhoneMenu::On(false));
            }
        });
        let mut prefs = self.prefs.clone();
        match picked {
            None => return,
            Some(PhoneMenu::Code) => {
                (self.settings_open, self.settings_category) = (true, crate::settings::Category::Phone);
                return;
            }
            // the token comes from `companion_tend` when it is turned on without one
            Some(PhoneMenu::On(on)) => prefs.phone = on,
            Some(PhoneMenu::NewCode) => prefs.phone_token = crate::companion::new_token(),
        }
        self.set_prefs(ui.ctx(), prefs);
    }

    /// Once a frame: DMX in listens where the mappings say, opening the Art-Net socket if no light has
    /// (both share it: Art-Net sends and receives on one port).
    pub(crate) fn dmx_in_tend(&mut self) {
        // never on a port a bridge sends to, however it was set (a mappings file loaded, a bridge changed
        // since): the app would hear its own lights as desk input
        let wanted = self.dmx_in.filter(|port| self.dmx_in_refused(*port).is_none());
        if wanted == self.dmx_listening {
            return;
        }
        self.dmx_listening = wanted;
        let Some(wake) = self.wake.clone() else { return };
        if wanted.is_none() && self.dmx.get().is_none() {
            return;
        }
        let status = self.rigging.dmx.clone();
        let dmx = self.dmx.get_or_init(|| control::Dmx::reporting(status));
        dmx.listen_dmx(wanted.map(|port| control::DmxIn { port, events: self.feed.clone(), wake }));
    }

    /// Why DMX in can't take `port`: a bridge sends there, and two senders on one universe flicker
    /// (Decided 11); over sACN the app would also hear its own lights. Names a free one.
    pub(crate) fn dmx_in_refused(&self, port: DeskPort) -> Option<String> {
        let port = match port {
            DeskPort::ArtNet(port) => port,
            DeskPort::Sacn { sacn } => return self.sacn_in_refused(sacn),
        };
        let setup = engine::lock(&self.setup);
        // only Art-Net bridges share DMX in's port numbers; sACN goes to UDP 5568, USB down a cable
        let artnet = || setup.rig.bridges.iter().filter(|b| b.protocol == output::Protocol::ArtNet).flat_map(|b| &b.universes);
        let ports: Vec<u16> = artnet().map(|u| u.port).collect();
        let sender = artnet().find(|u| u.port == port)?;
        let free = (0..=0x7fffu16).find(|p| !ports.contains(p)).unwrap_or(0);
        Some(format!(
            "{} is taken: the lights' Universe {} is sent there (Lights › Bridge). Pick another port; {} is free.",
            crate::lights::port_name(port),
            sender.number,
            crate::lights::port_name(free)
        ))
    }

    /// Why DMX in can't take sACN universe `universe`: an sACN bridge sends it (D1, Decided 11's
    /// twin), and the app would hear its own lights through the multicast group.
    fn sacn_in_refused(&self, universe: u16) -> Option<String> {
        let setup = engine::lock(&self.setup);
        // an sACN universe's port is its number (Lights › Bridge sets it so)
        let sacn = || setup.rig.bridges.iter().filter(|b| b.protocol == output::Protocol::Sacn).flat_map(|b| &b.universes);
        // as the sender sends it: a port of 0 goes out as universe 1
        let sent = |port: u16| port.clamp(1, MOST_SACN_UNIVERSE);
        let sender = sacn().find(|u| sent(u.port) == universe)?;
        let free = (1..=MOST_SACN_UNIVERSE).find(|u| sacn().all(|out| sent(out.port) != *u)).unwrap_or(1);
        Some(format!(
            "sACN universe {universe} is taken: the lights' Universe {} is sent there (Lights › Bridge). Pick another; {free} is free.",
            sender.number
        ))
    }

    /// Look for MIDI inputs again, so a controller plugged in after start works.
    pub fn rescan_midi(&mut self) {
        let Some(wake) = self.wake.clone() else { return self.say(Err("MIDI is not available here".into())) };
        self.midi.clear(); // let go of the inputs before connecting again
        match control::listen_midi(self.feed.clone(), wake, &self.prefs.midi_off) {
            Ok((connections, names)) => {
                let open = connections.len();
                let busy = names.len() - open;
                let said = Ok(format!(
                    "{open} MIDI input{} found{}",
                    if open == 1 { "" } else { "s" },
                    if busy > 0 { format!(", {busy} in use by another program") } else { String::new() }
                ));
                (self.midi, self.midi_inputs) = (connections, names);
                self.echo.open_midi(&self.midi_inputs);
                self.say(said);
            }
            Err(e) => self.say(Err(format!("MIDI is not available: {e}"))),
        }
    }

    /// Listen for OSC on `port` instead, from this computer only when `local`, and remember it for the next start.
    pub fn listen_osc(&mut self, port: u16, local: bool) {
        if (self.prefs.osc_port, self.prefs.osc_local) != (port, local) {
            (self.prefs.osc_port, self.prefs.osc_local) = (port, local);
            self.save_settings();
        }
        let Some(wake) = self.wake.clone() else {
            self.osc_port = port;
            return;
        };
        self.osc = None; // frees the old port
        match control::listen_osc(port, local, self.feed.clone(), wake) {
            Ok(listener) => {
                (self.osc, self.osc_port) = (Some(listener), port);
                self.osc_status.clear();
                self.say(Ok(format!("Listening on UDP port {port}")));
            }
            Err(e) => {
                // the port asked for, so Control's tag and Settings name the one that was refused
                self.osc_port = port;
                self.say(Err(osc_said(port, &e)));
                self.osc_status = e;
            }
        }
    }

    /// Why OSC is not listening, as `osc_trouble` words it; None while it listens (or where nothing can,
    /// the headless tests).
    pub(crate) fn osc_refused(&self) -> Option<(&'static str, String)> {
        (self.osc.is_none() && self.wake.is_some()).then(|| osc_trouble(self.osc_port, &self.osc_status))
    }
}

/// A refused OSC port in plain words (Settings' row, the status bar) and as Control's tag, from the
/// system's error text kept in `App::osc_status`, which the hovers show whole.
/// shortcut: `control::listen_osc` hands its error on as text, so the kind is read back from the
/// "(os error N)" it ends in; have it return the `io::Error` when another caller needs the kind.
pub(crate) fn osc_trouble(port: u16, error: &str) -> (&'static str, String) {
    let code = error.rsplit_once("(os error ").and_then(|(_, code)| code.trim_end_matches(')').parse::<i32>().ok());
    match code.map(|code| std::io::Error::from_raw_os_error(code).kind()) {
        Some(std::io::ErrorKind::AddrInUse) => ("Taken by another program", format!("{port} taken")),
        Some(std::io::ErrorKind::PermissionDenied) => ("Not allowed on this computer", format!("{port} refused")),
        _ => ("Not listening", "not listening".into()),
    }
}

/// The status message for a refused OSC port: the plain words where there are some, else the system's.
fn osc_said(port: u16, error: &str) -> String {
    let why = match osc_trouble(port, error).0 {
        "Not listening" => error.to_string(),
        words => words.to_lowercase(),
    };
    format!("OSC is not listening on UDP {port}: {why}. Pick another port in Settings › Inputs")
}

/// What the Phone row's menu was asked.
enum PhoneMenu {
    On(bool),
    Code,
    NewCode,
}

/// The Phone row's tag: off, on with no phone, else how many are connected. Tags are lower case
/// (`widgets::tag`, the type review of 2026-11-24); names (MIDI, UDP, Art-Net) keep theirs.
pub(super) fn phone_tag(on: bool, phones: usize) -> String {
    match (on, phones) {
        (false, _) => "off".into(),
        (true, 0) => "on".into(),
        (true, 1) => "1 phone".into(),
        (true, n) => format!("{n} phones"),
    }
}

/// The field a port is typed into, under its input's row. Returns whether the typing ended.
fn port_field(ui: &mut Ui, draft: &mut String, hint: &str) -> bool {
    let width = ui.available_width() - 20.0;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        crate::widgets::draft_field(ui, draft, hint, width)
    })
    .inner
}

/// An Art-Net port typed as net:sub:universe ("0:0:1") or as a number (0 to 32767).
fn parse_port(text: &str) -> Option<u16> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    match parts[..] {
        [whole] => whole.parse().ok().filter(|p| *p <= 0x7fff),
        [net, sub, universe] => {
            let (net, sub, universe): (u16, u16, u16) = (net.parse().ok()?, sub.parse().ok()?, universe.parse().ok()?);
            (net <= 0x7f && sub <= 0xf && universe <= 0xf).then_some(net << 8 | sub << 4 | universe)
        }
        _ => None,
    }
}

/// A row of the inputs column: a light, the name, a tag.
/// The tag is MUTE, or RED where the input can't listen.
fn device_row(ui: &mut Ui, name: &str, tag: &str, tag_colour: Color32, lit: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, CONTROL);
    }
    ui.painter().circle_filled(Pos2::new(rect.left() + 13.5, rect.center().y), 3.5, if lit { focus() } else { LAMP_OFF });
    ui.painter().with_clip_rect(rect).text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        body(12.0),
        if lit { FG } else { DIM },
    );
    ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, tag, mono(10.0), tag_colour);
    crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name} input")));
    response
}
