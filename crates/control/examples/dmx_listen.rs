//! What the app sends to the lights, seen as a node would: a DMX listener for Art-Net and sACN, to check the
//! lights desk, pixel mapping, strobe caps and fog without fixtures.
//!
//! ```sh
//! cargo dmx-listen [--seconds N] [--sacn 1,2] [--watch 0.010,1.001] [--quiet]
//! ```
//!
//! - Art-Net on UDP 6454: the app binds 6454 only when it is free and else sends from another port, so start this
//!   first, or set the bridge's node to 127.0.0.1. Universes are port addresses, as the Bridge view shows them.
//! - sACN on UDP 5568: joins the multicast groups of the `--sacn` universes (1 to 4 by default).
//! - Each universe prints a line when it changes (at most five a second): who sends, packets a second, and the
//!   channels that are not 0 as `channel=level`.
//! - `--watch U.CCC` follows one channel (universe U, channel CCC from 1): each rise from 0 and fall to 0 with its
//!   time, and in the summary the most rises in any one second (a strobe's flashes) and the longest time on
//!   (fog's max-on time).
//! - `--seconds N` stops after N seconds with a summary of every universe and watched channel; without it, it runs
//!   until stopped. `--quiet` prints only the summary.
//!
//! The packets are read here by the protocols' own layouts, not by `control`'s parsers, so this checks our sender
//! against the specs rather than against itself.

use std::collections::{BTreeMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

const ARTNET_PORT: u16 = 6454;
const SACN_PORT: u16 = 5568;
/// Least time between two printed lines of one universe.
const PRINT_EVERY: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Protocol {
    ArtNet,
    Sacn,
}

impl Protocol {
    fn name(self) -> &'static str {
        match self {
            Protocol::ArtNet => "artnet",
            Protocol::Sacn => "sacn",
        }
    }
}

struct Frame {
    protocol: Protocol,
    universe: u16,
    from: IpAddr,
    priority: Option<u8>,
    levels: Vec<u8>,
}

/// An ArtDmx (Art-Net 4: id "Art-Net\0", opcode 0x5000 low byte first, version, sequence, physical, SubUni, Net,
/// length high byte first, then the levels).
fn art_dmx(packet: &[u8]) -> Option<(u16, Vec<u8>)> {
    if packet.len() < 18 || &packet[..8] != b"Art-Net\0" || packet[8..10] != [0x00, 0x50] {
        return None;
    }
    let universe = u16::from(packet[14]) | u16::from(packet[15] & 0x7f) << 8;
    let length = usize::from(u16::from_be_bytes([packet[16], packet[17]]));
    Some((universe, packet.get(18..18 + length.min(512))?.to_vec()))
}

/// An E1.31 data packet (ACN identifier at 4, root vector 4, framing vector 2, universe at 113, priority at 108,
/// DMP property count at 123, START code at 125 then the levels); preview data and START codes other than 0 are
/// left out, as a fixture would.
fn sacn_data(packet: &[u8]) -> Option<(u16, u8, Vec<u8>)> {
    if packet.len() < 126 || &packet[4..16] != b"ASC-E1.17\0\0\0" {
        return None;
    }
    let root_vector = u32::from_be_bytes(packet[18..22].try_into().ok()?);
    let framing_vector = u32::from_be_bytes(packet[40..44].try_into().ok()?);
    let preview = packet[112] & 0x80 != 0;
    if root_vector != 4 || framing_vector != 2 || preview || packet[125] != 0 {
        return None;
    }
    let universe = u16::from_be_bytes([packet[113], packet[114]]);
    let count = usize::from(u16::from_be_bytes([packet[123], packet[124]]));
    Some((universe, packet[108], packet.get(126..125 + count.clamp(1, 513))?.to_vec()))
}

fn receive(socket: UdpSocket, protocol: Protocol, frames: Sender<Frame>) {
    let mut buffer = [0u8; 1500];
    loop {
        let Ok((size, from)) = socket.recv_from(&mut buffer) else { continue };
        let packet = &buffer[..size];
        let frame = match protocol {
            Protocol::ArtNet => art_dmx(packet).map(|(universe, levels)| (universe, None, levels)),
            Protocol::Sacn => sacn_data(packet).map(|(universe, priority, levels)| (universe, Some(priority), levels)),
        };
        if let Some((universe, priority, levels)) = frame
            && frames.send(Frame { protocol, universe, from: from.ip(), priority, levels }).is_err()
        {
            return;
        }
    }
}

