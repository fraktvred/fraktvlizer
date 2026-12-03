//! Control input from outside: MIDI and OSC. Each incoming message becomes
//! an `Event`, a source and a value 0..1, sent down a channel; what an event
//! does (the mappings) is the caller's business, as is the keyboard, which
//! the UI toolkit delivers. Parsing is apart from listening so it can be
//! tested without a device.
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

/// Where a control value comes from: what a mapping listens to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Source {
    /// A MIDI controller (knob, fader). Channels count from 1, as controllers label them.
    Cc { channel: u8, number: u8 },
    /// A MIDI note (pad, key).
    Note { channel: u8, number: u8 },
    /// An OSC address, e.g. `/fraktvlizer/master`.
    Osc(String),
    /// A key of the computer keyboard, by the UI toolkit's name for it.
    Key(String),
    /// A channel (1..=512) of a lighting desk's universe, received over Art-Net (DMX in, Lights M9).
    Dmx { channel: u16 },
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Source::Cc { channel, number } => write!(f, "MIDI ch {channel} CC {number}"),
            Source::Note { channel, number } => {
                let name = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][(number % 12) as usize];
                write!(f, "MIDI ch {channel} note {name}{}", *number as i32 / 12 - 1)
            }
            Source::Osc(address) => write!(f, "OSC {address}"),
            Source::Key(key) => write!(f, "Key {key}"),
            Source::Dmx { channel } => write!(f, "DMX ch {channel}"),
        }
    }
}

/// A source reporting a value: 0..1 for knobs and faders; 1 for a pad or key
/// going down and 0 for it coming up.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub source: Source,
    pub value: f32,
    /// What sent it: a MIDI input's name, "OSC" or "Keyboard"; empty when not known.
    pub device: String,
}

impl Event {
    pub fn new(source: Source, value: f32) -> Event {
        Event { source, value, device: String::new() }
    }
}

/// Called after an event is sent, so the receiver can wake up and handle it at once.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The event in one MIDI message, if it is a controller or a note.
/// A note's velocity is ignored: a soft hit triggers like a hard one.
pub fn midi_event(bytes: &[u8]) -> Option<Event> {
    let [status, number, value, ..] = *bytes else { return None };
    let channel = (status & 0x0f) + 1;
    match status & 0xf0 {
        0xb0 => Some(Event::new(Source::Cc { channel, number }, value as f32 / 127.0)),
        // a note-on with velocity 0 is how many devices send note-off
        0x90 => Some(Event::new(Source::Note { channel, number }, if value > 0 { 1.0 } else { 0.0 })),
        0x80 => Some(Event::new(Source::Note { channel, number }, 0.0)),
        _ => None,
    }
}

