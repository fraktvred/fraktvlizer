//! The phone companion's server: a web page on
//! the local network that a phone opens from Settings › Phone remote's QR code, and a WebSocket it keeps
//! open. The code carries a random token; without it nothing but the fonts is served. The server
//! never touches the show: later milestones hand the phone's actions to the UI by a channel.
//!
//! Threads: "companion" accepts, and each phone gets a "companion phone" thread of its own (sync
//! tungstenite, no async runtime), at most `MOST_PHONES` at once, so a flood of connections from
//! the venue's network can't start threads without end.
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, Role, WebSocket, WebSocketConfig};
use tungstenite::{Error as WsError, Message};

mod act;
mod said;
mod state;
#[cfg(test)]
mod tests;
mod tiles;

pub use said::Act;
use said::{Clock, Said};

/// The port tried first; taken, the system picks a free one (the QR code carries whichever).
pub const PORT: u16 = 7700;
/// Connections handled at once, pages and fonts included.
const MOST_PHONES: usize = 16;
/// The longest request head read: the page's requests are a few hundred bytes.
const MOST_HEAD: usize = 8 * 1024;
/// How long a connection may take to send its request head.
const HEAD_TIME: Duration = Duration::from_secs(5);
/// How often a phone hears from the server while nothing else is said: the page counts the
/// server gone after three of these unheard (`page.html` `SILENT`), since a browser can't see pings.
const ALIVE_EVERY: Duration = Duration::from_secs(2);
/// The first alive messages after a connect come this often, `QUICK_ALIVES` of them, so the clocks
/// agree (and Downbeat stops saying "Syncing…") within a second instead of after several.
const ALIVE_QUICKLY: Duration = Duration::from_millis(150);
const QUICK_ALIVES: u32 = 8;
/// How long a phone's thread waits for its socket before it looks for new state to send: the
/// laptop's changes reach the phone at most this late.
const READ_WAIT: Duration = Duration::from_millis(15);
/// The longest message a phone may send: the page's are under 200 bytes.
const MOST_SAID: usize = 16 * 1024;
/// The close code a phone gets for a token that is not (or no longer) the one in Settings: the
/// page then asks for the new code instead of reconnecting.
pub const CLOSE_BAD_TOKEN: u16 = 4001;

const PAGE: &str = include_str!("companion/page.html");
const RUSSO_ONE: &[u8] = include_bytes!("../fonts/RussoOne-Regular.ttf");

/// The running server; dropping it stops the server and closes every phone within about a second.
pub struct Server {
    port: u16,
    shared: Arc<Shared>,
    accepting: Option<JoinHandle<()>>,
    /// What the phones asked, for the UI's frame (`App::companion_act`).
    acts: Receiver<Act>,
    /// Where the pictures thread hands the tiles it read back (`output::ReadBack::to`).
    cells_in: SyncSender<output::Cells>,
}

/// One part of the state the phones are told (`state.rs`): its name, its JSON, and a number bumped
/// on every change, so each phone's thread sends what it hasn't sent yet. A phone that connects sends
/// them all; a sleeping one never builds up a queue, it just finds the newest when it wakes.
struct Section {
    name: &'static str,
    json: String,
    version: u64,
}

/// What the server's threads share with the UI.
struct Shared {
    token: Mutex<String>,
    /// Bumped with every new token: a phone's thread whose generation is older closes it.
    generation: AtomicU64,
    stop: AtomicBool,
    /// The phones with a WebSocket open, by address.
    phones: Mutex<Vec<SocketAddr>>,
    /// Connections being handled, pages included (`MOST_PHONES`).
    busy: AtomicUsize,
    wake: control::Wake,
    /// The app's clock (`App::start`): taps and alive messages are in its seconds.
    start: Instant,
    sections: Mutex<Vec<Section>>,
    acts: Sender<Act>,
    /// The newest tile pictures (`tiles.rs`), and how many phones show them.
    tiles: Mutex<tiles::Tiles>,
    watching: AtomicUsize,
    /// Bytes of tile pictures sent to phones, for `FRAKTVLIZER_PHONE_COST`.
    tile_bytes: AtomicU64,
}

