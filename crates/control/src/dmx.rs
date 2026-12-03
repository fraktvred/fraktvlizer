//! DMX over the network: the one Art-Net socket (UDP 6454 sends and receives every Art-Net packet, so a
//! process has one) and its "dmx-net" thread. The output crate hands it universes through the UI's sink;
//! sending never waits on the network: a full queue drops the frame, a failed send is an error to show.
use crate::{artnet, lock, sacn};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};

/// Frames waiting for the thread: a few, since only the newest look matters.
const QUEUE: usize = 8;

/// What the "dmx-net" thread has done, for the status bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DmxStatus {
    /// Packets sent since it started.
    pub sent: u64,
    /// Frames dropped because the thread was behind.
    pub dropped: u64,
    /// The last send's error, cleared by the next that works.
    pub error: Option<String>,
    /// The socket's own address; None when none could be bound (`error` says why).
    pub bound: Option<SocketAddr>,
    /// Set by whoever shows the nodes (the Bridge view's Find nodes): the next send also polls.
    pub find: bool,
    /// When the last poll went out; the nodes that answered since, one per address, ports merged.
    pub asked: Option<std::time::Instant>,
    pub nodes: Vec<artnet::Node>,
    /// DMX in: the desk's universe as last received on the input's port, and who sent it.
    pub desk: Option<([u8; 512], [u8; 4])>,
    /// The sACN priority the desk's universe plays at (the highest source wins); None over Art-Net.
    pub desk_priority: Option<u8>,
}

/// Where a desk sends DMX in: an Art-Net port address, or an sACN universe (1..=63999). Saved in the
/// mappings file: Art-Net as the bare number older files hold, sACN as `{"sacn": n}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum DeskPort {
    ArtNet(u16),
    Sacn { sacn: u16 },
}

/// Where DMX in goes: the port it listens to and the app's event channel.
#[derive(Clone)]
pub struct DmxIn {
    pub port: DeskPort,
    pub events: std::sync::mpsc::Sender<crate::Event>,
    pub wake: crate::Wake,
}

/// The input as "dmx-in" keeps it: the last value of each channel, so only changes become events.
struct Listening {
    to: DmxIn,
    /// None until the first frame, which is the baseline: a fader already up at start must not act as a
    /// press (a toggle mapped to it would flip with nobody touching the desk).
    last: Option<[u8; 512]>,
}

/// The "dmx-net" thread's status, shared with whoever shows it.
pub type SharedDmxStatus = Arc<Mutex<DmxStatus>>;

struct Out {
    to: SocketAddr,
    universes: Vec<(u16, [u8; 512])>,
    sync: bool,
    /// sACN instead of Art-Net: the priority, and the node (None: each universe's multicast group).
    sacn: Option<(u8, Option<IpAddr>)>,
}

/// This source's sACN component id. shortcut: fixed for every copy of the app (receivers tell two
/// apps on one network apart by it); make it per computer if two ever share a network.
const CID: [u8; 16] = *b"fraktvlizer-sacn";
const SOURCE_NAME: &str = "Fraktvlizer";
/// How often sACN universe discovery is sent (E1.31: every 10 s).
const DISCOVERY_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// The running Art-Net side; dropping it stops the thread.
pub struct Dmx {
    out: SyncSender<Out>,
    status: Arc<Mutex<DmxStatus>>,
    /// The socket again, for polls, and the "dmx-in" thread's go-on flag (dropping stops it).
    poller: Option<UdpSocket>,
    alive: Arc<AtomicBool>,
    input: Arc<Mutex<Option<Listening>>>,
    /// The "sacn-in" thread's go-on flag while DMX in listens to an sACN universe.
    sacn_in: Mutex<Option<Arc<AtomicBool>>>,
}

impl Drop for Dmx {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        if let Some(sacn) = lock(&self.sacn_in).as_ref() {
            sacn.store(false, Ordering::Relaxed);
        }
    }
}

/// How long "dmx-in" waits for a packet before it looks whether it should stop.
const LISTEN: std::time::Duration = std::time::Duration::from_millis(250);

impl Dmx {
    /// Bind Art-Net's port and start the thread. With the port taken (another Art-Net program on this
    /// computer) it sends from any free port: nodes take ArtDmx from anywhere, only replies need 6454.
    pub fn open() -> Dmx {
        Dmx::reporting(Default::default())
    }