#[derive(Default)]
struct Universe {
    packets: u64,
    first: Option<Instant>,
    last: Option<Instant>,
    levels: Vec<u8>,
    most: Vec<u8>,
    sources: BTreeMap<String, u64>,
    printed: Option<Instant>,
    /// Packets since the last printed line, and when that count started.
    recent: (u64, Option<Instant>),
}

/// A followed channel: its rises and falls.
struct Watch {
    protocol: Option<Protocol>,
    universe: u16,
    channel: usize,
    on_since: Option<Instant>,
    /// When its universe last came: a channel still on is on until then, not until the summary.
    seen: Option<Instant>,
    rises: Vec<Instant>,
    longest_on: Duration,
    most: u8,
}

impl Watch {
    fn parse(text: &str) -> Option<Watch> {
        let (universe, channel) = text.split_once('.')?;
        let channel: usize = channel.parse().ok()?;
        (1..=512).contains(&channel).then_some(())?;
        Some(Watch {
            protocol: None,
            universe: universe.parse().ok()?,
            channel,
            on_since: None,
            seen: None,
            rises: Vec::new(),
            longest_on: Duration::ZERO,
            most: 0,
        })
    }

    fn name(&self) -> String {
        format!("{}.{:03}", self.universe, self.channel)
    }

    fn see(&mut self, protocol: Protocol, level: u8, now: Instant, start: Instant, quiet: bool) {
        self.protocol = Some(protocol);
        self.most = self.most.max(level);
        self.seen = Some(now);
        let at = (now - start).as_secs_f64();
        match (self.on_since, level > 0) {
            (None, true) => {
                self.on_since = Some(now);
                self.rises.push(now);
                if !quiet {
                    println!("  {} {} ↑ {level} at {at:.3} s", protocol.name(), self.name());
                }
            }
            (Some(since), false) => {
                self.longest_on = self.longest_on.max(now - since);
                self.on_since = None;
                if !quiet {
                    println!("  {} {} ↓ at {at:.3} s, on {:.0} ms", protocol.name(), self.name(), (now - since).as_secs_f64() * 1000.0);
                }
            }
            _ => {}
        }
    }

    /// Rises a second from the median gap between two, steadier than a count in a window.
    fn rate(&self) -> Option<f64> {
        let mut gaps: Vec<f64> = self.rises.windows(2).map(|w| (w[1] - w[0]).as_secs_f64()).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2).filter(|g| **g > 0.0).map(|g| 1.0 / g)
    }

    /// The most rises within any one second.
    fn most_in_a_second(&self) -> usize {
        (0..self.rises.len())
            .map(|i| self.rises[i..].iter().take_while(|t| **t - self.rises[i] < Duration::from_secs(1)).count())
            .max()
            .unwrap_or(0)
    }
}