/// The events in one OSC packet: one per message, bundles unpacked. The
/// value is the first argument if it is a number or a boolean, clamped to
/// 0..1; a message without one counts as a press (1).
pub fn osc_events(packet: &[u8]) -> Vec<Event> {
    fn unpack(packet: rosc::OscPacket, events: &mut Vec<Event>) {
        match packet {
            rosc::OscPacket::Bundle(bundle) => {
                for inner in bundle.content {
                    unpack(inner, events);
                }
            }
            rosc::OscPacket::Message(message) => {
                let value = match message.args.first() {
                    Some(rosc::OscType::Float(value)) => *value,
                    Some(rosc::OscType::Double(value)) => *value as f32,
                    Some(rosc::OscType::Int(value)) => *value as f32,
                    Some(rosc::OscType::Bool(value)) => {
                        if *value {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    _ => 1.0,
                };
                // a NaN passes `clamp`, and in a parameter it makes the saved show unloadable
                if value.is_nan() {
                    return;
                }
                events.push(Event { device: "OSC".into(), ..Event::new(Source::Osc(message.addr), value.clamp(0.0, 1.0)) });
            }
        }
    }
    let mut events = Vec::new();
    if let Ok((_, packet)) = rosc::decoder::decode_udp(packet) {
        unpack(packet, &mut events);
    }
    events
}

/// Appended to the name of a MIDI input that could not be opened (`listen_midi`).
pub const BUSY: &str = " (in use by another program)";
/// Appended to the name of a MIDI input left out in Settings › MIDI devices (`listen_midi`).
pub const OFF: &str = " (off in Settings)";

/// A MIDI input's name without what `listen_midi` appended (`BUSY`, `OFF`).
pub fn device_name(listed: &str) -> &str {
    listed.strip_suffix(BUSY).or_else(|| listed.strip_suffix(OFF)).unwrap_or(listed)
}

/// Listen to every MIDI input connected right now but those named in `off`. Returns the
/// connections, which must be kept alive, and the names of all inputs (`OFF` after those left
/// out). Called again to rescan: drop the old connections first.
pub fn listen_midi(
    events: Sender<Event>,
    wake: Wake,
    off: &[String],
) -> Result<(Vec<midir::MidiInputConnection<()>>, Vec<String>), String> {
    let scan = midir::MidiInput::new("Fraktvlizer").map_err(|e| e.to_string())?;
    let (mut connections, mut names) = (Vec::new(), Vec::new());
    for port in scan.ports() {
        let name = scan.port_name(&port).unwrap_or_else(|_| "MIDI input".into());
        if off.contains(&name) {
            names.push(format!("{name}{OFF}"));
            continue;
        }
        // connecting uses up the `MidiInput`, so each port gets its own
        let input = midir::MidiInput::new("Fraktvlizer").map_err(|e| e.to_string())?;
        let (events, wake, device) = (events.clone(), wake.clone(), name.clone());
        let connected = input.connect(
            &port,
            "fraktvlizer-in",
            move |_, bytes, _| {
                if let Some(event) = midi_event(bytes) {
                    let _ = events.send(Event { device: device.clone(), ..event });
                    wake();
                }
            },
            (),
        );
        // An input another program holds is skipped, not fatal, but listed so the person knows why
        // it does nothing: on Windows (WinMM) only one program at a time can open a MIDI input.
        match connected {
            Ok(connection) => {
                connections.push(connection);
                names.push(name);
            }
            Err(_) => names.push(format!("{name}{BUSY}")),
        }
    }
    Ok((connections, names))
}

/// Watch the MIDI inputs on a thread of its own: the flag goes up (and `wake` is called) whenever
/// the list of inputs changes, so the UI can `listen_midi` again and a controller plugged in or
/// out while the app runs works without Rescan. Start it after the first `listen_midi`: on macOS
/// CoreMIDI updates its list on the run loop of the thread that made the process's first client,
/// which must be the main thread, not this one.
pub fn watch_midi(wake: Wake) -> Arc<AtomicBool> {
    let changed = Arc::new(AtomicBool::new(false));
    let flag = changed.clone();
    let names = |scan: &midir::MidiInput| -> Vec<String> { scan.ports().iter().filter_map(|port| scan.port_name(port).ok()).collect() };
    let started = std::thread::Builder::new().name("midi-watch".into()).spawn(move || {
        let Ok(scan) = midir::MidiInput::new("Fraktvlizer watch") else { return };
        let mut known = names(&scan);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = names(&scan);
            if now != known {
                known = now;
                flag.store(true, Ordering::Relaxed);
                wake();
            }
        }
    });
    // without the thread, Rescan MIDI still works
    drop(started);
    changed
}

/// An OSC listener; dropping it stops it within a quarter of a second, so the port can change.
pub struct Osc(Arc<AtomicBool>);

impl Drop for Osc {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Listen for OSC over UDP on `port`, on a thread of its own, until the returned `Osc` is dropped:
/// from this computer only when `local` (so a phone on the venue's network can't drive the show),
/// else from the whole network.
pub fn listen_osc(port: u16, local: bool, events: Sender<Event>, wake: Wake) -> Result<Osc, String> {
    let socket = UdpSocket::bind((if local { "127.0.0.1" } else { "0.0.0.0" }, port)).map_err(|e| e.to_string())?;
    socket.set_read_timeout(Some(std::time::Duration::from_millis(250))).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::Builder::new()
        .name("osc".into())
        .spawn(move || {
            let mut packet = [0; rosc::decoder::MTU];
            while !stopped.load(Ordering::Relaxed) {
                // a timeout only gives the loop a chance to see the stop flag
                let Ok((size, _)) = socket.recv_from(&mut packet) else { continue };
                for event in osc_events(&packet[..size]) {
                    if events.send(event).is_err() {
                        return;
                    }
                }
                wake();
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Osc(stop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_and_osc_messages_become_events() {
        let event = |source, value| Some(Event::new(source, value));
        assert_eq!(midi_event(&[0xb0, 20, 127]), event(Source::Cc { channel: 1, number: 20 }, 1.0));
        assert_eq!(midi_event(&[0xb3, 21, 0]), event(Source::Cc { channel: 4, number: 21 }, 0.0));
        assert_eq!(midi_event(&[0x90, 36, 12]), event(Source::Note { channel: 1, number: 36 }, 1.0)); // a soft hit still triggers
        assert_eq!(midi_event(&[0x90, 36, 0]), event(Source::Note { channel: 1, number: 36 }, 0.0));
        assert_eq!(midi_event(&[0x81, 36, 64]), event(Source::Note { channel: 2, number: 36 }, 0.0));
        assert_eq!((midi_event(&[0xf8]), midi_event(&[0xe0, 0, 64])), (None, None)); // clock and pitch bend are not mapped
        assert_eq!(Source::Note { channel: 1, number: 36 }.to_string(), "MIDI ch 1 note C2");

        let message = |addr: &str, args| rosc::OscPacket::Message(rosc::OscMessage { addr: addr.into(), args });
        let bundle = rosc::OscPacket::Bundle(rosc::OscBundle {
            timetag: (0, 1).into(),
            content: vec![
                message("/master", vec![rosc::OscType::Float(0.25)]),
                message("/big", vec![rosc::OscType::Int(7)]),
                message("/go", vec![]),
            ],
        });
        let events = osc_events(&rosc::encoder::encode(&bundle).unwrap());
        let got: Vec<(String, f32)> = events.iter().map(|event| (event.source.to_string(), event.value)).collect();
        assert_eq!(got, [("OSC /master".to_string(), 0.25), ("OSC /big".to_string(), 1.0), ("OSC /go".to_string(), 1.0)]);
        assert_eq!(osc_events(b"not osc"), vec![]);
        assert_eq!(osc_events(&rosc::encoder::encode(&message("/nan", vec![rosc::OscType::Float(f32::NAN)])).unwrap()), vec![]);
    }
}

#[cfg(test)]
mod osc_tests {
    use super::*;

    /// What `listen_midi` appends to a name comes off again, so Settings stores the device's own name.
    #[test]
    fn a_listed_midi_input_has_its_own_name_under_the_notes() {
        assert_eq!(device_name(&format!("Launchpad{BUSY}")), "Launchpad");
        assert_eq!(device_name(&format!("DJM-900{OFF}")), "DJM-900");
        assert_eq!(device_name("APC40"), "APC40");
    }

    /// A listener stops when dropped, so another can take the same port.
    #[test]
    fn an_osc_listener_lets_go_of_its_port() {
        let (events, received) = std::sync::mpsc::channel();
        let port = 47_911;
        let first = listen_osc(port, true, events.clone(), Arc::new(|| {})).unwrap();
        drop(first);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let _second = listen_osc(port, true, events, Arc::new(|| {})).expect("the port is free again");
        let message =
            rosc::encoder::encode(&rosc::OscPacket::Message(rosc::OscMessage { addr: "/x".into(), args: vec![rosc::OscType::Float(0.5)] }))
                .unwrap();
        UdpSocket::bind("127.0.0.1:0").unwrap().send_to(&message, ("127.0.0.1", port)).unwrap();
        let event = received.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert_eq!((event.source, event.device), (Source::Osc("/x".into()), "OSC".to_string()));
    }
}