    /// As `open`, writing what it does into `status`, which the UI holds from before the first light
    /// is sent (the DMX lamp turns red on an error).
    pub fn reporting(status: SharedDmxStatus) -> Dmx {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, artnet::PORT)).or_else(|_| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)));
        let find = lock(&status).find;
        *lock(&status) = DmxStatus {
            bound: socket.as_ref().ok().and_then(|s| s.local_addr().ok()),
            error: socket.as_ref().err().map(|e| format!("Art-Net: {e}")),
            find,
            ..DmxStatus::default()
        };
        let (out, receiver) = sync_channel::<Out>(QUEUE);
        let alive = Arc::new(AtomicBool::new(true));
        let input: Arc<Mutex<Option<Listening>>> = Default::default();
        let mut poller = None;
        if let Ok(socket) = socket {
            let _ = socket.set_broadcast(true);
            if let Ok(listening) = socket.try_clone() {
                let (shared, alive, input) = (status.clone(), alive.clone(), input.clone());
                let _ = listening.set_read_timeout(Some(LISTEN));
                let started = std::thread::Builder::new().name("dmx-in".into()).spawn(move || listen_loop(listening, shared, alive, input));
                if let Err(e) = started {
                    lock(&status).error = Some(e.to_string());
                }
            }
            poller = socket.try_clone().ok();
            let shared = status.clone();
            let started = std::thread::Builder::new().name("dmx-net".into()).spawn(move || send_loop(socket, receiver, shared));
            if let Err(e) = started {
                lock(&status).error = Some(e.to_string());
            }
        }
        Dmx { out, status, poller, alive, input, sacn_in: Mutex::new(None) }
    }

    /// Listen to a desk on `to.port` (DMX in), or stop with None. Changed channels become events.
    /// Art-Net comes on the one Art-Net socket's "dmx-in" thread; an sACN universe gets a "sacn-in"
    /// thread of its own on UDP 5568, joined to the universe's multicast group.
    pub fn listen_dmx(&self, to: Option<DmxIn>) {
        let mut input = lock(&self.input);
        let universe = match (to, input.as_mut()) {
            (Some(to), Some(kept)) if kept.to.port == to.port => {
                kept.to = to;
                return;
            }
            (to, _) => {
                let universe = to.as_ref().and_then(|to| if let DeskPort::Sacn { sacn } = to.port { Some(sacn) } else { None });
                *input = to.map(|to| Listening { to, last: None });
                universe
            }
        };
        drop(input);
        {
            let mut status = lock(&self.status);
            (status.desk, status.desk_priority) = (None, None);
            status.report("sACN in", None);
        }
        let mut sacn_in = lock(&self.sacn_in);
        if let Some(old) = sacn_in.take() {
            old.store(false, Ordering::Relaxed);
        }
        let Some(universe) = universe else { return };
        let alive = Arc::new(AtomicBool::new(true));
        let (status, input, going) = (self.status.clone(), self.input.clone(), alive.clone());
        let started = std::thread::Builder::new().name("sacn-in".into()).spawn(move || sacn_loop(universe, status, going, input));
        if let Err(e) = started {
            lock(&self.status).report("sACN in", Some(format!("sACN in: {e}")));
        }
        *sacn_in = Some(alive);
    }

    /// Ask every Art-Net node to say who it is, when the status asks (`DmxStatus::find`): the answers
    /// replace the node list as they come. Never waits.
    fn poll_if_asked(&self) {
        let mut status = lock(&self.status);
        if !std::mem::take(&mut status.find) {
            return;
        }
        (status.asked, status.nodes) = (Some(std::time::Instant::now()), Vec::new());
        if let Some(socket) = &self.poller
            && let Err(e) = socket.send_to(&artnet::art_poll(), (Ipv4Addr::BROADCAST, artnet::PORT))
        {
            status.error = Some(format!("Art-Net poll: {e}"));
        }
    }

    /// Send universes (port address, channels) as ArtDmx to `node`, or broadcast with None; an ArtSync
    /// after them when `sync`.
    pub fn send_artnet(&self, node: Option<IpAddr>, universes: &[(u16, [u8; 512])], sync: bool) {
        let ip = node.unwrap_or(IpAddr::V4(Ipv4Addr::BROADCAST));
        self.poll_if_asked();
        self.send_to(SocketAddr::new(ip, artnet::PORT), universes, sync);
    }

    pub(crate) fn send_to(&self, to: SocketAddr, universes: &[(u16, [u8; 512])], sync: bool) {
        self.queue(Out { to, universes: universes.to_vec(), sync, sacn: None });
    }

    /// Send universes (sACN universe numbers 1..=63999, channels) as E1.31 data at `priority` (0..=200),
    /// to `node` or each universe's multicast group, from the same thread and socket as Art-Net.
    pub fn send_sacn(&self, node: Option<IpAddr>, universes: &[(u16, [u8; 512])], priority: u8) {
        let to = SocketAddr::new(node.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)), sacn::PORT);
        self.queue(Out { to, universes: universes.to_vec(), sync: false, sacn: Some((priority, node)) });
    }

    fn queue(&self, out: Out) {
        if self.out.try_send(out).is_err() {
            lock(&self.status).dropped += 1;
        }
    }

    pub fn status(&self) -> DmxStatus {
        lock(&self.status).clone()
    }
}

