//! Echo (M1): each mapped target's value sent back to its source, so motor faders, LED rings and
//! OSC surfaces follow the show. Generic: a CC gets its value, a note its velocity, an OSC address a
//! float; no device profiles. What value a target holds is the caller's (the mappings); this keeps
//! what each source was last told or last sent, in wire units, so only a change goes out and a
//! value never goes back to the hand that just sent it.
use crate::input::{Event, Source};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};

/// The message that sets `source` to `value` (0..1) on a controller; None for a key or DMX, which
/// can't be told anything.
pub fn echo_message(source: &Source, value: f32) -> Option<Vec<u8>> {
    // NaN casts to 0, so a stray NaN sends 0 instead of nothing
    let seven = (value.clamp(0.0, 1.0) * 127.0).round() as u8;
    let status = |kind: u8, channel: u8| kind | (channel.clamp(1, 16) - 1);
    match source {
        Source::Cc { channel, number } => Some(vec![status(0xb0, *channel), *number, seven]),
        // a note-on of velocity 0 is note-off: a lit pad goes dark
        Source::Note { channel, number } => Some(vec![status(0x90, *channel), *number, seven]),
        Source::Osc(address) => {
            let message = rosc::OscMessage { addr: address.clone(), args: vec![rosc::OscType::Float(value.clamp(0.0, 1.0))] };
            rosc::encoder::encode(&rosc::OscPacket::Message(message)).ok()
        }
        Source::Key(_) | Source::Dmx { .. } => None,
    }
}

/// A value as a source can hold it: MIDI's 128 steps; OSC's float to 1/10000, since a value that
/// went through a mapping's range and back is a hair off what the hand sent.
fn level(source: &Source, value: f32) -> Option<u32> {
    let steps = match source {
        Source::Cc { .. } | Source::Note { .. } => 127.0,
        Source::Osc(_) => 10_000.0,
        Source::Key(_) | Source::Dmx { .. } => return None,
    };
    Some((value.clamp(0.0, 1.0) * steps).round() as u32)
}

/// How long after an echo the same value coming in is taken for that echo returned by a loopback
/// port (an IAC bus, ALSA's Midi Through, loopMIDI hand back all they are sent), not a hand. A
/// frame or two; a toggle pad pressed again this soon after it was let go loses that press.
const LOOPED: std::time::Duration = std::time::Duration::from_millis(100);

/// What each source holds, as last heard from it or sent to it. A value the hand just sent is held
/// already, so it never goes back; only where the target ended elsewhere (a stepped mapping, a
/// toggle pad let go, a pick-up refusal) is the source told at once.
#[derive(Default)]
pub struct Held {
    held: HashMap<Source, u32>,
    /// When each source was last sent its held value.
    sent: HashMap<Source, std::time::Instant>,
}

impl Held {
    /// A source sent `event`: it holds that value now. False when it is our own echo come back
    /// through a loopback port, which is then no input at all.
    pub fn heard(&mut self, event: &Event) -> bool {
        let Some(level) = level(&event.source, event.value) else { return true };
        let sent = self.sent.remove(&event.source).is_some_and(|at| at.elapsed() < LOOPED);
        if sent && self.held.get(&event.source) == Some(&level) {
            return false;
        }
        self.held.insert(event.source.clone(), level);
        true
    }

    /// The message to send `source` for its target's `value`, if that differs from what it holds;
    /// it is then taken as held.
    pub fn due(&mut self, source: &Source, value: f32) -> Option<Vec<u8>> {
        let level = level(source, value)?;
        if self.held.get(source) == Some(&level) {
            return None;
        }
        self.held.insert(source.clone(), level);
        self.sent.insert(source.clone(), std::time::Instant::now());
        echo_message(source, value)
    }

    /// Forget what every source holds, so the next round tells each its value again (a controller
    /// plugged in starts from nothing).
    pub fn forget(&mut self) {
        self.held.clear();
        self.sent.clear();
    }
}

/// Where echoes go: the MIDI outputs of the controllers listened to, and one OSC destination.
#[derive(Default)]
pub struct Echo {
    pub held: Held,
    /// Each open output with its port's name (`send_raw` picks by name).
    midi: Vec<(String, midir::MidiOutputConnection)>,
    osc: Option<(UdpSocket, SocketAddr)>,
}