fn shown(levels: &[u8]) -> String {
    let on: Vec<String> = levels.iter().enumerate().filter(|(_, l)| **l > 0).map(|(i, l)| format!("{}={l}", i + 1)).collect();
    match on.len() {
        0 => "all 0".into(),
        n if n > 32 => format!("{} … +{} more", on[..32].join(" "), n - 32),
        _ => on.join(" "),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut seconds = None;
    let mut sacn: Vec<u16> = vec![1, 2, 3, 4];
    let mut watches: Vec<Watch> = Vec::new();
    let mut quiet = false;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let mut next = || words.next().cloned().unwrap_or_default();
        match word.as_str() {
            "--seconds" => seconds = next().parse::<f64>().ok().map(Duration::from_secs_f64),
            "--sacn" => sacn = next().split(',').filter_map(|u| u.trim().parse().ok()).collect(),
            "--watch" => {
                for text in next().split(',') {
                    match Watch::parse(text.trim()) {
                        Some(watch) => watches.push(watch),
                        None => {
                            eprintln!("--watch takes U.CCC, a universe and a channel from 1 to 512: {text}");
                            std::process::exit(2);
                        }
                    }
                }
            }
            "--quiet" => quiet = true,
            _ => {
                eprintln!("usage: cargo dmx-listen [--seconds N] [--sacn 1,2] [--watch U.CCC,…] [--quiet]");
                std::process::exit(2);
            }
        }
    }

    let (frames, arriving) = channel();
    match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, ARTNET_PORT)) {
        Ok(socket) => {
            let frames = frames.clone();
            std::thread::Builder::new().name("artnet-listen".into()).spawn(move || receive(socket, Protocol::ArtNet, frames)).unwrap();
            eprintln!("listening: Art-Net on {ARTNET_PORT}");
        }
        Err(e) => eprintln!(
            "Art-Net: UDP {ARTNET_PORT} is taken ({e}): another Art-Net program, or the app, holds it. Start this before the app, \
             or send to a node on another computer."
        ),
    }
    match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, SACN_PORT)) {
        Ok(socket) => {
            let joined: Vec<u16> = sacn
                .iter()
                .copied()
                .filter(|&u| socket.join_multicast_v4(&Ipv4Addr::new(239, 255, (u >> 8) as u8, u as u8), &Ipv4Addr::UNSPECIFIED).is_ok())
                .collect();
            std::thread::Builder::new().name("sacn-listen".into()).spawn(move || receive(socket, Protocol::Sacn, frames)).unwrap();
            eprintln!("listening: sACN on {SACN_PORT}, universes {joined:?}");
        }
        Err(e) => eprintln!("sACN: UDP {SACN_PORT} is taken ({e}): the app's sACN DMX in holds it while it listens to a desk."),
    }

    let start = Instant::now();
    let mut universes: BTreeMap<(Protocol, u16), Universe> = BTreeMap::new();
    loop {
        let left = seconds.map(|s| s.saturating_sub(start.elapsed()));
        if left == Some(Duration::ZERO) {
            break;
        }
        let Ok(frame) = arriving.recv_timeout(left.unwrap_or(Duration::from_secs(3600)).min(Duration::from_millis(250))) else {
            continue;
        };
        let now = Instant::now();
        let u = universes.entry((frame.protocol, frame.universe)).or_default();
        u.packets += 1;
        u.first.get_or_insert(now);
        u.last = Some(now);
        let source = match frame.priority {
            Some(p) => format!("{} priority {p}", frame.from),
            None => frame.from.to_string(),
        };
        *u.sources.entry(source.clone()).or_default() += 1;
        if u.most.len() < frame.levels.len() {
            u.most.resize(frame.levels.len(), 0);
        }
        for (most, level) in u.most.iter_mut().zip(&frame.levels) {
            *most = (*most).max(*level);
        }
        for watch in watches.iter_mut().filter(|w| w.universe == frame.universe && w.protocol.is_none_or(|p| p == frame.protocol)) {
            watch.see(frame.protocol, frame.levels.get(watch.channel - 1).copied().unwrap_or(0), now, start, quiet);
        }
        let changed = u.levels != frame.levels;
        u.levels = frame.levels;
        u.recent.0 += 1;
        let since = *u.recent.1.get_or_insert(now);
        let due = u.printed.is_none_or(|t| now - t >= PRINT_EVERY);
        if changed && due && !quiet {
            let rate = u.recent.0 as f64 / (now - since).as_secs_f64().max(PRINT_EVERY.as_secs_f64());
            println!(
                "{:7.3} s  {} {}  from {source}  {rate:.0}/s  {}",
                (now - start).as_secs_f64(),
                frame.protocol.name(),
                frame.universe,
                shown(&u.levels)
            );
            u.printed = Some(now);
            u.recent = (0, Some(now));
        }
    }

    let took = start.elapsed().as_secs_f64();
    println!("\nsummary after {took:.1} s");
    if universes.is_empty() {
        println!("  nothing received");
    }
    for ((protocol, universe), u) in &universes {
        // a rate over the time packets came, not the time after the sender stopped
        let span = u.first.zip(u.last).map_or(0.0, |(f, l)| (l - f).as_secs_f64()).max(1e-3);
        let sources: Vec<String> = u.sources.iter().map(|(s, n)| format!("{s} ({n})")).collect();
        println!("  {} {universe}: {} packets, {:.1}/s, from {}", protocol.name(), u.packets, u.packets as f64 / span, sources.join(", "));
        println!("    highest levels: {}", shown(&u.most));
        println!("    last levels:    {}", shown(&u.levels));
    }
    let mut named: HashSet<String> = HashSet::new();
    for watch in &watches {
        if !named.insert(watch.name()) {
            continue;
        }
        let still_on = watch.on_since.zip(watch.seen).map(|(since, seen)| seen - since).unwrap_or_default();
        println!(
            "  watch {}: {} rises ({}), at most {} in one second, longest on {:.0} ms{}, highest level {}",
            watch.name(),
            watch.rises.len(),
            watch.rate().map_or("no rate".into(), |hz| format!("{hz:.2} a second")),
            watch.most_in_a_second(),
            watch.longest_on.max(still_on).as_secs_f64() * 1000.0,
            if watch.on_since.is_some() { " (still on)" } else { "" },
            watch.most
        );
    }
}