impl DmxStatus {
    /// Set an error, or clear the last one only when it was this way out's (`way` starts its message):
    /// Art-Net, sACN and each USB interface share the one slot, and one working must not hide another failing.
    pub(crate) fn report(&mut self, way: &str, error: Option<String>) {
        match error {
            Some(error) => self.error = Some(error),
            None if self.error.as_deref().is_some_and(|e| e.starts_with(way)) => self.error = None,
            None => {}
        }
    }
}

/// "dmx-in": what comes in on the Art-Net socket. ArtPollReplies join the node list (a node with more
/// than four ports answers once per four, so ports of the same address are merged); ArtDmx on DMX in's
/// port becomes an event per channel that changed (a desk sends 44 frames a second whether anything
/// moved or not, and the Control workspace's readouts freeze between inputs on purpose).
fn listen_loop(socket: UdpSocket, status: Arc<Mutex<DmxStatus>>, alive: Arc<AtomicBool>, input: Arc<Mutex<Option<Listening>>>) {
    let mut packet = [0u8; 1024];
    while alive.load(Ordering::Relaxed) {
        let Ok((size, from)) = socket.recv_from(&mut packet) else { continue };
        if let Some(dmx) = artnet::parse_dmx(&packet[..size]) {
            let mut input = lock(&input);
            let Some(listening) = input.as_mut().filter(|l| l.to.port == DeskPort::ArtNet(dmx.port)) else { continue };
            let mut channels = [0u8; 512];
            channels[..dmx.data.len()].copy_from_slice(&dmx.data);
            {
                let mut status = lock(&status);
                (status.desk, status.desk_priority) = (Some((channels, v4(from))), None);
            }
            listening.take(channels);
            continue;
        }
        if let Some(node) = artnet::parse_poll_reply(&packet[..size]) {
            let mut status = lock(&status);
            match status.nodes.iter_mut().find(|n| n.ip == node.ip) {
                Some(known) => {
                    for (kept, new) in [(&mut known.ports_out, node.ports_out), (&mut known.ports_in, node.ports_in)] {
                        for port in new {
                            if !kept.contains(&port) {
                                kept.push(port);
                            }
                        }
                    }
                }
                None => status.nodes.push(node),
            }
        }
    }
}

/// The sender's IPv4 address, for the desk panel; 0.0.0.0 over IPv6.
fn v4(from: SocketAddr) -> [u8; 4] {
    match from.ip() {
        IpAddr::V4(v4) => v4.octets(),
        IpAddr::V6(_) => [0; 4],
    }
}

impl Listening {
    /// A frame of the desk's universe: each channel that changed since the last becomes an event; the
    /// first frame is the baseline only.
    fn take(&mut self, channels: [u8; 512]) {
        let Some(last) = self.last.as_mut() else {
            self.last = Some(channels);
            return;
        };
        let mut moved = false;
        for (at, (&now, last)) in channels.iter().zip(last.iter_mut()).enumerate() {
            if now != *last {
                *last = now;
                let event = crate::Event {
                    source: crate::Source::Dmx { channel: at as u16 + 1 },
                    value: now as f32 / 255.0,
                    device: "DMX in".into(),
                };
                moved |= self.to.events.send(event).is_ok();
            }
        }
        if moved {
            (self.to.wake)();
        }
    }
}