impl Echo {
    /// Open the MIDI output of every input in `inputs` (as `listen_midi` lists them) that has one
    /// by the same name. Call on the main thread, after `listen_midi` (CoreMIDI's first client).
    /// shortcut: matched by exact name; Windows names some devices' outputs apart from their inputs
    /// ("MIDIIN2 (X)" / "MIDIOUT2 (X)"), match looser when such a controller shows up.
    pub fn open_midi(&mut self, inputs: &[String]) {
        self.midi.clear();
        self.held.forget();
        let Ok(scan) = midir::MidiOutput::new("Fraktvlizer") else { return };
        for port in scan.ports() {
            let Ok(name) = scan.port_name(&port) else { continue };
            if !inputs.contains(&name) {
                continue;
            }
            // connecting uses up the `MidiOutput`, so each port gets its own
            let Ok(output) = midir::MidiOutput::new("Fraktvlizer") else { continue };
            // an output another program holds just gets no echo
            if let Ok(connection) = output.connect(&port, "fraktvlizer-out") {
                self.midi.push((name, connection));
            }
        }
    }

    /// Send `message` as it is (a SysEx that puts a controller in a mode) to the outputs whose name holds
    /// `port`; false when none is open.
    pub fn send_raw(&mut self, port: &str, message: &[u8]) -> bool {
        let mut sent = false;
        for (_, output) in self.midi.iter_mut().filter(|(name, _)| name.contains(port)) {
            sent |= output.send(message).is_ok();
        }
        sent
    }

    /// Send OSC echoes to `to` ("host:port"); empty turns them off.
    pub fn osc_to(&mut self, to: &str) -> Result<(), String> {
        self.osc = None;
        let to = to.trim();
        if to.is_empty() {
            return Ok(());
        }
        let address = std::net::ToSocketAddrs::to_socket_addrs(to)
            .map_err(|e| format!("{to}: {e}"))?
            .next()
            .ok_or_else(|| format!("{to}: no such host"))?;
        let socket = UdpSocket::bind(if address.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).map_err(|e| e.to_string())?;
        self.osc = Some((socket, address));
        Ok(())
    }

    /// Whether any echo can go out at all, so the caller can skip reading the targets.
    pub fn open(&self) -> bool {
        !self.midi.is_empty() || self.osc.is_some()
    }