impl Server {
    /// Listens on every interface, on `PORT` or else a free port. `wake` is called when a phone
    /// comes or goes, so Settings shows it without waiting for the pointer.
    pub fn start(token: String, wake: control::Wake, start: Instant) -> io::Result<Server> {
        let listener = TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind(("0.0.0.0", 0)))?;
        let port = listener.local_addr()?.port();
        // polled, so a stop is seen without a connection to wake the accept
        listener.set_nonblocking(true)?;
        let (acts_in, acts) = std::sync::mpsc::channel();
        // one set of tiles waiting at most: the pictures thread drops a read rather than queue it
        let (cells_in, cells) = std::sync::mpsc::sync_channel(1);
        let shared = Arc::new(Shared {
            token: Mutex::new(token),
            generation: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            phones: Mutex::new(Vec::new()),
            busy: AtomicUsize::new(0),
            wake,
            start,
            sections: Mutex::new(Vec::new()),
            acts: acts_in,
            tiles: Mutex::default(),
            watching: AtomicUsize::new(0),
            tile_bytes: AtomicU64::new(0),
        });
        let accepting = {
            let shared = shared.clone();
            std::thread::Builder::new().name("companion".into()).spawn(move || accept(&listener, &shared, &cells))?
        };
        Ok(Server { port, shared, accepting: Some(accepting), acts, cells_in })
    }

    /// What the pictures thread is asked to read back for the phones: Jam's eight tiles, while a
    /// phone shows them; None otherwise, so no phone costs the thread anything.
    pub fn read_back(&self) -> Option<output::ReadBack> {
        (self.shared.watching.load(Ordering::SeqCst) > 0).then(|| output::ReadBack {
            numbers: (0..8).collect(),
            every: tiles::TILES_EVERY,
            to: self.cells_in.clone(),
        })
    }

    /// Part `name` of the state phones are told is now `json`; only a change reaches them.
    pub fn publish(&self, name: &'static str, json: String) {
        let mut sections = engine::lock(&self.shared.sections);
        match sections.iter_mut().find(|section| section.name == name) {
            Some(section) if section.json == json => {}
            Some(section) => (section.json, section.version) = (json, section.version + 1),
            None => sections.push(Section { name, json, version: 1 }),
        }
    }

    /// What the phones asked since the last frame, oldest first.
    pub fn acts(&self) -> Vec<Act> {
        self.acts.try_iter().collect()
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// How many phones have the page open and connected.
    pub fn phones(&self) -> usize {
        engine::lock(&self.shared.phones).len()
    }

    /// A new pairing code: phones paired with the old one are closed and must scan again.
    pub fn set_token(&self, token: &str) {
        let mut held = engine::lock(&self.shared.token);
        if *held != token {
            *held = token.to_string();
            self.shared.generation.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // the accept loop sleeps at most 50 ms; the phones' threads see `stop` within a read timeout
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// A new pairing token: 128 bits from the OS's randomness, as hex. `RandomState` seeds its keys
/// from the OS, so no random crate is needed for two numbers.
pub fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let half = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", half(), half())
}

/// The address phones on this computer's network reach it by: the one the system would send
/// from. Connecting a UDP socket sends nothing; it only asks the routing table.
/// shortcut: one address, the default route's; a hotspot on a second interface without the
/// default route is not offered. List every interface if that bites at a venue.
pub fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// The page's address with the token, as the QR code carries it.
pub fn url(ip: IpAddr, port: u16, token: &str) -> String {
    format!("http://{}/?t={token}", SocketAddr::new(ip, port))
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>, cells: &Receiver<output::Cells>) {
    let tell = std::env::var_os("FRAKTVLIZER_PHONE_COST").is_some();
    let mut told = Instant::now();
    while !shared.stop.load(Ordering::SeqCst) {
        // on this thread, never on the pictures thread: JPEG takes milliseconds
        if let Some(took) = tiles::encode(cells, shared)
            && tell
        {
            eprintln!("phone tiles: encoded in {:.2} ms", took.as_secs_f64() * 1000.0);
        }
        if tell && told.elapsed() >= Duration::from_secs(5) {
            let bytes = shared.tile_bytes.swap(0, Ordering::Relaxed);
            eprintln!("phone tiles: {:.0} KB/s sent", bytes as f64 / 1024.0 / told.elapsed().as_secs_f64());
            told = Instant::now();
        }
        match listener.accept() {
            Ok((stream, from)) => {
                if shared.busy.load(Ordering::SeqCst) >= MOST_PHONES {
                    continue; // dropped: closes it
                }
                shared.busy.fetch_add(1, Ordering::SeqCst);
                let shared_here = shared.clone();
                let started = std::thread::Builder::new().name("companion phone".into()).spawn(move || {
                    // a failed connection is the phone's problem (it reconnects), never the app's
                    let _ = serve(stream, from, &shared_here);
                    shared_here.busy.fetch_sub(1, Ordering::SeqCst);
                });
                if started.is_err() {
                    shared.busy.fetch_sub(1, Ordering::SeqCst);
                }
            }
            // short: the tiles read back are encoded at this pace too
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                engine::trail::note(format!("companion: accept failed: {e}"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// One request as the server reads it.
#[derive(Debug, PartialEq)]
struct Request {
    path: String,
    token: Option<String>,
    /// `Sec-WebSocket-Key` of an upgrade.
    socket_key: Option<String>,
}

/// The method's path and query, and the WebSocket key, from a request head. None for anything
/// that is not a GET.
fn parse(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    if first.next()? != "GET" {
        return None;
    }
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token = query.split('&').find_map(|pair| pair.strip_prefix("t=")).map(str::to_string);
    let socket_key = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim().eq_ignore_ascii_case("sec-websocket-key").then(|| value.trim().to_string())
    });
    Some(Request { path: path.to_string(), token, socket_key })
}

/// Compares in time independent of where the two differ, so the token can't be guessed a
/// character at a time from how fast a refusal comes.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |differ, (x, y)| differ | (x ^ y)) == 0
}

fn serve(mut stream: TcpStream, from: SocketAddr, shared: &Arc<Shared>) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(HEAD_TIME))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let head = read_head(&mut stream)?;
    let Some(request) = parse(&head) else { return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"GET only") };
    let paired = {
        let token = engine::lock(&shared.token);
        request.token.as_deref().is_some_and(|given| !token.is_empty() && same(given, &token))
    };
    match (request.path.as_str(), request.socket_key) {
        // fonts are no secret, and the refusal page wants them too
        ("/font/inter", _) => respond_cached(&mut stream, "font/ttf", crate::style::INTER),
        ("/font/medium", _) => respond_cached(&mut stream, "font/ttf", crate::style::INTER_MEDIUM),
        ("/font/mono", _) => respond_cached(&mut stream, "font/ttf", crate::style::GEIST_MONO),
        ("/font/russo", _) => respond_cached(&mut stream, "font/ttf", RUSSO_ONE),
        // the page itself always loads: without the token it says to scan the code
        ("/", None) => respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        ("/ws", Some(key)) => {
            let socket = upgrade(stream, &key)?;
            phone(socket, from, paired, shared);
            Ok(())
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"Not here"),
    }
}

/// Reads up to the blank line that ends a request head; a GET has no body to wait for.
fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        if head.len() > MOST_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too long"));
        }
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(&chunk[..read]);
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)
}