/// "sacn-in": DMX in from an sACN universe. Binds UDP 5568 (every sACN receiver's port) and joins the
/// universe's multicast group (sources unicasting here arrive too); its sources are merged by priority
/// (`sacn::Merge`). With 5568 taken by another program on this computer it says so and ends.
fn sacn_loop(universe: u16, status: Arc<Mutex<DmxStatus>>, alive: Arc<AtomicBool>, input: Arc<Mutex<Option<Listening>>>) {
    // a universe changed a moment ago: the thread before still holds 5568 until its read times out
    // (`LISTEN`), so the bind is tried for a while before it counts as another program's
    let tries = 4 * LISTEN.as_millis() as u64 / 50;
    let mut bound = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, sacn::PORT));
    for _ in 0..tries {
        if bound.is_ok() || !alive.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        bound = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, sacn::PORT));
    }
    let socket = match bound {
        Ok(socket) => socket,
        Err(e) => {
            let why = format!("sACN in: UDP {} is taken by another program on this computer ({e})", sacn::PORT);
            return lock(&status).report("sACN in", Some(why));
        }
    };
    // without the group only unicast reaches it; say why, and listen anyway
    // shortcut: joined on the interface the system picks (the default route's), so a desk on a second
    // network card without a gateway is heard by unicast only; join every interface once a crate
    // lists them (none in the lockfile), as the sender's own multicast also leaves by that one card
    if let Err(e) = socket.join_multicast_v4(&sacn::multicast_address(universe), &Ipv4Addr::UNSPECIFIED) {
        lock(&status).report("sACN in", Some(format!("sACN in: can't join universe {universe}'s group ({e})")));
    }
    let _ = socket.set_read_timeout(Some(LISTEN));
    let mut merge = sacn::Merge::default();
    let mut packet = [0u8; 1144];
    while alive.load(Ordering::Relaxed) {
        let Ok((size, from)) = socket.recv_from(&mut packet) else { continue };
        let Some(dmx) = sacn::parse_data(&packet[..size]).filter(|dmx| dmx.universe == universe) else { continue };
        let Some((channels, priority)) = merge.take(&dmx, std::time::Instant::now()) else { continue };
        // told to stop while this packet came: the status is another port's by now
        if !alive.load(Ordering::Relaxed) {
            break;
        }
        {
            let mut status = lock(&status);
            (status.desk, status.desk_priority) = (Some((channels, v4(from))), Some(priority));
        }
        let mut input = lock(&input);
        if let Some(listening) = input.as_mut().filter(|l| l.to.port == (DeskPort::Sacn { sacn: universe })) {
            listening.take(channels);
        }
    }
}

