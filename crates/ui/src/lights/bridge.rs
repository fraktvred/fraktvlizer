//! The Bridge view (Lights M8, one column in the inspector):
//! a bridge picked in the tree shows whether it sends, Test, the way out, the nodes that answered, the
//! lights against the screens with Sync flash, the strobe cap, its universes and what happens when the
//! app closes. Status comes first: it is what one looks at when the lights don't answer.
use super::*;
use output::{Bridge, LightTest, OnClose, Protocol};

/// How long a Full white click stays armed for the second click that sends it.
const ARMED: f64 = 3.0;
/// How long after Find nodes an empty list still reads "asking".
const ASKING: std::time::Duration = std::time::Duration::from_secs(2);

impl Rigging {
    /// The Bridge view for bridge `index`.
    pub(super) fn bridge_view(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig, index: usize) {
        let header = crate::widgets::strip(ui, "Bridge", "");
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room(ui, header, crate::widgets::named("Bridge", "")), 4.0);
        let remove = bar.add("remove", |ui| Button::new("Remove").quiet().height(18.0).show(ui).hint(ui, "lights-remove-bridge"));
        let locked = setup.show_mode;
        if remove.is_some_and(|r| r.clicked()) && !locked {
            rig.bridges.remove(index);
            self.bridge = None;
            return;
        }
        self.bridge_status(ui, &rig.bridges[index]);
        self.bridge_test(ui, setup);
        let bridge = &mut rig.bridges[index];
        if crate::mapping::section(ui, &mut self.folded, "Way out", &bridge.node.clone().unwrap_or_else(|| "broadcast".into()), |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.add_enabled_ui(!locked, |ui| way_out(ui, bridge));
            });
        }
        self.nodes(ui, bridge, locked);
        self.against_screens(ui, bridge, locked);
        let cap = bridge.strobe_cap;
        if crate::mapping::section(ui, &mut self.folded, "Safety", &format!("{cap:.0} Hz"), |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.add_enabled_ui(!locked, |ui| {
                    let range = output::STROBE_CAPS;
                    Value::new("Strobe at most", &mut bridge.strobe_cap, range)
                        .default(3.0)
                        .decimals(1)
                        .suffix(" Hz")
                        .show(ui, ui.available_width())
                        .hint(ui, "lights-strobe-cap");
                    // Decided 14: a stuck pad or controller can't fill the room
                    Value::new("Fog at most", &mut bridge.fog_max_seconds, 1.0..=120.0)
                        .default(output::FOG_MAX_SECONDS)
                        .decimals(0)
                        .suffix(" s")
                        .show(ui, ui.available_width())
                        .hint(ui, "lights-fog-max");
                });
                if bridge.strobe_cap > 3.0 {
                    ui.label(egui::RichText::new("Above 3 Hz: only where the venue allows it.").font(body(11.0)).color(ORANGE));
                } else {
                    crate::widgets::note(
                        ui,
                        "Nothing (the picture, a modulator, a mapping) flashes a light faster. Pan and tilt limits are per light.",
                    );
                }
            });
        }
        self.universes(ui, rig, index, locked);
        let bridge = &mut rig.bridges[index];
        let closing = match bridge.on_close {
            OnClose::SendDark => "Send dark, then stop",
            OnClose::Stop => "Stop: the node decides",
        };
        if crate::mapping::section(ui, &mut self.folded, "When the app closes", closing, |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let width = ui.available_width();
                ui.add_enabled_ui(!locked, |ui| {
                    crate::widgets::picker(ui, "Lights", closing, width, |ui| {
                        for (option, words) in [(OnClose::SendDark, "Send dark, then stop"), (OnClose::Stop, "Stop: the node decides")] {
                            if crate::menu::choice(ui, words, "", bridge.on_close == option) {
                                bridge.on_close = option;
                            }
                        }
                    })
                    .hint(ui, "lights-on-close");
                });
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::hover());
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
                ui.painter().text(rect.left_center() + Vec2::new(7.0, 0.0), Align2::LEFT_CENTER, "Lights master", body(12.0), MUTE);
                let master = crate::meta::Meta::new().number(format!("{:.2}", show.master.lights), MUTE).item("set in Perform", MUTE);
                master.paint(ui.painter(), rect.right_center() - Vec2::new(7.0, 0.0), Align2::RIGHT_CENTER);
                response.hint(ui, "lights-master-here");
                crate::widgets::note(ui, "A crash sends dark on every bridge, whatever this says.");
            });
        }
    }

    /// One line: the lamp and whether it sends, at what rate, or what keeps it from it.
    fn bridge_status(&self, ui: &mut Ui, bridge: &Bridge) {
        let trouble = if output::sender_stopped() {
            Some("The sender has stopped. crash.log says why.".to_string())
        } else {
            engine::lock(&self.dmx).error.clone()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW + 8.0), Sense::hover());
        let (colour, words) = match (&trouble, bridge.protocol) {
            (Some(error), _) => (RED, error.clone()),
            (None, Protocol::Usb) if bridge.device.is_none() => (ORANGE, "Not sent: pick the USB interface".into()),
            (None, protocol) => {
                let universes = if protocol == Protocol::Usb { 1 } else { bridge.universes.len() };
                (focus(), format!("Sending\t{:.0} Hz\t{universes} universe{}", bridge.rate, if universes == 1 { "" } else { "s" }))
            }
        };
        let painter = ui.painter();
        painter.circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 3.5, colour);
        let clip = rect.shrink2(Vec2::new(24.0, 0.0));
        let words = crate::meta::Meta::split(&words, body(12.0), if trouble.is_some() { RED } else { FG });
        words.paint(&painter.with_clip_rect(clip), Pos2::new(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER);
        response.hint(ui, "lights-bridge-status");
    }

    /// Test: Full white (armed, a second click sends it), All dark, Chase lights, Flash picked. Over the
    /// picture until turned off or the tab is left (`App::lights_tend`).
    fn bridge_test(&mut self, ui: &mut Ui, setup: &Setup) {
        let live = *engine::lock(&self.live);
        let summary = match live.test {
            Some(LightTest::Chase) => "chasing",
            Some(LightTest::Flash(_)) => "flashing one",
            None if live.full_white => "full white",
            None if live.dark => "dark",
            None => "",
        };
        if !crate::mapping::section(ui, &mut self.folded, "Test", summary, |_| {}) {
            return;
        }
        let now = ui.input(|input| input.time);
        let armed = self.armed.is_some_and(|at| now - at < ARMED);
        let mut pressed: Option<usize> = None;
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            let half = (ui.available_width() - 4.0) / 2.0;
            let flash = self.last_light.filter(|i| *i < setup.rig.fixtures.len());
            let buttons = [
                (if armed { "Again: full white" } else { "Full white" }, live.full_white, true, "lights-test-white"),
                ("All dark", live.dark, true, "lights-test-dark"),
                ("Chase lights", live.test == Some(LightTest::Chase), !setup.rig.fixtures.is_empty(), "lights-test-chase"),
                ("Flash picked", matches!(live.test, Some(LightTest::Flash(_))), flash.is_some(), "lights-test-flash"),
            ];
            for row in buttons.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (n, (words, on, enabled, hint)) in row.1.iter().enumerate() {
                        if Button::new(words).toggle(*on).width(half).enabled(*enabled).show(ui).hint(ui, hint).clicked() {
                            pressed = Some(row.0 * 2 + n);
                        }
                    }
                });
            }
            crate::widgets::note(ui, "Test is over the picture, as the test pattern is over the screens. Chase and Flash end when you leave Lights; Full white and All dark stay until pressed again.");
        });
        let mut live = engine::lock(&self.live);
        match pressed {
            Some(0) if live.full_white => live.full_white = false,
            Some(0) if armed => (live.full_white, self.armed) = (true, None),
            Some(0) => self.armed = Some(now),
            Some(1) => live.dark = !live.dark,
            Some(2) => live.test = if live.test == Some(LightTest::Chase) { None } else { Some(LightTest::Chase) },
            Some(3) => {
                let flashing = matches!(live.test, Some(LightTest::Flash(_)));
                live.test = if flashing { None } else { self.last_light.map(LightTest::Flash) };
            }
            _ => {}
        }
    }

    /// The nodes that answered Find nodes, each with Use, or why the list is empty.
    fn nodes(&mut self, ui: &mut Ui, bridge: &mut Bridge, locked: bool) {
        let status = engine::lock(&self.dmx).clone();
        let summary = match status.nodes.len() {
            0 => String::new(),
            1 => "1 found".into(),
            n => format!("{n} found"),
        };
        let mut find = false;
        if !crate::mapping::section(ui, &mut self.folded, "Nodes", &summary, |ui| {
            find = Button::new("Find nodes").height(18.0).show(ui).hint(ui, "lights-find-nodes").clicked();
        }) {
            return;
        }
        if find {
            engine::lock(&self.dmx).find = true;
        }
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
            let empty = match status.asked {
                _ if status.bound.is_some_and(|b| b.port() != 6454) => {
                    Some("Another Art-Net program here holds port 6454: sending works, but nodes can't answer this app.")
                }
                None => Some("Find nodes asks the network which Art-Net nodes are there."),
                Some(at) if status.nodes.is_empty() && at.elapsed() < ASKING => Some("Asking…"),
                Some(_) if status.nodes.is_empty() => Some("No node answered. Is it on this computer's network and switched to Art-Net?"),
                Some(_) => None,
            };
            if let Some(words) = empty {
                crate::widgets::note(ui, words);
                return;
            }
            for node in &status.nodes {
                let ip = std::net::Ipv4Addr::from(node.ip).to_string();
                let chosen = bridge.node.as_deref() == Some(ip.as_str());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let width = ui.available_width() - 44.0;
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::hover());
                    let painter = ui.painter();
                    painter.text(rect.left_center(), Align2::LEFT_CENTER, &node.name, body(12.0), if chosen { FG } else { DIM });
                    let ports = node.ports_out.iter().map(|p| port_name(*p)).collect::<Vec<_>>().join(" ");
                    painter.text(rect.right_center(), Align2::RIGHT_CENTER, format!("{ip}  {ports}"), mono(10.0), MUTE);
                    response.hint(ui, "lights-node");
                    if Button::new("Use").width(40.0).enabled(!locked && !chosen).show(ui).hint(ui, "lights-use-node").clicked() {
                        bridge.node = Some(ip.clone());
                        // one universe that the node doesn't take goes to the node's first port, so it hears it
                        if let ([universe], Some(&port)) = (bridge.universes.as_mut_slice(), node.ports_out.first())
                            && !node.ports_out.contains(&universe.port)
                        {
                            universe.port = port;
                        }
                    }
                });
            }
        });
    }

    /// The offset (plus side only, the minus side says why it is not there) and Sync flash.
    fn against_screens(&mut self, ui: &mut Ui, bridge: &mut Bridge, locked: bool) {
        let flashing = output::SYNC_FLASH.load(std::sync::atomic::Ordering::Relaxed);
        let summary = format!("+{:.0} ms", bridge.offset_ms.max(0.0));
        if !crate::mapping::section(ui, &mut self.folded, "Lights against screens", &summary, |_| {}) {
            return;
        }
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let width = ui.available_width() - 104.0;
                // shortcut: the minus side (screens held back) is not built (user, 2026-11-21); ask after the Lightboks
                // the field spans −200..+200 as decided; the minus half is hatched over and refused
                let field = ui
                    .add_enabled_ui(!locked, |ui| {
                        Value::new("Lights later by", &mut bridge.offset_ms, -output::MOST_OFFSET..=output::MOST_OFFSET)
                            .default(0.0)
                            .signed()
                            .decimals(0)
                            .suffix(" ms")
                            .show(ui, width)
                            .hint(ui, "lights-offset")
                    })
                    .inner;
                // only on an edit: a file's negative offset (the sender reads it as 0) must not become an
                // unsaved change, or a refusal every frame in Show mode, just by showing the Bridge
                if field.changed() {
                    bridge.offset_ms = bridge.offset_ms.max(0.0);
                }
                let minus = Rect::from_min_max(field.rect.min, Pos2::new(field.rect.center().x, field.rect.max.y)).shrink(1.0);
                let hatched = ui.painter().with_clip_rect(minus);
                let mut x = minus.left() - minus.height();
                while x < minus.right() {
                    hatched
                        .line_segment([Pos2::new(x, minus.bottom()), Pos2::new(x + minus.height(), minus.top())], Stroke::new(1.0, LINE));
                    x += 5.0;
                }
                if Button::new("Sync flash").toggle(flashing).width(100.0).enabled(!locked).show(ui).hint(ui, "lights-sync-flash").clicked()
                {
                    output::SYNC_FLASH.store(!flashing, std::sync::atomic::Ordering::Relaxed);
                    self.flashing = !flashing;
                }
            });
            crate::widgets::note(
                ui,
                "Plus holds the lights back for screens that show late. The minus side (hatched), holding the screens back, \
                 is not built: it costs much GPU memory and puts every screen that late against the music.",
            );
        });
    }

    /// The bridge's universes with their ports; two universes on one port are red, the later one says why.
    fn universes(&mut self, ui: &mut Ui, rig: &mut Rig, index: usize, locked: bool) {
        let count = rig.bridges[index].universes.len();
        let mut add = false;
        if !crate::mapping::section(ui, &mut self.folded, "Universes", &count.to_string(), |ui| {
            add = Button::new("+ Universe").height(18.0).enabled(!locked).show(ui).hint(ui, "lights-add-universe").clicked();
        }) {
            return;
        }
        if add {
            tree::add_universe(rig, index);
        }
        let used: Vec<(u16, u16)> = rig.bridges[index]
            .universes
            .iter()
            .map(|u| (u.number, rig.fixtures.iter().filter(|f| f.universe == u.number).map(|f| rig.footprint(f)).sum()))
            .collect();
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            // the desk's port in this bridge's way out: an Art-Net port, or an sACN universe (whose port is its
            // number); a USB universe goes down a cable and never meets it
            let protocol = rig.bridges[index].protocol;
            let desk_port = self.desk_port;
            let desks = move |port: u16| match protocol {
                output::Protocol::ArtNet => desk_port == Some(control::DeskPort::ArtNet(port)),
                // as the sender sends it: a port of 0 goes out as universe 1
                output::Protocol::Sacn => desk_port == Some(control::DeskPort::Sacn { sacn: port.clamp(1, 63999) }),
                output::Protocol::Usb => false,
            };
            let universes = &mut rig.bridges[index].universes;
            for at in 0..universes.len() {
                let desk = desks(universes[at].port);
                let clash = desk || universes[..at].iter().any(|u| u.port == universes[at].port);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let half = (ui.available_width() - 4.0) / 2.0;
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(half, ROW), Sense::click());
                    let painter = ui.painter();
                    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, if clash { RED } else { LINE }), StrokeKind::Inside);
                    painter.text(
                        rect.left_center() + Vec2::new(7.0, 0.0),
                        Align2::LEFT_CENTER,
                        format!("Universe {}", used[at].0),
                        body(12.0),
                        FG,
                    );
                    painter.text(
                        rect.right_center() - Vec2::new(7.0, 0.0),
                        Align2::RIGHT_CENTER,
                        format!("{} ch", used[at].1),
                        mono(11.0),
                        MUTE,
                    );
                    let label = format!("Universe {}", used[at].0);
                    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, &label));
                    if response.hint(ui, "lights-bridge-universe").clicked() {
                        self.universe = used[at].0;
                    }
                    let mut port = universes[at].port as f32;
                    ui.add_enabled_ui(!locked, |ui| {
                        let words = port_name(universes[at].port);
                        Value::new("Port", &mut port, 0.0..=32767.0)
                            .integer()
                            .default(0.0)
                            .show(ui, half)
                            .hint_with(ui, || crate::widgets::value_info("Port", words.clone()));
                    });
                    universes[at].port = port.round() as u16;
                });
                if clash {
                    let free = (0..=0x7fffu16).find(|p| universes.iter().all(|u| u.port != *p) && !desks(*p)).unwrap_or(0);
                    let taken = if desk { "a desk sends there (Control › Inputs › DMX in)" } else { "another universe here uses it" };
                    let words = format!("{} is taken: {taken}. {} is free.", port_name(universes[at].port), port_name(free));
                    ui.label(egui::RichText::new(words).font(body(11.0)).color(RED));
                }
            }
        });
    }
}