    /// Tell `source` its target's `value` if it changed. Never waits: a UDP send and a MIDI write.
    pub fn send(&mut self, source: &Source, value: f32) {
        let midi = matches!(source, Source::Cc { .. } | Source::Note { .. });
        if (midi && self.midi.is_empty()) || (matches!(source, Source::Osc(_)) && self.osc.is_none()) {
            return;
        }
        let Some(message) = self.held.due(source, value) else { return };
        if midi {
            // shortcut: every controller listened to gets it, since a mapping names no device; a
            // second controller using the same CC hears the first's echo
            for (_, output) in &mut self.midi {
                let _ = output.send(&message);
            }
        } else if let Some((socket, address)) = &self.osc {
            let _ = socket.send_to(&message, address);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_become_the_messages_controllers_read() {
        let cc = Source::Cc { channel: 1, number: 20 };
        assert_eq!(echo_message(&cc, 1.0), Some(vec![0xb0, 20, 127]));
        assert_eq!(echo_message(&Source::Cc { channel: 16, number: 7 }, 0.5), Some(vec![0xbf, 7, 64]));
        assert_eq!(echo_message(&Source::Note { channel: 2, number: 36 }, 0.0), Some(vec![0x91, 36, 0]));
        assert_eq!(echo_message(&cc, 2.0), echo_message(&cc, 1.0));
        assert_eq!(echo_message(&Source::Key("B".into()), 1.0), None);
        assert_eq!(echo_message(&Source::Dmx { channel: 1 }, 1.0), None);
        // what comes back in reads as the value sent
        let osc = echo_message(&Source::Osc("/master".into()), 0.25).unwrap();
        let events = crate::input::osc_events(&osc);
        assert_eq!((events[0].source.clone(), events[0].value), (Source::Osc("/master".into()), 0.25));
        let midi = echo_message(&cc, 0.5).unwrap();
        assert_eq!(crate::input::midi_event(&midi).unwrap().source, cc);
    }

    #[test]
    fn only_changes_go_out_and_never_back_to_the_hand() {
        let cc = Source::Cc { channel: 1, number: 1 };
        let mut held = Held::default();
        assert_eq!(held.due(&cc, 0.5), Some(vec![0xb0, 1, 64]));
        assert_eq!(held.due(&cc, 0.5), None, "unchanged");
        assert_eq!(held.due(&cc, 0.502), None, "the same 7-bit step");
        assert_eq!(held.due(&cc, 0.6), Some(vec![0xb0, 1, 76]));

        // the hand moves the knob: the value it sent is never echoed back
        held.heard(&Event::new(cc.clone(), 0.3));
        assert_eq!(held.due(&cc, 0.3), None, "the knob already holds it");
        // a target that landed elsewhere (a stepped mapping) is told where it is
        held.heard(&Event::new(cc.clone(), 0.31));
        assert_eq!(held.due(&cc, 0.25), Some(vec![0xb0, 1, 32]));
        // a toggle pad let go (note-off) while its target stays on lights again
        let pad = Source::Note { channel: 10, number: 36 };
        held.heard(&Event::new(pad.clone(), 1.0));
        assert_eq!(held.due(&pad, 1.0), None);
        held.heard(&Event::new(pad.clone(), 0.0));
        assert_eq!(held.due(&pad, 1.0), Some(vec![0x99, 36, 127]));
        // a loopback port hands that echo straight back: no input, so the toggle doesn't flip
        assert!(!held.heard(&Event::new(pad.clone(), 1.0)));
        // once only: the next press is the hand's
        assert!(held.heard(&Event::new(pad.clone(), 1.0)));

        // OSC through a range and back is a hair off what the hand sent: still not echoed
        let fader = Source::Osc("/fader".into());
        assert!(held.heard(&Event::new(fader.clone(), 0.3)));
        assert_eq!(held.due(&fader, 0.300_001), None);
        assert!(held.due(&fader, 0.31).is_some());

        held.forget();
        assert_eq!(held.due(&cc, 0.8), Some(vec![0xb0, 1, 102]), "a fresh controller is told again");
    }

    #[test]
    fn osc_echoes_reach_the_address_typed() {
        let surface = UdpSocket::bind("127.0.0.1:0").unwrap();
        surface.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let mut echo = Echo::default();
        assert!(echo.osc_to("not a host").is_err());
        echo.osc_to(&surface.local_addr().unwrap().to_string()).unwrap();
        assert!(echo.open());
        let fader = Source::Osc("/fader".into());
        echo.send(&fader, 0.75);
        echo.send(&fader, 0.75); // unchanged: nothing
        echo.send(&Source::Cc { channel: 1, number: 1 }, 0.5); // no MIDI output: nothing
        let mut packet = [0; 1024];
        let size = surface.recv(&mut packet).unwrap();
        let events = crate::input::osc_events(&packet[..size]);
        assert_eq!((events[0].source.clone(), events[0].value), (fader, 0.75));
        surface.set_read_timeout(Some(std::time::Duration::from_millis(200))).unwrap();
        assert!(surface.recv(&mut packet).is_err(), "sent once");
        echo.osc_to("").unwrap();
        assert!(!echo.open());
    }

    /// The loopback check without a controller: a virtual MIDI destination stands in for one with
    /// an output, and gets the CC. Ignored: it needs CoreMIDI or ALSA.
    #[cfg(unix)]
    #[test]
    #[ignore]
    fn midi_echoes_reach_a_controller_with_an_output() {
        use midir::os::unix::VirtualInput;
        let name = "Fraktvlizer echo test";
        let (heard, got) = std::sync::mpsc::channel();
        let input = midir::MidiInput::new("echo test").unwrap();
        let _port = input.create_virtual(name, move |_, bytes, _| heard.send(bytes.to_vec()).unwrap(), ()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut echo = Echo::default();
        echo.open_midi(&[name.to_string()]);
        assert!(echo.open(), "found the destination by its name");
        echo.send(&Source::Cc { channel: 3, number: 7 }, 1.0);
        assert_eq!(got.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), vec![0xb2, 7, 127]);
    }
}