fn send_loop(socket: UdpSocket, receiver: Receiver<Out>, status: Arc<Mutex<DmxStatus>>) {
    // per port address: 1..=255, 0 would turn the node's reordering off
    let mut sequences: std::collections::HashMap<u16, u8> = std::collections::HashMap::new();
    let mut sacn_sequences: std::collections::HashMap<u16, u8> = std::collections::HashMap::new();
    let mut discovered: Option<std::time::Instant> = None;
    while let Ok(out) = receiver.recv() {
        let mut result = Ok(());
        let mut sent = 0;
        if let Some((priority, node)) = out.sacn {
            for (universe, channels) in &out.universes {
                let universe = (*universe).clamp(1, 63999);
                let sequence = sacn_sequences.entry(universe).or_insert(0);
                *sequence = sequence.wrapping_add(1);
                let to = SocketAddr::new(node.unwrap_or(IpAddr::V4(sacn::multicast_address(universe))), sacn::PORT);
                match socket.send_to(&sacn::data_packet(CID, SOURCE_NAME, priority, *sequence, universe, channels), to) {
                    Ok(_) => sent += 1,
                    Err(e) => result = Err(e),
                }
            }
            if discovered.is_none_or(|at| at.elapsed() >= DISCOVERY_EVERY) {
                discovered = Some(std::time::Instant::now());
                let list: Vec<u16> = out.universes.iter().map(|(u, _)| (*u).clamp(1, 63999)).collect();
                let to = SocketAddr::new(IpAddr::V4(sacn::multicast_address(sacn::DISCOVERY_UNIVERSE)), sacn::PORT);
                let _ = socket.send_to(&sacn::discovery_packet(CID, SOURCE_NAME, 0, 0, &list), to);
            }
            let mut status = lock(&status);
            status.sent += sent;
            // "sACN:", not "sACN": a send that works must not clear DMX in's "sACN in" trouble
            status.report("sACN:", result.err().map(|e| format!("sACN: {e}")));
            continue;
        }
        for (port, channels) in &out.universes {
            let sequence = sequences.entry(*port).or_insert(0);
            *sequence = sequence.wrapping_add(1).max(1);
            match socket.send_to(&artnet::art_dmx(*sequence, *port, channels), out.to) {
                Ok(_) => sent += 1,
                Err(e) => result = Err(e),
            }
        }
        if out.sync && !out.universes.is_empty() {
            match socket.send_to(&artnet::art_sync(), out.to) {
                Ok(_) => sent += 1,
                Err(e) => result = Err(e),
            }
        }
        let mut status = lock(&status);
        status.sent += sent;
        status.report("Art-Net", result.err().map(|e| format!("Art-Net to {}: {e}", out.to.ip())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the thread sends arrives as ArtDmx, then ArtSync, at a socket on this computer.
    #[test]
    fn universes_arrive_as_art_dmx_and_sync() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let dmx = Dmx::open();
        let mut channels = [0u8; 512];
        channels[..3].copy_from_slice(&[255, 10, 20]);
        dmx.send_to(listener.local_addr().unwrap(), &[(0x0001, channels)], true);
        let mut packet = [0u8; 600];
        let (size, _) = listener.recv_from(&mut packet).unwrap();
        let got = artnet::parse_dmx(&packet[..size]).expect("an ArtDmx");
        assert_eq!((got.port, got.sequence, &got.data[..3], got.data.len()), (1, 1, &[255, 10, 20][..], 512));
        let (size, _) = listener.recv_from(&mut packet).unwrap();
        assert_eq!(&packet[..size], &artnet::art_sync()[..]);
    }

    /// A send that fails is said in the status, and sending never waits on the thread.
    /// A node's ArtPollReply arriving at the socket joins the node list, and a second reply of the same
    /// address adds its ports to it; Find asked before the socket opened is kept.
    #[test]
    fn a_poll_reply_joins_the_node_list() {
        let status: SharedDmxStatus = Default::default();
        lock(&status).find = true;
        let dmx = Dmx::reporting(status.clone());
        assert!(dmx.status().find, "an ask from before the socket opened is kept");
        let port = dmx.status().bound.expect("a socket").port();
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut second = artnet::tests::reply();
        second[190] = 3;
        for packet in [artnet::tests::reply(), second] {
            node.send_to(&packet, ("127.0.0.1", port)).unwrap();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while dmx.status().nodes.first().is_none_or(|n| n.ports_out.len() < 2) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let nodes = dmx.status().nodes;
        assert_eq!((nodes.len(), nodes[0].name.as_str(), &nodes[0].ports_out[..]), (1, "DMX-Node 4", &[1, 3][..]));
    }

    /// DMX in: the first frame is the baseline (faders already up press nothing), then ArtDmx on the
    /// input's port becomes an event per channel that changed, none for a frame that repeats or for
    /// another port; the desk's last frame is kept for the Control panel.
    #[test]
    fn dmx_in_sends_only_changed_channels() {
        let dmx = Dmx::open();
        let (events, got) = std::sync::mpsc::channel();
        dmx.listen_dmx(Some(DmxIn { port: DeskPort::ArtNet(1), events, wake: Arc::new(|| {}) }));
        let port = dmx.status().bound.expect("a socket").port();
        let desk = UdpSocket::bind("127.0.0.1:0").unwrap();
        let send = |port_address: u16, data: &[u8]| desk.send_to(&artnet::art_dmx(1, port_address, data), ("127.0.0.1", port)).unwrap();
        let wait = || got.recv_timeout(std::time::Duration::from_secs(2)).expect("an event");
        send(1, &[0, 0, 0, 255]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while dmx.status().desk.is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(got.try_recv().is_err(), "the first frame is the baseline, no event");
        send(1, &[0, 255, 0, 128]);
        let (first, second) = (wait(), wait());
        assert_eq!((first.source, first.value), (crate::Source::Dmx { channel: 2 }, 1.0));
        assert_eq!(second.source, crate::Source::Dmx { channel: 4 });
        send(1, &[0, 255, 0, 128]);
        send(2, &[9, 9, 9]);
        send(1, &[0, 255, 7, 128]);
        assert_eq!(wait().source, crate::Source::Dmx { channel: 3 }, "the repeat and the other port gave nothing");
        assert_eq!(dmx.status().desk.map(|(channels, ip)| (channels[2], ip)), Some((7, [127, 0, 0, 1])));
    }

    /// The tests that bind sACN's UDP 5568 take turns.
    static SACN_PORT: Mutex<()> = Mutex::new(());

    /// D1: DMX in from an sACN universe: our own sender's packets to this computer become events for
    /// the channels that changed after the baseline, with the source's priority kept for the panel;
    /// another universe gives nothing.
    #[test]
    fn dmx_in_over_sacn_hears_our_own_sender() {
        let _port = lock(&SACN_PORT);
        let desk = Dmx::open();
        let dmx = Dmx::open();
        let (events, got) = std::sync::mpsc::channel();
        dmx.listen_dmx(Some(DmxIn { port: DeskPort::Sacn { sacn: 7 }, events, wake: Arc::new(|| {}) }));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let here = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let mut channels = [0u8; 512];
        // the baseline: sent until it lands (the thread binds first)
        while dmx.status().desk.is_none() && std::time::Instant::now() < deadline {
            if let Some(error) = dmx.status().error.filter(|e| e.starts_with("sACN in")) {
                return eprintln!("skipped: {error}"); // another sACN program holds 5568 here
            }
            desk.send_sacn(here, &[(7, channels)], 120);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(dmx.status().desk_priority, Some(120));
        assert!(got.try_recv().is_err(), "the first frame is the baseline, no event");
        desk.send_sacn(here, &[(8, [255; 512])], 120);
        channels[4] = 255;
        desk.send_sacn(here, &[(7, channels)], 120);
        let event = got.recv_timeout(std::time::Duration::from_secs(2)).expect("an event");
        assert_eq!((event.source, event.value), (crate::Source::Dmx { channel: 5 }, 1.0));
        assert!(got.try_recv().is_err(), "universe 8 gave nothing");
        // straight on to universe 8: the new thread waits for the old one to let go of 5568
        let (events, got) = std::sync::mpsc::channel();
        dmx.listen_dmx(Some(DmxIn { port: DeskPort::Sacn { sacn: 8 }, events, wake: Arc::new(|| {}) }));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while dmx.status().desk.is_none() && std::time::Instant::now() < deadline {
            desk.send_sacn(here, &[(8, [0; 512])], 100);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(dmx.status().error, None, "the switch found 5568 free again");
        desk.send_sacn(here, &[(8, [9; 512])], 100);
        assert!(got.recv_timeout(std::time::Duration::from_secs(2)).is_ok(), "universe 8 is heard");
    }

    /// sACN to a node arrives as an E1.31 data packet of that universe at that priority.
    #[test]
    fn sacn_to_a_node_arrives_as_e131_data() {
        let _port = lock(&SACN_PORT);
        // sACN goes to port 5568 only; another sACN program holding it here leaves nothing to test
        let Ok(listener) = UdpSocket::bind(("127.0.0.1", sacn::PORT)) else { return };
        listener.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let dmx = Dmx::open();
        let mut channels = [0u8; 512];
        channels[..2].copy_from_slice(&[255, 7]);
        dmx.send_sacn(Some(IpAddr::V4(Ipv4Addr::LOCALHOST)), &[(3, channels)], 120);
        let mut packet = [0u8; 700];
        let (size, _) = listener.recv_from(&mut packet).unwrap();
        let got = sacn::parse_data(&packet[..size]).expect("an E1.31 data packet");
        assert_eq!((got.universe, got.priority, &got.data[..2], got.data.len()), (3, 120, &[255, 7][..], 512));
    }

    #[test]
    fn a_failed_send_is_an_error_and_never_waits() {
        let dmx = Dmx::open();
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            // an IPv4 socket cannot send to an IPv6 address
            dmx.send_to("[::1]:6454".parse().unwrap(), &[(0, [0; 512])], false);
        }
        assert!(started.elapsed() < std::time::Duration::from_millis(200), "{:?}", started.elapsed());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while dmx.status().error.is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let status = dmx.status();
        assert!(status.error.is_some() && status.dropped > 0, "{status:?}");
    }
}