/// Protocol, broadcast or one node, its address, rate and sync.
fn way_out(ui: &mut Ui, bridge: &mut Bridge) {
    let width = ui.available_width();
    let protocols = [Protocol::ArtNet, Protocol::Sacn, Protocol::Usb];
    let at = protocols.iter().position(|p| *p == bridge.protocol).unwrap_or(0);
    if let Some(picked) = crate::widgets::segmented(ui, &["Art-Net", "sACN", "USB"], at, Some(width)) {
        // sACN names a universe by its number (1..=63999), where Art-Net's port 0 is the first
        if protocols[picked] == Protocol::Sacn && bridge.protocol != Protocol::Sacn {
            bridge.universes.iter_mut().for_each(|u| u.port = u.number);
        }
        // and back, so a round trip leaves each universe on the Art-Net port it started on
        if protocols[picked] == Protocol::ArtNet && bridge.protocol == Protocol::Sacn {
            bridge.universes.iter_mut().for_each(|u| u.port = u.number.saturating_sub(1) & 0x7fff);
        }
        bridge.protocol = protocols[picked];
    }
    let half = (width - 4.0) / 2.0;
    if bridge.protocol == Protocol::Usb {
        let current = bridge.device.clone().unwrap_or_else(|| "none".into());
        let ports = control::serial_ports();
        crate::widgets::picker(ui, "Interface", &current, width, |ui| {
            if ports.is_empty() {
                crate::menu::disabled(ui, "No serial port found", "", "Plug the interface in, then open this again.");
            }
            for port in &ports {
                if crate::menu::choice(ui, port, "", bridge.device.as_ref() == Some(port)) {
                    bridge.device = Some(port.clone());
                }
            }
        })
        .hint(ui, "lights-usb-device");
        Value::new("Rate", &mut bridge.rate, output::RATES).default(40.0).decimals(0).suffix(" Hz").show(ui, width).hint(ui, "lights-rate");
        crate::widgets::note(ui, "An Enttec DMX USB Pro or one that talks like it. It sends the bridge's first universe.");
        return;
    }
    if bridge.protocol == Protocol::Sacn {
        let mut priority = bridge.priority as f32;
        Value::new("Priority", &mut priority, 0.0..=200.0).integer().default(100.0).show(ui, width).hint(ui, "lights-priority");
        bridge.priority = priority.round() as u8;
    }
    let to_node = bridge.node.is_some() as usize;
    if let Some(picked) = crate::widgets::segmented(ui, &["Broadcast", "To node"], to_node, Some(width)) {
        bridge.node = (picked == 1).then(|| bridge.node.clone().unwrap_or_else(|| "2.0.0.10".into()));
    }
    if let Some(node) = &mut bridge.node {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(egui::RichText::new("Node").font(body(12.0)).color(MUTE));
            crate::widgets::field(ui, node, "2.0.0.10", ui.available_width()).hint(ui, "lights-node-address");
        });
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let rate = if bridge.protocol == Protocol::ArtNet { half } else { width };
        Value::new("Rate", &mut bridge.rate, output::RATES).default(40.0).decimals(0).suffix(" Hz").show(ui, rate).hint(ui, "lights-rate");
        // ArtSync is Art-Net's; sACN's sync universe is not used
        if bridge.protocol == Protocol::ArtNet
            && Button::new("Sync").toggle(bridge.sync).width(half).show(ui).hint(ui, "lights-sync").clicked()
        {
            bridge.sync = !bridge.sync;
        }
    });
}