fn respond_cached(stream: &mut TcpStream, kind: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: max-age=604800\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)
}

/// Answers a WebSocket upgrade by hand (the head is already read, so tungstenite's own accept,
/// which wants to read it, can't be used) and wraps the stream.
fn upgrade(mut stream: TcpStream, key: &str) -> io::Result<WebSocket<TcpStream>> {
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    let head =
        format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    // short, so new state goes out without waiting for the phone to speak
    stream.set_read_timeout(Some(READ_WAIT))?;
    let config = WebSocketConfig::default().max_message_size(Some(MOST_SAID)).max_frame_size(Some(MOST_SAID));
    Ok(WebSocket::from_raw_socket(stream, Role::Server, Some(config)))
}

/// The hello a phone gets first: who it reached.
fn hello() -> String {
    serde_json::json!({ "hello": "Fraktvlizer", "version": env!("CARGO_PKG_VERSION"), "name": computer_name() }).to_string()
}

/// The computer's network name, which the page's top bar shows (board P1: "Connected to Studio
/// Mac"): the host name without macOS's ".local", or Windows' computer name. None where it can't be read.
fn computer_name() -> Option<String> {
    #[cfg(unix)]
    let name = {
        let mut bytes = [0u8; 256];
        // SAFETY: gethostname writes at most the length handed to it into the buffer handed to it
        let read = unsafe { libc::gethostname(bytes.as_mut_ptr().cast(), bytes.len()) };
        let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        (read == 0).then(|| String::from_utf8_lossy(&bytes[..end]).into_owned())?
    };
    #[cfg(not(unix))]
    let name = std::env::var("COMPUTERNAME").ok()?;
    let name = name.strip_suffix(".local").unwrap_or(&name).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// An alive message: the app's time, which the page answers with its own (`Said::Pong`), and the
/// offset the clocks agree on so far (phone seconds minus app seconds; null until known).
fn alive(now: f64, offset: Option<f64>) -> String {
    let offset = offset.map_or("null".to_string(), |offset| format!("{offset:.4}"));
    format!(r#"{{"alive":{now:.4},"offset":{offset}}}"#)
}

/// The sections that changed since this phone was sent them (all of them for a new phone), as one
/// `{"set":{name: json, ...}}` message; None when nothing did.
fn news(sections: &Mutex<Vec<Section>>, sent: &mut Vec<(&'static str, u64)>) -> Option<String> {
    let sections = engine::lock(sections);
    let mut parts = Vec::new();
    for section in sections.iter() {
        match sent.iter_mut().find(|(name, _)| *name == section.name) {
            Some((_, version)) if *version == section.version => continue,
            Some((_, version)) => *version = section.version,
            None => sent.push((section.name, section.version)),
        }
        parts.push(format!("{:?}:{}", section.name, section.json));
    }
    (!parts.is_empty()).then(|| format!(r#"{{"set":{{{}}}}}"#, parts.join(",")))
}

/// One phone's connection until it closes, the token changes or the server stops. An unpaired
/// phone is told why and closed, so the page asks for the code instead of retrying.
fn phone(mut socket: WebSocket<TcpStream>, from: SocketAddr, paired: bool, shared: &Arc<Shared>) {
    if !paired {
        let _ = socket.close(Some(CloseFrame { code: CloseCode::from(CLOSE_BAD_TOKEN), reason: "scan the code in Settings".into() }));
        let _ = socket.flush();
        return;
    }
    let generation = shared.generation.load(Ordering::SeqCst);
    engine::lock(&shared.phones).push(from);
    engine::trail::note(format!("companion: a phone connected from {from}"));
    (shared.wake)();
    let mut said = Instant::now();
    let mut open = socket.send(Message::text(hello())).is_ok();
    // the version of each section this phone was sent last
    let mut sent: Vec<(&'static str, u64)> = Vec::new();
    let (mut clock, mut alives) = (Clock::default(), 0);
    // whether the page shows Jam's tiles, and the set of tile pictures it was sent last
    let (mut watching, mut tiles_sent) = (false, 0);
    while open {
        if shared.stop.load(Ordering::SeqCst) {
            let _ = socket.close(None);
            let _ = socket.flush();
            break;
        }
        if shared.generation.load(Ordering::SeqCst) != generation {
            let reason = "a new code was made";
            let _ = socket.close(Some(CloseFrame { code: CloseCode::from(CLOSE_BAD_TOKEN), reason: reason.into() }));
            let _ = socket.flush();
            break;
        }
        if let Some(news) = news(&shared.sections, &mut sent) {
            open = socket.send(Message::text(news)).is_ok();
        }
        if watching && open {
            let fresh = {
                let tiles = engine::lock(&shared.tiles);
                (tiles.version != tiles_sent).then(|| (tiles.version, tiles.messages.clone()))
            };
            // a phone on a slow link blocks only its own thread here, and then gets the newest set, never a queue
            if let Some((version, messages)) = fresh {
                tiles_sent = version;
                for message in messages {
                    shared.tile_bytes.fetch_add(message.len() as u64, Ordering::Relaxed);
                    open = open && socket.send(Message::binary(message)).is_ok();
                }
            }
        }
        let every = if alives < QUICK_ALIVES { ALIVE_QUICKLY } else { ALIVE_EVERY };
        if open && (alives == 0 || said.elapsed() >= every) {
            let now = shared.start.elapsed().as_secs_f64();
            open = socket.send(Message::text(alive(now, clock.offset()))).is_ok();
            (said, alives) = (Instant::now(), alives + 1);
        }
        match socket.read() {
            Ok(Message::Close(_)) => open = false,
            Ok(Message::Text(text)) => {
                // anything that isn't one of the page's messages is ignored, never trusted
                let Ok(heard) = serde_json::from_str::<Said>(&text) else { continue };
                let now = shared.start.elapsed().as_secs_f64();
                let act = match heard {
                    Said::Pong { laptop, phone } => {
                        clock.sample(laptop, phone, now, Instant::now());
                        None
                    }
                    Said::Tap { phone } => Some(Act::Tap(clock.tap(phone, now))),
                    Said::Watch { tiles } => {
                        if tiles != watching {
                            watching = tiles;
                            if tiles {
                                shared.watching.fetch_add(1, Ordering::SeqCst)
                            } else {
                                shared.watching.fetch_sub(1, Ordering::SeqCst)
                            };
                            tiles_sent = 0;
                        }
                        None
                    }
                    other => said::check(other),
                };
                if let Some(act) = act {
                    let _ = shared.acts.send(act);
                    (shared.wake)();
                }
            }
            Ok(_) => {}
            Err(WsError::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(_) => open = false,
        }
    }
    if watching {
        shared.watching.fetch_sub(1, Ordering::SeqCst);
    }
    engine::lock(&shared.phones).retain(|phone| *phone != from);
    engine::trail::note(format!("companion: the phone at {from} went"));
    (shared.wake)();
}

/// The UI's side: the server while Settings › Phone remote is on.
#[derive(Default)]
pub struct Companion {
    pub server: Option<Server>,
    /// Why the server isn't running although it was asked to (a bind refused).
    pub problem: Option<String>,
    /// The setting the server was last started or stopped for.
    on: bool,
    /// Until when a phone's finger counts as on a value box (`Companion::holding`).
    held_until: Option<Instant>,
}

impl crate::App {
    /// Starts or stops the server as Settings asks, and hands it a new token. Each frame; does
    /// something only when the setting or the token changed, so a refused bind is not retried
    /// every frame (switching it off and on again retries).
    pub(crate) fn companion_tend(&mut self) {
        if self.prefs.phone && self.prefs.phone_token.is_empty() {
            let mut prefs = self.prefs.clone();
            prefs.phone_token = new_token();
            self.prefs = prefs;
            self.save_settings();
        }
        if self.prefs.phone != self.companion.on {
            self.companion.on = self.prefs.phone;
            self.companion.server = None; // frees the port before a new bind
            self.companion.problem = None;
            if self.prefs.phone {
                let wake = self.wake.clone().unwrap_or_else(|| Arc::new(|| {}));
                match Server::start(self.prefs.phone_token.clone(), wake, self.start) {
                    Ok(server) => self.companion.server = Some(server),
                    Err(e) => self.companion.problem = Some(format!("Can't listen for phones: {e}")),
                }
            }
        }
        if let Some(server) = &self.companion.server {
            server.set_token(&self.prefs.phone_token);
        }
    }
}
